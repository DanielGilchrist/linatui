use crossterm::event::{KeyCode, KeyEvent};

use super::{
    arrivals, default_grouping, default_order, OpenPicker, Placement, Row, Setup, SetupInput,
    SetupMenu, SetupRefusal, Source, SETUP,
};
use crate::api::{IssueNumber, NotificationTarget};
use crate::tui::app::App;
use crate::tui::feed::{access_all, access_here, access_source};
use crate::tui::focus::{Direction, Focus};
use crate::tui::message::{ApiCommand, Commands, Effect, Effects, RuntimeCommand, StoreCommand};
use crate::tui::overlay::{Input, InputPurpose, Overlay};
use crate::tui::problems::{self, Remedy, Report as ProblemReport};
use crate::tui::status::Status;
use crate::tui::update::input::is_plain;
use crate::tui::update::{Outcome, Report};

pub(crate) fn cycle_panel(app: &mut App, direction: Direction) -> Effects {
    app.workspace.panels.cycle_panel(direction);

    access_here(app)
}

pub(crate) fn cycle_tab(app: &mut App, direction: Direction) -> Effects {
    app.workspace.panels.cycle_tab(direction);
    app.ui.find_query = None;

    access_here(app)
}

pub(crate) fn jump_panel(app: &mut App, panel: usize) -> Report {
    if !app.workspace.panels.focus(panel) {
        return Report::status(Status::NoPanel(panel + 1));
    }

    app.leave_main();

    access_here(app).into()
}

pub(crate) fn open_source(app: &mut App, source: Source, placement: Placement) -> Report {
    app.leave_main();
    app.ui.find_query = None;

    let held = app.workspace.panels.setup().find(&source);

    if let Some(at) = held {
        app.workspace.panels.show(at.panel, &source);
        let effects = access_here(app);

        return match placement {
            Placement::Peek => effects.into(),
            Placement::Tab | Placement::Panel => {
                Report::with_status(effects, Status::AlreadyInPanels)
            }
        };
    }

    let changed = match placement {
        Placement::Peek => {
            app.workspace.panels.peek(source.clone());

            return access_source(app, &source).into();
        }
        Placement::Tab => app.workspace.panels.add_tab(source.clone()),
        Placement::Panel => app.workspace.panels.add_panel(source.clone()),
    };

    let mut effects = access_source(app, &source);

    match changed {
        Ok(()) => {
            effects.push(save_setup(app));
            Report::with_status(effects, Status::SetupSaved)
        }
        Err(refusal) => refuse(app, refusal),
    }
}

fn save_setup(app: &App) -> Effect {
    Effect::Store(StoreCommand::SaveSetup(
        app.workspace.panels.setup().clone(),
    ))
}

fn refuse(app: &mut App, refusal: SetupRefusal) -> Report {
    match refusal {
        SetupRefusal::Unreadable(complaint) => {
            report_unreadable(app, complaint);

            match app.ui.status.clone() {
                Some(status) => Report::status(status),
                None => Effects::default().into(),
            }
        }
        SetupRefusal::Temporary => Report::status(Status::TemporaryTab),
        SetupRefusal::OnlyTab => Report::status(Status::OnlyTab),
    }
}

pub(crate) fn report_unreadable(app: &mut App, complaint: String) {
    problems::report(
        app,
        ProblemReport::new("Your panel setup can't be read, so it won't be changed. Te opens it")
            .with_detail(complaint),
        Remedy::None,
    );
}

pub(crate) fn reload_setup(app: &mut App, setup: Result<Setup, String>) -> Effects {
    match setup {
        Ok(setup) if setup == *app.workspace.panels.setup() => {
            app.workspace.panels.adopt(Ok(setup));

            Effects::default()
        }
        Ok(setup) => {
            app.workspace.panels.adopt(Ok(setup));
            app.leave_main();
            app.ui.status = Some(Status::SetupReloaded);

            access_all(app)
        }
        Err(complaint) => {
            app.workspace.panels.adopt(Err(complaint.clone()));
            report_unreadable(app, complaint);

            Effects::default()
        }
    }
}

fn saved(app: &mut App, changed: Result<bool, SetupRefusal>) -> Report {
    match changed {
        Ok(true) => {
            let mut effects = access_here(app);
            effects.push(save_setup(app));

            Report::with_status(effects, Status::SetupSaved)
        }
        Ok(false) => Effects::default().into(),
        Err(refusal) => refuse(app, refusal),
    }
}

pub(crate) fn keep_peek(app: &mut App) -> Report {
    let kept = app.workspace.panels.keep_peek();

    saved(app, kept)
}

pub(crate) fn close_peek(app: &mut App) -> Effects {
    if app.workspace.panels.is_peeking() && app.workspace.panels.close_peek() {
        access_here(app)
    } else {
        Effects::default()
    }
}

