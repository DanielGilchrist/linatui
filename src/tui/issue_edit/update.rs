use crossterm::event::{KeyCode, KeyEvent};
use ratatui::widgets::ListState;

use super::{
    AssignOptions, LabelResults, Labels, LabelsInput, Picker, PickerAction, PickerItem, PickerKind,
};
use crate::api::{IssueUpdate, Label, Priority, StateOption, TeamId, User};
use crate::tui::action::PickerInput;
use crate::tui::app::{App, FocusedIssue};
use crate::tui::cache::{RefreshPolicy, Remote};
use crate::tui::focus::{navigate_list, select_edge, Direction, Edge};
use crate::tui::message::{ApiCommand, Effect, Effects};
use crate::tui::overlay::{Confirm, Input, InputPurpose, Overlay, PrefixUnder};
use crate::tui::status::Status;
use crate::tui::update::input::{is_plain, open_prefix};
use crate::tui::update::issue::require;
use crate::tui::update::nav::clamp_selection;
use crate::tui::update::{Outcome, Report};

const STATES_REFRESH: RefreshPolicy = RefreshPolicy::new(60 * 60, 24 * 60 * 60);

const MEMBERS_REFRESH: RefreshPolicy = RefreshPolicy::new(60 * 60, 24 * 60 * 60);

pub(crate) fn open_status_picker(app: &mut App) -> Report {
    let target = match require(app.action_target(), Status::NeedHighlightedIssue) {
        Ok(target) => target,
        Err(status) => return Report::status(status),
    };

    open_picker(app, PickerKind::Status, target).into()
}

pub(crate) fn open_assign_picker(app: &mut App) -> Report {
    let target = match require(app.action_target(), Status::NeedHighlightedIssue) {
        Ok(target) => target,
        Err(status) => return Report::status(status),
    };

    open_picker(app, PickerKind::Assign(AssignOptions::Suggested), target).into()
}

pub(crate) fn open_priority_picker(app: &mut App) -> Report {
    let target = match require(app.action_target(), Status::NeedHighlightedIssue) {
        Ok(target) => target,
        Err(status) => return Report::status(status),
    };

    open_picker(app, PickerKind::Priority, target).into()
}

pub(crate) fn open_labels(app: &mut App) -> Report {
    let target = match require(app.action_target(), Status::NeedHighlightedIssue) {
        Ok(target) => target,
        Err(status) => return Report::status(status),
    };
    let current = current_labels(app);

    app.set_overlay(Overlay::Labels(Labels::new(
        target.id,
        target.identifier,
        current,
    )));

    Effects::one(Effect::Api(ApiCommand::SearchLabels {
        query: String::new(),
    }))
    .into()
}

fn current_labels(app: &App) -> Vec<Label> {
    if let Some(detail) = app.open_detail() {
        return detail.labels.clone();
    }

    app.selected_issue()
        .map(|issue| issue.labels.clone())
        .unwrap_or_default()
}

pub(crate) fn priority_items() -> Vec<PickerItem> {
    [
        Priority::Urgent,
        Priority::High,
        Priority::Medium,
        Priority::Low,
        Priority::None,
    ]
    .into_iter()
    .map(PickerItem::from)
    .collect()
}

pub(crate) fn status_items(states: &[StateOption]) -> Vec<PickerItem> {
    states.iter().cloned().map(PickerItem::from).collect()
}

pub(crate) fn assign_suggestions(app: &App) -> Vec<PickerItem> {
    let mut items = vec![PickerItem::unassign()];

    if let Some(session) = app.workspace.session.value() {
        items.push(PickerItem::from(session.user.clone()));
    }

    items
}

pub(crate) fn found_users(users: Vec<User>) -> Vec<PickerItem> {
    users.into_iter().map(PickerItem::from).collect()
}

pub(crate) fn fill_picker(picker: &mut Picker, items: Vec<PickerItem>) {
    let was_empty = picker.items.is_empty();
    picker.items = items;

    if was_empty {
        picker.state.select(Some(0));
    } else {
        clamp_selection(&mut picker.state, picker.items.len());
    }
}

pub(crate) fn stop_assign_picker(picker: Option<&mut Picker>) {
    if let Some(picker) = picker {
        picker.settle_search();
    }
}

pub(crate) fn access_states(app: &mut App, team_id: &TeamId) -> Effects {
    let began = app
        .workspace
        .states
        .get_or_default(team_id)
        .begin_access(app.now, &STATES_REFRESH);

    Effects::when(
        began,
        Effect::Api(ApiCommand::LoadStates {
            team_id: team_id.clone(),
        }),
    )
}

pub(crate) fn access_members(app: &mut App, team_id: &TeamId) -> Effects {
    let began = app
        .workspace
        .members
        .get_or_default(team_id)
        .begin_access(app.now, &MEMBERS_REFRESH);

    Effects::when(
        began,
        Effect::Api(ApiCommand::LoadMembers {
            team_id: team_id.clone(),
        }),
    )
}

pub(crate) fn open_picker(app: &mut App, kind: PickerKind, target: FocusedIssue) -> Effects {
    let team_id = target.team_id;
    let (items, command) = match kind {
        PickerKind::Status => {
            let command = access_states(app, &team_id);
            let items = app
                .workspace
                .states
                .get(&team_id)
                .and_then(Remote::value)
                .map_or_else(Vec::new, |states| status_items(states));
            (items, command)
        }
        PickerKind::Assign(_) => (assign_suggestions(app), Effects::default()),
        PickerKind::Priority => (priority_items(), Effects::default()),
    };

    app.set_overlay(Overlay::Picker(Picker {
        kind,
        target_issue: target.id,
        target_label: target.identifier,
        target_team: team_id,
        items,
        state: ListState::default().with_selected(Some(0)),
    }));

    command
}

