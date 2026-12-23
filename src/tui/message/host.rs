use crate::api::{Credential, IssueSummary, WebUrl};
use crate::store::{Account, PersistedCache};
use crate::tui::accounts::AddedBy;
use crate::tui::panels::Setup;

#[derive(Debug, Clone)]
pub enum StoreCommand {
    SaveFeeds(PersistedCache),
    SaveSetup(Setup),
    LoadRecent,
    SaveRecent(Vec<IssueSummary>),
    ClearRecent,
}

#[derive(Debug, Clone)]
pub enum PlatformCommand {
    OpenUrl(WebUrl),
    CopyToClipboard(String),
}

#[derive(Debug, Clone)]
pub enum RuntimeCommand {
    SwitchWorkspace(Box<Account>),
    OpenAddedWorkspace(Box<Account>),
    AddAccount {
        credential: Credential,
        by: AddedBy,
    },
    ForgetAccount {
        account: Box<Account>,
        was_active: bool,
    },
    RefreshToken {
        workspace_key: String,
    },
    RecheckLogin {
        workspace_key: String,
        failed: Credential,
    },
    SaveAccounts,
    Reconnect,
    EditSetup,
    BeginLogin,
}