pub(crate) fn open_picker(app: &mut App, placement: Placement) {
    app.set_overlay(Overlay::Open(OpenPicker::new(&app.workspace, placement)));
}

pub(crate) fn apply_open(app: &mut App, mut picker: OpenPicker, key: KeyEvent) -> Outcome {
    let last = picker.found.len().saturating_sub(1);

    match key.code {
        KeyCode::Esc => return Outcome::close(),
        KeyCode::Enter => {
            return match picker.selected().cloned() {
                Some(candidate) => {
                    open_source(app, candidate.source, picker.placement).into_dismiss()
                }
                None => Outcome::set(Overlay::Open(picker)),
            };
        }
        KeyCode::Down | KeyCode::Tab => picker.at = (picker.at + 1).min(last),
        KeyCode::Up | KeyCode::BackTab => picker.at = picker.at.saturating_sub(1),
        KeyCode::Backspace => {
            picker.query.pop();
            picker.search(&app.workspace);
        }
        KeyCode::Char(c) if is_plain(key) => {
            picker.query.push(c);
            picker.search(&app.workspace);
        }
        _ => {}
    }

    Outcome::set(Overlay::Open(picker))
}

pub(crate) fn open_setup(app: &mut App) {
    let tab = app.workspace.title_of(app.here());

    app.set_overlay(Overlay::Setup(SetupMenu { tab }));
}

pub(crate) fn apply_setup(app: &mut App, menu: SetupMenu, key: KeyEvent) -> Outcome {
    let Some(input) = SETUP.resolve(key).filter(|_| is_plain(key)) else {
        return Outcome::set(Overlay::Setup(menu));
    };

    let panels = &mut app.workspace.panels;

    let changed = match input {
        SetupInput::Close => return Outcome::close(),
        SetupInput::AddTab => {
            open_picker(app, Placement::Tab);
            return Outcome::set(app.take_overlay());
        }
        SetupInput::AddPanel => {
            open_picker(app, Placement::Panel);
            return Outcome::set(app.take_overlay());
        }
        SetupInput::AddSubIssues => return add_sub_issues(app).into_dismiss(),
        SetupInput::EditFile => {
            return Outcome::dismiss(Commands::runtime(RuntimeCommand::EditSetup));
        }
        SetupInput::Rename if panels.is_peeking() => Err(SetupRefusal::Temporary),
        SetupInput::Rename => {
            return Outcome::set(Overlay::Input(Input::seeded(
                InputPurpose::RenameTab,
                "Rename tab",
                &menu.tab,
            )));
        }
        SetupInput::Undo => {
            if !panels.undo() {
                return Outcome::set_reporting(Overlay::None, Status::NothingToUndo);
            }

            return saved(app, Ok(true)).into_dismiss();
        }
        SetupInput::Remove => panels.remove_tab().map(|()| true),
        SetupInput::MoveLeft => panels.move_tab(Direction::Prev),
        SetupInput::MoveRight => panels.move_tab(Direction::Next),
        SetupInput::MoveDown => panels.move_tab_across(Direction::Next),
        SetupInput::MoveUp => panels.move_tab_across(Direction::Prev),
        SetupInput::PanelDown => panels.move_panel(Direction::Next),
        SetupInput::PanelUp => panels.move_panel(Direction::Prev),
    };

    saved(app, changed).into_dismiss()
}

pub(crate) fn rename_tab(app: &mut App, name: String) -> Report {
    let renamed = app.workspace.panels.rename_tab(name).map(|()| true);

    saved(app, renamed)
}

fn add_sub_issues(app: &mut App) -> Report {
    let Some(issue) = app.selected_issue() else {
        return Report::status(Status::NeedHighlightedIssue);
    };

    let is_parent = app
        .open_detail()
        .is_some_and(|detail| !detail.children.is_empty())
        || app
            .workspace
            .known_issues()
            .any(|known| known.parent.as_ref().is_some_and(|p| p.id == issue.id));
    let root = if is_parent {
        Some(&issue.identifier)
    } else {
        issue.parent.as_ref().map(|parent| &parent.identifier)
    };

    match root.and_then(|identifier| IssueNumber::parse(identifier)) {
        Some(number) => open_source(app, Source::Tree(number), Placement::Tab),
        None => Report::status(Status::NoSubIssues),
    }
}

