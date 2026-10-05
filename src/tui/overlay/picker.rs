use ratatui::widgets::ListState;

use crate::api::{IssueId, Priority, StateId, StateOption, TeamId, User, UserId};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PickerKind {
    Status,
    Assign(AssignOptions),
    Priority,
}

/// Assignees are not enumerated: an account can hold thousands, so the picker
/// offers yourself and searches for anyone else.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AssignOptions {
    Suggested,
    Matching { query: String, phase: SearchPhase },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SearchPhase {
    InFlight,
    Settled,
}

#[derive(Debug, Clone)]
pub enum PickerAction {
    SetStatus(StateId),
    SetAssignee(Option<UserId>),
    SetPriority(Priority),
}

#[derive(Debug, Clone)]
pub struct PickerItem {
    pub label: String,
    pub hint: String,
    pub action: PickerAction,
}

impl PickerItem {
    pub fn hint(&self) -> Option<&str> {
        (!self.hint.is_empty()).then_some(self.hint.as_str())
    }

    pub fn unassign() -> Self {
        Self {
            label: "Unassigned".into(),
            hint: String::new(),
            action: PickerAction::SetAssignee(None),
        }
    }
}

impl From<StateOption> for PickerItem {
    fn from(state: StateOption) -> Self {
        Self {
            hint: state.state_type.as_api().to_string(),
            label: state.name,
            action: PickerAction::SetStatus(state.id),
        }
    }
}

impl From<User> for PickerItem {
    fn from(user: User) -> Self {
        Self {
            hint: if user.is_me {
                "you".into()
            } else {
                String::new()
            },
            label: user.display_name,
            action: PickerAction::SetAssignee(Some(user.id)),
        }
    }
}

impl From<Priority> for PickerItem {
    fn from(priority: Priority) -> Self {
        Self {
            label: priority.label().to_string(),
            hint: String::new(),
            action: PickerAction::SetPriority(priority),
        }
    }
}

pub struct Picker {
    pub kind: PickerKind,
    pub target_issue: IssueId,
    pub target_label: String,
    pub target_team: TeamId,
    pub items: Vec<PickerItem>,
    pub state: ListState,
}

impl Picker {
    pub fn verb(&self) -> &'static str {
        match self.kind {
            PickerKind::Status => "Set status",
            PickerKind::Assign(_) => "Assign",
            PickerKind::Priority => "Set priority",
        }
    }

    pub fn searching(&self) -> Option<&str> {
        match &self.kind {
            PickerKind::Assign(AssignOptions::Matching {
                query,
                phase: SearchPhase::InFlight,
            }) => Some(query),
            PickerKind::Assign(AssignOptions::Matching {
                phase: SearchPhase::Settled,
                ..
            })
            | PickerKind::Status
            | PickerKind::Assign(AssignOptions::Suggested)
            | PickerKind::Priority => None,
        }
    }

    pub fn search_query(&self) -> Option<&str> {
        match &self.kind {
            PickerKind::Assign(AssignOptions::Matching { query, .. }) => Some(query),
            PickerKind::Status
            | PickerKind::Assign(AssignOptions::Suggested)
            | PickerKind::Priority => None,
        }
    }

    pub fn settle_search(&mut self) {
        if let PickerKind::Assign(AssignOptions::Matching { phase, .. }) = &mut self.kind {
            *phase = SearchPhase::Settled;
        }
    }

    pub fn searchable(&self) -> bool {
        matches!(self.kind, PickerKind::Assign(_))
    }

    pub fn selected(&self) -> Option<&PickerItem> {
        self.state.selected().and_then(|i| self.items.get(i))
    }
}
