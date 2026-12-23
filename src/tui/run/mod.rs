mod api;
mod screen;
mod session;

use std::sync::Arc;
use std::time::Duration;

use anyhow::{anyhow, Result};
use crossterm::event::{
    DisableFocusChange, EnableFocusChange, Event as CrosstermEvent, EventStream, KeyEventKind,
};
use crossterm::terminal::EnterAlternateScreen;
use futures::StreamExt;
use screen::Screen;
use session::{
    add_account, begin_login, dispatch_check, forget_account, forget_if_removed_elsewhere,
    open_added_workspace, persist_accounts, recheck_login, reconnect, refresh_token,
    report_unread_logins, startup_connection, switch_workspace,
};
use tokio::sync::mpsc::{self, UnboundedReceiver, UnboundedSender};
use tokio::sync::Semaphore;

use crate::api::{Credential, ImageUrl, LinearApi, Timestamp};
use crate::github::{self, PullAddress, PullFailure};
use crate::store::{
    AccountsFile, MemoryFile, MemoryNotSaved, MemoryStore, OpenedAccounts, SavedMemory, SetupFile,
    StateDir,
};
use crate::tui::accounts::{self, AddedBy};
use crate::tui::app::App;
use crate::tui::event::{Event, Generation, Lane, Redraw};
use crate::tui::message::{
    ApiCommand, Commands, Effect, EncodeImage, FailureTarget, ImageCommand, ImageFailure, Message,
    PlatformCommand, RequestError, RuntimeCommand, StoreCommand,
};
use crate::tui::panels::update as panels;
use crate::tui::platform::Platform;
use crate::tui::render::image::EncodeFailure;
use crate::tui::{images, update};

const IMAGE_FETCHES: usize = 2;
const IMAGE_ENCODES: usize = 2;

pub enum Bootstrap {
    Saved,
    CommandLine(String),
    FirstRun { variable: String },
}

pub type ClientFactory = Arc<dyn Fn(Credential) -> Arc<dyn LinearApi> + Send + Sync>;

type Tx = UnboundedSender<(Lane, Message)>;

struct Connection {
    api: Arc<dyn LinearApi>,
    namespace: String,
    setup: SetupFile,
    memory: MemoryStore,
}

impl Connection {
    fn open(app: &mut App, state: &StateDir, api: Arc<dyn LinearApi>, namespace: String) -> Self {
        let (setup_file, setup) = SetupFile::open(state, &namespace);
        let opened = MemoryFile::open(state, &namespace);
        let unreadable = setup.as_ref().err().cloned();
        let now = app.now;
        app.visit(|panels, left| panels.restore(setup, opened.memory, now, left));

        if let Some(cache) = crate::store::load_feeds(state, &namespace) {
            update::restore_feeds(app, cache);
        }

        if let Some(complaint) = opened.complaint {
            panels::report_forgotten(app, complaint);
        }

        if let Some(complaint) = unreadable {
            panels::report_unreadable(app, complaint);
        }

        Self {
            api,
            namespace,
            setup: setup_file,
            memory: opened.store,
        }
    }
}

struct Runtime {
    conn: Option<Connection>,
    generation: Generation,
    make_client: ClientFactory,
    tx: Tx,
    platform: Platform,
    state: StateDir,
    accounts: AccountsFile,
    image_fetches: Arc<Semaphore>,
    image_encodes: Arc<Semaphore>,
}

impl Runtime {
    fn lane(&self) -> Lane {
        Lane::Workspace(self.generation)
    }
}

pub async fn run(
    app: &mut App,
    bootstrap: Bootstrap,
    make_client: ClientFactory,
    state: StateDir,
) -> Result<()> {
    let (tx, mut rx) = mpsc::unbounded_channel::<(Lane, Message)>();
    let mut screen = Screen::stdout()?;
    let platform = Platform::host();

    let OpenedAccounts {
        file: accounts,
        accounts: loaded,
        complaint: unread,
    } = AccountsFile::open(&state);
    app.session.set_accounts(loaded.accounts.clone());

    let conn = match bootstrap {
        Bootstrap::CommandLine(_) => None,
        Bootstrap::Saved | Bootstrap::FirstRun { .. } => {
            startup_connection(app, &loaded, &state, &make_client)
        }
    };

    let mut rt = Runtime {
        conn,
        generation: Generation::START,
        make_client,
        tx,
        platform,
        state,
        accounts,
        image_fetches: Arc::new(Semaphore::new(IMAGE_FETCHES)),
        image_encodes: Arc::new(Semaphore::new(IMAGE_ENCODES)),
    };

    match (&rt.conn, bootstrap) {
        (_, Bootstrap::CommandLine(key)) => {
            app.ui.status = Some(super::status::Status::ConnectingWorkspace);
            add_account(&rt, Credential::PersonalKey(key), AddedBy::CommandLine);
        }
        (Some(_), Bootstrap::Saved | Bootstrap::FirstRun { .. }) => {
            for effect in update::initial_commands(app) {
                run_effect(&mut rt, effect);
            }
        }
        (None, Bootstrap::FirstRun { variable }) => {
            app.ui.status = Some(super::status::Status::ConnectingWorkspace);
            add_account(&rt, Credential::EnvVar(variable), AddedBy::FirstRun);
        }
        (None, Bootstrap::Saved) => {
            for effect in accounts::open_picker(app) {
                run_effect(&mut rt, effect);
            }
        }
    }

    if let Some(complaint) = unread {
        report_unread_logins(app, complaint);
    }

    crossterm::execute!(screen.writer(), EnableFocusChange)?;
    let outcome = watch(&mut screen, app, &mut rt, &mut rx).await;
    let _ = crossterm::execute!(screen.writer(), DisableFocusChange);

    let saved = save_memory(app, &mut rt);
    let forgotten = forget_if_removed_elsewhere(&rt, app);
    let saved = saved.and(forgotten).map_err(|error| anyhow!(error));

    match (outcome, saved) {
        (Err(stopped), Err(unsaved)) => Err(stopped.context(unsaved)),
        (outcome, saved) => outcome.and(saved),
    }
}

async fn watch(
    screen: &mut Screen,
    app: &mut App,
    rt: &mut Runtime,
    rx: &mut UnboundedReceiver<(Lane, Message)>,
) -> Result<()> {
    let mut events = EventStream::new();
    let mut ticker = tokio::time::interval(Duration::from_millis(120));

    app.follow_selection();
    screen.draw(app)?;
    let encodes = images::after_render(app);
    run_commands(rt, app, encodes);

    loop {
        let commands = match next_event(&mut events, rx, &mut ticker).await {
            Event::Closed => break,
            Event::Ignored => continue,
            Event::Tick(now) => {
                let redraw = update::tick(app, now);
                let commands = app.maybe_refresh_token();
                let due = update::due(app);
                save_due_memory(app, rt);

                if commands.is_empty() && due.is_empty() && redraw == Redraw::Skipped {
                    continue;
                }

                run_commands(rt, app, due.into());
                commands
            }
            Event::Resize => Commands::default(),
            Event::WindowFocused(focused) => update::window_focused(app, focused).into(),
            Event::Input(key) => update::handle_key(app, key),
            Event::Message { lane, message } => {
                if is_stale(lane, rt.generation) {
                    continue;
                }

                update::apply(app, *message)
            }
        };

        if let Commands::Runtime(RuntimeCommand::EditSetup) = commands {
            drop(events);
            edit_setup(screen, app, rt)?;
            events = EventStream::new();
        } else {
            run_commands(rt, app, commands);
        }

        if app.should_quit {
            break;
        }

        screen.draw(app)?;
        let encodes = images::after_render(app);
        run_commands(rt, app, encodes);
    }

    Ok(())
}

