use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ratatui::widgets::ListState;

use super::issue::{clear_recent, open_in_browser, open_issue, yank_url};
use super::nav::{
    ascend, cycle_panel, cycle_view, cycle_view_group, cycle_view_sort, descend, history_step,
    jump_edge, jump_panel, move_selection, scroll_half,
};
use super::{Outcome, StatusEdit};
use crate::api::{Credential, IssueRef};
use crate::tui::accounts::AccountOrigin;
use crate::tui::action::{self, Action, ConfirmInput, InputInput, MenuInput};
use crate::tui::app::App;
use crate::tui::comments;
use crate::tui::feed::{force_feed, reload, FeedKey};
use crate::tui::focus::{DetailView, Direction, Edge, Focus};
use crate::tui::images::{open_image_view, toggle_images};
use crate::tui::issue_edit::{
    open_assign_picker, open_labels, open_priority_picker, open_status_picker, AssignOptions,
    Picker, PickerKind, SearchPhase,
};
use crate::tui::message::{ApiCommand, Commands, Effect, Effects, RuntimeCommand};
use crate::tui::overlay::{
    Confirm, Input, InputPurpose, Menu, ModalOverlay, Overlay, Prefix, PrefixUnder,
};
use crate::tui::reactions::{open_reactions, toggle_reaction};
use crate::tui::search::{find_step, open_find, Search};
use crate::tui::status::Status;
use crate::tui::{accounts, problems};

pub(crate) fn apply_outcome(app: &mut App, outcome: Outcome) -> Commands {
    match outcome {
        Outcome::Set {
            overlay,
            commands,
            status,
        } => {
            app.set_overlay(overlay);

            if let StatusEdit::Set(status) = status {
                app.ui.status = Some(status);
            }

            commands
        }
        Outcome::Act { under, action } => {
            app.set_overlay(under);
            apply_action(app, action).into()
        }
    }
}

pub(crate) fn resolve_browse(app: &App, key: KeyEvent) -> Option<Action> {
    if is_plain(key) {
        if let Some(action) = context_keymap(app.focus()).and_then(|keymap| keymap.resolve(key)) {
            return Some(action);
        }
    }

    Action::from_key(key)
}

pub(crate) fn context_keymap(focus: &Focus) -> Option<&'static action::Keymap<Action>> {
    match focus {
        Focus::Detail(detail) => match detail.view {
            DetailView::Reading { .. } => Some(&action::DETAIL_KEYS),
            DetailView::Comments { .. } => Some(&action::COMMENTS_KEYS),
        },
        Focus::View(_) => Some(&action::VIEW_KEYS),
        Focus::MyWork | Focus::Recent | Focus::SavedViews | Focus::Teams => None,
    }
}

pub(crate) fn open_prefix(under: Overlay) -> Overlay {
    let (keymap, under) = match ModalOverlay::try_from_overlay(under) {
        Ok(modal) => (&action::GO_MODAL, PrefixUnder::Modal(modal)),
        Err(_) => (&action::GO_GROUP, PrefixUnder::Browse),
    };

    Overlay::Prefix(Prefix {
        title: "Go to",
        keymap,
        under,
    })
}

pub(crate) fn open_display_prefix() -> Overlay {
    Overlay::Prefix(Prefix {
        title: "Display",
        keymap: &action::VIEW_GROUP,
        under: PrefixUnder::Browse,
    })
}

pub(crate) fn open_edit_prefix() -> Overlay {
    Overlay::Prefix(Prefix {
        title: "Edit",
        keymap: &action::EDIT_GROUP,
        under: PrefixUnder::Browse,
    })
}

pub(crate) fn apply_prefix(prefix: Prefix, key: KeyEvent) -> Outcome {
    let action = prefix.keymap.resolve(key);

    let under = match prefix.under {
        PrefixUnder::Browse => Overlay::None,
        PrefixUnder::Modal(modal) => modal.into_overlay(),
    };

    match action {
        Some(action) => Outcome::act(under, action),
        None => Outcome::set(under),
    }
}