pub(crate) fn go_to_new(app: &mut App) -> Report {
    let arrivals = arrivals(&app.workspace);
    let here = app.selected_row().and_then(|row| row.key());
    let next = arrivals
        .iter()
        .position(|arrival| Some(&arrival.row) == here.as_ref())
        .map_or(0, |at| (at + 1) % arrivals.len());

    match arrivals.into_iter().nth(next) {
        Some(arrival) => {
            app.leave_main();
            app.workspace.panels.show(arrival.panel, &arrival.source);
            app.put_cursor(&arrival.source, arrival.row, 0);

            access_here(app).into()
        }
        None => Report::status(Status::NothingNew),
    }
}

pub(crate) fn toggle_queued(app: &mut App) -> Report {
    let Some(issue) = app.selected_issue().cloned() else {
        return Report::status(Status::NeedHighlightedIssue);
    };
    let queue = &mut app.workspace.panels.memory_mut().queue;

    match queue.iter().position(|queued| queued.id == issue.id) {
        Some(at) => {
            queue.remove(at);
            Report::status(Status::Unqueued(issue.identifier))
        }
        None => {
            let identifier = issue.identifier.clone();
            queue.push(issue);

            Report::status(Status::Queued(identifier))
        }
    }
}

pub(crate) fn move_queued(app: &mut App, direction: Direction) {
    if let Some(id) = app.selected_issue().map(|issue| issue.id.clone()) {
        app.workspace.panels.move_queued(&id, direction);
    }
}

pub(crate) fn toggle_done(app: &mut App) -> Report {
    let unread = match app.selected_row() {
        Some(Row::Notification { item, unread }) => Some((item.target(), unread, true)),
        Some(Row::Issue(row)) => Some((
            NotificationTarget::Issue(row.issue.id.clone()),
            app.workspace.is_unread(&row.issue.id),
            false,
        )),
        _ => None,
    };

    let Some((target, unread, in_inbox)) = unread else {
        return Report::status(Status::NeedHighlightedIssue);
    };

    if !unread && !in_inbox {
        return Report::status(Status::NothingUnread);
    }

    if unread && in_inbox {
        app.step_selection(Direction::Next);
    }

    app.workspace.mark(&target, unread);
    app.workspace.marking.push((target.clone(), unread));

    Effects::one(Effect::Api(ApiCommand::MarkNotifications {
        target,
        read: unread,
    }))
    .into()
}

pub(crate) fn see_all(app: &mut App) -> Report {
    let source = app.here().show.clone();
    let ids: Vec<_> = app
        .workspace
        .issues_in(&source)
        .iter()
        .map(|issue| issue.id.clone())
        .collect();
    let now = app.now;

    for id in ids {
        app.workspace.panels.memory_mut().see(id, now);
    }

    Report::status(Status::AllSeen)
}

pub(crate) fn fold(app: &mut App, open: bool) {
    let Some(Row::Issue(row)) = app.selected_row() else {
        return;
    };

    if row.branch.is_some_and(|branch| branch.open != open) {
        let id = row.issue.id.clone();
        app.workspace.panels.toggle_fold(&id);
    }
}

pub(crate) fn cycle_group(app: &mut App) -> Report {
    let default = default_grouping(&app.workspace, &app.here().show);
    let next = app.here().group.unwrap_or(default).next();
    let label = next.label();
    let explicit = matches!(app.here().show, Source::View(_)) || next != default;

    display_changed(app, Status::GroupedBy(label), |tab| {
        tab.group = explicit.then_some(next);
    })
}

pub(crate) fn cycle_sort(app: &mut App) -> Report {
    let default = default_order(&app.workspace, &app.here().show).sort_by();
    let next = app.here().sort.unwrap_or(default).next();
    let explicit = matches!(app.here().show, Source::View(_)) || next != default;

    display_changed(app, Status::SortedBy(next), |tab| {
        tab.sort = explicit.then_some(next);
    })
}

fn display_changed(app: &mut App, status: Status, change: impl FnOnce(&mut super::Tab)) -> Report {
    match app.workspace.panels.change_here(change) {
        Ok(kept) => Report::with_status(Effects::when(kept, save_setup(app)), status),
        Err(refusal) => refuse(app, refusal),
    }
}

pub(crate) fn browse_recent(app: &mut App) -> Effects {
    if app.workspace.recently_viewed.is_empty() {
        return Effects::default();
    }

    let focus = app.focus();
    let viewed = app.workspace.shown().cloned();
    app.leave_main();

    if app.here().show != Source::Recent {
        app.workspace.panels.peek(Source::Recent);
        app.reveal_focused(Some(0));

        let latest = app.selected_issue().map(|issue| issue.id.clone());

        if viewed.is_none() || latest != viewed {
            return resume(app, focus);
        }
    }

    app.step_selection(Direction::Next);

    resume(app, focus)
}

fn resume(app: &mut App, focus: Focus) -> Effects {
    if let Focus::Main(face) = focus {
        app.enter_main(face);
    }

    Effects::default()
}
