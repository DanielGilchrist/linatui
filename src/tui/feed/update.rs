use super::{Feed, FeedKey, FeedRequest, HasId, FEED_REFRESH, INBOX_REFRESH, PREFETCH_MARGIN};
use crate::api::{IssueFilter, IssueId, IssueSummary, NotificationItem, Page, SavedView, Team};
use crate::tui::accounts::AuthState;
use crate::tui::app::{App, Settling};
use crate::tui::cache::RefreshPolicy;
use crate::tui::focus::Reveal;
use crate::tui::message::{ApiCommand, Commands, Effect, Effects, StoreCommand};
use crate::tui::message::{FeedParts, FeedPayload};
use crate::tui::panels::{Listed, Source};

const TEAMS_REFRESH: RefreshPolicy = RefreshPolicy::new(60 * 60, super::STALE_HORIZON);
const POLL_FOCUSED: i64 = 2 * 60;
const POLL_UNFOCUSED: i64 = 10 * 60;
const POLL_ON_RETURN: i64 = 30;

pub fn initial_commands(app: &mut App) -> Effects {
    let mut commands = access_session(app);

    commands.extend([Effect::Store(StoreCommand::LoadRecent)]);
    commands.extend(load_custom_views(app));
    commands.extend(access_teams(app));
    commands.extend(access_all(app));
    app.ui.polled_at = app.now;

    commands
}

pub fn restore_feeds(app: &mut App, cache: crate::store::PersistedCache) {
    for (key, persisted) in cache.issues {
        app.workspace.feeds.get_or_insert_with(key, || {
            Feed::restored(persisted.items, persisted.truncated, persisted.fetched_at)
        });
    }

    for (view, preferences) in cache.view_preferences {
        app.workspace
            .view_preferences
            .entry(view)
            .or_insert(preferences);
    }

    if app.workspace.inbox.needs_initial_load() {
        if let Some(persisted) = cache.inbox {
            app.workspace.inbox =
                Feed::restored(persisted.items, persisted.truncated, persisted.fetched_at);
        }
    }

    if app.workspace.saved_views.value().is_none() {
        if let Some(views) = cache.saved_views {
            app.workspace.saved_views.set(views, app.now);
        }
    }
}

fn access_session(app: &mut App) -> Effects {
    if app.workspace.session.in_flight() {
        return Effects::default();
    }

    app.workspace.session.begin();

    Effects::one(Effect::Api(ApiCommand::LoadSession))
}

fn load_custom_views(app: &mut App) -> Effects {
    if app.workspace.saved_views.in_flight() {
        return Effects::default();
    }

    app.workspace.saved_views.begin();

    Effects::one(Effect::Api(ApiCommand::LoadCustomViews))
}

fn access_teams(app: &mut App) -> Effects {
    let began = app.workspace.teams.begin_access(app.now, &TEAMS_REFRESH);

    Effects::when(began, Effect::Api(ApiCommand::LoadTeams))
}

fn access_feed(app: &mut App, key: FeedKey) -> Effects {
    let began = app
        .workspace
        .feeds
        .get_or_default(&key)
        .begin_access(app.now, &FEED_REFRESH);

    Effects::when(began, load_feed(key))
}

fn load_feed(key: FeedKey) -> Effect {
    Effect::Api(ApiCommand::LoadFeed {
        key,
        request: FeedRequest::Refresh,
    })
}

fn access_inbox(app: &mut App) -> Effects {
    let began = app.workspace.inbox.begin_access(app.now, &INBOX_REFRESH);

    Effects::when(began, load_inbox())
}

fn load_inbox() -> Effect {
    Effect::Api(ApiCommand::LoadInboxFeed {
        request: FeedRequest::Refresh,
    })
}

fn load_unknown_root(app: &App, source: &Source) -> Effects {
    match source {
        Source::Tree(number) if app.workspace.root_of(source).is_none() => {
            Effects::one(Effect::Api(ApiCommand::LoadDetail {
                target: crate::api::IssueRef::Identifier(number.to_string()),
                reveal: Reveal::Keep,
            }))
        }
        _ => Effects::default(),
    }
}

