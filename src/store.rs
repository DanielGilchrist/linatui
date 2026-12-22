mod watched;

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::api::{
    Credential, IssueFilter, IssueSummary, NotificationItem, SavedView, Timestamp, ViewId,
    ViewPreferences,
};
use crate::tui::feed::{Feed, FeedKey, HasId, STALE_HORIZON};
use crate::tui::panels::{Memory, MemoryError, ReadMemory, Setup};
use crate::tui::workspace::WorkspaceData;
use watched::{NotWritten, WatchedFile};

const FEEDS_VERSION: u32 = 5;
const FEED_ITEM_CAP: usize = 100;
const ACCOUNTS_VERSION: u32 = 1;
const UNREADABLE: &str = "unreadable";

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

#[derive(Debug, Clone, Serialize, Deserialize)]
struct PersistedAccounts {
    version: u32,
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
pub struct StateDir(PathBuf);

impl StateDir {
    pub fn at(path: PathBuf) -> Self {
        StateDir(path)
    }

    fn accounts(&self) -> PathBuf {
        self.0.join("accounts.json")
    }

    fn feeds(&self, namespace: &str) -> PathBuf {
        self.0.join(format!("feeds-{namespace}.json"))
    }

    fn setup(&self, namespace: &str) -> PathBuf {
        self.0.join(format!("panels-{namespace}.toml"))
    }

    fn memory(&self, namespace: &str) -> PathBuf {
        self.0.join(format!("memory-{namespace}.json"))
    }

    fn recent(&self, namespace: &str) -> PathBuf {
        self.0.join(format!("recently-viewed-{namespace}.json"))
    }
}

pub fn load_accounts(dir: &StateDir) -> Accounts {
    let Ok(raw) = std::fs::read_to_string(dir.accounts()) else {
        return Accounts::default();
    };

    match serde_json::from_str::<PersistedAccounts>(&raw) {
        Ok(store) if store.version == ACCOUNTS_VERSION => Accounts {
            accounts: store.accounts,
            active: store.active,
        },
        _ => Accounts::default(),
    }
}

pub fn save_accounts(dir: &StateDir, accounts: &[Account], active: Option<&str>) {
    let path = dir.accounts();
    let store = PersistedAccounts {
        version: ACCOUNTS_VERSION,
        active: active.map(str::to_string),
        accounts: accounts.to_vec(),
    };

    if let Ok(json) = serde_json::to_string(&store) {
        let _ = write_atomic(&path, &json);
        restrict_permissions(&path);
    }
}

pub fn forget_workspace(dir: &StateDir, namespace: &str) {
    let _ = std::fs::remove_file(dir.feeds(namespace));
    let _ = std::fs::remove_file(dir.recent(namespace));
    let _ = std::fs::remove_file(dir.setup(namespace));
    let _ = std::fs::remove_file(dir.memory(namespace));

    let set_aside = format!("memory-{namespace}.{UNREADABLE}-");

    for entry in std::fs::read_dir(&dir.0).into_iter().flatten().flatten() {
        if entry.file_name().to_string_lossy().starts_with(&set_aside) {
            let _ = std::fs::remove_file(entry.path());
        }
    }
}

#[cfg(unix)]
fn restrict_permissions(path: &Path) {
    use std::os::unix::fs::PermissionsExt;
    let _ = std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600));
}

#[cfg(not(unix))]
fn restrict_permissions(_path: &Path) {}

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

fn write_atomic(path: &Path, contents: &str) -> Result<(), String> {
    let explain = |error: std::io::Error| format!("{}: {error}", path.display());
    let target = link_target(path).map_err(explain)?;

    if let Some(dir) = target.parent() {
        std::fs::create_dir_all(dir).map_err(explain)?;
    }

    let tmp = target.with_extension(format!("tmp{}", std::process::id()));
    std::fs::write(&tmp, contents).map_err(explain)?;

    std::fs::rename(&tmp, &target).map_err(|error| {
        let _ = std::fs::remove_file(&tmp);
        explain(error)
    })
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
        let _ = write_atomic(&dir.feeds(namespace), &json);
    }

    prune_orphan_namespaces(dir, namespace);
}

fn prune_orphan_namespaces(dir: &StateDir, current: &str) {
    let Ok(entries) = std::fs::read_dir(&dir.0) else {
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
        let _ = write_atomic(&dir.recent(namespace), &json);
    }
}

pub struct SetupFile(WatchedFile);

impl SetupFile {
    pub fn open(dir: &StateDir, namespace: &str) -> (Self, Result<Setup, String>) {
        let mut file = Self(WatchedFile::new(dir.setup(namespace)));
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

        self.0.write(text).map_err(|error| match error {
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
        let mut file = Self(WatchedFile::new(dir.memory(namespace)));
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

    pub fn save(&mut self, memory: &Memory) -> Result<SavedMemory, MemoryNotSaved> {
        let text = memory.to_text().map_err(MemoryNotSaved::Failed)?;
        let last_saved = self.0.understood().map(str::to_string);

        let recovered = match self.0.write(text) {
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
            .save(merged.as_ref().unwrap_or(memory))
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

        write_atomic(&path, "{\"ok\":true}")?;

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

    #[test]
    fn accounts_round_trip_through_a_state_dir() -> TestResult {
        let dir = tempfile::tempdir()?;
        let state = StateDir::at(dir.path().into());

        assert!(load_accounts(&state).accounts.is_empty());

        let stored = vec![Account {
            workspace_key: "acme".into(),
            org_name: "Acme".into(),
            credential: Credential::PersonalKey("k".into()),
        }];
        save_accounts(&state, &stored, Some("acme"));

        let loaded = load_accounts(&state);

        assert_eq!(loaded.accounts, stored);
        assert_eq!(loaded.active.as_deref(), Some("acme"));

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
        assert!(
            std::fs::read_dir(dir.path())?.next().is_none(),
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
        assert_eq!(std::fs::read_dir(dir.path())?.count(), 1);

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