fn save_memory(app: &mut App, rt: &mut Runtime) -> Result<(), String> {
    let panels = &mut app.workspace.panels;

    let (Some(conn), Some(memory)) = (&mut rt.conn, panels.unsaved_memory()) else {
        return Ok(());
    };
    let MemoryStore::Writable(file) = &mut conn.memory else {
        return Ok(());
    };

    let reason = match file.save(memory) {
        Ok(SavedMemory { merged, complaint }) => {
            panels.memory_saved(merged);

            if let Some(complaint) = complaint {
                panels::report_forgotten(app, complaint);
            }

            return Ok(());
        }
        Err(MemoryNotSaved::Failed(reason)) => reason,
        Err(MemoryNotSaved::Blocked(reason)) => {
            conn.memory = MemoryStore::Blocked;

            reason
        }
    };
    panels.memory_not_saved(app.now);

    Err(format!("Your queue and places couldn't be saved: {reason}"))
}

fn save_due_memory(app: &mut App, rt: &mut Runtime) {
    if !update::memory_is_due(app) {
        return;
    }

    if let Err(error) = save_memory(app, rt) {
        let _ = rt.tx.send((Lane::Host, ephemeral_failure(error)));
    }
}

fn edit_setup(screen: &mut Screen, app: &mut App, rt: &mut Runtime) -> Result<()> {
    let Some(conn) = &mut rt.conn else {
        settle_disconnected_store(rt);
        return Ok(());
    };
    let file = &mut conn.setup;

    if !file.path().exists() {
        if let Err(error) = file.save(app.workspace.panels.setup()) {
            let _ = rt.tx.send((Lane::Host, ephemeral_failure(error)));
            return Ok(());
        }
    }

    crossterm::execute!(screen.writer(), DisableFocusChange)?;
    ratatui::restore();
    let edited = rt.platform.edit(file.path());
    crossterm::terminal::enable_raw_mode()?;
    crossterm::execute!(screen.writer(), EnterAlternateScreen, EnableFocusChange)?;
    screen.redraw_everything()?;

    if let Err(error) = edited {
        let _ = rt
            .tx
            .send((Lane::Host, ephemeral_failure(error.to_string())));
        return Ok(());
    }

    let commands = panels::reload_setup(app, file.reload());
    app.follow_selection();
    run_commands(rt, app, commands.into());

    Ok(())
}

pub async fn settle(app: &mut App, api: &dyn LinearApi, commands: Commands) {
    let mut waiting = vec![commands];

    while let Some(Commands::Effects(effects)) = waiting.pop() {
        for effect in effects {
            let message = match effect {
                Effect::Api(command) => api::execute(api, command).await,
                Effect::LoadPullRequest(address) => Message::PullRequestLoaded {
                    address,
                    outcome: Err(PullFailure::Offline),
                },
                Effect::Store(_)
                | Effect::Platform(_)
                | Effect::Image(_)
                | Effect::CheckAccount(_) => continue,
            };

            waiting.push(update::apply(app, message));
        }
    }
}

fn is_stale(lane: Lane, generation: Generation) -> bool {
    match lane {
        Lane::Workspace(sent) => sent != generation,
        Lane::Host => false,
    }
}

async fn next_event(
    events: &mut EventStream,
    rx: &mut UnboundedReceiver<(Lane, Message)>,
    ticker: &mut tokio::time::Interval,
) -> Event {
    tokio::select! {
        polled = events.next() => classify(polled),
        Some((lane, message)) = rx.recv() => Event::Message { lane, message: Box::new(message) },
        _ = ticker.tick() => Event::Tick(Timestamp::now()),
    }
}

fn run_commands(rt: &mut Runtime, app: &mut App, commands: Commands) {
    match commands {
        Commands::Runtime(command) => run_runtime(rt, app, command),
        Commands::Effects(effects) => {
            for effect in effects {
                run_effect(rt, effect);
            }
        }
    }
}

fn run_effect(rt: &mut Runtime, effect: Effect) {
    match effect {
        Effect::Api(command) => match &rt.conn {
            Some(conn) => dispatch_api(conn, rt.lane(), &rt.tx, command),
            None => settle_offline(rt, &command),
        },
        Effect::Store(command) => {
            let lane = rt.lane();

            match &mut rt.conn {
                Some(conn) => dispatch_store(&rt.state, conn, &rt.tx, lane, command),
                None => settle_disconnected_store(rt),
            }
        }
        Effect::Platform(command) => dispatch_platform(rt.platform, &rt.tx, command),
        Effect::Image(command) => dispatch_image(rt, command),
        Effect::LoadPullRequest(address) => dispatch_pull(rt.platform, &rt.tx, address),
        Effect::CheckAccount(account) => dispatch_check(rt, *account),
    }
}

fn settle_disconnected_store(rt: &Runtime) {
    let _ = rt
        .tx
        .send((rt.lane(), ephemeral_failure("Not connected".to_string())));
}

fn run_runtime(rt: &mut Runtime, app: &mut App, command: RuntimeCommand) {
    match command {
        RuntimeCommand::SwitchWorkspace(account) => switch_workspace(rt, app, &account),
        RuntimeCommand::OpenAddedWorkspace(account) => open_added_workspace(rt, app, &account),
        RuntimeCommand::SaveAccounts => persist_accounts(rt, app),
        RuntimeCommand::AddAccount { credential, by } => add_account(rt, credential, by),
        RuntimeCommand::ForgetAccount {
            account,
            was_active,
        } => forget_account(rt, app, &account, was_active),
        RuntimeCommand::RefreshToken { workspace_key } => refresh_token(rt, app, workspace_key),
        RuntimeCommand::RecheckLogin {
            workspace_key,
            failed,
        } => recheck_login(rt, app, workspace_key, &failed),
        RuntimeCommand::Reconnect => reconnect(rt, app),
        RuntimeCommand::BeginLogin => begin_login(rt),
        RuntimeCommand::EditSetup => {}
    }
}

fn settle_offline(rt: &Runtime, command: &ApiCommand) {
    let message = Message::Failed {
        target: command.failure_target(),
        error: RequestError::Other("Not connected".into()),
    };

    let _ = rt.tx.send((rt.lane(), message));
}

fn classify(polled: Option<std::io::Result<CrosstermEvent>>) -> Event {
    match polled {
        None => Event::Closed,
        Some(Ok(CrosstermEvent::Key(key))) if key.kind == KeyEventKind::Press => Event::Input(key),
        Some(Ok(CrosstermEvent::Resize(..))) => Event::Resize,
        Some(Ok(CrosstermEvent::FocusGained)) => Event::WindowFocused(true),
        Some(Ok(CrosstermEvent::FocusLost)) => Event::WindowFocused(false),
        Some(_) => Event::Ignored,
    }
}

fn failed(target: FailureTarget, error: &crate::api::ApiError) -> Message {
    Message::Failed {
        target,
        error: RequestError::from(error),
    }
}

fn ephemeral_failure(error: String) -> Message {
    Message::Failed {
        target: FailureTarget::Ephemeral,
        error: RequestError::Other(error.into()),
    }
}

fn dispatch_api(conn: &Connection, lane: Lane, tx: &Tx, command: ApiCommand) {
    let api = Arc::clone(&conn.api);
    let tx = tx.clone();

    tokio::spawn(async move {
        let message = api::execute(api.as_ref(), command).await;
        let _ = tx.send((lane, message));
    });
}

fn dispatch_store(
    state: &StateDir,
    conn: &mut Connection,
    tx: &Tx,
    lane: Lane,
    command: StoreCommand,
) {
    let state = state.clone();
    let namespace = conn.namespace.clone();

    match command {
        StoreCommand::SaveSetup(setup) => {
            if let Err(error) = conn.setup.save(&setup) {
                let _ = tx.send((lane, ephemeral_failure(error)));
            }
        }
        StoreCommand::SaveFeeds(cache) => in_background(tx, lane, move || {
            crate::store::save_feeds(&state, &namespace, &cache);
            None
        }),
        StoreCommand::LoadRecent => in_background(tx, lane, move || {
            Some(Message::RecentLoaded(crate::store::load_recent(
                &state, &namespace,
            )))
        }),
        StoreCommand::SaveRecent(issues) => in_background(tx, lane, move || {
            crate::store::save_recent(&state, &namespace, &issues);
            None
        }),
        StoreCommand::ClearRecent => in_background(tx, lane, move || {
            crate::store::save_recent(&state, &namespace, &[]);
            Some(Message::RecentCleared)
        }),
    }
}