pub(crate) fn access_source(app: &mut App, source: &Source) -> Effects {
    if *source == Source::Inbox {
        return access_inbox(app);
    }

    let mut effects = load_unknown_root(app, source);

    if let Some(key) = app.workspace.feed_key(source) {
        effects.extend(access_feed(app, key));
    }

    effects
}

pub(crate) fn access_here(app: &mut App) -> Effects {
    let source = app.here().show.clone();

    access_source(app, &source)
}

pub(crate) fn access_all(app: &mut App) -> Effects {
    access_each(app, app.workspace.panels.sources())
}

pub(crate) fn access_visible(app: &mut App) -> Effects {
    let visible = app
        .workspace
        .panels
        .shown()
        .map(|tab| tab.show.clone())
        .collect();

    access_each(app, visible)
}

fn access_each(app: &mut App, sources: Vec<Source>) -> Effects {
    let mut effects = Effects::default();

    for source in sources {
        effects.extend(access_source(app, &source));
    }

    effects
}

fn force_source(app: &mut App, source: &Source) -> Effects {
    if *source == Source::Inbox {
        if app.workspace.inbox.in_flight() {
            return Effects::default();
        }

        app.workspace.inbox.begin(&FeedRequest::Refresh);

        return Effects::one(load_inbox());
    }

    let mut effects = load_unknown_root(app, source);

    if let Source::View(_) = source {
        if app.workspace.view_for(source).is_none() {
            effects.extend(load_custom_views(app));
        }
    }

    if let Some(key) = app.workspace.feed_key(source) {
        let feed = app.workspace.feeds.get_or_default(&key);

        if !feed.in_flight() {
            feed.begin(&FeedRequest::Refresh);
            effects.push(load_feed(key));
        }
    }

    effects
}

pub(crate) fn reload(app: &mut App) -> Effects {
    let mut effects = Effects::default();

    if app.workspace.session.is_failed() {
        effects.extend(access_session(app));
    }

    if !app.workspace.detail().in_flight() {
        if let Some(target) = app.workspace.begin_detail() {
            app.ui.settling = Settling::Settled;
            effects.push(Effect::Api(ApiCommand::LoadDetail {
                target,
                reveal: Reveal::Keep,
            }));
        }
    }

    for address in app.unfolded_pulls() {
        if app.workspace.reload_pull(&address) {
            effects.push(Effect::LoadPullRequest(address));
        }
    }

    let source = app.here().show.clone();
    effects.extend(force_source(app, &source));

    effects
}

pub(crate) fn poll(app: &mut App) -> Effects {
    let interval = if app.ui.window_focused {
        POLL_FOCUSED
    } else {
        POLL_UNFOCUSED
    };

    refresh_older_than(app, interval)
}

pub fn window_focused(app: &mut App, focused: bool) -> Effects {
    let returning = focused && !app.ui.window_focused;
    app.ui.window_focused = focused;

    if returning {
        refresh_older_than(app, POLL_ON_RETURN)
    } else {
        Effects::default()
    }
}

fn refresh_older_than(app: &mut App, age: i64) -> Effects {
    let connected = app.session.active_workspace().is_some()
        && matches!(app.session.auth(), AuthState::Authenticated);

    if !connected || app.now.seconds_since(app.ui.polled_at) < age {
        return Effects::default();
    }

    app.ui.polled_at = app.now;

    let here = app.here().show.clone();
    let mut effects = Effects::default();

    for source in app.workspace.panels.sources() {
        let (fetched_at, extended) = match app.workspace.feed_for(&source) {
            Some(feed) => (feed.fetched_at(), feed.extended()),
            None if source == Source::Inbox => (
                app.workspace.inbox.fetched_at(),
                app.workspace.inbox.extended(),
            ),
            None => continue,
        };
        let paged_through = extended && source == here;

        if !paged_through && app.now.seconds_since(fetched_at) >= age / 2 {
            effects.extend(force_source(app, &source));
        }
    }

    effects
}

fn take_load_more<T: HasId>(feed: &mut Feed<T>, below: usize) -> Option<FeedRequest> {
    if !feed.can_load_more() || below >= PREFETCH_MARGIN {
        return None;
    }

    let after = feed.next().cloned()?;
    let request = FeedRequest::LoadMore { after };
    feed.begin(&request);

    Some(request)
}

