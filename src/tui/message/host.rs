use crate::api::{Credential, IssueSummary};
use crate::store::{Account, PersistedCache};
use crate::tui::accounts::AccountOrigin;

#[derive(Debug, Clone)]
pub enum StoreCommand {
    SaveFeeds(PersistedCache),
    LoadRecent,
    SaveRecent(Vec<IssueSummary>),
    ClearRecent,
}

#[derive(Debug, Clone)]
pub enum PlatformCommand {
    OpenUrl(String),
    CopyToClipboard(String),
}

#[derive(Debug, Clone)]
pub enum RuntimeCommand {
    SwitchWorkspace(Box<Account>),
    AddAccount {
        credential: Credential,
        origin: AccountOrigin,
    },
    ForgetAccount {
        account: Box<Account>,
        was_active: bool,
    },
    RefreshToken {
        workspace_key: String,
    },
    Reconnect,
    BeginLogin,
}