pub(crate) fn apply_input(app: &mut App, mut input: Input, key: KeyEvent) -> Outcome {
    match InputInput::from_key(key) {
        Some(InputInput::Cancel) => Outcome::set_reporting(Overlay::None, Status::Cancelled),
        Some(InputInput::Submit) => submit_input(app, input),
        Some(InputInput::Erase) => {
            input.backspace();
            Outcome::set(Overlay::Input(input))
        }
        Some(InputInput::MoveLeft) => {
            input.move_left();
            Outcome::set(Overlay::Input(input))
        }
        Some(InputInput::MoveRight) => {
            input.move_right();
            Outcome::set(Overlay::Input(input))
        }
        None => match key.code {
            KeyCode::Char(c)
                if !key
                    .modifiers
                    .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT) =>
            {
                input.insert(c);
                Outcome::set(Overlay::Input(input))
            }
            _ => Outcome::set(Overlay::Input(input)),
        },
    }
}

fn submit_input(app: &mut App, input: Input) -> Outcome {
    let query = input.buffer.trim().to_string();

    if query.is_empty() {
        return Outcome::close();
    }

    match input.purpose {
        InputPurpose::Jump => {
            let origin = app.take_origin();
            Outcome::dismiss(open_issue(app, IssueRef::parse(&query), None, origin))
        }
        InputPurpose::Search => {
            let key = FeedKey::Search(query.clone());

            app.workspace
                .feeds
                .retain(|existing, _| !existing.is_search() || *existing == key);

            let command = force_feed(app, key);

            Outcome::with(Overlay::Search(Search::new(query)), command)
        }
        InputPurpose::CustomReaction { issue_id, target } => {
            toggle_reaction(app, &issue_id, target, &query).into_dismiss()
        }
        InputPurpose::AssignSearch { issue, label, team } => {
            let picker = Picker {
                kind: PickerKind::Assign(AssignOptions::Matching {
                    query: query.clone(),
                    phase: SearchPhase::InFlight,
                }),
                target_issue: issue,
                target_label: label,
                target_team: team,
                items: Vec::new(),
                state: ListState::default().with_selected(Some(0)),
            };

            Outcome::with(
                Overlay::Picker(picker),
                Effect::Api(ApiCommand::SearchUsers { query }),
            )
        }
        InputPurpose::AddWorkspaceKey => Outcome::dismiss_reporting(
            Commands::runtime(RuntimeCommand::AddAccount {
                credential: Credential::PersonalKey(query),
                origin: AccountOrigin::Saved,
            }),
            Status::ConnectingWorkspace,
        ),
        InputPurpose::AddWorkspaceEnvVar => Outcome::dismiss_reporting(
            Commands::runtime(RuntimeCommand::AddAccount {
                credential: Credential::EnvVar(query),
                origin: AccountOrigin::Saved,
            }),
            Status::ConnectingWorkspace,
        ),
    }
}

pub(crate) fn is_plain(key: KeyEvent) -> bool {
    !key.modifiers
        .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT)
}

pub(crate) fn apply_menu(mut menu: Menu, key: KeyEvent) -> Outcome {
    match key.code {
        KeyCode::Char('g') => {
            return Outcome::set(open_prefix(Overlay::Menu(menu)));
        }
        KeyCode::Char('G') => {
            menu.jump_edge(Edge::Bottom);
            return Outcome::set(Overlay::Menu(menu));
        }
        _ => {}
    }

    match MenuInput::from_key(key) {
        Some(MenuInput::Next) => {
            menu.move_selection(Direction::Next);
            Outcome::set(Overlay::Menu(menu))
        }
        Some(MenuInput::Prev) => {
            menu.move_selection(Direction::Prev);
            Outcome::set(Overlay::Menu(menu))
        }
        Some(MenuInput::SectionNext) => {
            menu.jump_section(Direction::Next);
            Outcome::set(Overlay::Menu(menu))
        }
        Some(MenuInput::SectionPrev) => {
            menu.jump_section(Direction::Prev);
            Outcome::set(Overlay::Menu(menu))
        }
        Some(MenuInput::Run) => match menu.selected_action() {
            Some(action) => Outcome::act(Overlay::None, action),
            None => Outcome::set(Overlay::Menu(menu)),
        },
        Some(MenuInput::Close) => Outcome::close(),
        None => Outcome::set(Overlay::Menu(menu)),
    }
}