fn in_background(tx: &Tx, lane: Lane, work: impl FnOnce() -> Option<Message> + Send + 'static) {
    let tx = tx.clone();

    tokio::spawn(async move {
        if let Some(message) = work() {
            let _ = tx.send((lane, message));
        }
    });
}

fn dispatch_image(rt: &Runtime, command: ImageCommand) {
    let tx = rt.tx.clone();

    match command {
        ImageCommand::Fetch { url } => {
            let lane = rt.lane();
            let Some(conn) = &rt.conn else {
                let reason = ImageFailure::Offline;
                let _ = tx.send((lane, Message::ImageFailed { url, reason }));

                return;
            };
            let api = Arc::clone(&conn.api);
            let permits = Arc::clone(&rt.image_fetches);

            tokio::spawn(async move {
                let message = match permits.acquire_owned().await {
                    Ok(_permit) => fetch_image(api.as_ref(), url).await,
                    Err(_) => Message::ImageFailed {
                        url,
                        reason: ImageFailure::WorkerStopped,
                    },
                };

                let _ = tx.send((lane, message));
            });
        }
        ImageCommand::Encode(EncodeImage { url, request }) => {
            let permits = Arc::clone(&rt.image_encodes);
            let size = request.size;

            tokio::spawn(async move {
                let encoded = match permits.acquire_owned().await {
                    Ok(_permit) => tokio::task::spawn_blocking(move || {
                        crate::tui::render::image::encode(&request.source, request.size)
                    })
                    .await
                    .unwrap_or(Err(EncodeFailure::WorkerStopped)),
                    Err(_) => Err(EncodeFailure::WorkerStopped),
                };

                let _ = tx.send((
                    Lane::Host,
                    Message::ImageEncoded {
                        url,
                        size,
                        encoded: encoded.map(Box::new),
                    },
                ));
            });
        }
    }
}

async fn fetch_image(api: &dyn LinearApi, url: ImageUrl) -> Message {
    let bytes = match api.image(&url).await {
        Ok(bytes) => bytes,
        Err(error) => {
            return Message::ImageFailed {
                url,
                reason: ImageFailure::Fetch(error),
            };
        }
    };

    let decoded =
        tokio::task::spawn_blocking(move || crate::tui::render::image::decode(&bytes)).await;

    match decoded {
        Ok(Some(image)) => Message::ImageLoaded {
            url,
            image: Box::new(image),
        },
        Ok(None) => Message::ImageFailed {
            url,
            reason: ImageFailure::Undecodable,
        },
        Err(_) => Message::ImageFailed {
            url,
            reason: ImageFailure::WorkerStopped,
        },
    }
}

fn dispatch_pull(platform: Platform, tx: &Tx, address: PullAddress) {
    let tx = tx.clone();

    tokio::spawn(async move {
        let outcome = github::fetch(platform.github, &address).await.map(Box::new);
        let _ = tx.send((Lane::Host, Message::PullRequestLoaded { address, outcome }));
    });
}

