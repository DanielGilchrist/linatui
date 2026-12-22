use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ratatui::widgets::ListState;

use super::issue::{clear_recent, open_in_browser, yank_url};
use super::nav::{back, enter, jump_edge, move_selection, scroll_half, swap_face, PEEK_SCROLL};
use super::{Outcome, StatusEdit};
use crate::api::Credential;
use crate::tui::accounts::AccountOrigin;
use crate::tui::action::{self, Action, Answer, ConfirmInput, Guide, InputInput};
use crate::tui::app::App;
use crate::tui::comments;
use crate::tui::feed::reload;
use crate::tui::focus::{select_edge, Direction, Edge, Face};
use crate::tui::images::{open_image_view, toggle_images};
use crate::tui::issue_edit::{
    open_assign_picker, open_labels, open_priority_picker, open_status_picker, AssignOptions,
    Picker, PickerKind, SearchPhase,
};
use crate::tui::message::{ApiCommand, Commands, Effect, Effects, RuntimeCommand};
use crate::tui::overlay::{Confirm, Help, Input, InputPurpose, Overlay, Prefix, PrefixUnder};
use crate::tui::panels::update::{self as panels, open_source, rename_tab};
use crate::tui::panels::{Placement, Source};
use crate::tui::reactions::{open_reactions, toggle_reaction};
use crate::tui::search::{find_step, open_find};
use crate::tui::status::Status;
use crate::tui::{accounts, problems};

pub(crate) fn apply_outcome(app: &mut App, outcome: Outcome) -> Commands {
    match outcome {
        Outcome::Set {
            overlay,
            commands,
            status,
        } => {
            app.set_overlay(*overlay);

            if let StatusEdit::Set(status) = status {
                app.ui.status = Some(status);
            }

            commands
        }
        Outcome::Act { pressed, action } => {
            app.set_overlay(Overlay::None);
            attempt(app, action, pressed).into()
        }
    }
}

pub(crate) fn browse(app: &mut App, key: KeyEvent) -> Effects {
    let pressed = action::key_name(key);

    match Action::from_key(app.focus(), key) {
        Some(action) => attempt(app, action, pressed),
        None => dead_key(app, pressed),
    }
}

fn attempt(app: &mut App, action: Action, pressed: String) -> Effects {
    let answer = Guide::new(app).answer(action);

    match answer {
        Answer::Acts => perform(app, action),
        Answer::NotYet(refusal) | Answer::Declines(refusal) => {
            app.ui.status = Some(refusal);

            Effects::default()
        }
        Answer::Silent => {
            app.ui.status = None;

            Effects::default()
        }
        Answer::Unused => dead_key(app, pressed),
    }
}

fn dead_key(app: &mut App, pressed: String) -> Effects {
    if !app.ui.status.as_ref().is_some_and(Status::is_error) {
        app.ui.status = Some(Status::DeadKey(pressed));
    }

    Effects::default()
}