pub(crate) fn load_more_here(app: &mut App) -> Effects {
    let source = app.here().show.clone();
    let listing = app.listing();
    let at = listing.locate(&app.workspace.panels, &source).unwrap_or(0);
    let below = listing.rows.len().saturating_sub(at + 1);

    if source == Source::Inbox {
        return take_load_more(&mut app.workspace.inbox, below)
            .map(|request| Effect::Api(ApiCommand::LoadInboxFeed { request }))
            .into();
    }

    if source == Source::Queue {
        return Effects::default();
    }

    let Some(key) = app.workspace.feed_key(&source) else {
        return Effects::default();
    };

    take_load_more(app.workspace.feeds.get_or_default(&key), below)
        .map(|request| Effect::Api(ApiCommand::LoadFeed { key, request }))
        .into()
}

pub(crate) fn commit_feed(app: &mut App, request: &FeedRequest, feed: FeedPayload) -> Commands {
    let FeedParts {
        key,
        page,
        preferences,
    } = feed.into_parts();
    let key = &key;

    let (held, was_truncated) = app
        .workspace
        .feeds
        .get(key)
        .map_or((0, false), |feed| (feed.items().len(), feed.truncated()));
    let listed = match request {
        FeedRequest::Refresh if was_truncated || page.next.is_some() => Listed::FirstPage,
        FeedRequest::Refresh => Listed::Whole,
        FeedRequest::LoadMore { .. } => Listed::MoreFrom(held),
    };

    app.workspace.absorb(&page.items);

    if !app.apply_feed(key, request, page) {
        return Commands::default();
    }

    app.workspace.view_preferences.extend(preferences);

    app.clear_transient_status();
    note_present(app, key, listed);
    drop_unlisted_feeds(app, key);

    save_after(app, request)
}

fn note_present(app: &mut App, key: &FeedKey, listed: Listed) {
    let sources: Vec<Source> = app
        .workspace
        .panels
        .setup()
        .tabs()
        .map(|tab| tab.show.clone())
        .filter(|source| source.is_feed_of_issues())
        .filter(|source| app.workspace.feed_key(source).as_ref() == Some(key))
        .collect();

    for source in sources {
        let present: Vec<IssueId> = app
            .workspace
            .issues_in(&source)
            .iter()
            .map(|issue| issue.id.clone())
            .collect();
        let now = app.now;

        app.workspace
            .panels
            .memory_mut()
            .note_present(&source, &present, listed, now);
    }
}

fn drop_unlisted_feeds(app: &mut App, latest: &FeedKey) {
    let queue = app.workspace.feed_key(&Source::Queue);
    let searches: Vec<FeedKey> = app
        .workspace
        .panels
        .sources()
        .iter()
        .filter(|source| matches!(source, Source::Search(_)))
        .filter_map(|source| app.workspace.feed_key(source))
        .collect();

    app.workspace.feeds.retain(|key, _| {
        key == latest
            || match key {
                FeedKey::Search(_) => searches.contains(key),
                FeedKey::Issues(filter) => {
                    !matches!(filter, IssueFilter::Ids(_)) || Some(key) == queue.as_ref()
                }
                FeedKey::View(_) => true,
            }
    });
}

pub(crate) fn commit_inbox(
    app: &mut App,
    request: &FeedRequest,
    page: Page<NotificationItem>,
) -> Commands {
    let issues: Vec<IssueSummary> = page
        .items
        .iter()
        .filter_map(|item| item.issue.clone())
        .collect();
    app.workspace.absorb(&issues);

    if !app.apply_inbox(request, page) {
        return Commands::default();
    }

    app.clear_transient_status();

    save_after(app, request)
}

fn save_after(app: &App, request: &FeedRequest) -> Commands {
    match request {
        FeedRequest::Refresh => Commands::from(Effect::Store(StoreCommand::SaveFeeds(
            app.persisted_cache(),
        ))),
        FeedRequest::LoadMore { .. } => Commands::default(),
    }
}

pub(crate) fn commit_custom_views(app: &mut App, views: Vec<SavedView>) -> Commands {
    app.workspace.saved_views.set(views, app.now);

    access_all(app).into()
}

pub(crate) fn commit_teams(app: &mut App, mut teams: Vec<Team>) {
    teams.sort_by(|a, b| a.key.cmp(&b.key));
    app.workspace.teams.set(teams, app.now);
}
