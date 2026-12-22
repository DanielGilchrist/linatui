use super::checks::{CheckOutcome, CheckState, Checks};
use super::logins::{AccountOrigin, AddedBy, Login, Logins};
use crate::api::{Credential, OAuthToken, Timestamp};
use crate::store::{Account, KeptLogins};

const REFRESH_SKEW_SECS: i64 = 60;
const REFRESH_DEADLINE_SECS: i64 = 60;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AuthState {
    Authenticated,
    Refreshing { since: Timestamp },
    Unauthenticated,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Active {
    None,
    Authenticated { workspace: String },
    Refreshing { workspace: String, since: Timestamp },
    Unauthenticated { workspace: String },
}

impl Active {
    pub fn workspace(&self) -> Option<&str> {
        match self {
            Active::None => None,
            Active::Authenticated { workspace }
            | Active::Unauthenticated { workspace }
            | Active::Refreshing { workspace, .. } => Some(workspace),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Health {
    Unknown,
    Connected,
    Refreshing,
    Rejected,
    Checking,
    Checked(CheckOutcome),
}

pub struct Removal {
    pub account: Account,
    pub was_active: bool,
}

pub struct SessionState {
    logins: Logins,
    active: Active,
    checks: Checks,
}

impl Default for SessionState {
    fn default() -> Self {
        Self {
            logins: Logins::default(),
            active: Active::None,
            checks: Checks::default(),
        }
    }
}

impl SessionState {
    pub fn auth(&self) -> AuthState {
        match &self.active {
            Active::Authenticated { .. } => AuthState::Authenticated,
            Active::Refreshing { since, .. } => AuthState::Refreshing { since: *since },
            Active::None | Active::Unauthenticated { .. } => AuthState::Unauthenticated,
        }
    }

    pub fn active(&self) -> &Active {
        &self.active
    }

    pub fn logins(&self) -> impl Iterator<Item = &Login> {
        self.logins.iter()
    }

    pub fn saved_accounts(&self) -> Vec<Account> {
        self.logins
            .kept()
            .map(|login| login.account.clone())
            .collect()
    }

    pub fn kept_logins(&self) -> KeptLogins {
        KeptLogins {
            logins: self.logins.kept().cloned().collect(),
            active: self.saved_active().map(str::to_string),
        }
    }

    pub fn login(&self, workspace_key: &str) -> Option<&Login> {
        self.logins.get(workspace_key)
    }

    pub fn account(&self, workspace_key: &str) -> Option<&Account> {
        self.login(workspace_key).map(Login::account)
    }

    pub fn active_workspace(&self) -> Option<&str> {
        self.active.workspace()
    }

    pub fn active_login(&self) -> Option<&Login> {
        self.logins.get(self.active.workspace()?)
    }

    pub fn active_account(&self) -> Option<&Account> {
        self.active_login().map(Login::account)
    }

    pub fn active_origin(&self) -> Option<AccountOrigin> {
        self.active_login().map(Login::origin)
    }

    pub fn saved_active(&self) -> Option<&str> {
        match self.active_origin()? {
            AccountOrigin::Saved => self.active.workspace(),
            AccountOrigin::RemovedElsewhere | AccountOrigin::CommandLine => None,
        }
    }

    pub fn active_label(&self) -> Option<String> {
        let login = self.active_login()?;
        let name = &login.account().org_name;

        Some(match login.origin() {
            AccountOrigin::Saved => name.clone(),
            AccountOrigin::RemovedElsewhere => format!("{name} (removed elsewhere)"),
            AccountOrigin::CommandLine => format!("{name} (--api-key)"),
        })
    }

    pub fn begin_refresh(&mut self, now: Timestamp) -> bool {
        match &self.active {
            Active::Authenticated { workspace } => {
                self.active = Active::Refreshing {
                    workspace: workspace.clone(),
                    since: now,
                };

                true
            }
            Active::None | Active::Refreshing { .. } | Active::Unauthenticated { .. } => false,
        }
    }

    pub fn begin_due_refresh(&mut self, now: Timestamp) -> Option<String> {
        if self.auth() != AuthState::Authenticated {
            return None;
        }

        let token = self.active_oauth()?;
        let expiring =
            token.refresh_token.is_some() && token.is_expiring(now.epoch(), REFRESH_SKEW_SECS);
        let workspace_key = self.active.workspace()?.to_string();

        (expiring && self.begin_refresh(now)).then_some(workspace_key)
    }

    pub fn expire_stuck_refresh(&mut self, now: Timestamp) -> bool {
        let AuthState::Refreshing { since } = self.auth() else {
            return false;
        };

        let stuck = now.seconds_since(since) > REFRESH_DEADLINE_SECS;

        if stuck {
            self.expired();
        }

        stuck
    }

    pub fn authenticated(&mut self) {
        if let Some(workspace) = self.active.workspace() {
            self.active = Active::Authenticated {
                workspace: workspace.to_string(),
            };
        }
    }

    pub fn expired(&mut self) {
        if let Some(workspace) = self.active.workspace() {
            self.active = Active::Unauthenticated {
                workspace: workspace.to_string(),
            };
        }
    }

    pub fn set_accounts(&mut self, accounts: Vec<Account>) {
        self.logins
            .replace_stored(accounts, self.active.workspace());
    }

    pub fn upsert_account(&mut self, account: Account) {
        self.logins.add(account, AddedBy::User);
    }

    pub fn add_command_line_account(&mut self, account: Account) {
        self.logins.add(account, AddedBy::CommandLine);
    }

    pub fn add_account(&mut self, account: Account, by: AddedBy) {
        self.logins.add(account, by);
    }

    pub fn remove_account(&mut self, workspace_key: &str) -> Option<Removal> {
        let account = self.logins.remove_kept(workspace_key)?;
        let was_active = self.active.workspace() == Some(workspace_key);

        if was_active {
            self.active = Active::None;
        }

        Some(Removal {
            account,
            was_active,
        })
    }

    #[must_use]
    pub fn activate(&mut self, workspace_key: &str) -> bool {
        let known = self.logins.get(workspace_key).is_some();

        if known {
            self.logins.leave_for(workspace_key);
            self.active = Active::Authenticated {
                workspace: workspace_key.to_string(),
            };
        }

        known
    }

    pub fn set_credential(&mut self, workspace_key: &str, credential: Credential) {
        self.logins.set_credential(workspace_key, credential);
    }

    #[must_use]
    pub fn take_refreshed(
        &mut self,
        workspace_key: &str,
        refreshed: &Credential,
        credential: Credential,
    ) -> bool {
        let still_held = self
            .account(workspace_key)
            .is_some_and(|account| &account.credential == refreshed);

        if still_held {
            self.set_credential(workspace_key, credential);
        }

        still_held
    }

    pub fn active_oauth(&self) -> Option<&OAuthToken> {
        match &self.active_account()?.credential {
            Credential::OAuth(token) => Some(token),
            Credential::PersonalKey(_) | Credential::EnvVar(_) => None,
        }
    }

    pub fn active_refresh_token(&self) -> Option<String> {
        self.active_oauth()?.refresh_token.clone()
    }

    pub fn refresh_token_for(&self, workspace_key: &str) -> Option<String> {
        match &self.account(workspace_key)?.credential {
            Credential::OAuth(token) => token.refresh_token.clone(),
            Credential::PersonalKey(_) | Credential::EnvVar(_) => None,
        }
    }

    pub fn request_checks(&mut self, now: Timestamp) -> Vec<Account> {
        let active = self.active.workspace();
        let due: Vec<Account> = self
            .logins
            .iter()
            .map(Login::account)
            .filter(|account| active != Some(account.workspace_key.as_str()))
            .filter(|account| self.checks.is_due(account, now))
            .cloned()
            .collect();

        for account in &due {
            self.checks.begin(account);
        }

        due
    }

    pub fn settle_check(
        &mut self,
        workspace_key: &str,
        credential: &Credential,
        outcome: CheckOutcome,
        now: Timestamp,
    ) {
        self.checks.settle(workspace_key, credential, outcome, now);
    }

    pub fn checks_in_flight(&self) -> bool {
        self.checks.in_flight()
    }

    pub fn health(&self, workspace_key: &str) -> Health {
        if self.active.workspace() == Some(workspace_key) {
            return match &self.active {
                Active::Authenticated { .. } => Health::Connected,
                Active::Refreshing { .. } => Health::Refreshing,
                Active::Unauthenticated { .. } => Health::Rejected,
                Active::None => Health::Unknown,
            };
        }

        let Some(account) = self.account(workspace_key) else {
            return Health::Unknown;
        };

        match self.checks.state(account) {
            None => Health::Unknown,
            Some(CheckState::Checking { previous: None }) => Health::Checking,
            Some(CheckState::Checking {
                previous: Some(checked),
            })
            | Some(CheckState::Checked(checked)) => Health::Checked(checked.outcome),
        }
    }
}