pub(crate) fn open_prefix(under: PrefixUnder) -> Overlay {
    Overlay::Prefix(Prefix {
        title: "Go to",
        keymap: &action::GO_GROUP,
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
    match prefix.under {
        PrefixUnder::Browse => match prefix.keymap.resolve(key) {
            Some(action) => Outcome::act(action::key_name(key), action),
            None => Outcome::close(),
        },
        PrefixUnder::Picker(mut picker) => {
            if key.code == KeyCode::Char('g') {
                select_edge(&mut picker.state, picker.items.len(), Edge::Top);
            }

            Outcome::set(Overlay::Picker(picker))
        }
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
        InputPurpose::Search => {
            open_source(app, Source::Search(query), Placement::Peek).into_dismiss()
        }
        InputPurpose::RenameTab => rename_tab(app, query).into_dismiss(),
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

pub(crate) fn apply_help(mut help: Help, key: KeyEvent) -> Outcome {
    match key.code {
        KeyCode::Esc if help.query.is_empty() => return Outcome::close(),
        KeyCode::Char('?') => return Outcome::close(),
        KeyCode::Esc => {
            help.query.clear();
            help.at = 0;
        }
        KeyCode::Enter => {
            return match help.chosen() {
                Some(choice) => Outcome::act(choice.keys, choice.action),
                None => Outcome::set(Overlay::Help(help)),
            };
        }
        KeyCode::Down | KeyCode::Tab => {
            help.at = (help.at + 1).min(help.found().len().saturating_sub(1));
        }
        KeyCode::Up | KeyCode::BackTab => help.at = help.at.saturating_sub(1),
        KeyCode::Backspace => {
            help.query.pop();
            help.at = 0;
        }
        KeyCode::Char(c) if is_plain(key) => {
            help.query.push(c);
            help.at = 0;
        }
        _ => {}
    }

    Outcome::set(Overlay::Help(help))
}

fn show(app: &mut App, overlay: Overlay) -> Effects {
    app.set_overlay(overlay);

    Effects::default()
}

fn perform(app: &mut App, action: Action) -> Effects {
    app.ui.status = None;

    match action {
        Action::Quit => {
            app.should_quit = true;
            Effects::default()
        }
        Action::Help => show(app, Overlay::Help(Help::new(app))),
        Action::SelectNext => move_selection(app, Direction::Next),
        Action::SelectPrev => move_selection(app, Direction::Prev),
        Action::HalfPageDown => scroll_half(app, Direction::Next),
        Action::HalfPageUp => scroll_half(app, Direction::Prev),
        Action::JumpToTop => jump_edge(app, Edge::Top),
        Action::JumpToBottom => jump_edge(app, Edge::Bottom),
        Action::NextPanel => panels::cycle_panel(app, Direction::Next),
        Action::PrevPanel => panels::cycle_panel(app, Direction::Prev),
        Action::JumpToPanel(index) => panels::jump_panel(app, index),
        Action::NextTab => panels::cycle_tab(app, Direction::Next),
        Action::PrevTab => panels::cycle_tab(app, Direction::Prev),
        Action::EnterMain => enter(app, Face::Ticket),
        Action::SwapFace => swap_face(app),
        Action::Back => back(app),
        Action::ScrollMainDown => {
            app.scroll_face(app.facing(), Direction::Next, PEEK_SCROLL);
            Effects::default()
        }
        Action::ScrollMainUp => {
            app.scroll_face(app.facing(), Direction::Prev, PEEK_SCROLL);
            Effects::default()
        }
        Action::ToggleZoom => {
            app.ui.zoom = app.ui.zoom.toggle();
            Effects::default()
        }
        Action::GoPrefix => show(app, open_prefix(PrefixUnder::Browse)),
        Action::Open => {
            panels::open_picker(app, Placement::Peek);
            Effects::default()
        }
        Action::KeepTab => panels::keep_peek(app).write(app),
        Action::GoToNew => panels::go_to_new(app).write(app),
        Action::SeeAll => panels::see_all(app).write(app),
        Action::ToggleDone => panels::toggle_done(app),
        Action::ToggleQueued => panels::toggle_queued(app).write(app),
        Action::QueueEarlier => {
            panels::move_queued(app, Direction::Prev);
            Effects::default()
        }
        Action::QueueLater => {
            panels::move_queued(app, Direction::Next);
            Effects::default()
        }
        Action::Fold | Action::Unfold => {
            panels::toggle_fold(app);
            Effects::default()
        }
        Action::ToggleClosed => {
            app.workspace.panels.toggle_closed();
            Effects::default()
        }
        Action::Display => show(app, open_display_prefix()),
        Action::CycleGroup => panels::cycle_group(app).write(app),
        Action::CycleSort => panels::cycle_sort(app).write(app),
        Action::SetUp => {
            app.leave_main();
            panels::open_setup(app);
            Effects::default()
        }
        Action::Search => show(
            app,
            Overlay::Input(Input::new(InputPurpose::Search, "Search every ticket")),
        ),
        Action::Find => {
            open_find(app);
            Effects::default()
        }
        Action::FindNext => {
            find_step(app, Direction::Next);
            Effects::default()
        }
        Action::FindPrev => {
            find_step(app, Direction::Prev);
            Effects::default()
        }
        Action::BrowseRecent => panels::browse_recent(app),
        Action::ClearRecent => {
            clear_recent(app);
            Effects::default()
        }
        Action::Reload => reload(app),
        Action::OpenInBrowser => open_in_browser(app),
        Action::YankUrl => yank_url(app).write(app),
        Action::Edit => show(app, open_edit_prefix()),
        Action::SetStatus => open_status_picker(app),
        Action::Assign => open_assign_picker(app),
        Action::SetPriority => open_priority_picker(app),
        Action::SetLabels => open_labels(app),
        Action::Comment => comments::open_comment_input(app),
        Action::Reply => comments::open_reply_editor(app),
        Action::EditComment => comments::open_edit_editor(app),
        Action::DeleteComment => {
            comments::open_delete_comment(app);
            Effects::default()
        }
        Action::React => open_reactions(app),
        Action::ViewImage => open_image_view(app),
        Action::ToggleImages => toggle_images(app),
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