pub(crate) fn open_menu(app: &mut App) {
    app.set_overlay(Overlay::Menu(Menu::for_focus(app.focus())));
}

pub(crate) fn apply_action(app: &mut App, action: Action) -> Effects {
    app.ui.status = None;

    match action {
        Action::Quit => {
            app.should_quit = true;
            Effects::default()
        }
        Action::NextPanel => cycle_panel(app, Direction::Next),
        Action::PrevPanel => cycle_panel(app, Direction::Prev),
        Action::Descend => descend(app),
        Action::Ascend => ascend(app),
        Action::SelectNext => move_selection(app, Direction::Next),
        Action::SelectPrev => move_selection(app, Direction::Prev),
        Action::NextView => cycle_view(app, Direction::Next),
        Action::PrevView => cycle_view(app, Direction::Prev),
        Action::JumpToPanel(index) => jump_panel(app, index),
        Action::Reload => reload(app),
        Action::OpenInBrowser => open_in_browser(app).write(app),
        Action::YankUrl => yank_url(app).write(app),
        Action::Edit => {
            app.set_overlay(open_edit_prefix());
            Effects::default()
        }
        Action::SetStatus => open_status_picker(app).write(app),
        Action::Assign => open_assign_picker(app).write(app),
        Action::SetPriority => open_priority_picker(app).write(app),
        Action::SetLabels => open_labels(app).write(app),
        Action::Comment => comments::open_comment_input(app).write(app),
        Action::EnterComments => comments::enter_comments(app).write(app),
        Action::Reply => comments::open_reply_editor(app),
        Action::EditComment => comments::open_edit_editor(app).write(app),
        Action::DeleteComment => comments::open_delete_comment(app).write(app),
        Action::React => open_reactions(app),
        Action::CycleGroup => {
            cycle_view_group(app);
            Effects::default()
        }
        Action::CycleSort => {
            cycle_view_sort(app);
            Effects::default()
        }
        Action::ToggleZoom => {
            app.ui.zoom = app.ui.zoom.toggle();
            Effects::default()
        }
        Action::ViewDisplay => {
            app.set_overlay(open_display_prefix());
            Effects::default()
        }
        Action::ClearRecent => {
            clear_recent(app);
            Effects::default()
        }
        Action::GoPrefix => {
            app.set_overlay(open_prefix(Overlay::None));
            Effects::default()
        }
        Action::GoToIssue => {
            app.set_overlay(Overlay::Input(Input::new(
                InputPurpose::Jump,
                "Issue id or URL",
            )));
            Effects::default()
        }
        Action::Search => {
            app.set_overlay(Overlay::Input(Input::new(
                InputPurpose::Search,
                "Search issues",
            )));
            Effects::default()
        }
        Action::Find => open_find(app).write(app),
        Action::FindNext => find_step(app, Direction::Next).write(app),
        Action::FindPrev => find_step(app, Direction::Prev).write(app),
        Action::HalfPageDown => scroll_half(app, Direction::Next),
        Action::HalfPageUp => scroll_half(app, Direction::Prev),
        Action::HistoryBack => history_step(app, Direction::Prev),
        Action::HistoryForward => history_step(app, Direction::Next),
        Action::JumpToTop => jump_edge(app, Edge::Top),
        Action::JumpToBottom => jump_edge(app, Edge::Bottom),
        Action::Help => {
            open_menu(app);
            Effects::default()
        }
        Action::ViewImage => open_image_view(app).write(app),
        Action::ToggleImages => toggle_images(app).write(app),
        Action::Workspaces => accounts::open_picker(app),
        Action::Problems => {
            problems::open(app);
            Effects::default()
        }
    }
}

pub(crate) fn apply_confirm(confirm: Confirm, input: Option<ConfirmInput>) -> Outcome {
    match input {
        Some(ConfirmInput::Accept) => Outcome::dismiss_reporting(confirm.command, Status::Applying),
        Some(ConfirmInput::Reject) => Outcome::set_reporting(Overlay::None, Status::Cancelled),
        None => Outcome::set(Overlay::Confirm(confirm)),
    }
}