fn dispatch_platform(platform: Platform, tx: &Tx, command: PlatformCommand) {
    let tx = tx.clone();

    tokio::spawn(async move {
        let outcome = match command {
            PlatformCommand::OpenUrl(url) => {
                tokio::task::spawn_blocking(move || platform.open_url(&url)).await
            }
            PlatformCommand::CopyToClipboard(text) => {
                tokio::task::spawn_blocking(move || platform.copy_to_clipboard(&text)).await
            }
        };

        let message = match outcome {
            Ok(Ok(())) => None,
            Ok(Err(error)) => Some(ephemeral_failure(error.to_string())),
            Err(error) => Some(ephemeral_failure(error.to_string())),
        };

        if let Some(message) = message {
            let _ = tx.send((Lane::Host, message));
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::api::fixture::FixtureClient;
    use crate::api::Page;
    use crate::api::WebUrl;
    use crate::store::{Account, KeptLogin, KeptLogins, Standing};
    use crate::tui::accounts::{AccountOrigin, CheckOutcome};
    use crate::tui::feed::{Feed, FeedKey};
    use crate::tui::message::FeedPayload;
    use tempfile::TempDir;

    type TestResult<T = ()> = std::result::Result<T, Box<dyn std::error::Error>>;
    type Harness = (Runtime, UnboundedReceiver<(Lane, Message)>, TempDir);

    fn offline_runtime() -> TestResult<Harness> {
        runtime_with(Platform::inert())
    }

    fn runtime_with(platform: Platform) -> TestResult<Harness> {
        let dir = tempfile::tempdir()?;
        let (tx, rx) = mpsc::unbounded_channel();
        let make_client: ClientFactory =
            Arc::new(|_| Arc::new(FixtureClient::sample()) as Arc<dyn LinearApi>);

        let state = StateDir::at(dir.path().into());
        let accounts = AccountsFile::open(&state).file;
        let rt = Runtime {
            conn: None,
            generation: Generation::START,
            make_client,
            tx,
            platform,
            state,
            accounts,
            image_fetches: Arc::new(Semaphore::new(IMAGE_FETCHES)),
            image_encodes: Arc::new(Semaphore::new(IMAGE_ENCODES)),
        };

        Ok((rt, rx, dir))
    }

    fn connected_runtime(namespace: &str) -> TestResult<Harness> {
        let (mut rt, rx, dir) = offline_runtime()?;

        rt.conn = Some(Connection::open(
            &mut App::new(),
            &rt.state,
            Arc::new(FixtureClient::sample()),
            namespace.to_string(),
        ));

        Ok((rt, rx, dir))
    }

    fn stored(rt: &Runtime) -> crate::store::Accounts {
        AccountsFile::open(&rt.state).accounts
    }

    fn store_memory(
        state: &StateDir,
        account: &Account,
        memory: &crate::tui::panels::Memory,
    ) -> TestResult {
        match MemoryFile::open(state, &account.namespace()).store {
            MemoryStore::Writable(mut file) => file
                .save(memory)
                .map(|_| ())
                .map_err(|error| format!("{error:?}").into()),
            MemoryStore::Blocked => Err("the memory is blocked".into()),
        }
    }

    fn account(workspace_key: &str) -> Account {
        Account {
            workspace_key: workspace_key.to_string(),
            org_name: workspace_key.to_string(),
            credential: Credential::PersonalKey("k".into()),
        }
    }

    fn issue(id: &str) -> crate::api::IssueSummary {
        crate::api::IssueSummary {
            id: crate::api::IssueId::from_raw(id),
            identifier: id.to_string(),
            title: None,
            state: crate::api::WorkflowState {
                name: "Todo".into(),
                state_type: crate::api::StateType::Unstarted,
            },
            priority: crate::api::Priority::None,
            assignee: None,
            labels: Vec::new(),
            url: String::new(),
            branch_name: String::new(),
            team_id: crate::api::TeamId::from_raw("t"),
            updated_at: Timestamp::from_epoch(1_000),
            parent: None,
        }
    }

    fn feed_reply(key: &FeedKey, id: &str) -> Message {
        let page = crate::api::Page::single(vec![issue(id)]);
        Message::FeedLoaded {
            request: crate::tui::feed::FeedRequest::Refresh,
            feed: FeedPayload::for_key(key.clone(), page),
        }
    }

    fn deliver(rt: &mut Runtime, app: &mut App, lane: Lane, message: Message) {
        if is_stale(lane, rt.generation) {
            return;
        }

        let commands = update::apply(app, message);
        run_commands(rt, app, commands);
    }

    #[test]
    fn an_offline_load_settles_the_cell_instead_of_vanishing() -> TestResult {
        let (mut rt, mut rx, _dir) = offline_runtime()?;

        run_effect(&mut rt, Effect::Api(ApiCommand::LoadCustomViews));

        match rx.try_recv() {
            Ok((_, Message::Failed { target, .. })) => {
                assert!(matches!(target, FailureTarget::CustomViews));
            }
            other => {
                return Err(format!(
                    "expected an offline failure that settles the cell, got {other:?}"
                )
                .into())
            }
        }

        Ok(())
    }

    #[tokio::test]
    async fn a_platform_effect_runs_without_a_connection() -> TestResult {
        let (mut rt, mut rx, _dir) = offline_runtime()?;

        run_effect(
            &mut rt,
            Effect::Platform(PlatformCommand::OpenUrl(
                WebUrl::parse("https://example.com").ok_or("an address")?,
            )),
        );

        tokio::time::sleep(Duration::from_millis(50)).await;

        assert!(
            rx.try_recv().is_err(),
            "a platform effect dispatches instead of settling as not connected"
        );

        Ok(())
    }

    #[tokio::test]
    async fn an_account_added_after_a_generation_bump_still_lands() -> TestResult {
        let (mut rt, mut rx, _dir) = offline_runtime()?;

        add_account(&rt, Credential::PersonalKey("k".into()), AddedBy::User);
        rt.generation = rt.generation.next();

        let (lane, message) = rx.recv().await.ok_or("an account reply")?;

        assert!(matches!(message, Message::AccountAdded { .. }));
        assert!(
            !is_stale(lane, rt.generation),
            "an account fact is not connection-scoped, so a bump cannot drop it"
        );

        Ok(())
    }

    #[tokio::test]
    async fn a_pull_request_without_gh_settles_even_after_a_generation_bump() -> TestResult {
        let (mut rt, mut rx, _dir) = runtime_with(Platform::broken())?;
        let address =
            PullAddress::parse("https://github.com/dans-donuts/oven/pull/7").ok_or("an address")?;

        run_effect(&mut rt, Effect::LoadPullRequest(address.clone()));
        rt.generation = rt.generation.next();

        let (lane, message) = rx.recv().await.ok_or("a reply")?;
        let Message::PullRequestLoaded {
            address: answered,
            outcome,
        } = message
        else {
            return Err("a pull request reply".into());
        };

        assert_eq!(answered, address);
        assert_eq!(outcome, Err(PullFailure::NotInstalled));
        assert!(!is_stale(lane, rt.generation));

        Ok(())
    }

    #[tokio::test]
    async fn a_platform_failure_lands_after_a_generation_bump() -> TestResult {
        let (mut rt, mut rx, _dir) = runtime_with(Platform::broken())?;

        run_effect(
            &mut rt,
            Effect::Platform(PlatformCommand::CopyToClipboard("DAN2-7".into())),
        );
        rt.generation = rt.generation.next();

        let (lane, message) = rx.recv().await.ok_or("a platform failure")?;

        assert!(matches!(
            message,
            Message::Failed {
                target: FailureTarget::Ephemeral,
                ..
            }
        ));
        assert!(
            !is_stale(lane, rt.generation),
            "a host fact is invalidated by no retargeting, so a bump cannot drop it"
        );

        Ok(())
    }

    #[test]
    fn a_workspace_reply_from_before_a_switch_is_dropped() -> TestResult {
        let (mut rt, _rx, _dir) = offline_runtime()?;
        let mut app = App::new();
        let key = app
            .workspace
            .feed_key(&app.here().show)
            .ok_or("an active feed")?;
        let before_switch = rt.lane();

        deliver(&mut rt, &mut app, before_switch, feed_reply(&key, "i1"));
        assert_eq!(
            app.workspace.feeds.get(&key).map(|feed| feed.items().len()),
            Some(1),
            "a reply on the live lane lands"
        );

        rt.generation = rt.generation.next();
        app.reset_workspace();

        assert!(is_stale(
            Lane::Workspace(Generation::START),
            Generation::START.next()
        ));

        deliver(&mut rt, &mut app, before_switch, feed_reply(&key, "i2"));

        assert!(
            app.workspace.feeds.get(&key).is_none(),
            "a reply for the superseded connection must not write the new workspace"
        );

        Ok(())
    }

    #[tokio::test]
    async fn reconnect_bumps_the_generation_so_pre_reconnect_replies_drop() -> TestResult {
        let (mut rt, _rx, _dir) = offline_runtime()?;
        let mut app = App::new();

        app.session.upsert_account(account("ws"));
        assert!(app.session.activate("ws"));

        let before_reconnect = rt.lane();
        assert!(!is_stale(before_reconnect, rt.generation));

        reconnect(&mut rt, &mut app);

        assert!(
            is_stale(before_reconnect, rt.generation),
            "reconnect retargets the connection, so replies for the old one must drop"
        );

        Ok(())
    }

    #[tokio::test]
    async fn switching_workspaces_clears_the_previous_workspace_state() -> TestResult {
        let outgoing = account("a");
        let (mut rt, _rx, _dir) = connected_runtime(&outgoing.namespace())?;
        let mut app = App::new();

        app.session.upsert_account(outgoing);
        app.session.upsert_account(account("b"));
        assert!(app.session.activate("a"));

        let key = app
            .workspace
            .feed_key(&app.here().show)
            .ok_or("an active feed")?;
        app.workspace.feeds.insert(
            key.clone(),
            Feed::ready(Page::single(vec![issue("i1")]), app.now),
        );
        app.workspace.recently_viewed.push(issue("i1"));

        switch_workspace(&mut rt, &mut app, &account("b"));

        assert!(app.workspace.recently_viewed.is_empty());
        assert!(
            app.workspace
                .feeds
                .get(&key)
                .is_none_or(|feed| feed.items().is_empty()),
            "the previous workspace's rows must not survive the switch"
        );
        assert_eq!(app.session.active_workspace(), Some("b"));

        Ok(())
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn a_memory_that_cannot_be_saved_is_reported_and_keeps_the_workspace_open() -> TestResult
    {
        use std::os::unix::fs::PermissionsExt;

        let outgoing = account("outgoing");
        let (mut rt, mut rx, dir) = connected_runtime(&outgoing.namespace())?;
        let mut app = App::new();
        app.session.upsert_account(outgoing.clone());
        app.session.upsert_account(account("incoming"));
        assert!(app.session.activate("outgoing"));
        app.workspace
            .panels
            .memory_mut()
            .queue
            .push(issue("queued"));

        let allow =
            |mode| std::fs::set_permissions(dir.path(), std::fs::Permissions::from_mode(mode));

        allow(0o500)?;
        save_due_memory(&mut app, &mut rt);
        save_due_memory(&mut app, &mut rt);
        switch_workspace(&mut rt, &mut app, &account("incoming"));
        allow(0o700)?;

        for _ in ["the save", "the switch"] {
            assert!(matches!(
                rx.try_recv(),
                Ok((
                    Lane::Host,
                    Message::Failed {
                        target: FailureTarget::Ephemeral,
                        ..
                    }
                ))
            ));
        }
        assert!(
            rx.try_recv().is_err(),
            "a failed save waits before retrying"
        );
        assert_eq!(app.session.active_workspace(), Some("outgoing"));
        assert_eq!(app.workspace.panels.memory().queue.len(), 1);

        switch_workspace(&mut rt, &mut app, &account("incoming"));

        assert_eq!(app.session.active_workspace(), Some("incoming"));
        let kept = MemoryFile::open(&rt.state, &outgoing.namespace()).memory;
        assert_eq!(kept.queue.len(), 1);

        Ok(())
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn a_refused_switch_says_so_once_and_the_login_just_added_is_kept() -> TestResult {
        use std::os::unix::fs::PermissionsExt;

        let outgoing = account("outgoing");
        let (mut rt, mut rx, dir) = connected_runtime(&outgoing.namespace())?;
        let mut app = App::new();
        app.session.upsert_account(outgoing.clone());
        assert!(app.session.activate("outgoing"));
        app.visit(|panels, left| panels.focus(1, left));
        let memory = dir
            .path()
            .join(format!("memory-{}.json", outgoing.namespace()));
        std::fs::write(&memory, "{}")?;
        let allow = |mode| std::fs::set_permissions(&memory, std::fs::Permissions::from_mode(mode));
        allow(0o000)?;

        let added = Message::AccountAdded {
            account: Box::new(account("incoming")),
            by: AddedBy::User,
        };
        deliver(&mut rt, &mut app, Lane::Host, added);

        assert_eq!(app.session.active_workspace(), Some("outgoing"));
        assert_eq!(stored(&rt).accounts, app.session.saved_accounts());
        let (_, refusal) = rx.try_recv()?;
        assert!(
            format!("{refusal:?}").contains("switch again to leave without saving"),
            "got {refusal:?}"
        );

        switch_workspace(&mut rt, &mut app, &account("incoming"));
        allow(0o600)?;

        assert_eq!(app.session.active_workspace(), Some("incoming"));
        assert_eq!(std::fs::read_to_string(&memory)?, "{}");

        Ok(())
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn a_blocked_memory_is_reported_at_open_and_never_holds_up_a_switch() -> TestResult {
        use std::os::unix::fs::PermissionsExt;

        let outgoing = account("outgoing");
        let (mut rt, mut rx, dir) = offline_runtime()?;
        let mut app = App::new();
        app.session.upsert_account(outgoing.clone());
        app.session.upsert_account(account("incoming"));
        let memory = dir
            .path()
            .join(format!("memory-{}.json", outgoing.namespace()));
        std::fs::write(&memory, "bad")?;
        let allow =
            |mode| std::fs::set_permissions(dir.path(), std::fs::Permissions::from_mode(mode));

        allow(0o500)?;
        switch_workspace(&mut rt, &mut app, &outgoing);
        allow(0o700)?;
        assert!(app
            .ui
            .status
            .as_ref()
            .is_some_and(super::super::status::Status::is_error));

        app.visit(|panels, left| panels.focus(1, left));
        save_due_memory(&mut app, &mut rt);
        assert_eq!(save_memory(&mut app, &mut rt), Ok(()));
        switch_workspace(&mut rt, &mut app, &account("incoming"));

        assert_eq!(app.session.active_workspace(), Some("incoming"));
        assert_eq!(std::fs::read_to_string(&memory)?, "bad");
        while let Ok((_, message)) = rx.try_recv() {
            assert!(
                !format!("{message:?}").contains("couldn't be saved"),
                "got {message:?}"
            );
        }

        Ok(())
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn each_run_of_failed_saves_warns_once_before_leaving() -> TestResult {
        use std::os::unix::fs::PermissionsExt;

        let outgoing = account("outgoing");
        let (mut rt, mut rx, dir) = connected_runtime(&outgoing.namespace())?;
        let mut app = App::new();
        app.session.upsert_account(outgoing.clone());
        app.session.upsert_account(account("incoming"));
        assert!(app.session.activate("outgoing"));
        let path = dir.path().to_path_buf();
        let allow = |mode| std::fs::set_permissions(&path, std::fs::Permissions::from_mode(mode));

        for time in ["first", "second"] {
            app.visit(|panels, left| panels.focus(1, left));
            allow(0o500)?;
            switch_workspace(&mut rt, &mut app, &account("incoming"));
            allow(0o700)?;

            assert_eq!(app.session.active_workspace(), Some("outgoing"), "{time}");
            let (_, warning) = rx.try_recv()?;
            assert!(
                format!("{warning:?}").contains("switch again to leave without saving"),
                "got {warning:?}"
            );
            assert_eq!(save_memory(&mut app, &mut rt), Ok(()));
        }

        Ok(())
    }

    #[test]
    fn a_memory_blocked_while_running_is_not_tried_again() -> TestResult {
        let workspace = account("ws");
        let (mut rt, _rx, dir) = connected_runtime(&workspace.namespace())?;
        let mut app = App::new();
        let memory = dir
            .path()
            .join(format!("memory-{}.json", workspace.namespace()));
        std::fs::write(&memory, r#"{"version":99}"#)?;
        app.visit(|panels, left| panels.focus(1, left));

        assert!(save_memory(&mut app, &mut rt).is_err());
        assert_eq!(save_memory(&mut app, &mut rt), Ok(()));
        assert_eq!(std::fs::read_to_string(&memory)?, r#"{"version":99}"#);

        Ok(())
    }

    #[test]
    fn a_memory_set_aside_while_running_is_reported() -> TestResult {
        let workspace = account("ws");
        let (mut rt, _rx, dir) = connected_runtime(&workspace.namespace())?;
        let mut app = App::new();
        let memory = dir
            .path()
            .join(format!("memory-{}.json", workspace.namespace()));
        std::fs::write(memory, "not json")?;
        app.visit(|panels, left| panels.focus(1, left));

        assert_eq!(save_memory(&mut app, &mut rt), Ok(()));
        assert!(app
            .ui
            .status
            .as_ref()
            .is_some_and(super::super::status::Status::is_error));

        Ok(())
    }

    #[test]
    fn a_queue_change_from_another_app_reaches_the_running_one() -> TestResult {
        let workspace = account("ws");
        let (mut rt, _rx, _dir) = connected_runtime(&workspace.namespace())?;
        let mut app = App::new();
        let mut theirs = crate::tui::panels::Memory::default();
        theirs.queue.push(issue("theirs"));
        store_memory(&rt.state, &workspace, &theirs)?;

        app.workspace.panels.memory_mut().queue.push(issue("ours"));
        assert_eq!(save_memory(&mut app, &mut rt), Ok(()));

        assert_eq!(
            app.workspace.panels.memory().queue,
            [issue("theirs"), issue("ours")]
        );
        assert!(app.workspace.panels.unsaved_memory().is_none());

        Ok(())
    }

    #[test]
    fn without_a_connection_no_memory_is_saved_and_nothing_fails() -> TestResult {
        let (mut rt, mut rx, dir) = offline_runtime()?;
        let mut app = App::new();
        app.visit(|panels, left| panels.focus(1, left));

        save_due_memory(&mut app, &mut rt);

        assert!(rx.try_recv().is_err());
        assert!(app.workspace.panels.unsaved_memory().is_some());
        assert!(std::fs::read_dir(dir.path())?.next().is_none());

        Ok(())
    }

    #[tokio::test]
    async fn reconnecting_without_a_connection_reads_the_files_before_writing_them() -> TestResult {
        let workspace = account("ws");
        let (mut rt, _rx, _dir) = offline_runtime()?;
        let mut stored = crate::tui::panels::Memory::default();
        stored.queue.push(issue("queued"));
        store_memory(&rt.state, &workspace, &stored)?;

        let mut app = App::new();
        app.session.upsert_account(workspace);
        assert!(app.session.activate("ws"));
        app.visit(|panels, left| panels.focus(1, left));

        reconnect(&mut rt, &mut app);

        assert_eq!(app.workspace.panels.memory().queue.len(), 1);

        Ok(())
    }

    #[tokio::test]
    async fn a_reconnect_still_knows_what_the_setup_file_last_said() -> TestResult {
        let workspace = account("ws");
        let (mut rt, mut rx, _dir) = connected_runtime(&workspace.namespace())?;
        let mut app = App::new();
        app.session.upsert_account(workspace);
        assert!(app.session.activate("ws"));
        let save = || Effect::Store(StoreCommand::SaveSetup(crate::tui::panels::Setup::default()));

        run_effect(&mut rt, save());
        let path = rt
            .conn
            .as_ref()
            .map(|conn| conn.setup.path().to_path_buf())
            .ok_or("a connection")?;
        std::fs::write(&path, "[[panel]]\ntab = [{ show = \"inbox\" }]\n")?;
        let edited = std::fs::read_to_string(&path)?;

        reconnect(&mut rt, &mut app);
        run_effect(&mut rt, save());

        assert_eq!(std::fs::read_to_string(&path)?, edited);
        assert!(std::iter::from_fn(|| rx.try_recv().ok())
            .any(|(_, message)| matches!(message, Message::Failed { .. })));

        Ok(())
    }

    #[tokio::test]
    async fn switching_workspaces_saves_the_outgoing_feed_cache() -> TestResult {
        let outgoing = account("outgoing");
        let namespace = outgoing.namespace();
        let (mut rt, _rx, _dir) = connected_runtime(&namespace)?;
        let mut app = App::new();

        app.session.upsert_account(outgoing);
        app.session.upsert_account(account("incoming"));
        assert!(app.session.activate("outgoing"));

        let key = app
            .workspace
            .feed_key(&app.here().show)
            .ok_or("an active feed")?;
        app.workspace
            .feeds
            .insert(key, Feed::ready(Page::single(vec![issue("i1")]), app.now));

        switch_workspace(&mut rt, &mut app, &account("incoming"));

        let saved = crate::store::load_feeds(&rt.state, &namespace)
            .ok_or("the outgoing cache is written")?;
        assert_eq!(saved.issues.len(), 1);

        Ok(())
    }

    #[test]
    fn switching_to_an_unknown_workspace_is_a_no_op() -> TestResult {
        let (mut rt, _rx, _dir) = offline_runtime()?;
        let mut app = App::new();

        app.session.upsert_account(Account {
            workspace_key: "ws".into(),
            org_name: "Known".into(),
            credential: Credential::PersonalKey("k".into()),
        });
        assert!(app.session.activate("ws"));

        let unknown = Account {
            workspace_key: "nope".into(),
            org_name: "Unknown".into(),
            credential: Credential::PersonalKey("k".into()),
        };

        switch_workspace(&mut rt, &mut app, &unknown);

        assert_eq!(rt.generation, Generation::START);
        assert!(rt.conn.is_none());
        assert_eq!(app.session.active_workspace(), Some("ws"));

        Ok(())
    }

    #[tokio::test]
    async fn switching_to_the_command_line_account_keeps_the_saved_active_workspace() -> TestResult
    {
        let (mut rt, _rx, _dir) = offline_runtime()?;
        let mut app = App::new();

        app.session.upsert_account(account("saved"));
        switch_workspace(&mut rt, &mut app, &account("saved"));

        app.session
            .add_command_line_account(account("command-line"));
        switch_workspace(&mut rt, &mut app, &account("command-line"));

        let stored = stored(&rt);
        assert_eq!(stored.active.as_deref(), Some("saved"));
        assert!(
            stored
                .accounts
                .iter()
                .all(|a| a.workspace_key != "command-line"),
            "an --api-key account is never written to disk"
        );

        Ok(())
    }

    #[tokio::test]
    async fn forgetting_the_active_account_deletes_its_cache_and_disconnects() -> TestResult {
        let doomed = account("doomed");
        let namespace = doomed.namespace();
        let (mut rt, _rx, _dir) = connected_runtime(&namespace)?;
        let mut app = App::new();

        app.session.upsert_account(doomed.clone());
        app.session.upsert_account(account("kept"));
        assert!(app.session.activate("doomed"));
        crate::store::save_recent(&rt.state, &namespace, &[issue("i1")]);

        let removal = app.session.remove_account("doomed").ok_or("a removal")?;
        let generation = rt.generation;

        forget_account(&mut rt, &mut app, &removal.account, removal.was_active);

        assert!(crate::store::load_recent(&rt.state, &namespace).is_empty());
        assert!(rt.conn.is_none());
        assert_ne!(rt.generation, generation);
        assert!(matches!(
            app.overlay(),
            crate::tui::overlay::Overlay::Workspaces(_)
        ));

        let stored = stored(&rt);
        assert_eq!(stored.accounts.len(), 1);
        assert_eq!(stored.active, None);

        Ok(())
    }

    #[tokio::test]
    async fn an_account_check_reports_back_on_the_host_lane_without_a_connection() -> TestResult {
        let (mut rt, mut rx, _dir) = offline_runtime()?;

        run_effect(&mut rt, Effect::CheckAccount(Box::new(account("ws"))));
        rt.generation = rt.generation.next();

        let (lane, message) = rx.recv().await.ok_or("an account check reply")?;

        assert!(!is_stale(lane, rt.generation));
        assert!(matches!(
            message,
            Message::AccountChecked {
                outcome: CheckOutcome::Reachable,
                ..
            }
        ));

        Ok(())
    }

    #[test]
    fn logins_that_cannot_be_saved_are_reported() -> TestResult {
        let (mut rt, _rx, dir) = offline_runtime()?;
        let mut app = App::new();
        app.session.upsert_account(account("ws"));
        std::fs::write(dir.path().join("accounts.json"), r#"{"version":99}"#)?;

        persist_accounts(&mut rt, &mut app);

        assert!(app.ui.status.is_some_and(|status| status.is_error()));
        assert_eq!(app.ui.problems.len(), 1);

        Ok(())
    }

    #[test]
    fn an_offline_store_effect_settles_as_a_failure() -> TestResult {
        let (mut rt, mut rx, _dir) = offline_runtime()?;

        run_effect(&mut rt, Effect::Store(StoreCommand::ClearRecent));

        match rx.try_recv() {
            Ok((_, Message::Failed { target, .. })) => {
                assert!(matches!(target, FailureTarget::Ephemeral));
            }
            other => {
                return Err(
                    format!("expected an offline store effect to settle, got {other:?}").into(),
                )
            }
        }

        Ok(())
    }

    fn problems(app: &App) -> Vec<String> {
        (0..app.ui.problems.len())
            .filter_map(|index| app.ui.problems.get(index))
            .map(|problem| format!("{} {:?}", problem.headline(), problem.occurrences()))
            .collect()
    }

    fn signed_in(key: &str, secret: &str) -> Account {
        Account {
            credential: Credential::PersonalKey(secret.into()),
            ..account(key)
        }
    }

    fn elsewhere(rt: &Runtime, change: impl FnOnce(&mut crate::store::Accounts)) -> TestResult {
        let OpenedAccounts {
            mut file,
            mut accounts,
            ..
        } = AccountsFile::open(&rt.state);
        change(&mut accounts);
        let logins = accounts
            .accounts
            .into_iter()
            .map(|account| KeptLogin {
                account,
                standing: Standing::Added,
            })
            .collect();
        let _ = file.save(&KeptLogins {
            logins,
            active: accounts.active,
        })?;

        Ok(())
    }

    fn in_workspaces(keys: &[&str]) -> TestResult<(Harness, App)> {
        let (mut rt, rx, dir) = offline_runtime()?;
        let mut app = App::new();

        for key in keys {
            app.session.upsert_account(account(key));
        }
        let first = keys.first().ok_or("a workspace")?;
        switch_workspace(&mut rt, &mut app, &account(first));

        Ok(((rt, rx, dir), app))
    }

    fn listed(app: &App) -> TestResult<Vec<String>> {
        let crate::tui::overlay::Overlay::Workspaces(workspaces) = app.overlay() else {
            return Err("the workspaces are not open".into());
        };

        Ok(workspaces
            .rows
            .iter()
            .filter_map(|row| match row {
                accounts::WorkspaceRow::Account { key, .. } => Some(key.clone()),
                _ => None,
            })
            .collect())
    }

    #[tokio::test]
    async fn a_token_refreshed_for_a_workspace_left_behind_is_saved() -> TestResult {
        let ((mut rt, _rx, _dir), mut app) = in_workspaces(&["b", "a"])?;
        let credential = Credential::PersonalKey("refreshed".into());

        deliver(
            &mut rt,
            &mut app,
            Lane::Host,
            Message::TokenRefreshed {
                workspace_key: "a".into(),
                refreshed: account("a").credential,
                credential,
            },
        );

        assert!(stored(&rt).accounts.contains(&signed_in("a", "refreshed")));
        assert_eq!(app.session.active_workspace(), Some("b"));

        Ok(())
    }

    #[tokio::test]
    async fn a_login_added_elsewhere_is_listed_here_and_survives_the_next_save() -> TestResult {
        let ((mut rt, _rx, _dir), mut app) = in_workspaces(&["a"])?;
        elsewhere(&rt, |stored| stored.accounts.push(account("theirs")))?;
        let _ = accounts::open_picker(&mut app);

        persist_accounts(&mut rt, &mut app);
        persist_accounts(&mut rt, &mut app);

        assert_eq!(listed(&app)?, ["a", "theirs"]);
        assert_eq!(stored(&rt).accounts, [account("a"), account("theirs")]);

        Ok(())
    }

    fn removed_elsewhere(rt: &Runtime, key: &str) -> TestResult {
        crate::store::forget_workspace(&rt.state, &account(key).namespace());

        elsewhere(rt, |stored| {
            stored.accounts.retain(|kept| kept.workspace_key != key);
        })
    }

    fn readded(key: &str) -> Message {
        Message::AccountAdded {
            account: Box::new(account(key)),
            by: AddedBy::User,
        }
    }

    fn refreshed(key: &str, held: &str, secret: &str) -> Message {
        Message::TokenRefreshed {
            workspace_key: key.into(),
            refreshed: Credential::PersonalKey(held.into()),
            credential: Credential::PersonalKey(secret.into()),
        }
    }

    fn files_of(dir: &TempDir, key: &str) -> TestResult<Vec<String>> {
        let namespace = account(key).namespace();
        let mut found = std::fs::read_dir(dir.path())?
            .map(|entry| Ok(entry?.file_name().to_string_lossy().into_owned()))
            .collect::<std::io::Result<Vec<_>>>()?;
        found.retain(|name| name.contains(&namespace));
        found.sort();

        Ok(found)
    }

    fn save_a_setup_and_queue(rt: &mut Runtime, app: &mut App) -> TestResult {
        let setup = app.workspace.panels.setup().clone();
        run_effect(rt, Effect::Store(StoreCommand::SaveSetup(setup)));
        app.workspace
            .panels
            .memory_mut()
            .queue
            .push(issue("queued"));

        Ok(save_memory(app, rt)?)
    }

    #[tokio::test]
    async fn an_open_workspace_removed_elsewhere_stays_open_until_it_is_left() -> TestResult {
        use crate::tui::comments::{Compose, Editor};
        use crate::tui::overlay::Overlay;

        let ((mut rt, _rx, dir), mut app) = in_workspaces(&["a", "b"])?;
        save_a_setup_and_queue(&mut rt, &mut app)?;
        removed_elsewhere(&rt, "a")?;
        app.set_overlay(Overlay::Editor(Editor::seeded(
            crate::api::IssueId::from_raw("i"),
            crate::api::TeamId::from_raw("t"),
            Compose::Comment,
            "a long draft",
        )));

        for (held, secret) in [("k", "first"), ("first", "second")] {
            deliver(&mut rt, &mut app, Lane::Host, refreshed("a", held, secret));
            assert_eq!(stored(&rt).accounts, [account("b")]);
        }

        let problems = problems(&app);
        assert_eq!(problems.len(), 1, "{problems:?}");
        assert!(
            problems[0].contains(
                "a was removed in another running copy. It stays open here until you leave"
            ) && problems[0].contains("(1)"),
            "{problems:?}"
        );
        assert!(matches!(app.overlay(), Overlay::Editor(_)));
        assert_eq!(app.workspace.panels.memory().queue, [issue("queued")]);
        assert_eq!(app.session.active_workspace(), Some("a"));
        assert_eq!(
            app.session.active_origin(),
            Some(AccountOrigin::RemovedElsewhere)
        );
        assert_eq!(
            app.session.active_account(),
            Some(&signed_in("a", "second"))
        );
        assert!(rt.conn.is_some());

        switch_workspace(&mut rt, &mut app, &account("b"));

        assert_eq!(app.session.active_workspace(), Some("b"));
        assert!(app.session.account("a").is_none());
        assert_eq!(files_of(&dir, "a")?, Vec::<String>::new());

        Ok(())
    }

    #[tokio::test]
    async fn a_workspace_found_removed_only_on_leaving_leaves_no_files() -> TestResult {
        let ((mut rt, _rx, dir), mut app) = in_workspaces(&["a", "b"])?;
        removed_elsewhere(&rt, "a")?;
        save_a_setup_and_queue(&mut rt, &mut app)?;
        assert!(!files_of(&dir, "a")?.is_empty());

        forget_if_removed_elsewhere(&rt, &app)?;
        assert_eq!(files_of(&dir, "a")?, Vec::<String>::new(), "on quitting");

        save_a_setup_and_queue(&mut rt, &mut app)?;
        switch_workspace(&mut rt, &mut app, &account("b"));
        assert_eq!(files_of(&dir, "a")?, Vec::<String>::new(), "on switching");

        Ok(())
    }

    #[tokio::test]
    async fn a_login_that_was_never_written_keeps_its_files() -> TestResult {
        let ((mut rt, _rx, dir), mut app) = in_workspaces(&["b"])?;
        std::fs::write(dir.path().join("accounts.json"), r#"{"version":99}"#)?;
        deliver(&mut rt, &mut app, Lane::Host, readded("a"));
        save_a_setup_and_queue(&mut rt, &mut app)?;
        let kept = files_of(&dir, "a")?;

        forget_if_removed_elsewhere(&rt, &app)?;
        switch_workspace(&mut rt, &mut app, &account("b"));

        assert_eq!(kept.len(), 2, "{kept:?}");
        assert!(kept
            .iter()
            .all(|name| files_of(&dir, "a").is_ok_and(|files| files.contains(name))));

        Ok(())
    }

    #[tokio::test]
    async fn adding_the_open_workspace_again_brings_it_back_with_everything_in_use() -> TestResult {
        for noticed in [true, false] {
            let ((mut rt, _rx, _dir), mut app) = in_workspaces(&["a", "b"])?;
            save_a_setup_and_queue(&mut rt, &mut app)?;
            removed_elsewhere(&rt, "a")?;

            if noticed {
                persist_accounts(&mut rt, &mut app);
                crate::store::forget_workspace(&rt.state, &account("a").namespace());
            }
            deliver(&mut rt, &mut app, Lane::Host, readded("a"));
            save_due_memory(&mut app, &mut rt);

            assert_eq!(app.session.active_origin(), Some(AccountOrigin::Saved));
            assert_eq!(app.session.active_workspace(), Some("a"));
            assert!(stored(&rt).accounts.contains(&account("a")), "{noticed}");
            let namespace = account("a").namespace();
            assert_eq!(
                MemoryFile::open(&rt.state, &namespace).memory.queue,
                [issue("queued")]
            );
            assert!(SetupFile::open(&rt.state, &namespace).0.path().exists());
        }

        Ok(())
    }

    #[tokio::test]
    async fn a_workspace_added_again_here_is_saved_the_first_time() -> TestResult {
        let ((mut rt, _rx, _dir), mut app) = in_workspaces(&["b", "a"])?;
        removed_elsewhere(&rt, "a")?;

        deliver(&mut rt, &mut app, Lane::Host, readded("a"));

        assert_eq!(stored(&rt).accounts, [account("b"), account("a")]);
        assert_eq!(app.session.active_workspace(), Some("a"));
        assert_eq!(problems(&app), Vec::<String>::new());

        Ok(())
    }

    #[tokio::test]
    async fn a_workspace_added_again_elsewhere_is_saved_here_too() -> TestResult {
        let ((mut rt, _rx, dir), mut app) = in_workspaces(&["a", "b"])?;
        removed_elsewhere(&rt, "a")?;
        persist_accounts(&mut rt, &mut app);
        elsewhere(&rt, |stored| stored.accounts.push(signed_in("a", "newer")))?;
        save_a_setup_and_queue(&mut rt, &mut app)?;

        switch_workspace(&mut rt, &mut app, &account("b"));

        assert_eq!(app.session.account("a"), Some(&signed_in("a", "newer")));
        assert!(stored(&rt).accounts.contains(&signed_in("a", "newer")));
        assert!(!files_of(&dir, "a")?.is_empty());

        Ok(())
    }

    #[tokio::test]
    async fn checks_begun_as_a_removal_is_noticed_all_finish() -> TestResult {
        let ((mut rt, mut rx, _dir), mut app) = in_workspaces(&["a", "b"])?;
        removed_elsewhere(&rt, "a")?;
        app.set_overlay(crate::tui::overlay::Overlay::Workspaces(
            accounts::Workspaces::new(&app.session),
        ));

        persist_accounts(&mut rt, &mut app);
        assert_eq!(listed(&app)?, ["a", "b"]);
        assert!(app.session.checks_in_flight());
        while app.session.checks_in_flight() {
            let (lane, message) = tokio::time::timeout(Duration::from_secs(5), rx.recv())
                .await?
                .ok_or("a check reply")?;
            deliver(&mut rt, &mut app, lane, message);
        }

        assert_eq!(
            app.session.health("b"),
            accounts::Health::Checked(CheckOutcome::Reachable)
        );

        Ok(())
    }

    #[tokio::test]
    async fn switching_to_a_workspace_removed_elsewhere_opens_it_without_saving_it() -> TestResult {
        let ((mut rt, _rx, _dir), mut app) = in_workspaces(&["a", "b"])?;
        removed_elsewhere(&rt, "b")?;

        switch_workspace(&mut rt, &mut app, &account("b"));

        assert!(rt.conn.is_some());
        assert_eq!(
            app.session.active_origin(),
            Some(AccountOrigin::RemovedElsewhere)
        );
        assert_eq!(stored(&rt).accounts, [account("a")]);
        assert_eq!(problems(&app).len(), 1);

        Ok(())
    }

    #[tokio::test]
    async fn a_failed_refresh_takes_a_newer_sign_in_from_elsewhere() -> TestResult {
        let ((mut rt, _rx, _dir), mut app) = in_workspaces(&["a"])?;
        let failed = |secret: &str| Message::RefreshFailed {
            workspace_key: "a".into(),
            failed: Credential::PersonalKey(secret.into()),
        };
        elsewhere(&rt, |stored| {
            stored.accounts = vec![signed_in("a", "newer")]
        })?;
        app.session.begin_refresh(app.now);
        let generation = rt.generation;

        deliver(&mut rt, &mut app, Lane::Host, failed("k"));

        assert_eq!(app.session.auth(), accounts::AuthState::Authenticated);
        assert_eq!(app.session.active_account(), Some(&signed_in("a", "newer")));
        assert_ne!(rt.generation, generation);
        assert_eq!(problems(&app), Vec::<String>::new());

        deliver(&mut rt, &mut app, Lane::Host, failed("k"));
        assert_eq!(
            app.session.auth(),
            accounts::AuthState::Authenticated,
            "a late failure of the old sign-in says nothing of the new one"
        );

        deliver(&mut rt, &mut app, Lane::Host, failed("newer"));
        assert_eq!(app.session.auth(), accounts::AuthState::Unauthenticated);
        assert_eq!(problems(&app).len(), 1);

        Ok(())
    }

    #[tokio::test]
    async fn a_late_refresh_never_replaces_a_login_added_here_since() -> TestResult {
        let ((mut rt, _rx, _dir), mut app) = in_workspaces(&["a"])?;
        app.session.begin_refresh(app.now);
        deliver(
            &mut rt,
            &mut app,
            Lane::Host,
            Message::AccountAdded {
                account: Box::new(signed_in("a", "explicit")),
                by: AddedBy::User,
            },
        );

        deliver(&mut rt, &mut app, Lane::Host, refreshed("a", "k", "late"));

        assert_eq!(stored(&rt).accounts, [signed_in("a", "explicit")]);
        assert_eq!(
            app.session.active_account(),
            Some(&signed_in("a", "explicit"))
        );
        assert_eq!(app.session.auth(), accounts::AuthState::Authenticated);

        Ok(())
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn a_failed_refresh_never_goes_back_to_an_older_sign_in() -> TestResult {
        use std::os::unix::fs::PermissionsExt;

        let ((mut rt, _rx, dir), mut app) = in_workspaces(&["a"])?;
        let allow =
            |mode| std::fs::set_permissions(dir.path(), std::fs::Permissions::from_mode(mode));
        allow(0o500)?;
        deliver(&mut rt, &mut app, Lane::Host, refreshed("a", "k", "newer"));
        allow(0o700)?;
        app.session.begin_refresh(app.now);

        deliver(
            &mut rt,
            &mut app,
            Lane::Host,
            Message::RefreshFailed {
                workspace_key: "a".into(),
                failed: Credential::PersonalKey("newer".into()),
            },
        );

        assert_eq!(app.session.active_account(), Some(&signed_in("a", "newer")));
        assert_eq!(app.session.auth(), accounts::AuthState::Unauthenticated);

        Ok(())
    }

    #[tokio::test]
    async fn an_accounts_file_replaced_elsewhere_costs_no_login_queue_or_setup() -> TestResult {
        let ((mut rt, _rx, dir), mut app) = in_workspaces(&["a", "b"])?;
        save_a_setup_and_queue(&mut rt, &mut app)?;
        std::fs::write(dir.path().join("accounts.json"), "nope")?;
        elsewhere(&rt, |stored| stored.accounts.push(account("c")))?;

        forget_if_removed_elsewhere(&rt, &app)?;
        assert_eq!(files_of(&dir, "a")?.len(), 2);

        persist_accounts(&mut rt, &mut app);
        assert_eq!(
            stored(&rt).accounts,
            [account("c"), account("a"), account("b")]
        );
        assert_eq!(app.session.active_origin(), Some(AccountOrigin::Saved));
        assert_eq!(problems(&app), Vec::<String>::new());

        Ok(())
    }

    #[tokio::test]
    async fn a_sign_in_from_elsewhere_is_used_by_the_open_connection() -> TestResult {
        let ((mut rt, _rx, _dir), mut app) = in_workspaces(&["a"])?;
        elsewhere(&rt, |stored| {
            stored.accounts = vec![signed_in("a", "newer")]
        })?;
        let asked = Arc::new(std::sync::Mutex::new(Vec::new()));
        let seen = Arc::clone(&asked);
        rt.make_client = Arc::new(move |credential| {
            if let Ok(mut seen) = seen.lock() {
                seen.push(credential);
            }
            Arc::new(FixtureClient::sample())
        });

        app.session.expired();
        let generation = rt.generation;

        persist_accounts(&mut rt, &mut app);

        assert_eq!(app.session.auth(), accounts::AuthState::Authenticated);
        assert_ne!(rt.generation, generation);
        assert_eq!(
            asked.lock().map_err(|error| error.to_string())?.as_slice(),
            [Credential::PersonalKey("newer".into())]
        );
        assert_eq!(app.session.saved_accounts(), [signed_in("a", "newer")]);

        Ok(())
    }

    #[tokio::test]
    async fn adding_a_workspace_reports_an_accounts_problem_once_and_leaves_it_showing(
    ) -> TestResult {
        for (broken, said) in [
            ("nope", "couldn't be read"),
            (r#"{"version":99}"#, "couldn't be saved"),
        ] {
            let ((mut rt, _rx, dir), mut app) = in_workspaces(&["a"])?;
            std::fs::write(dir.path().join("accounts.json"), broken)?;

            deliver(
                &mut rt,
                &mut app,
                Lane::Host,
                Message::AccountAdded {
                    account: Box::new(account("b")),
                    by: AddedBy::User,
                },
            );

            let problems = problems(&app);
            assert_eq!(app.session.active_workspace(), Some("b"));
            assert_eq!(problems.len(), 1, "{problems:?}");
            assert!(
                problems[0].contains(said) && problems[0].contains("(1)"),
                "{problems:?}"
            );
            assert!(app
                .ui
                .status
                .as_ref()
                .is_some_and(|status| status.is_error()));
        }

        Ok(())
    }
}