pub(crate) fn apply_labels(mut labels: Labels, key: KeyEvent) -> Outcome {
    match LabelsInput::from_key(key) {
        Some(LabelsInput::Cancel) => Outcome::set_reporting(Overlay::None, Status::Cancelled),
        Some(LabelsInput::Submit) => Outcome::dismiss(Effect::Api(ApiCommand::UpdateIssue {
            id: labels.target_issue.clone(),
            update: IssueUpdate::Labels(labels.selected_ids()),
        })),
        Some(LabelsInput::Toggle) => {
            labels.toggle_highlighted();
            Outcome::set(Overlay::Labels(labels))
        }
        Some(LabelsInput::Next) => {
            let len = labels.results().len();
            navigate_list(&mut labels.state, len, Direction::Next);
            Outcome::set(Overlay::Labels(labels))
        }
        Some(LabelsInput::Prev) => {
            let len = labels.results().len();
            navigate_list(&mut labels.state, len, Direction::Prev);
            Outcome::set(Overlay::Labels(labels))
        }
        Some(LabelsInput::Erase) => {
            labels.query.pop();
            search_labels(labels)
        }
        None => match key.code {
            KeyCode::Char(c) if is_plain(key) => {
                labels.query.push(c);
                search_labels(labels)
            }
            _ => Outcome::set(Overlay::Labels(labels)),
        },
    }
}

fn search_labels(mut labels: Labels) -> Outcome {
    let query = labels.query.clone();
    labels.results = LabelResults::Loading;
    labels.state.select(Some(0));
    Outcome::with(
        Overlay::Labels(labels),
        Effect::Api(ApiCommand::SearchLabels { query }),
    )
}

pub(crate) fn apply_picker(mut picker: Picker, key: KeyEvent) -> Outcome {
    match key.code {
        KeyCode::Char('/') if picker.searchable() => {
            let purpose = InputPurpose::AssignSearch {
                issue: picker.target_issue.clone(),
                label: picker.target_label.clone(),
                team: picker.target_team.clone(),
            };

            return Outcome::set(Overlay::Input(Input::new(purpose, "Search people")));
        }
        KeyCode::Char('g') => {
            return Outcome::set(open_prefix(PrefixUnder::Picker(picker)));
        }
        KeyCode::Char('G') => {
            select_edge(&mut picker.state, picker.items.len(), Edge::Bottom);
            return Outcome::set(Overlay::Picker(picker));
        }
        _ => {}
    }

    match PickerInput::from_key(key) {
        Some(PickerInput::Next) => {
            let len = picker.items.len();
            navigate_list(&mut picker.state, len, Direction::Next);
            Outcome::set(Overlay::Picker(picker))
        }
        Some(PickerInput::Prev) => {
            let len = picker.items.len();
            navigate_list(&mut picker.state, len, Direction::Prev);
            Outcome::set(Overlay::Picker(picker))
        }
        Some(PickerInput::Accept) => confirm_picker(picker),
        Some(PickerInput::Cancel) => Outcome::set_reporting(Overlay::None, Status::Cancelled),
        None => Outcome::set(Overlay::Picker(picker)),
    }
}

fn confirm_picker(picker: Picker) -> Outcome {
    let Some(item) = picker.selected() else {
        return Outcome::set(Overlay::Picker(picker));
    };

    let (update, message) = match &item.action {
        PickerAction::Status(state_id) => (
            IssueUpdate::Status(state_id.clone()),
            format!("Set {} to \"{}\"?", picker.target_label, item.label),
        ),
        PickerAction::Assignee(Some(assignee_id)) => (
            IssueUpdate::Assignee(Some(assignee_id.clone())),
            format!("Assign {} to {}?", picker.target_label, item.label),
        ),
        PickerAction::Assignee(None) => (
            IssueUpdate::Assignee(None),
            format!("Unassign {}?", picker.target_label),
        ),
        PickerAction::Priority(priority) => (
            IssueUpdate::Priority(*priority),
            format!(
                "Set {} priority to \"{}\"?",
                picker.target_label, item.label
            ),
        ),
    };

    Outcome::set(Overlay::Confirm(Confirm {
        message,
        command: Effect::Api(ApiCommand::UpdateIssue {
            id: picker.target_issue.clone(),
            update,
        }),
    }))
}

pub fn commit_states_loaded(app: &mut App, team_id: TeamId, states: Vec<StateOption>) {
    let items = status_items(&states);

    app.workspace
        .states
        .get_or_default(&team_id)
        .set(states, app.now);

    if let Some(picker) = app.picker_mut() {
        if picker.kind == PickerKind::Status && picker.target_team == team_id {
            fill_picker(picker, items);
        }
    }
}

pub fn commit_members_loaded(app: &mut App, team_id: TeamId, members: Vec<User>) {
    app.workspace
        .members
        .get_or_default(&team_id)
        .set(members.clone(), app.now);

    if let Some(editor) = app.editor_mut() {
        if editor.target_team == team_id {
            editor.set_members(members);
        }
    }
}

pub fn commit_users_found(app: &mut App, query: &str, users: Vec<User>) {
    if let Some(picker) = app.picker_mut() {
        if picker.searching() == Some(query) {
            fill_picker(picker, found_users(users));
            picker.settle_search();
        }
    }
}

pub fn commit_labels_found(app: &mut App, query: &str, labels: Vec<Label>) {
    if let Some(overlay) = app.labels_mut() {
        if overlay.query == query {
            overlay.results = LabelResults::Loaded(labels);

            let len = overlay.results().len();
            clamp_selection(&mut overlay.state, len);
        }
    }
}
