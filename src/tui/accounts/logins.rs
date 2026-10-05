use crate::api::Credential;
use crate::store::Account;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AccountOrigin {
    Saved,
    CommandLine,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Login {
    Saved(Account),
    CommandLine {
        account: Account,
        covers: Option<Credential>,
    },
}

impl Login {
    pub fn account(&self) -> &Account {
        match self {
            Login::Saved(account) | Login::CommandLine { account, .. } => account,
        }
    }

    fn account_mut(&mut self) -> &mut Account {
        match self {
            Login::Saved(account) | Login::CommandLine { account, .. } => account,
        }
    }

    pub fn origin(&self) -> AccountOrigin {
        match self {
            Login::Saved(_) => AccountOrigin::Saved,
            Login::CommandLine { .. } => AccountOrigin::CommandLine,
        }
    }

    fn key(&self) -> &str {
        &self.account().workspace_key
    }

    fn persisted(&self) -> Option<Account> {
        match self {
            Login::Saved(account) => Some(account.clone()),
            Login::CommandLine {
                account,
                covers: Some(credential),
            } => Some(Account {
                credential: credential.clone(),
                ..account.clone()
            }),
            Login::CommandLine { covers: None, .. } => None,
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct Logins(Vec<Login>);

impl Logins {
    pub fn saved(accounts: Vec<Account>) -> Self {
        Logins(accounts.into_iter().map(Login::Saved).collect())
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

    pub fn persisted(&self) -> Vec<Account> {
        self.0.iter().filter_map(Login::persisted).collect()
    }

    pub fn add(&mut self, account: Account, origin: AccountOrigin) {
        let existing = self.position(&account.workspace_key);
        let previous = existing.map(|index| self.0.remove(index));

        let login = match (origin, previous) {
            (AccountOrigin::Saved, _) => Login::Saved(account),
            (AccountOrigin::CommandLine, Some(Login::Saved(saved))) => Login::CommandLine {
                account,
                covers: Some(saved.credential),
            },
            (AccountOrigin::CommandLine, Some(Login::CommandLine { covers, .. })) => {
                Login::CommandLine { account, covers }
            }
            (AccountOrigin::CommandLine, None) => Login::CommandLine {
                account,
                covers: None,
            },
        };

        match (existing, login.origin()) {
            (Some(index), _) => self.0.insert(index, login),
            (None, AccountOrigin::CommandLine) => self.0.insert(0, login),
            (None, AccountOrigin::Saved) => self.0.push(login),
        }
    }

    pub fn remove_saved(&mut self, workspace_key: &str) -> Option<Account> {
        let index = self.0.iter().position(
            |login| matches!(login, Login::Saved(account) if account.workspace_key == workspace_key),
        )?;

        match self.0.remove(index) {
            Login::Saved(account) => Some(account),
            Login::CommandLine { .. } => None,
        }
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

    fn keys(logins: &Logins) -> Vec<(AccountOrigin, String)> {
        logins
            .iter()
            .map(|login| (login.origin(), login.account().workspace_key.clone()))
            .collect()
    }

    #[test]
    fn a_command_line_login_comes_first_and_is_never_persisted() {
        let mut logins = Logins::saved(vec![account("acme", "a")]);

        logins.add(account("scratch", "s"), AccountOrigin::CommandLine);

        assert_eq!(
            keys(&logins),
            vec![
                (AccountOrigin::CommandLine, "scratch".into()),
                (AccountOrigin::Saved, "acme".into()),
            ]
        );
        assert_eq!(logins.persisted(), vec![account("acme", "a")]);
    }

    #[test]
    fn a_command_line_login_covers_a_saved_one_without_losing_it() {
        let mut logins = Logins::saved(vec![account("acme", "saved")]);

        logins.add(account("acme", "command-line"), AccountOrigin::CommandLine);

        assert_eq!(
            logins.get("acme").map(|login| &login.account().credential),
            Some(&Credential::PersonalKey("command-line".into()))
        );
        assert_eq!(logins.persisted(), vec![account("acme", "saved")]);
        assert_eq!(logins.remove_saved("acme"), None);
    }

    #[test]
    fn saving_a_workspace_replaces_its_command_line_login() {
        let mut logins = Logins::default();

        logins.add(account("acme", "command-line"), AccountOrigin::CommandLine);
        logins.add(account("acme", "saved"), AccountOrigin::Saved);

        assert_eq!(keys(&logins), vec![(AccountOrigin::Saved, "acme".into())]);
        assert_eq!(logins.persisted(), vec![account("acme", "saved")]);
    }
}
