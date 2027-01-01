mod watched;

use std::collections::HashMap;
use std::io::Write;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::api::{
    Credential, IssueFilter, IssueSummary, NotificationItem, SavedView, Timestamp, ViewId,
    ViewPreferences,
};
use crate::tui::feed::{Feed, FeedKey, HasId, STALE_HORIZON};
use crate::tui::panels::{Memory, MemoryError, ReadMemory, Setup};
use crate::tui::workspace::WorkspaceData;
use watched::{Locked, NotWritten, WatchedFile};

const FEEDS_VERSION: u32 = 5;
const FEED_ITEM_CAP: usize = 100;
const ACCOUNTS_VERSION: u32 = 1;
const FILE_ID_BYTES: usize = 16;
const UNREADABLE: &str = "unreadable";
#[cfg(unix)]
const PRIVATE_MODE: u32 = 0o600;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Account {
    pub workspace_key: String,
    pub org_name: String,
    pub credential: Credential,
}

impl Account {
    pub fn namespace(&self) -> String {
        namespace(&self.workspace_key)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Standing {
    Added,
    FirstRun,
    Stored,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeptLogin {
    pub account: Account,
    pub standing: Standing,
}

impl KeptLogin {
    pub fn stored(account: Account) -> Self {
        Self {
            account,
            standing: Standing::Stored,
        }
    }

    fn merged_onto(&self, last_read: &LastRead, on_disk: Account) -> KeptLogin {
        match self.standing {
            Standing::Added => self.clone(),
            Standing::Stored if last_read.has_credential_of(&on_disk) => {
                KeptLogin::stored(Account {
                    credential: self.account.credential.clone(),
                    ..on_disk
                })
            }
            Standing::FirstRun | Standing::Stored => KeptLogin::stored(on_disk),
        }
    }

    fn outlives_absence(&self, last_read: &LastRead) -> bool {
        match self.standing {
            Standing::Added => true,
            Standing::FirstRun | Standing::Stored => {
                !last_read.absence_means_removed(&self.account.workspace_key)
            }
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct KeptLogins {
    pub logins: Vec<KeptLogin>,
    pub active: Option<String>,
}

impl KeptLogins {
    fn get(&self, workspace_key: &str) -> Option<&KeptLogin> {
        self.logins
            .iter()
            .find(|login| login.account.workspace_key == workspace_key)
    }

    fn written(&self, stored_active: Option<&str>) -> Accounts {
        let active = [self.active.as_deref(), stored_active]
            .into_iter()
            .flatten()
            .find(|key| self.get(key).is_some())
            .map(str::to_string);

        Accounts {
            accounts: self
                .logins
                .iter()
                .map(|login| login.account.clone())
                .collect(),
            active,
        }
    }

    fn merged_onto(&self, last_read: &LastRead, on_disk: Accounts) -> KeptLogins {
        let absent = self
            .logins
            .iter()
            .filter(|ours| on_disk.get(&ours.account.workspace_key).is_none())
            .filter(|ours| ours.outlives_absence(last_read))
            .cloned()
            .collect::<Vec<_>>();
        let logins = on_disk
            .accounts
            .into_iter()
            .filter_map(|theirs| {
                let key = &theirs.workspace_key;

                match (self.get(key), last_read.accounts().get(key)) {
                    (Some(ours), _) => Some(ours.merged_onto(last_read, theirs)),
                    (None, Some(_)) => None,
                    (None, None) => Some(KeptLogin::stored(theirs)),
                }
            })
            .chain(absent)
            .collect();

        KeptLogins {
            logins,
            active: self.active.clone(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum FileId {
    Upgraded,
    Started(String),
}

impl FileId {
    fn start() -> Result<Self, String> {
        crate::oauth::random_token(FILE_ID_BYTES)
            .map(FileId::Started)
            .map_err(|error| error.to_string())
    }
}

#[derive(Debug, Clone, Default)]
struct ReadAccounts {
    id: Option<FileId>,
    accounts: Accounts,
}

impl ReadAccounts {
    fn became(&self, on_disk: &ReadAccounts) -> bool {
        match (&self.id, &on_disk.id) {
            (None, None | Some(FileId::Upgraded)) => true,
            (Some(ours), Some(theirs)) => ours == theirs,
            (None, Some(FileId::Started(_))) | (Some(_), None) => false,
        }
    }
}

enum LastRead {
    ThisFile(Accounts),
    AnotherFile(Accounts),
}

impl LastRead {
    fn beside(before: Option<ReadAccounts>, on_disk: &ReadAccounts) -> Self {
        match before {
            Some(before) if before.became(on_disk) => LastRead::ThisFile(before.accounts),
            before => LastRead::AnotherFile(before.unwrap_or_default().accounts),
        }
    }

    fn accounts(&self) -> &Accounts {
        match self {
            LastRead::ThisFile(accounts) | LastRead::AnotherFile(accounts) => accounts,
        }
    }

    fn has_credential_of(&self, on_disk: &Account) -> bool {
        self.accounts()
            .get(&on_disk.workspace_key)
            .is_some_and(|read| read.credential == on_disk.credential)
    }

    fn absence_means_removed(&self, workspace_key: &str) -> bool {
        match self {
            LastRead::ThisFile(accounts) => accounts.get(workspace_key).is_some(),
            LastRead::AnotherFile(_) => false,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct PersistedAccounts {
    version: u32,
    #[serde(default)]
    id: Option<FileId>,
    #[serde(default)]
    active: Option<String>,
    accounts: Vec<Account>,
}

#[derive(Debug, Clone, Default)]
pub struct Accounts {
    pub accounts: Vec<Account>,
    pub active: Option<String>,
}

#[derive(Debug, Clone)]
pub struct StateDir {
    path: PathBuf,
    lock_pause: fn(),
}

impl StateDir {
    pub fn at(path: PathBuf) -> Self {
        Self {
            path,
            lock_pause: watched::pause_before_retrying,
        }
    }

    #[cfg(test)]
    fn without_pauses(path: PathBuf) -> Self {
        Self {
            path,
            lock_pause: || {},
        }
    }

    fn watched(&self, path: PathBuf, access: Access) -> WatchedFile {
        WatchedFile::new(path, access, self.lock_pause)
    }

    fn accounts(&self) -> PathBuf {
        self.path.join("accounts.json")
    }

    fn feeds(&self, namespace: &str) -> PathBuf {
        self.path.join(format!("feeds-{namespace}.json"))
    }

    fn setup(&self, namespace: &str) -> PathBuf {
        self.path.join(format!("panels-{namespace}.toml"))
    }

    fn memory(&self, namespace: &str) -> PathBuf {
        self.path.join(format!("memory-{namespace}.json"))
    }

    fn recent(&self, namespace: &str) -> PathBuf {
        self.path.join(format!("recently-viewed-{namespace}.json"))
    }
}

#[derive(Deserialize)]
struct AccountsVersion {
    version: u32,
}

enum AccountsNotUnderstood {
    Newer,
    Broken,
}

impl ReadAccounts {
    fn parse(text: &str) -> Result<Self, AccountsNotUnderstood> {
        if serde_json::from_str::<AccountsVersion>(text)
            .is_ok_and(|AccountsVersion { version }| version > ACCOUNTS_VERSION)
        {
            return Err(AccountsNotUnderstood::Newer);
        }

        match serde_json::from_str::<PersistedAccounts>(text) {
            Ok(store) if store.version == ACCOUNTS_VERSION => Ok(ReadAccounts {
                id: store.id,
                accounts: Accounts {
                    accounts: store.accounts,
                    active: store.active,
                },
            }),
            Ok(_) | Err(_) => Err(AccountsNotUnderstood::Broken),
        }
    }
}

impl Accounts {
    fn to_text(&self, id: FileId) -> Result<String, String> {
        serde_json::to_string(&PersistedAccounts {
            version: ACCOUNTS_VERSION,
            id: Some(id),
            active: self.active.clone(),
            accounts: self.accounts.clone(),
        })
        .map_err(|_| "the logins can't be written as JSON".into())
    }

    fn get(&self, workspace_key: &str) -> Option<&Account> {
        self.accounts
            .iter()
            .find(|account| account.workspace_key == workspace_key)
    }
}

pub struct AccountsFile(WatchedFile);

pub struct OpenedAccounts {
    pub file: AccountsFile,
    pub accounts: Accounts,
    pub complaint: Option<String>,
}

#[must_use]
#[derive(Debug)]
pub struct SavedAccounts {
    pub accounts: Vec<Account>,
    pub complaint: Option<String>,
}

enum AccountsUnusable {
    LeftAlone(String),
    Broken(&'static str),
}

impl AccountsFile {
    pub fn open(dir: &StateDir) -> OpenedAccounts {
        let mut file = Self(dir.watched(dir.accounts(), Access::Private));
        let (accounts, complaint) = match file.read_anew() {
            Ok(accounts) => (accounts, None),
            Err(AccountsUnusable::LeftAlone(complaint)) => (Accounts::default(), Some(complaint)),
            Err(AccountsUnusable::Broken(broken)) => match file.0.lock() {
                Ok(locked) => file.recover(&locked),
                Err(error) => {
                    let complaint = file.cannot_set_aside(broken, error);

                    (Accounts::default(), Some(complaint))
                }
            },
        };

        OpenedAccounts {
            file,
            accounts,
            complaint,
        }
    }

    pub fn save(&mut self, ours: &KeptLogins) -> Result<SavedAccounts, String> {
        let locked = self.0.lock()?;

        self.save_locked(ours, &locked)
    }

    fn save_locked(&mut self, ours: &KeptLogins, locked: &Locked) -> Result<SavedAccounts, String> {
        let before = self.last_understood();
        let active = before
            .as_ref()
            .and_then(|before| before.accounts.active.as_deref());
        let saving = ours.written(active);
        let text = saving.to_text(self.id_to_write(before.as_ref())?)?;

        let found = match self.0.write(text, locked) {
            Ok(()) => {
                return Ok(SavedAccounts {
                    accounts: saving.accounts,
                    complaint: None,
                })
            }
            Err(NotWritten::Failed(error)) => return Err(error),
            Err(NotWritten::ChangedOutside(text)) => Ok(text),
            Err(NotWritten::Unreadable(error)) => Err(error),
        };
        let last_saved = self.0.understood().map(str::to_string);

        match self.understand(found) {
            Ok(on_disk) => {
                let last_read = LastRead::beside(before, &on_disk);

                self.save_locked(&ours.merged_onto(&last_read, on_disk.accounts), locked)
                    .inspect_err(|_| self.0.understand(last_saved))
            }
            Err(AccountsUnusable::LeftAlone(complaint)) => Err(complaint),
            Err(AccountsUnusable::Broken(broken)) => {
                let complaint = self.set_aside(broken, locked)?;

                match self.save_locked(ours, locked) {
                    Ok(saved) => Ok(SavedAccounts {
                        complaint: Some(complaint),
                        ..saved
                    }),
                    Err(error) => Err(format!("{error}\n\n{complaint}")),
                }
            }
        }
    }

    fn id_to_write(&self, before: Option<&ReadAccounts>) -> Result<FileId, String> {
        match self.0.read() {
            Ok(None) => FileId::start(),
            Ok(Some(_)) | Err(_) => Ok(before
                .and_then(|before| before.id.clone())
                .unwrap_or(FileId::Upgraded)),
        }
    }

    pub fn changed_elsewhere(&self, workspace_key: &str) -> Option<Account> {
        let text = self.0.read().ok()??;
        let on_disk = ReadAccounts::parse(&text).ok()?;
        let last_read = LastRead::beside(self.last_understood(), &on_disk);

        on_disk
            .accounts
            .get(workspace_key)
            .filter(|stored| !last_read.has_credential_of(stored))
            .cloned()
    }

    pub fn forget_if_removed(&self, dir: &StateDir, namespace: &str) -> Result<(), String> {
        if !self.is_removed(namespace)? {
            return Ok(());
        }

        let _locked = self.0.lock()?;

        if self.is_removed(namespace)? {
            forget_workspace(dir, namespace);
        }

        Ok(())
    }

    fn is_removed(&self, namespace: &str) -> Result<bool, String> {
        let shown = self.0.path().display();
        let Some(text) = self
            .0
            .read()
            .map_err(|error| format!("{shown} can't be read: {error}"))?
        else {
            return Ok(false);
        };

        match ReadAccounts::parse(&text) {
            Ok(on_disk) => Ok(match LastRead::beside(self.last_understood(), &on_disk) {
                LastRead::ThisFile(_) => on_disk
                    .accounts
                    .accounts
                    .iter()
                    .all(|account| account.namespace() != namespace),
                LastRead::AnotherFile(_) => false,
            }),
            Err(AccountsNotUnderstood::Newer | AccountsNotUnderstood::Broken) => {
                Err(format!("{shown} can't be understood"))
            }
        }
    }

    fn last_understood(&self) -> Option<ReadAccounts> {
        self.0
            .understood()
            .and_then(|text| ReadAccounts::parse(text).ok())
    }

    fn read_anew(&mut self) -> Result<Accounts, AccountsUnusable> {
        match self.0.read().transpose() {
            None => Ok(Accounts::default()),
            Some(found) => self.understand(found).map(|read| read.accounts),
        }
    }

    fn recover(&mut self, locked: &Locked) -> (Accounts, Option<String>) {
        match self.read_anew() {
            Ok(accounts) => (accounts, None),
            Err(AccountsUnusable::LeftAlone(complaint)) => (Accounts::default(), Some(complaint)),
            Err(AccountsUnusable::Broken(broken)) => {
                let (Ok(complaint) | Err(complaint)) = self.set_aside(broken, locked);

                (Accounts::default(), Some(complaint))
            }
        }
    }

    fn understand(
        &mut self,
        found: std::io::Result<String>,
    ) -> Result<ReadAccounts, AccountsUnusable> {
        let shown = self.0.path().display();

        match found {
            Ok(text) => match ReadAccounts::parse(&text) {
                Ok(read) => {
                    self.0.understand(Some(text));

                    Ok(read)
                }
                Err(AccountsNotUnderstood::Newer) => Err(AccountsUnusable::LeftAlone(format!(
                    "{shown} is from a newer version of the app, so it is left as it is"
                ))),
                Err(AccountsNotUnderstood::Broken) => {
                    Err(AccountsUnusable::Broken("isn't a valid accounts file"))
                }
            },
            Err(error) if error.kind() == std::io::ErrorKind::InvalidData => {
                Err(AccountsUnusable::Broken("isn't text"))
            }
            Err(error) => Err(AccountsUnusable::LeftAlone(format!(
                "{shown} can't be read: {error}"
            ))),
        }
    }

    fn set_aside(&mut self, broken: &str, _locked: &Locked) -> Result<String, String> {
        let kept = set_aside(self.0.path(), |from, to| {
            make_private(from)?;
            std::fs::rename(from, to)
        })
        .map_err(|error| self.cannot_set_aside(broken, error.to_string()))?;

        Ok(format!(
            "{} {broken}. It is kept at {} and may contain logins. You can delete it once you have recovered them",
            self.0.path().display(),
            kept.display()
        ))
    }

    fn cannot_set_aside(&self, broken: &str, error: String) -> String {
        format!(
            "{} {broken} and can't be set aside: {error}",
            self.0.path().display()
        )
    }
}

pub fn forget_workspace(dir: &StateDir, namespace: &str) {
    let _ = std::fs::remove_file(dir.feeds(namespace));
    let _ = std::fs::remove_file(dir.recent(namespace));
    let _ = std::fs::remove_file(dir.setup(namespace));
    let _ = std::fs::remove_file(dir.memory(namespace));

    let set_aside = format!("memory-{namespace}.{UNREADABLE}-");

    for entry in std::fs::read_dir(&dir.path).into_iter().flatten().flatten() {
        if entry.file_name().to_string_lossy().starts_with(&set_aside) {
            let _ = std::fs::remove_file(entry.path());
        }
    }
}

#[cfg(unix)]
fn make_private(path: &Path) -> std::io::Result<()> {
    use std::os::unix::fs::PermissionsExt;

    std::fs::set_permissions(path, std::fs::Permissions::from_mode(PRIVATE_MODE))
}

#[cfg(not(unix))]
fn make_private(_path: &Path) -> std::io::Result<()> {
    Ok(())
}

fn namespace(workspace_key: &str) -> String {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;

    for byte in workspace_key.bytes() {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }

    format!("{hash:016x}")
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PersistedFeed<T> {
    pub items: Vec<T>,
    pub truncated: bool,
    pub fetched_at: Timestamp,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PersistedCache {
    pub version: u32,
    pub issues: Vec<(FeedKey, PersistedFeed<IssueSummary>)>,
    pub inbox: Option<PersistedFeed<NotificationItem>>,
    pub saved_views: Option<Vec<SavedView>>,
    #[serde(default)]
    pub view_preferences: HashMap<ViewId, ViewPreferences>,
}

fn persist_feed<T: HasId + Clone>(feed: &Feed<T>) -> PersistedFeed<T> {
    let capped = feed.items().len() > FEED_ITEM_CAP;

    PersistedFeed {
        items: feed.items().iter().take(FEED_ITEM_CAP).cloned().collect(),
        truncated: feed.truncated() || capped,
        fetched_at: feed.fetched_at(),
    }
}

pub fn build_cache(workspace: &WorkspaceData, now: Timestamp) -> PersistedCache {
    let inbox = &workspace.inbox;
    let issues = workspace
        .feeds
        .iter()
        .filter(|(key, _)| is_worth_keeping(key))
        .filter(|(_, feed)| !feed.items().is_empty() && fresh_enough(now, feed.fetched_at()))
        .map(|(key, feed)| (key.clone(), persist_feed(feed)))
        .collect();

    let inbox = (!inbox.items().is_empty() && fresh_enough(now, inbox.fetched_at()))
        .then(|| persist_feed(inbox));

    PersistedCache {
        version: FEEDS_VERSION,
        issues,
        inbox,
        saved_views: workspace.saved_views.value().cloned(),
        view_preferences: workspace.view_preferences.clone(),
    }
}

fn is_worth_keeping(key: &FeedKey) -> bool {
    match key {
        FeedKey::Search(_) => false,
        FeedKey::Issues(filter) => !matches!(filter, IssueFilter::Ids(_)),
        FeedKey::View(_) => true,
    }
}

pub fn load_feeds(dir: &StateDir, namespace: &str) -> Option<PersistedCache> {
    let raw = std::fs::read_to_string(dir.feeds(namespace)).ok()?;
    let cache: PersistedCache = serde_json::from_str(&raw).ok()?;

    (cache.version == FEEDS_VERSION).then_some(cache)
}

#[derive(Clone, Copy)]
enum Access {
    Private,
    AsFound,
}

fn write_atomic(path: &Path, contents: &str, access: Access) -> Result<(), String> {
    let explain = |error: std::io::Error| format!("{}: {error}", path.display());
    let target = link_target(path).map_err(explain)?;

    if let Some(dir) = target.parent() {
        std::fs::create_dir_all(dir).map_err(explain)?;
    }

    let tmp = target.with_extension(format!("tmp{}", std::process::id()));

    write_private(&tmp, contents)
        .and_then(|()| match access {
            Access::Private => Ok(()),
            Access::AsFound => copy_permissions(&target, &tmp),
        })
        .and_then(|()| std::fs::rename(&tmp, &target))
        .map_err(|error| {
            let _ = std::fs::remove_file(&tmp);
            explain(error)
        })
}

fn write_private(path: &Path, contents: &str) -> std::io::Result<()> {
    match std::fs::remove_file(path) {
        Err(error) if error.kind() != std::io::ErrorKind::NotFound => return Err(error),
        Ok(()) | Err(_) => {}
    }

    private_options()
        .create_new(true)
        .open(path)?
        .write_all(contents.as_bytes())
}

fn private_options() -> std::fs::OpenOptions {
    let mut options = std::fs::OpenOptions::new();
    options.write(true);

    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, PRIVATE_MODE);

    options
}

fn copy_permissions(from: &Path, to: &Path) -> std::io::Result<()> {
    match std::fs::metadata(from) {
        Ok(found) => std::fs::set_permissions(to, found.permissions()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(error),
    }
}

fn link_target(path: &Path) -> std::io::Result<PathBuf> {
    match std::fs::canonicalize(path) {
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            match std::fs::read_link(path) {
                Ok(link) => link_target(&path.parent().unwrap_or(path).join(link)),
                Err(_) => Ok(path.to_path_buf()),
            }
        }
        found => found,
    }
}

pub fn save_feeds(dir: &StateDir, namespace: &str, cache: &PersistedCache) {
    if let Ok(json) = serde_json::to_string(cache) {
        let _ = write_atomic(&dir.feeds(namespace), &json, Access::Private);
    }

    prune_orphan_namespaces(dir, namespace);
}

fn prune_orphan_namespaces(dir: &StateDir, current: &str) {
    let Ok(entries) = std::fs::read_dir(&dir.path) else {
        return;
    };

    let horizon = std::time::Duration::from_secs(STALE_HORIZON as u64);

    for entry in entries.flatten() {
        let name = entry.file_name();
        let name = name.to_string_lossy();

        let ours = (name.starts_with("feeds-") || name.starts_with("recently-viewed-"))
            && name.ends_with(".json");

        if !ours || name.contains(current) {
            continue;
        }

        let stale = entry
            .metadata()
            .and_then(|meta| meta.modified())
            .ok()
            .and_then(|modified| modified.elapsed().ok())
            .is_some_and(|age| age > horizon);

        if stale {
            let _ = std::fs::remove_file(entry.path());
        }
    }
}

pub fn load_recent(dir: &StateDir, namespace: &str) -> Vec<IssueSummary> {
    std::fs::read_to_string(dir.recent(namespace))
        .ok()
        .and_then(|raw| serde_json::from_str(&raw).ok())
        .unwrap_or_default()
}

pub fn save_recent(dir: &StateDir, namespace: &str, issues: &[IssueSummary]) {
    if let Ok(json) = serde_json::to_string(issues) {
        let _ = write_atomic(&dir.recent(namespace), &json, Access::Private);
    }
}

pub struct SetupFile(WatchedFile);

impl SetupFile {
    pub fn open(dir: &StateDir, namespace: &str) -> (Self, Result<Setup, String>) {
        let mut file = Self(dir.watched(dir.setup(namespace), Access::AsFound));
        let setup = file.reload();

        (file, setup)
    }

    pub fn path(&self) -> &Path {
        self.0.path()
    }

    pub fn reload(&mut self) -> Result<Setup, String> {
        self.0.understand(None);

        let Some(text) = self.0.read().map_err(|error| error.to_string())? else {
            return Ok(Setup::default());
        };
        let setup = Setup::parse(&text)?;
        self.0.understand(Some(text));

        Ok(setup)
    }

    pub fn save(&mut self, setup: &Setup) -> Result<(), String> {
        let text = setup.written_over(self.0.understood().unwrap_or_default())?;
        let locked = self.0.lock()?;

        self.0.write(text, &locked).map_err(|error| match error {
            NotWritten::ChangedOutside(_) => {
                "Your panel setup file was changed outside the app, so this wasn't saved. Te reloads it"
                    .into()
            }
            NotWritten::Unreadable(error) => {
                format!("Your panel setup can't be read, so it wasn't saved: {error}")
            }
            NotWritten::Failed(error) => error,
        })
    }

    pub fn put_back_if_gone(&mut self, setup: &Setup) -> Result<(), String> {
        match (self.0.understood(), self.0.read()) {
            (Some(_), Ok(None)) => self.save(setup),
            (None, _) | (Some(_), Ok(Some(_)) | Err(_)) => Ok(()),
        }
    }
}

pub struct MemoryFile(WatchedFile);

pub enum MemoryStore {
    Writable(MemoryFile),
    Blocked,
}

pub struct OpenedMemory {
    pub store: MemoryStore,
    pub memory: Memory,
    pub complaint: Option<String>,
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct SavedMemory {
    pub merged: Option<Memory>,
    pub complaint: Option<String>,
}

#[derive(Debug, PartialEq, Eq)]
pub enum MemoryNotSaved {
    Failed(String),
    Blocked(String),
}

#[derive(Default)]
struct Recovered {
    memory: Option<Memory>,
    complaint: Option<String>,
}

struct Unrecoverable {
    memory: Box<Memory>,
    complaint: String,
}

impl MemoryFile {
    pub fn open(dir: &StateDir, namespace: &str) -> OpenedMemory {
        let mut file = Self(dir.watched(dir.memory(namespace), Access::Private));
        let recovered = match file.0.read() {
            Ok(None) => Ok(Recovered::default()),
            Ok(Some(text)) => file.understand(text),
            Err(error) => file.recover(error.into()),
        };

        match recovered {
            Ok(Recovered { memory, complaint }) => OpenedMemory {
                store: MemoryStore::Writable(file),
                memory: memory.unwrap_or_default(),
                complaint,
            },
            Err(Unrecoverable { memory, complaint }) => OpenedMemory {
                store: MemoryStore::Blocked,
                memory: *memory,
                complaint: Some(complaint),
            },
        }
    }

    pub fn start_over_if_gone(&mut self) -> bool {
        let gone = matches!(self.0.read(), Ok(None));

        if gone {
            self.0.understand(None);
        }

        gone
    }

    pub fn save(&mut self, memory: &Memory) -> Result<SavedMemory, MemoryNotSaved> {
        let locked = self.0.lock().map_err(MemoryNotSaved::Failed)?;

        self.save_locked(memory, &locked)
    }

    fn save_locked(
        &mut self,
        memory: &Memory,
        locked: &Locked,
    ) -> Result<SavedMemory, MemoryNotSaved> {
        let text = memory.to_text().map_err(MemoryNotSaved::Failed)?;
        let last_saved = self.0.understood().map(str::to_string);

        let recovered = match self.0.write(text, locked) {
            Ok(()) => return Ok(SavedMemory::default()),
            Err(NotWritten::Failed(error)) => return Err(MemoryNotSaved::Failed(error)),
            Err(NotWritten::ChangedOutside(text)) => {
                let before = self.last_understood();

                self.understand(text).map(|recovered| Recovered {
                    memory: recovered
                        .memory
                        .map(|on_disk| memory.merged_onto(&before, on_disk)),
                    ..recovered
                })
            }
            Err(NotWritten::Unreadable(error)) => match error.into() {
                MemoryError::Unreadable(error) => {
                    return Err(MemoryNotSaved::Failed(error.to_string()))
                }
                error @ (MemoryError::Newer(_) | MemoryError::Broken(_)) => self.recover(error),
            },
        };
        let Recovered {
            memory: merged,
            complaint,
        } = recovered.map_err(|blocked| MemoryNotSaved::Blocked(blocked.complaint))?;
        let saved = self
            .save_locked(merged.as_ref().unwrap_or(memory), locked)
            .inspect_err(|_| self.0.understand(last_saved))?;

        Ok(SavedMemory {
            merged: saved.merged.or(merged),
            complaint: complaint.or(saved.complaint),
        })
    }

    fn last_understood(&self) -> Memory {
        self.0
            .understood()
            .and_then(|text| Memory::parse(text).ok())
            .map(|read| read.memory)
            .unwrap_or_default()
    }

    fn understand(&mut self, text: String) -> Result<Recovered, Unrecoverable> {
        let ReadMemory {
            memory,
            not_understood,
        } = match Memory::parse(&text) {
            Ok(read) => read,
            Err(error) => return self.recover(error),
        };

        let kept = if not_understood.is_empty() {
            Ok(None)
        } else {
            let reason = format!("doesn't understand {}", not_understood.join(", "));

            self.set_aside(&reason, |from, to| std::fs::copy(from, to).map(|_| ()))
                .map(Some)
        };
        let complaint = match kept {
            Ok(complaint) => complaint,
            Err(complaint) => {
                return Err(Unrecoverable {
                    memory: Box::new(memory),
                    complaint,
                })
            }
        };
        self.0.understand(Some(text));

        Ok(Recovered {
            memory: Some(memory),
            complaint,
        })
    }

    fn recover(&mut self, error: MemoryError) -> Result<Recovered, Unrecoverable> {
        let unrecoverable = |complaint| Unrecoverable {
            memory: Box::default(),
            complaint,
        };

        match error {
            MemoryError::Broken(reason) => {
                let complaint = self
                    .set_aside(&reason, |from, to| std::fs::rename(from, to))
                    .map_err(unrecoverable)?;
                self.0.understand(None);

                Ok(Recovered {
                    memory: None,
                    complaint: Some(complaint),
                })
            }
            MemoryError::Newer(_) | MemoryError::Unreadable(_) => Err(unrecoverable(format!(
                "{error}. {} is left as it is, so changes to your queue and places won't be saved",
                self.0.path().display()
            ))),
        }
    }

    fn set_aside(
        &self,
        reason: &str,
        keep: impl FnOnce(&Path, &Path) -> std::io::Result<()>,
    ) -> Result<String, String> {
        let path = self.0.path();

        set_aside(path, keep)
            .map(|kept| format!("{reason}\n\nThe file is kept at {}", kept.display()))
            .map_err(|error| {
                format!(
                    "{reason}. {} can't be set aside: {error}, so changes to your queue and places won't be saved",
                    path.display()
                )
            })
    }
}

fn set_aside(
    path: &Path,
    keep: impl FnOnce(&Path, &Path) -> std::io::Result<()>,
) -> std::io::Result<PathBuf> {
    let mut number = 1;

    let free = loop {
        let candidate = path.with_extension(format!("{UNREADABLE}-{number}.json"));

        match std::fs::symlink_metadata(&candidate) {
            Ok(_) => number += 1,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => break candidate,
            Err(error) => return Err(error),
        }
    };

    keep(path, &free)?;

    Ok(free)
}

fn fresh_enough(now: Timestamp, fetched_at: Timestamp) -> bool {
    now.seconds_since(fetched_at) <= STALE_HORIZON
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::api::{
        IssueFilter, IssueId, IssueSummary, Page, StateType, TeamId, ViewId, WorkflowState,
    };
    use crate::tui::feed::Feed;

    type TestResult<T = ()> = std::result::Result<T, Box<dyn std::error::Error>>;

    fn issue(id: &str) -> IssueSummary {
        IssueSummary {
            id: IssueId::from_raw(id),
            identifier: id.into(),
            title: None,
            state: WorkflowState {
                name: "Todo".into(),
                state_type: StateType::Unstarted,
            },
            priority: Default::default(),
            assignee: None,
            labels: Vec::new(),
            url: String::new(),
            branch_name: String::new(),
            team_id: TeamId::default(),
            updated_at: Default::default(),
            parent: None,
        }
    }

    fn said(error: MemoryNotSaved) -> String {
        format!("{error:?}")
    }

    fn writable(opened: OpenedMemory) -> std::result::Result<(MemoryFile, Memory), String> {
        match opened.store {
            MemoryStore::Writable(file) => Ok((file, opened.memory)),
            MemoryStore::Blocked => Err(format!("blocked: {:?}", opened.complaint)),
        }
    }

    #[test]
    fn build_cache_caps_items_marks_truncated_and_drops_search_and_stale() -> TestResult {
        let mut workspace = WorkspaceData::new();
        let feeds = &mut workspace.feeds;
        let many: Vec<IssueSummary> = (0..FEED_ITEM_CAP + 5)
            .map(|n| issue(&format!("i{n}")))
            .collect();

        feeds.insert(
            FeedKey::Issues(IssueFilter::assigned_to_me()),
            Feed::ready(Page::single(many), Timestamp::from_epoch(1_000)),
        );
        feeds.insert(
            FeedKey::Search("oven".into()),
            Feed::ready(
                Page::single(vec![issue("s1")]),
                Timestamp::from_epoch(1_000),
            ),
        );
        feeds.insert(
            FeedKey::View(ViewId::from_raw("old")),
            Feed::ready(Page::single(vec![issue("o1")]), Timestamp::from_epoch(0)),
        );

        let now = Timestamp::from_epoch(STALE_HORIZON + 500);
        let cache = build_cache(&workspace, now);

        assert_eq!(cache.issues.len(), 1, "search and stale feeds excluded");

        let (_, persisted) = cache.issues.first().ok_or("no persisted feed")?;
        assert_eq!(persisted.items.len(), FEED_ITEM_CAP);
        assert!(persisted.truncated, "a capped feed is marked truncated");

        Ok(())
    }

    #[test]
    fn write_atomic_writes_contents_and_leaves_no_temp_file() -> TestResult {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("feeds.json");

        write_atomic(&path, "{\"ok\":true}", Access::Private)?;

        assert_eq!(std::fs::read_to_string(&path)?, "{\"ok\":true}");

        let stragglers = std::fs::read_dir(dir.path())?
            .filter_map(Result::ok)
            .any(|entry| entry.file_name().to_string_lossy().contains("tmp"));

        assert!(
            !stragglers,
            "temp file should be renamed away, not left behind"
        );

        Ok(())
    }

    fn login(key: &str, secret: &str) -> Account {
        Account {
            workspace_key: key.into(),
            org_name: key.into(),
            credential: Credential::PersonalKey(secret.into()),
        }
    }

    fn logins<const N: usize>(accounts: [(&str, &str); N], active: Option<&str>) -> KeptLogins {
        KeptLogins {
            logins: accounts.map(|(key, secret)| added(key, secret)).to_vec(),
            active: active.map(str::to_string),
        }
    }

    fn added(key: &str, secret: &str) -> KeptLogin {
        KeptLogin {
            account: login(key, secret),
            standing: Standing::Added,
        }
    }

    struct RunningCopy {
        file: AccountsFile,
        logins: KeptLogins,
    }

    impl RunningCopy {
        fn start(state: &StateDir) -> Self {
            Self::opened(AccountsFile::open(state))
        }

        fn opened(OpenedAccounts { file, accounts, .. }: OpenedAccounts) -> Self {
            let logins = KeptLogins {
                logins: accounts
                    .accounts
                    .into_iter()
                    .map(KeptLogin::stored)
                    .collect(),
                active: accounts.active,
            };

            Self { file, logins }
        }

        fn add(&mut self, key: &str, secret: &str) {
            self.forget(key);
            self.logins.logins.push(added(key, secret));
        }

        fn refresh(&mut self, key: &str, secret: &str) {
            for login in &mut self.logins.logins {
                if login.account.workspace_key == key {
                    login.account.credential = Credential::PersonalKey(secret.into());
                }
            }
        }

        fn forget(&mut self, key: &str) {
            self.logins
                .logins
                .retain(|login| login.account.workspace_key != key);
        }

        fn save(&mut self) -> std::result::Result<Option<String>, String> {
            let saved = self.file.save(&self.logins)?;
            self.logins.logins = saved.accounts.into_iter().map(KeptLogin::stored).collect();

            Ok(saved.complaint)
        }

        fn accounts(&self) -> Accounts {
            self.logins.written(None)
        }
    }

    fn files(dir: &Path) -> TestResult<Vec<String>> {
        let mut found = std::fs::read_dir(dir)?
            .map(|entry| Ok(entry?.file_name().to_string_lossy().into_owned()))
            .collect::<std::io::Result<Vec<_>>>()?;
        found.sort();

        Ok(found)
    }

    fn sorted(accounts: &Accounts) -> Vec<(String, String)> {
        let mut found: Vec<_> = accounts
            .accounts
            .iter()
            .map(|account| (account.workspace_key.clone(), account.credential.secret()))
            .collect();
        found.sort();

        found
    }

    fn pairs<const N: usize>(expected: [(&str, &str); N]) -> Vec<(String, String)> {
        expected
            .map(|(key, secret)| (key.to_string(), secret.to_string()))
            .to_vec()
    }

    #[cfg(unix)]
    fn mode(path: &Path) -> TestResult<u32> {
        use std::os::unix::fs::PermissionsExt;

        Ok(std::fs::metadata(path)?.permissions().mode() & 0o777)
    }

    #[cfg(unix)]
    fn allow(path: &Path, mode: u32) -> TestResult {
        use std::os::unix::fs::PermissionsExt;

        Ok(std::fs::set_permissions(
            path,
            std::fs::Permissions::from_mode(mode),
        )?)
    }

    #[test]
    fn accounts_round_trip_and_keep_the_stored_active_workspace_while_it_is_listed() -> TestResult {
        let dir = tempfile::tempdir()?;
        let state = StateDir::at(dir.path().into());
        let mut copy = RunningCopy::start(&state);
        assert!(copy.accounts().accounts.is_empty());

        copy.logins = logins([("acme", "k"), ("globex", "g")], Some("acme"));
        copy.save()?;
        copy.logins.active = None;
        copy.save()?;

        let opened = AccountsFile::open(&state);
        assert_eq!(opened.accounts.accounts, copy.accounts().accounts);
        assert_eq!(opened.accounts.active.as_deref(), Some("acme"));
        assert_eq!(opened.complaint, None);

        copy.forget("acme");
        copy.save()?;
        assert_eq!(AccountsFile::open(&state).accounts.active, None);

        Ok(())
    }

    #[test]
    fn two_copies_adding_forgetting_and_refreshing_agree_in_either_order() -> TestResult {
        for forgetter_first in [true, false] {
            let dir = tempfile::tempdir()?;
            let state = StateDir::at(dir.path().into());
            let mut seed = RunningCopy::start(&state);
            seed.logins = logins([("a", "a1"), ("b", "b1"), ("c", "c1")], Some("a"));
            seed.save()?;

            let mut one = RunningCopy::start(&state);
            let mut two = RunningCopy::start(&state);
            one.forget("b");
            one.add("from-one", "1");
            two.refresh("c", "c2");
            two.add("from-two", "2");

            let (first, second) = if forgetter_first {
                (&mut one, &mut two)
            } else {
                (&mut two, &mut one)
            };
            first.save()?;
            second.save()?;
            first.save()?;

            let expected = pairs([
                ("a", "a1"),
                ("c", "c2"),
                ("from-one", "1"),
                ("from-two", "2"),
            ]);
            assert_eq!(sorted(&AccountsFile::open(&state).accounts), expected);
            assert_eq!(sorted(&one.accounts()), expected, "{forgetter_first}");
            assert_eq!(sorted(&two.accounts()), expected, "{forgetter_first}");
        }

        Ok(())
    }

    #[test]
    fn a_login_added_here_wins_over_one_changed_or_forgotten_elsewhere() -> TestResult {
        let dir = tempfile::tempdir()?;
        let state = StateDir::at(dir.path().into());
        let mut seed = RunningCopy::start(&state);
        seed.logins = logins([("a", "a1"), ("b", "b1"), ("c", "c1")], Some("a"));
        seed.save()?;

        let mut one = RunningCopy::start(&state);
        let mut two = RunningCopy::start(&state);
        two.add("a", "theirs");
        two.forget("b");
        two.add("c", "theirs");
        two.logins.active = Some("c".into());
        two.save()?;
        one.add("a", "ours");
        one.add("b", "ours");
        one.forget("c");
        one.logins.active = None;
        one.save()?;

        let stored = AccountsFile::open(&state).accounts;
        assert_eq!(sorted(&stored), pairs([("a", "ours"), ("b", "ours")]));
        assert_eq!(stored.active, None, "the stored one is no longer listed");

        Ok(())
    }

    #[test]
    fn only_adding_again_brings_back_a_login_removed_elsewhere() -> TestResult {
        for refreshed_first in [true, false] {
            let dir = tempfile::tempdir()?;
            let state = StateDir::at(dir.path().into());
            let mut seed = RunningCopy::start(&state);
            seed.logins = logins([("a", "a1"), ("b", "b1")], Some("a"));
            seed.save()?;

            let mut remover = RunningCopy::start(&state);
            let mut refresher = RunningCopy::start(&state);
            remover.forget("a");
            refresher.refresh("a", "a2");

            if refreshed_first {
                refresher.save()?;
                remover.save()?;
            } else {
                remover.save()?;
            }
            refresher.save()?;
            remover.save()?;

            for copy in [&remover, &refresher] {
                assert_eq!(sorted(&copy.accounts()), pairs([("b", "b1")]));
            }

            refresher.add("a", "a3");
            refresher.save()?;
            remover.save()?;

            let expected = pairs([("a", "a3"), ("b", "b1")]);
            assert_eq!(sorted(&AccountsFile::open(&state).accounts), expected);
            assert_eq!(sorted(&remover.accounts()), expected, "{refreshed_first}");
        }

        Ok(())
    }

    #[cfg(unix)]
    #[test]
    fn adding_again_is_still_meant_after_a_write_that_failed() -> TestResult {
        let dir = tempfile::tempdir()?;
        let state = StateDir::at(dir.path().into());
        let mut one = RunningCopy::start(&state);
        one.add("a", "a1");
        one.save()?;
        let mut two = RunningCopy::start(&state);
        two.forget("a");
        two.save()?;

        one.add("a", "a1");
        allow(dir.path(), 0o500)?;
        let refused = one.save();
        allow(dir.path(), 0o700)?;
        assert!(refused.is_err());
        one.save()?;
        assert_eq!(
            sorted(&AccountsFile::open(&state).accounts),
            pairs([("a", "a1")])
        );

        two.save()?;
        two.forget("a");
        two.save()?;
        one.save()?;
        assert!(AccountsFile::open(&state).accounts.accounts.is_empty());

        Ok(())
    }

    #[cfg(unix)]
    #[test]
    fn a_stored_login_wins_over_a_first_run_key() -> TestResult {
        let dir = tempfile::tempdir()?;
        let state = StateDir::at(dir.path().into());
        let mut seed = RunningCopy::start(&state);
        seed.add("a", "stored");
        seed.save()?;
        allow(&state.accounts(), 0o000)?;
        let mut copy = RunningCopy::start(&state);
        for key in ["a", "b"] {
            copy.logins.logins.push(KeptLogin {
                standing: Standing::FirstRun,
                ..added(key, "environment")
            });
        }

        assert!(copy.save().is_err());
        allow(&state.accounts(), 0o600)?;
        copy.save()?;

        let expected = pairs([("a", "stored"), ("b", "environment")]);
        assert_eq!(sorted(&AccountsFile::open(&state).accounts), expected);
        assert_eq!(sorted(&copy.accounts()), expected);

        Ok(())
    }

    #[test]
    fn a_save_refused_during_another_copys_keeps_both_logins_once_it_is_free() -> TestResult {
        let dir = tempfile::tempdir()?;
        let state = StateDir::without_pauses(dir.path().into());
        let mut one = RunningCopy::start(&state);
        let mut two = RunningCopy::start(&state);
        one.add("one", "made-up");
        two.add("two", "made-up");

        let held = one.file.0.lock()?;
        assert!(two.save().is_err());
        let _ = one.file.save_locked(&one.logins, &held)?;
        drop(held);
        two.save()?;

        assert_eq!(
            sorted(&AccountsFile::open(&state).accounts),
            pairs([("one", "made-up"), ("two", "made-up")])
        );

        Ok(())
    }

    #[test]
    fn no_file_is_saved_while_another_copy_is_saving() -> TestResult {
        let dir = tempfile::tempdir()?;
        let state = StateDir::without_pauses(dir.path().into());
        let mut copy = RunningCopy::start(&state);
        copy.add("a", "made-up-secret");
        let mut memory = writable(MemoryFile::open(&state, "ns"))?.0;
        let (mut setup, _) = SetupFile::open(&state, "ns");

        let held = copy.file.0.lock()?;
        let refusals = [
            copy.save().err(),
            memory.save(&Memory::default()).err().map(said),
            setup.save(&Setup::default()).err(),
        ];
        drop(held);

        for refusal in refusals {
            let refusal = refusal.ok_or("a refusal")?;
            assert!(
                refusal.contains("another running copy is still saving"),
                "{refusal}"
            );
        }
        copy.save()?;
        let lock = dir.path().join("state.lock");
        assert_eq!(std::fs::read(&lock)?, b"");
        #[cfg(unix)]
        assert_eq!(mode(&lock)?, 0o600);

        Ok(())
    }

    #[test]
    fn files_go_only_when_the_stored_logins_say_the_workspace_was_removed() -> TestResult {
        let dir = tempfile::tempdir()?;
        let state = StateDir::at(dir.path().into());
        let mut copy = RunningCopy::start(&state);
        let namespace = login("a", "a1").namespace();
        let recent = state.recent(&namespace);
        save_recent(&state, &namespace, &[]);

        copy.file.forget_if_removed(&state, &namespace)?;
        assert!(recent.exists(), "no accounts file says nothing");

        copy.add("a", "a1");
        copy.save()?;
        copy.file.forget_if_removed(&state, &namespace)?;
        assert!(recent.exists());

        std::fs::write(state.accounts(), "made-up-secret")?;
        let refused = copy.file.forget_if_removed(&state, &namespace);
        assert!(refused.is_err_and(|error| !error.contains("made-up-secret")));
        assert!(recent.exists());

        copy.save()?;
        copy.forget("a");
        copy.save()?;
        copy.file.forget_if_removed(&state, &namespace)?;
        assert!(!recent.exists());

        Ok(())
    }

    #[test]
    fn a_refresh_never_replaces_a_login_added_again_elsewhere() -> TestResult {
        for removed_first in [true, false] {
            let dir = tempfile::tempdir()?;
            let state = StateDir::at(dir.path().into());
            let mut seed = RunningCopy::start(&state);
            seed.logins = logins([("a", "old")], Some("a"));
            seed.save()?;
            let mut one = RunningCopy::start(&state);
            let mut two = RunningCopy::start(&state);

            if removed_first {
                one.forget("a");
                one.save()?;
            }
            one.add("a", "explicit");
            one.save()?;
            two.refresh("a", "refreshed-old");
            two.save()?;
            one.save()?;

            for copy in [&one, &two] {
                assert_eq!(sorted(&copy.accounts()), pairs([("a", "explicit")]));
            }
            assert_eq!(
                sorted(&AccountsFile::open(&state).accounts),
                pairs([("a", "explicit")])
            );
        }

        Ok(())
    }

    fn id_on_disk(state: &StateDir) -> TestResult<Option<FileId>> {
        ReadAccounts::parse(&std::fs::read_to_string(state.accounts())?)
            .map(|read| read.id)
            .map_err(|_| "the accounts file isn't understood".into())
    }

    #[test]
    fn logins_missing_from_a_file_started_again_are_kept() -> TestResult {
        for deleted in [true, false] {
            let dir = tempfile::tempdir()?;
            let state = StateDir::at(dir.path().into());
            let mut one = RunningCopy::start(&state);
            one.add("a", "a1");
            one.save()?;
            let mut two = RunningCopy::start(&state);
            two.add("b", "b1");
            two.save()?;
            let first_id = id_on_disk(&state)?;
            let namespace = login("b", "b1").namespace();
            save_recent(&state, &namespace, &[]);

            if deleted {
                std::fs::remove_file(state.accounts())?;
            } else {
                std::fs::write(state.accounts(), "nope")?;
            }
            one.save()?;
            assert_ne!(id_on_disk(&state)?, first_id);
            assert_eq!(
                sorted(&AccountsFile::open(&state).accounts),
                pairs([("a", "a1")])
            );

            two.file.forget_if_removed(&state, &namespace)?;
            assert!(state.recent(&namespace).exists());

            two.refresh("a", "a2");
            two.save()?;
            one.save()?;
            let expected = pairs([("a", "a2"), ("b", "b1")]);
            assert_eq!(sorted(&one.accounts()), expected, "{deleted}");
            assert_eq!(sorted(&two.accounts()), expected, "{deleted}");

            one.forget("b");
            one.save()?;
            two.save()?;
            assert_eq!(sorted(&two.accounts()), pairs([("a", "a2")]));
        }

        Ok(())
    }

    const WITHOUT_AN_ID: &str = r#"{"version":1,"active":"a","accounts":[
        {"workspace_key":"a","org_name":"a","credential":{"PersonalKey":"a1"}},
        {"workspace_key":"b","org_name":"b","credential":{"PersonalKey":"b1"}}]}"#;

    #[test]
    fn copies_upgrading_a_file_without_an_id_still_agree_on_removals() -> TestResult {
        for remover_first in [true, false] {
            let dir = tempfile::tempdir()?;
            let state = StateDir::at(dir.path().into());
            std::fs::write(state.accounts(), WITHOUT_AN_ID)?;
            let mut one = RunningCopy::start(&state);
            let mut two = RunningCopy::start(&state);
            assert_eq!(
                sorted(&one.accounts()),
                pairs([("a", "a1"), ("b", "b1")]),
                "every login loads"
            );
            one.forget("a");
            one.add("c", "c1");
            two.refresh("b", "b2");
            two.add("d", "d1");

            let (first, second) = if remover_first {
                (&mut one, &mut two)
            } else {
                (&mut two, &mut one)
            };
            first.save()?;
            assert_eq!(id_on_disk(&state)?, Some(FileId::Upgraded));
            second.save()?;
            first.save()?;

            let expected = pairs([("b", "b2"), ("c", "c1"), ("d", "d1")]);
            assert_eq!(sorted(&one.accounts()), expected, "{remover_first}");
            assert_eq!(sorted(&two.accounts()), expected, "{remover_first}");
        }

        Ok(())
    }

    #[test]
    fn a_file_that_lost_its_id_or_was_started_after_one_without_says_nothing_of_removals(
    ) -> TestResult {
        let dir = tempfile::tempdir()?;
        let state = StateDir::at(dir.path().into());
        let without_logins = r#"{"version":1,"accounts":[]}"#;
        std::fs::write(state.accounts(), WITHOUT_AN_ID)?;
        let mut legacy = RunningCopy::start(&state);
        let mut upgraded = RunningCopy::start(&state);
        upgraded.save()?;

        std::fs::write(state.accounts(), without_logins)?;
        upgraded.save()?;
        std::fs::remove_file(state.accounts())?;
        RunningCopy::start(&state).save()?;
        legacy.save()?;

        let expected = pairs([("a", "a1"), ("b", "b1")]);
        assert_eq!(sorted(&upgraded.accounts()), expected);
        assert_eq!(sorted(&legacy.accounts()), expected);

        std::fs::write(state.accounts(), without_logins)?;
        legacy.save()?;
        assert_eq!(sorted(&legacy.accounts()), expected);

        Ok(())
    }

    #[test]
    fn a_refresh_survives_a_damaged_file_that_could_not_be_replaced_at_once() -> TestResult {
        let dir = tempfile::tempdir()?;
        let state = StateDir::at(dir.path().into());
        let mut one = RunningCopy::start(&state);
        one.add("a", "a1");
        one.save()?;
        let mut two = RunningCopy::start(&state);
        let in_the_way = state
            .accounts()
            .with_extension(format!("tmp{}", std::process::id()));

        one.refresh("a", "a2");
        std::fs::write(state.accounts(), "nope")?;
        std::fs::create_dir(&in_the_way)?;
        let refused = one.save();
        std::fs::remove_dir(&in_the_way)?;
        assert!(refused.is_err());
        assert!(!state.accounts().exists(), "it was set aside");
        two.save()?;
        one.save()?;

        assert_eq!(
            sorted(&AccountsFile::open(&state).accounts),
            pairs([("a", "a2")])
        );

        Ok(())
    }

    #[cfg(unix)]
    #[test]
    fn logins_unreadable_at_startup_are_kept_once_they_can_be_read() -> TestResult {
        let dir = tempfile::tempdir()?;
        let state = StateDir::at(dir.path().into());
        let mut seed = RunningCopy::start(&state);
        seed.logins = logins([("old", "o")], Some("old"));
        seed.save()?;

        allow(&state.accounts(), 0o000)?;
        let opened = AccountsFile::open(&state);
        assert!(opened.complaint.is_some());
        let mut copy = RunningCopy::opened(opened);
        copy.add("new", "n");
        assert!(copy.save().is_err());
        allow(&state.accounts(), 0o600)?;
        copy.save()?;

        let expected = pairs([("new", "n"), ("old", "o")]);
        assert_eq!(sorted(&AccountsFile::open(&state).accounts), expected);
        assert_eq!(sorted(&copy.accounts()), expected);

        Ok(())
    }

    #[cfg(unix)]
    #[test]
    fn a_merge_of_logins_that_cannot_be_written_is_merged_again_next_time() -> TestResult {
        let dir = tempfile::tempdir()?;
        let state = StateDir::at(dir.path().into());
        let mut one = RunningCopy::start(&state);
        one.add("a", "a1");
        one.save()?;
        let mut two = RunningCopy::start(&state);
        two.add("b", "b1");
        two.save()?;

        one.add("c", "c1");
        allow(dir.path(), 0o500)?;
        let refused = one.save();
        allow(dir.path(), 0o700)?;
        assert!(refused.is_err());
        one.save()?;

        assert_eq!(
            sorted(&AccountsFile::open(&state).accounts),
            pairs([("a", "a1"), ("b", "b1"), ("c", "c1")])
        );

        Ok(())
    }

    #[test]
    fn a_broken_accounts_file_is_set_aside_without_quoting_it() -> TestResult {
        let shapes = [
            br#"{"version":1,"accounts":"made-up-secret"}"#.as_slice(),
            b"made-up-secret",
            b"made-up-secret\xff",
        ];

        for broken in shapes {
            for broken_at_startup in [true, false] {
                let dir = tempfile::tempdir()?;
                let state = StateDir::at(dir.path().into());
                let break_it = || std::fs::write(state.accounts(), broken);

                let complaint = if broken_at_startup {
                    break_it()?;
                    AccountsFile::open(&state).complaint
                } else {
                    let mut copy = RunningCopy::start(&state);
                    copy.add("ours", "o");
                    copy.save()?;
                    break_it()?;
                    let complaint = copy.save()?;
                    assert_eq!(
                        sorted(&AccountsFile::open(&state).accounts),
                        pairs([("ours", "o")])
                    );
                    complaint
                }
                .ok_or("no complaint")?;

                let kept = dir.path().join("accounts.unreadable-1.json");
                assert!(!complaint.contains("made-up-secret"), "{complaint}");
                assert!(complaint.contains("may contain logins"), "{complaint}");
                assert!(complaint.contains(&kept.display().to_string()));
                assert_eq!(std::fs::read(&kept)?, broken);
                #[cfg(unix)]
                assert_eq!(mode(&kept)?, 0o600);
                assert_eq!(AccountsFile::open(&state).complaint, None);
            }
        }

        Ok(())
    }

    #[test]
    fn a_newer_accounts_file_is_left_untouched() -> TestResult {
        let dir = tempfile::tempdir()?;
        let state = StateDir::at(dir.path().into());
        let newer = r#"{"version":99,"accounts":{"made-up":"shape"}}"#;
        std::fs::write(state.accounts(), newer)?;

        assert!(AccountsFile::open(&state).complaint.is_some());
        assert!(RunningCopy::start(&state).save().is_err());
        assert_eq!(std::fs::read_to_string(state.accounts())?, newer);

        Ok(())
    }

    #[cfg(unix)]
    #[test]
    fn state_files_are_private_and_a_failed_write_leaves_no_temp_file() -> TestResult {
        let dir = tempfile::tempdir()?;
        let state = StateDir::at(dir.path().into());
        let mut copy = RunningCopy::start(&state);
        copy.save()?;
        save_recent(&state, "ns", &[]);
        save_feeds(
            &state,
            "ns",
            &build_cache(&WorkspaceData::new(), Timestamp::from_epoch(0)),
        );
        writable(MemoryFile::open(&state, "ns"))?
            .0
            .save(&Memory::default())
            .map_err(said)?;
        SetupFile::open(&state, "ns").0.save(&Setup::default())?;

        for path in [
            state.accounts(),
            state.recent("ns"),
            state.feeds("ns"),
            state.memory("ns"),
            state.setup("ns"),
        ] {
            assert_eq!(mode(&path)?, 0o600, "{}", path.display());
        }

        let blocked = dir.path().join("blocked.json");
        std::fs::create_dir(&blocked)?;
        assert!(write_atomic(&blocked, "made-up-secret", Access::Private).is_err());
        assert!(!std::fs::read_dir(dir.path())?
            .flatten()
            .any(|entry| entry.file_name().to_string_lossy().contains("tmp")));

        Ok(())
    }

    #[cfg(unix)]
    #[test]
    fn a_leftover_temp_file_never_lends_its_mode_to_the_logins() -> TestResult {
        let dir = tempfile::tempdir()?;
        let state = StateDir::at(dir.path().into());
        let leftover = state
            .accounts()
            .with_extension(format!("tmp{}", std::process::id()));
        std::fs::write(&leftover, "old")?;
        allow(&leftover, 0o644)?;

        RunningCopy::start(&state).save()?;

        assert_eq!(mode(&state.accounts())?, 0o600);
        assert!(!leftover.exists());

        Ok(())
    }

    #[cfg(unix)]
    #[test]
    fn a_setup_file_keeps_the_mode_its_owner_gave_it() -> TestResult {
        let dir = tempfile::tempdir()?;
        let state = StateDir::at(dir.path().join("state"));
        std::fs::create_dir_all(dir.path().join("state"))?;
        let target = dir.path().join("dotfiles.toml");
        std::fs::write(&target, "[[panel]]\ntab = [{ show = \"inbox\" }]\n")?;
        allow(&target, 0o664)?;
        std::os::unix::fs::symlink(&target, state.setup("ns"))?;

        SetupFile::open(&state, "ns").0.save(&Setup::default())?;

        assert_eq!(mode(&target)?, 0o664);
        assert!(std::fs::symlink_metadata(state.setup("ns"))?.is_symlink());

        Ok(())
    }

    #[test]
    fn the_setup_and_memory_round_trip_and_go_with_the_workspace() -> TestResult {
        let dir = tempfile::tempdir()?;
        let state = StateDir::at(dir.path().into());
        let setup = Setup::parse("[[panel]]\ntab = [{ show = \"inbox\" }]\n")?;
        let mut memory = Memory::default();
        memory.queue.push(issue("q1"));

        let (mut setup_file, read) = SetupFile::open(&state, "ns");
        assert_eq!(read?, Setup::default());

        setup_file.save(&setup)?;
        writable(MemoryFile::open(&state, "ns"))?
            .0
            .save(&memory)
            .map_err(said)?;

        assert_eq!(SetupFile::open(&state, "ns").1?, setup);

        let opened = MemoryFile::open(&state, "ns");
        assert_eq!(opened.memory, memory);
        assert_eq!(opened.complaint, None);

        std::fs::write(state.memory("ns"), "not json")?;
        assert!(MemoryFile::open(&state, "ns").complaint.is_some());

        forget_workspace(&state, "ns");

        assert_eq!(SetupFile::open(&state, "ns").1?, Setup::default());
        assert_eq!(MemoryFile::open(&state, "ns").memory, Memory::default());
        assert_eq!(
            files(dir.path())?,
            ["state.lock"],
            "forgetting a workspace leaves nothing of it behind"
        );

        Ok(())
    }

    #[test]
    fn a_setup_that_cannot_be_read_is_reported_and_left_alone() -> TestResult {
        let dir = tempfile::tempdir()?;
        let state = StateDir::at(dir.path().into());
        std::fs::write(state.setup("ns"), "[[panel")?;

        let (mut file, read) = SetupFile::open(&state, "ns");

        assert!(read.is_err());
        assert!(file.save(&Setup::default()).is_err());
        assert_eq!(std::fs::read_to_string(state.setup("ns"))?, "[[panel");

        Ok(())
    }

    #[test]
    fn a_setup_changed_outside_the_app_is_kept_until_it_is_reloaded() -> TestResult {
        let dir = tempfile::tempdir()?;
        let state = StateDir::at(dir.path().into());
        let (mut file, _) = SetupFile::open(&state, "ns");
        file.save(&Setup::default())?;
        file.save(&Setup::default())?;

        let edited = "# mine\n[[panel]]\ntab = [{ show = \"inbox\" }]\n";
        std::fs::write(state.setup("ns"), edited)?;

        let refused = file.save(&Setup::default());
        assert!(
            refused
                .as_ref()
                .is_err_and(|error| error.contains("Te reloads it")),
            "got {refused:?}"
        );
        assert_eq!(std::fs::read_to_string(state.setup("ns"))?, edited);

        let reloaded = file.reload()?;
        assert_eq!(reloaded, Setup::parse(edited)?);
        file.save(&reloaded)?;

        Ok(())
    }

    #[test]
    fn a_setup_file_that_appears_while_the_app_runs_is_kept() -> TestResult {
        let dir = tempfile::tempdir()?;
        let state = StateDir::at(dir.path().into());
        let (mut file, _) = SetupFile::open(&state, "ns");
        std::fs::write(state.setup("ns"), "[[panel")?;

        assert!(file.save(&Setup::default()).is_err());
        assert_eq!(std::fs::read_to_string(state.setup("ns"))?, "[[panel");

        Ok(())
    }

    #[test]
    fn an_unreadable_memory_is_set_aside_each_time_and_never_written_over() -> TestResult {
        let dir = tempfile::tempdir()?;
        let state = StateDir::at(dir.path().into());

        for (number, broken) in [(1, "not json"), (2, "{\"queue\":3}")] {
            std::fs::write(state.memory("ns"), broken)?;

            let opened = MemoryFile::open(&state, "ns");
            assert!(opened.complaint.is_some());
            writable(opened)?.0.save(&Memory::default()).map_err(said)?;

            let kept = dir
                .path()
                .join(format!("memory-ns.unreadable-{number}.json"));
            assert_eq!(std::fs::read_to_string(kept)?, broken);
        }

        assert_eq!(
            std::fs::read_to_string(dir.path().join("memory-ns.unreadable-1.json"))?,
            "not json"
        );

        Ok(())
    }

    fn having_visited_the_inbox(memory: &Memory) -> TestResult<Memory> {
        let text = memory
            .to_text()?
            .replace(r#""visited":[]"#, r#""visited":["inbox"]"#);

        Ok(Memory::parse(&text)?.memory)
    }

    #[test]
    fn one_unknown_source_in_the_memory_does_not_cost_the_queue() -> TestResult {
        let dir = tempfile::tempdir()?;
        let state = StateDir::at(dir.path().into());
        let mut memory = Memory::default();
        memory.queue.push(issue("q1"));
        let memory = having_visited_the_inbox(&memory)?;
        let text = memory.to_text()?.replace("inbox", "colour:red");
        std::fs::write(state.memory("ns"), &text)?;

        let opened = MemoryFile::open(&state, "ns");

        assert_eq!(opened.memory.queue, memory.queue);
        assert!(opened
            .complaint
            .is_some_and(|complaint| complaint.contains("colour:red")));
        assert_eq!(
            std::fs::read_to_string(dir.path().join("memory-ns.unreadable-1.json"))?,
            text
        );

        Ok(())
    }

    #[cfg(unix)]
    #[test]
    fn a_memory_that_cannot_be_set_aside_is_never_written_over() -> TestResult {
        use std::os::unix::fs::PermissionsExt;

        let dir = tempfile::tempdir()?;
        let state = StateDir::at(dir.path().into());
        std::fs::write(state.memory("ns"), "not json")?;
        std::fs::set_permissions(dir.path(), std::fs::Permissions::from_mode(0o500))?;

        let opened = MemoryFile::open(&state, "ns");

        std::fs::set_permissions(dir.path(), std::fs::Permissions::from_mode(0o700))?;

        assert!(matches!(opened.store, MemoryStore::Blocked));
        assert!(opened.complaint.is_some());
        assert_eq!(std::fs::read_to_string(state.memory("ns"))?, "not json");

        Ok(())
    }

    #[test]
    fn two_apps_on_one_workspace_keep_each_others_queue_changes() -> TestResult {
        let dir = tempfile::tempdir()?;
        let state = StateDir::at(dir.path().into());
        let mut stored = Memory::default();
        stored.queue = vec![issue("shared"), issue("done")];
        writable(MemoryFile::open(&state, "ns"))?
            .0
            .save(&stored)
            .map_err(said)?;

        let (mut first, mut in_first) = writable(MemoryFile::open(&state, "ns"))?;
        let (mut second, mut in_second) = writable(MemoryFile::open(&state, "ns"))?;

        in_second.queue.push(issue("from-second"));
        in_second.see(IssueId::from_raw("seen"), Timestamp::from_epoch(1));
        assert_eq!(second.save(&in_second), Ok(SavedMemory::default()));

        in_first.queue.retain(|queued| queued.identifier != "done");
        let in_first = having_visited_the_inbox(&in_first)?;
        let merged = first.save(&in_first).map_err(said)?.merged;
        let merged = merged.ok_or("the running app gets what was merged")?;

        assert_eq!(merged.queue, [issue("shared"), issue("from-second")]);
        assert!(merged.visited().eq(in_first.visited()));
        assert!(merged.has_seen(&IssueId::from_raw("seen")));
        assert_eq!(MemoryFile::open(&state, "ns").memory, merged);
        assert_eq!(first.save(&merged), Ok(SavedMemory::default()));

        Ok(())
    }

    #[cfg(unix)]
    #[test]
    fn a_merge_that_cannot_be_written_is_merged_again_next_time() -> TestResult {
        use std::os::unix::fs::PermissionsExt;

        let dir = tempfile::tempdir()?;
        let state = StateDir::at(dir.path().into());
        let mut theirs = Memory::default();
        let (mut file, mut ours) = writable(MemoryFile::open(&state, "ns"))?;
        file.save(&ours).map_err(said)?;
        theirs.queue.push(issue("theirs"));
        ours.queue.push(issue("ours"));
        std::fs::write(state.memory("ns"), theirs.to_text()?)?;
        let allow =
            |mode| std::fs::set_permissions(dir.path(), std::fs::Permissions::from_mode(mode));

        allow(0o500)?;
        let refused = file.save(&ours);
        allow(0o700)?;

        assert!(matches!(refused, Err(MemoryNotSaved::Failed(_))));
        file.save(&ours).map_err(said)?;
        assert_eq!(
            MemoryFile::open(&state, "ns").memory.queue,
            [issue("theirs"), issue("ours")]
        );

        Ok(())
    }

    #[test]
    fn a_memory_broken_while_the_app_runs_is_set_aside_and_the_queue_saved() -> TestResult {
        let dir = tempfile::tempdir()?;
        let state = StateDir::at(dir.path().into());
        let mut memory = Memory::default();
        memory.queue.push(issue("q1"));
        let (mut file, _) = writable(MemoryFile::open(&state, "ns"))?;
        file.save(&memory).map_err(said)?;

        for (number, broken) in [(1, b"not json".as_slice()), (2, b"\xff\xfe")] {
            std::fs::write(state.memory("ns"), broken)?;

            let saved = file.save(&memory).map_err(said)?;

            assert!(saved.complaint.is_some());
            assert_eq!(MemoryFile::open(&state, "ns").memory, memory);
            let kept = format!("memory-ns.unreadable-{number}.json");
            assert_eq!(std::fs::read(dir.path().join(kept))?, broken);
        }

        Ok(())
    }

    #[test]
    fn a_memory_from_a_newer_app_is_left_untouched() -> TestResult {
        let dir = tempfile::tempdir()?;
        let state = StateDir::at(dir.path().into());
        let (mut running, _) = writable(MemoryFile::open(&state, "ns"))?;
        let newer = r#"{"version":99,"queue":{"a":"shape this version doesn't know"}}"#;
        std::fs::write(state.memory("ns"), newer)?;

        let opened = MemoryFile::open(&state, "ns");

        assert!(matches!(opened.store, MemoryStore::Blocked));
        assert!(opened
            .complaint
            .is_some_and(|complaint| complaint.contains("newer version")));
        assert!(matches!(
            running.save(&Memory::default()),
            Err(MemoryNotSaved::Blocked(_))
        ));
        assert_eq!(std::fs::read_to_string(state.memory("ns"))?, newer);
        assert_eq!(files(dir.path())?, ["memory-ns.json", "state.lock"]);

        Ok(())
    }

    #[cfg(unix)]
    #[test]
    fn a_memory_that_cannot_be_read_is_blocked_and_not_moved() -> TestResult {
        use std::os::unix::fs::PermissionsExt;

        let dir = tempfile::tempdir()?;
        let state = StateDir::at(dir.path().into());
        std::fs::write(state.memory("ns"), Memory::default().to_text()?)?;
        std::fs::set_permissions(state.memory("ns"), std::fs::Permissions::from_mode(0o000))?;

        let opened = MemoryFile::open(&state, "ns");

        assert!(matches!(opened.store, MemoryStore::Blocked));
        assert!(opened.complaint.is_some());
        assert!(state.memory("ns").exists());
        assert_eq!(std::fs::read_dir(dir.path())?.count(), 1);

        Ok(())
    }

    #[test]
    fn saving_the_setup_keeps_the_comments_in_the_file() -> TestResult {
        let dir = tempfile::tempdir()?;
        let state = StateDir::at(dir.path().into());
        let text = "# mine\n[[panel]]\ntab = [{ show = \"inbox\" }]\n";
        std::fs::write(state.setup("ns"), text)?;

        let (mut file, setup) = SetupFile::open(&state, "ns");
        file.save(&setup?)?;

        assert_eq!(std::fs::read_to_string(state.setup("ns"))?, text);

        Ok(())
    }

    #[cfg(unix)]
    #[test]
    fn a_linked_setup_file_stays_a_link_and_its_target_is_written() -> TestResult {
        let dir = tempfile::tempdir()?;
        let state = StateDir::at(dir.path().join("state"));
        std::fs::create_dir_all(dir.path().join("state"))?;
        let target = dir.path().join("dotfiles.toml");
        std::os::unix::fs::symlink("../dotfiles.toml", state.setup("ns"))?;

        for _ in ["a missing target", "an existing one"] {
            let (mut file, setup) = SetupFile::open(&state, "ns");
            file.save(&setup?)?;

            assert!(std::fs::symlink_metadata(state.setup("ns"))?.is_symlink());
            assert_eq!(
                Setup::parse(&std::fs::read_to_string(&target)?)?,
                Setup::default()
            );
        }

        Ok(())
    }

    #[test]
    fn namespace_is_stable_and_per_key() {
        assert_eq!(namespace("key-a"), namespace("key-a"));
        assert_ne!(namespace("key-a"), namespace("key-b"));
    }

    #[test]
    fn a_version_mismatch_is_discarded() -> TestResult {
        let cache = PersistedCache {
            version: FEEDS_VERSION + 1,
            issues: Vec::new(),
            inbox: None,
            saved_views: None,
            view_preferences: Default::default(),
        };

        let json = serde_json::to_string(&cache)?;
        let parsed: PersistedCache = serde_json::from_str(&json)?;

        assert!((parsed.version == FEEDS_VERSION)
            .then_some(parsed)
            .is_none());

        Ok(())
    }
}
