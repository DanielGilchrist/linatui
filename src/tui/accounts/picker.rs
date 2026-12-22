use ratatui::widgets::ListState;

use super::logins::{AccountOrigin, Login};
use super::session::SessionState;

pub enum WorkspaceRow {
    Account {
        key: String,
        name: String,
        detail: String,
        origin: AccountOrigin,
    },
    AddBrowser,
    AddKey,
    AddEnvVar,
}

impl From<&Login> for WorkspaceRow {
    fn from(login: &Login) -> Self {
        let account = login.account();
        let origin = login.origin();

        WorkspaceRow::Account {
            key: account.workspace_key.clone(),
            name: account.org_name.clone(),
            detail: match origin {
                AccountOrigin::Saved => account.credential.describe(),
                AccountOrigin::RemovedElsewhere => "removed elsewhere".into(),
                AccountOrigin::CommandLine => "--api-key, this session only".into(),
            },
            origin,
        }
    }
}

impl WorkspaceRow {
    fn is_same_row(&self, other: &WorkspaceRow) -> bool {
        match (self, other) {
            (WorkspaceRow::Account { key, .. }, WorkspaceRow::Account { key: other, .. }) => {
                key == other
            }
            _ => std::mem::discriminant(self) == std::mem::discriminant(other),
        }
    }

    pub fn is_account(&self) -> bool {
        matches!(self, WorkspaceRow::Account { .. })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WorkspacesMode {
    Browsing,
    ConfirmRemove { key: String },
}

pub struct Workspaces {
    pub rows: Vec<WorkspaceRow>,
    pub state: ListState,
    pub(super) mode: WorkspacesMode,
}

impl Workspaces {
    pub fn new(session: &SessionState) -> Self {
        let mut rows: Vec<WorkspaceRow> = session.logins().map(WorkspaceRow::from).collect();

        rows.push(WorkspaceRow::AddBrowser);
        rows.push(WorkspaceRow::AddKey);
        rows.push(WorkspaceRow::AddEnvVar);

        let selected = session
            .logins()
            .position(|login| {
                session.active_workspace() == Some(login.account().workspace_key.as_str())
            })
            .unwrap_or(0);

        Self {
            rows,
            state: ListState::default().with_selected(Some(selected)),
            mode: WorkspacesMode::Browsing,
        }
    }

    pub(super) fn relisted(self, session: &SessionState) -> Self {
        let relisted = Self::new(session);
        let index = self
            .selected()
            .and_then(|row| relisted.rows.iter().position(|new| new.is_same_row(row)))
            .or(self.state.selected())
            .unwrap_or(0);
        let mode = match self.mode {
            WorkspacesMode::ConfirmRemove { key }
                if session.login(&key).map(Login::origin) == Some(AccountOrigin::Saved) =>
            {
                WorkspacesMode::ConfirmRemove { key }
            }
            WorkspacesMode::ConfirmRemove { .. } | WorkspacesMode::Browsing => {
                WorkspacesMode::Browsing
            }
        };

        Self { mode, ..relisted }.reselect(index)
    }

    pub fn reselect(mut self, index: usize) -> Self {
        let last = self.rows.len().saturating_sub(1);
        self.state.select(Some(index.min(last)));
        self
    }

    pub fn selected(&self) -> Option<&WorkspaceRow> {
        self.state.selected().and_then(|index| self.rows.get(index))
    }

    pub fn removing(&self) -> Option<&str> {
        match &self.mode {
            WorkspacesMode::ConfirmRemove { key } => Some(key),
            WorkspacesMode::Browsing => None,
        }
    }
}
