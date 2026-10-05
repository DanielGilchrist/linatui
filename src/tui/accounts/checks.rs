use std::collections::HashMap;

use crate::api::{ApiError, Credential, Timestamp};
use crate::store::Account;

pub const CHECK_TTL_SECS: i64 = 5 * 60;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CheckOutcome {
    Reachable,
    Rejected,
    NotSet,
    Unreachable,
    Failed,
}

impl CheckOutcome {
    pub fn from_error(error: &ApiError) -> Self {
        match error {
            ApiError::UnsetVariable(_) => CheckOutcome::NotSet,
            ApiError::Http(_) => CheckOutcome::Unreachable,
            ApiError::Auth(_) | ApiError::Rejected { .. } => CheckOutcome::Rejected,
            error if error.is_auth() => CheckOutcome::Rejected,
            ApiError::Status { .. }
            | ApiError::GraphQl(_)
            | ApiError::Empty
            | ApiError::NotFound { .. } => CheckOutcome::Failed,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Checked {
    pub outcome: CheckOutcome,
    pub at: Timestamp,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CheckState {
    Checking { previous: Option<Checked> },
    Checked(Checked),
}

#[derive(Debug, Clone)]
struct Check {
    credential: Credential,
    state: CheckState,
}

#[derive(Debug, Default)]
pub struct Checks(HashMap<String, Check>);

impl Checks {
    pub fn state(&self, account: &Account) -> Option<CheckState> {
        self.0
            .get(&account.workspace_key)
            .filter(|check| check.credential == account.credential)
            .map(|check| check.state)
    }

    pub fn is_due(&self, account: &Account, now: Timestamp) -> bool {
        match self.state(account) {
            None => true,
            Some(CheckState::Checking { .. }) => false,
            Some(CheckState::Checked(checked)) => now.seconds_since(checked.at) >= CHECK_TTL_SECS,
        }
    }

    pub fn begin(&mut self, account: &Account) {
        let previous = match self.state(account) {
            Some(CheckState::Checked(checked)) => Some(checked),
            Some(CheckState::Checking { previous }) => previous,
            None => None,
        };

        self.0.insert(
            account.workspace_key.clone(),
            Check {
                credential: account.credential.clone(),
                state: CheckState::Checking { previous },
            },
        );
    }

    pub fn settle(
        &mut self,
        workspace_key: &str,
        credential: &Credential,
        outcome: CheckOutcome,
        now: Timestamp,
    ) {
        let Some(check) = self.0.get_mut(workspace_key) else {
            return;
        };

        if &check.credential != credential {
            return;
        }

        check.state = CheckState::Checked(Checked { outcome, at: now });
    }

    pub fn in_flight(&self) -> bool {
        self.0
            .values()
            .any(|check| matches!(check.state, CheckState::Checking { .. }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn account(key: &str) -> Account {
        Account {
            workspace_key: key.into(),
            org_name: key.into(),
            credential: Credential::PersonalKey("k".into()),
        }
    }

    #[test]
    fn a_fresh_result_is_cached_and_an_old_one_rechecked() {
        let mut checks = Checks::default();
        let acme = account("acme");
        let start = Timestamp::from_epoch(1_000);

        assert!(checks.is_due(&acme, start));
        checks.begin(&acme);
        assert!(
            !checks.is_due(&acme, start),
            "one check in flight at a time"
        );

        checks.settle("acme", &acme.credential, CheckOutcome::Reachable, start);
        assert!(!checks.is_due(&acme, Timestamp::from_epoch(1_000 + CHECK_TTL_SECS - 1)));

        let later = Timestamp::from_epoch(1_000 + CHECK_TTL_SECS);
        assert!(checks.is_due(&acme, later));
        checks.begin(&acme);
        assert_eq!(
            checks.state(&acme),
            Some(CheckState::Checking {
                previous: Some(Checked {
                    outcome: CheckOutcome::Reachable,
                    at: start
                })
            })
        );
    }

    #[test]
    fn a_changed_credential_invalidates_the_cached_result() {
        let mut checks = Checks::default();
        let old = account("acme");
        let now = Timestamp::from_epoch(1_000);

        checks.begin(&old);
        checks.settle("acme", &old.credential, CheckOutcome::Rejected, now);

        let new = Account {
            credential: Credential::PersonalKey("new".into()),
            ..old.clone()
        };

        assert_eq!(checks.state(&new), None);
        assert!(checks.is_due(&new, now));
    }

    #[test]
    fn a_reply_for_a_superseded_credential_is_ignored() {
        let mut checks = Checks::default();
        let old = account("acme");
        let new = Account {
            credential: Credential::PersonalKey("new".into()),
            ..old.clone()
        };
        let now = Timestamp::from_epoch(1_000);

        checks.begin(&old);
        checks.begin(&new);

        checks.settle("acme", &old.credential, CheckOutcome::Rejected, now);

        assert_eq!(
            checks.state(&new),
            Some(CheckState::Checking { previous: None })
        );
    }
}
