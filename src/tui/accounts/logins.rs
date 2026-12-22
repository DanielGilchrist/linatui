use crate::api::Credential;
use crate::store::{Account, KeptLogin, Standing};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AddedBy {
    User,
    FirstRun,
    CommandLine,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AccountOrigin {
    Saved,
    RemovedElsewhere,
    CommandLine,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Login {
    Kept(KeptLogin),
    RemovedElsewhere(Account),
    CommandLine {
        account: Account,
        covers: Option<KeptLogin>,
    },
}

impl Login {
    pub fn account(&self) -> &Account {
        match self {
            Login::Kept(KeptLogin { account, .. })
            | Login::RemovedElsewhere(account)
            | Login::CommandLine { account, .. } => account,
        }
    }

    fn account_mut(&mut self) -> &mut Account {
        match self {
            Login::Kept(KeptLogin { account, .. })
            | Login::RemovedElsewhere(account)
            | Login::CommandLine { account, .. } => account,
        }
    }

    pub fn origin(&self) -> AccountOrigin {
        match self {
            Login::Kept(_) => AccountOrigin::Saved,
            Login::RemovedElsewhere(_) => AccountOrigin::RemovedElsewhere,
            Login::CommandLine { .. } => AccountOrigin::CommandLine,
        }
    }

    pub fn was_stored(&self) -> bool {
        match self {
            Login::Kept(login) => login.standing == Standing::Stored,
            Login::RemovedElsewhere(_) => true,
            Login::CommandLine { .. } => false,
        }
    }

    fn key(&self) -> &str {
        &self.account().workspace_key
    }

    fn kept(&self) -> Option<&KeptLogin> {
        match self {
            Login::Kept(login) => Some(login),
            Login::CommandLine { covers, .. } => covers.as_ref(),
            Login::RemovedElsewhere(_) => None,
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct Logins(Vec<Login>);

impl Logins {
    pub fn replace_stored(&mut self, accounts: Vec<Account>, open: Option<&str>) {
        let stored = accounts
            .into_iter()
            .map(|account| Login::Kept(KeptLogin::stored(account)))
            .collect();

        for (index, login) in std::mem::replace(&mut self.0, stored)
            .into_iter()
            .enumerate()
        {
            match login {
                Login::CommandLine { account, .. } => self.add(account, AddedBy::CommandLine),
                Login::Kept(KeptLogin { account, .. }) | Login::RemovedElsewhere(account) => {
                    let key = &account.workspace_key;

                    if open == Some(key) && self.get(key).is_none() {
                        let index = index.min(self.0.len());
                        self.0.insert(index, Login::RemovedElsewhere(account));
                    }
                }
            }
        }
    }

    pub fn iter(&self) -> impl Iterator<Item = &Login> {
        self.0.iter()
    }

    pub fn get(&self, workspace_key: &str) -> Option<&Login> {
        self.0.iter().find(|login| login.key() == workspace_key)
    }

    fn position(&self, workspace_key: &str) -> Option<usize> {
        self.0.iter().position(|login| login.key() == workspace_key)
    }

    pub fn kept(&self) -> impl Iterator<Item = &KeptLogin> {
        self.0.iter().filter_map(Login::kept)
    }

    pub fn add(&mut self, account: Account, by: AddedBy) {
        let existing = self.position(&account.workspace_key);
        let previous = existing.map(|index| self.0.remove(index));
        let kept = |standing| {
            Login::Kept(KeptLogin {
                account: account.clone(),
                standing,
            })
        };

        let login = match (by, previous) {
            (AddedBy::User, _) => kept(Standing::Added),
            (AddedBy::FirstRun, Some(previous)) => previous,
            (AddedBy::FirstRun, None) => kept(Standing::FirstRun),
            (AddedBy::CommandLine, previous) => Login::CommandLine {
                account,
                covers: previous.as_ref().and_then(Login::kept).cloned(),
            },
        };

        match (existing, by) {
            (Some(index), _) => self.0.insert(index, login),
            (None, AddedBy::CommandLine) => self.0.insert(0, login),
            (None, AddedBy::User | AddedBy::FirstRun) => self.0.push(login),
        }
    }

    pub fn remove_kept(&mut self, workspace_key: &str) -> Option<Account> {
        let index = self.0.iter().position(
            |login| matches!(login, Login::Kept(kept) if kept.account.workspace_key == workspace_key),
        )?;

        Some(self.0.remove(index).account().clone())
    }

    pub fn leave_for(&mut self, workspace_key: &str) {
        self.0.retain(|login| match login {
            Login::RemovedElsewhere(account) => account.workspace_key == workspace_key,
            Login::Kept(_) | Login::CommandLine { .. } => true,
        });
    }

    pub fn set_credential(&mut self, workspace_key: &str, credential: Credential) {
        if let Some(index) = self.position(workspace_key) {
            self.0[index].account_mut().credential = credential;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn account(key: &str, secret: &str) -> Account {
        Account {
            workspace_key: key.into(),
            org_name: key.into(),
            credential: Credential::PersonalKey(secret.into()),
        }
    }

    fn saved(accounts: Vec<Account>) -> Logins {
        let mut logins = Logins::default();
        logins.replace_stored(accounts, None);

        logins
    }

    fn persisted(logins: &Logins) -> Vec<Account> {
        logins.kept().map(|login| login.account.clone()).collect()
    }

    fn keys(logins: &Logins) -> Vec<(AccountOrigin, String)> {
        logins
            .iter()
            .map(|login| (login.origin(), login.account().workspace_key.clone()))
            .collect()
    }

    #[test]
    fn a_command_line_login_comes_first_and_is_never_persisted() {
        let mut logins = saved(vec![account("acme", "a")]);

        logins.add(account("scratch", "s"), AddedBy::CommandLine);

        assert_eq!(
            keys(&logins),
            vec![
                (AccountOrigin::CommandLine, "scratch".into()),
                (AccountOrigin::Saved, "acme".into()),
            ]
        );
        assert_eq!(persisted(&logins), vec![account("acme", "a")]);
    }

    #[test]
    fn a_command_line_login_covers_a_saved_one_without_losing_it() {
        let mut logins = saved(vec![account("acme", "saved")]);

        logins.add(account("acme", "command-line"), AddedBy::CommandLine);

        assert_eq!(
            logins.get("acme").map(|login| &login.account().credential),
            Some(&Credential::PersonalKey("command-line".into()))
        );
        assert_eq!(persisted(&logins), vec![account("acme", "saved")]);
        assert_eq!(logins.remove_kept("acme"), None);
    }

    #[test]
    fn saving_a_workspace_replaces_its_command_line_login() {
        let mut logins = Logins::default();

        logins.add(account("acme", "command-line"), AddedBy::CommandLine);
        logins.add(account("acme", "saved"), AddedBy::User);

        assert_eq!(keys(&logins), vec![(AccountOrigin::Saved, "acme".into())]);
        assert_eq!(persisted(&logins), vec![account("acme", "saved")]);
    }

    #[test]
    fn replacing_the_saved_logins_keeps_the_command_line_ones() {
        let mut logins = saved(vec![account("acme", "old"), account("gone", "g")]);
        logins.add(account("acme", "command-line"), AddedBy::CommandLine);
        logins.add(account("scratch", "s"), AddedBy::CommandLine);
        let stored = vec![account("new", "n"), account("acme", "refreshed")];

        logins.replace_stored(stored.clone(), None);

        assert_eq!(
            keys(&logins),
            vec![
                (AccountOrigin::CommandLine, "scratch".into()),
                (AccountOrigin::Saved, "new".into()),
                (AccountOrigin::CommandLine, "acme".into()),
            ]
        );
        assert_eq!(persisted(&logins), stored);
    }

    #[test]
    fn a_first_run_key_never_replaces_a_login_already_listed() {
        let mut logins = saved(vec![account("acme", "stored")]);

        logins.add(account("acme", "environment"), AddedBy::FirstRun);

        assert_eq!(persisted(&logins), vec![account("acme", "stored")]);
    }

    #[test]
    fn an_open_login_missing_from_the_stored_ones_stays_until_it_is_left() {
        let mut logins = saved(vec![
            account("a", "a"),
            account("b", "b"),
            account("c", "c"),
        ]);

        logins.replace_stored(vec![account("a", "a")], Some("b"));
        logins.replace_stored(vec![account("a", "a")], Some("b"));

        assert_eq!(
            keys(&logins),
            vec![
                (AccountOrigin::Saved, "a".into()),
                (AccountOrigin::RemovedElsewhere, "b".into()),
            ]
        );
        assert_eq!(persisted(&logins), vec![account("a", "a")]);

        logins.leave_for("a");
        assert_eq!(keys(&logins), vec![(AccountOrigin::Saved, "a".into())]);
    }
}
