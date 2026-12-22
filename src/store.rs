use std::collections::HashMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::api::{
    Credential, IssueFilter, IssueSummary, NotificationItem, SavedView, Timestamp, ViewId,
    ViewPreferences,
};
use crate::tui::feed::{Feed, FeedKey, HasId, STALE_HORIZON};
use crate::tui::panels::{Memory, Setup};
use crate::tui::workspace::WorkspaceData;

const FEEDS_VERSION: u32 = 4;
const FEED_ITEM_CAP: usize = 100;
const ACCOUNTS_VERSION: u32 = 1;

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

    pub fn setup(&self, namespace: &str) -> PathBuf {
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

    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(explain)?;
    }

    let tmp = path.with_extension(format!("tmp{}", std::process::id()));
    std::fs::write(&tmp, contents).map_err(explain)?;

    std::fs::rename(&tmp, path).map_err(|error| {
        let _ = std::fs::remove_file(&tmp);
        explain(error)
    })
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

pub fn load_setup(dir: &StateDir, namespace: &str) -> Result<Setup, String> {
    match std::fs::read_to_string(dir.setup(namespace)) {
        Ok(text) => Setup::parse(&text),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(Setup::default()),
        Err(error) => Err(error.to_string()),
    }
}

pub fn save_setup(dir: &StateDir, namespace: &str, setup: &Setup) -> Result<(), String> {
    write_atomic(&dir.setup(namespace), &setup.to_text()?)
}

pub fn load_memory(dir: &StateDir, namespace: &str) -> Memory {
    std::fs::read_to_string(dir.memory(namespace))
        .ok()
        .and_then(|raw| serde_json::from_str(&raw).ok())
        .unwrap_or_default()
}

pub fn save_memory(dir: &StateDir, namespace: &str, memory: &Memory) -> Result<(), String> {
    let json = serde_json::to_string(memory).map_err(|error| error.to_string())?;

    write_atomic(&dir.memory(namespace), &json)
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

    type TestResult = std::result::Result<(), Box<dyn std::error::Error>>;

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

        assert_eq!(load_setup(&state, "ns")?, Setup::default());

        save_setup(&state, "ns", &setup)?;
        save_memory(&state, "ns", &memory)?;

        assert_eq!(load_setup(&state, "ns")?, setup);
        assert_eq!(load_memory(&state, "ns"), memory);

        forget_workspace(&state, "ns");

        assert_eq!(load_setup(&state, "ns")?, Setup::default());
        assert_eq!(load_memory(&state, "ns"), Memory::default());

        Ok(())
    }

    #[test]
    fn a_setup_that_cannot_be_read_is_reported_and_left_alone() -> TestResult {
        let dir = tempfile::tempdir()?;
        let state = StateDir::at(dir.path().into());
        std::fs::write(state.setup("ns"), "[[panel")?;

        assert!(load_setup(&state, "ns").is_err());
        assert_eq!(std::fs::read_to_string(state.setup("ns"))?, "[[panel");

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
