#[path = "support/items.rs"]
mod items;
mod support;

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use items::{base_issue, base_notification as notification};
use linear_tui::api::fixture::FixtureClient;
use linear_tui::api::prelude::*;
use linear_tui::api::{
    CommentId, Cursor, GroupBy, IssueId, IssueRef, IssueSummary, Label, LabelChange, LabelId,
    Order, OrderDirection, Page, Reaction, ReactionId, ReactionTarget, Rgb, SortBy, StateId,
    StateType, TeamId, Timestamp, UserId, ViewId,
};
use linear_tui::api::{Credential, ImageFetchError, ImageUrl, IssueUpdate, OAuthToken, Priority};
use linear_tui::store::Account;
use linear_tui::tui::accounts::{
    AccountOrigin, AddedBy, AuthState, CheckOutcome, WorkspaceRow, CHECK_TTL_SECS,
};
use linear_tui::tui::app::{Activity, App, RECENT_CAP};
use linear_tui::tui::cache::{CacheStatus, Remote};
use linear_tui::tui::comments::Compose;
use linear_tui::tui::event::Redraw;
use linear_tui::tui::feed::{Feed, FeedKey, FeedRequest};
use linear_tui::tui::focus::{Direction, Face, Focus, Reveal};
use linear_tui::tui::issue_edit::{LabelResults, Labels, PickerKind};
use linear_tui::tui::message::{
    ApiCommand, Commands, Effect, Effects, FailureTarget, FeedPayload, ImageCommand, ImageFailure,
    Message, PlatformCommand, RequestError, RuntimeCommand, StoreCommand,
};
use linear_tui::tui::overlay::{InputPurpose, Overlay};
use linear_tui::tui::panels::{Query, Source};
use linear_tui::tui::problems::Remedy;
use linear_tui::tui::render::Pane;
use linear_tui::tui::render_to_string;
use linear_tui::tui::status::Status;
use linear_tui::tui::update::{apply as apply_all, handle_key as handle_key_all, tick};
use support::sign_in;

fn upload(path: &str) -> TestResult<ImageUrl> {
    ImageUrl::parse(&format!("https://uploads.linear.app/{path}"))
        .ok_or_else(|| format!("{path} is not a valid upload url").into())
}

fn press(code: KeyCode) -> KeyEvent {
    KeyEvent::new(code, KeyModifiers::NONE)
}

fn ctrl(c: char) -> KeyEvent {
    KeyEvent::new(KeyCode::Char(c), KeyModifiers::CONTROL)
}

type TestResult<T = ()> = Result<T, Box<dyn std::error::Error>>;

fn only(commands: Commands) -> TestResult<Option<Effect>> {
    match commands {
        Commands::Effects(effects) => {
            let mut iter = effects.into_iter();
            let first = iter.next();
            assert!(
                iter.next().is_none(),
                "expected at most one effect in the step"
            );

            Ok(first)
        }
        Commands::Runtime(command) => {
            Err(format!("expected effects, got a runtime step {command:?}").into())
        }
    }
}

fn effects(commands: Commands) -> TestResult<Effects> {
    match commands {
        Commands::Effects(effects) => Ok(effects),
        Commands::Runtime(command) => {
            Err(format!("expected effects, got a runtime step {command:?}").into())
        }
    }
}

fn handle_key(app: &mut App, key: KeyEvent) -> TestResult<Option<Effect>> {
    only(handle_key_all(app, key))
}

fn apply(app: &mut App, message: Message) -> TestResult<Option<Effect>> {
    only(apply_all(app, message))
}

fn edit(app: &mut App, field: char) -> TestResult<Option<Effect>> {
    handle_key(app, press(KeyCode::Char('e')))?;
    handle_key(app, press(KeyCode::Char(field)))
}

fn signed_in() -> App {
    let mut app = App::new();
    sign_in(&mut app);

    app
}

fn scroll_line(app: &App) -> TestResult<usize> {
    Ok(app
        .ui
        .reading
        .ticket
        .line()
        .ok_or("a resolved ticket scroll line")?)
}

#[test]
fn w_opens_the_workspace_selector() -> TestResult {
    let mut app = App::new();

    handle_key(&mut app, press(KeyCode::Char('w')))?;

    assert!(matches!(app.overlay(), Overlay::Workspaces(_)));

    Ok(())
}

#[test]
fn adding_a_key_requests_account_validation() -> TestResult {
    let mut app = App::new();

    handle_key(&mut app, press(KeyCode::Char('w')))?;
    // rows: browser, key, env var. Step past browser to "Add with an API key".
    handle_key(&mut app, press(KeyCode::Char('j')))?;
    handle_key(&mut app, press(KeyCode::Enter))?;
    assert_eq!(
        app.input().map(|input| input.purpose.clone()),
        Some(InputPurpose::AddWorkspaceKey)
    );

    handle_key(&mut app, press(KeyCode::Char('k')))?;
    let command = handle_key_all(&mut app, press(KeyCode::Enter));
    match command {
        Commands::Runtime(RuntimeCommand::AddAccount { credential, by }) => {
            assert_eq!(credential, Credential::PersonalKey("k".into()));
            assert_eq!(by, AddedBy::User);
        }
        other => return Err(format!("expected AddAccount, got {other:?}").into()),
    }

    Ok(())
}

#[test]
fn account_added_is_stored_and_switched_to() -> TestResult {
    let mut app = App::new();
    let account = Account {
        workspace_key: "acme".into(),
        org_name: "Acme".into(),
        credential: Credential::PersonalKey("k".into()),
    };

    let command = apply_all(
        &mut app,
        Message::AccountAdded {
            account: Box::new(account),
            by: AddedBy::User,
        },
    );

    assert!(app
        .session
        .saved_accounts()
        .iter()
        .any(|account| account.workspace_key == "acme"));
    match command {
        Commands::Runtime(RuntimeCommand::OpenAddedWorkspace(account)) => {
            assert_eq!(account.workspace_key, "acme")
        }
        other => return Err(format!("expected OpenAddedWorkspace, got {other:?}").into()),
    }

    Ok(())
}

fn account(key: &str, name: &str) -> Account {
    Account {
        workspace_key: key.into(),
        org_name: name.into(),
        credential: Credential::PersonalKey("k".into()),
    }
}

fn two_saved_accounts() -> App {
    let mut app = App::new();
    app.session.upsert_account(account("acme", "Acme"));
    app.session.upsert_account(account("globex", "Globex"));
    assert!(app.session.activate("acme"));

    app
}

fn workspace_names(app: &App) -> Vec<String> {
    match app.overlay() {
        Overlay::Workspaces(workspaces) => workspaces
            .rows
            .iter()
            .filter_map(|row| match row {
                WorkspaceRow::Account { name, .. } => Some(name.clone()),
                WorkspaceRow::AddBrowser | WorkspaceRow::AddKey | WorkspaceRow::AddEnvVar => None,
            })
            .collect(),
        _ => Vec::new(),
    }
}

fn unauthorised(summary: &str) -> Message {
    Message::Failed {
        target: FailureTarget::Session,
        error: RequestError::Unauthorised(summary.into()),
    }
}

#[test]
fn a_command_line_account_is_switched_to_but_never_saved() -> TestResult {
    let mut app = two_saved_accounts();

    let command = apply_all(
        &mut app,
        Message::AccountAdded {
            account: Box::new(account("scratch", "Scratch")),
            by: AddedBy::CommandLine,
        },
    );

    assert!(
        app.session
            .saved_accounts()
            .iter()
            .all(|account| account.workspace_key != "scratch"),
        "an --api-key account must not reach the saved list"
    );
    assert!(matches!(
        command,
        Commands::Runtime(RuntimeCommand::OpenAddedWorkspace(ref account)) if account.workspace_key == "scratch"
    ));

    assert!(app.session.activate("scratch"));
    assert_eq!(
        app.session.active_origin(),
        Some(AccountOrigin::CommandLine)
    );
    assert_eq!(app.session.saved_active(), None);

    handle_key_all(&mut app, press(KeyCode::Char('w')));
    assert_eq!(workspace_names(&app), vec!["Scratch", "Acme", "Globex"]);

    Ok(())
}

#[test]
fn switching_away_from_the_command_line_account_and_back_is_possible() -> TestResult {
    let mut app = two_saved_accounts();
    app.session
        .add_command_line_account(account("scratch", "Scratch"));
    assert!(app.session.activate("scratch"));

    handle_key_all(&mut app, press(KeyCode::Char('w')));
    handle_key_all(&mut app, press(KeyCode::Char('j')));
    let command = handle_key_all(&mut app, press(KeyCode::Enter));

    assert!(matches!(
        command,
        Commands::Runtime(RuntimeCommand::SwitchWorkspace(ref account)) if account.workspace_key == "acme"
    ));
    assert!(app.session.activate("acme"));

    handle_key_all(&mut app, press(KeyCode::Char('w')));
    handle_key_all(&mut app, press(KeyCode::Char('k')));
    let command = handle_key_all(&mut app, press(KeyCode::Enter));

    assert!(matches!(
        command,
        Commands::Runtime(RuntimeCommand::SwitchWorkspace(ref account)) if account.workspace_key == "scratch"
    ));

    Ok(())
}

#[test]
fn a_command_line_account_covers_a_saved_one_for_the_same_workspace() {
    let mut app = two_saved_accounts();
    app.session
        .add_command_line_account(account("acme", "Acme"));

    let listed: Vec<(AccountOrigin, String)> = app
        .session
        .logins()
        .map(|login| (login.origin(), login.account().workspace_key.clone()))
        .collect();

    assert_eq!(
        listed,
        vec![
            (AccountOrigin::CommandLine, "acme".to_string()),
            (AccountOrigin::Saved, "globex".to_string()),
        ]
    );
    assert_eq!(
        app.session.saved_accounts().len(),
        2,
        "the covered saved account stays on disk"
    );
}

fn checked_keys(commands: Commands) -> TestResult<Vec<String>> {
    Ok(effects(commands)?
        .into_iter()
        .filter_map(|effect| match effect {
            Effect::CheckAccount(account) => Some(account.workspace_key),
            Effect::Api(_)
            | Effect::Store(_)
            | Effect::Platform(_)
            | Effect::LoadPullRequest(_)
            | Effect::Image(_) => None,
        })
        .collect())
}

#[test]
fn opening_the_picker_checks_every_inactive_account() -> TestResult {
    let mut app = two_saved_accounts();
    app.session
        .add_command_line_account(account("scratch", "Scratch"));

    let checked = checked_keys(handle_key_all(&mut app, press(KeyCode::Char('w'))))?;

    assert_eq!(checked, vec!["scratch", "globex"]);
    assert_eq!(app.activity(), Some(Activity::AccountChecks));

    Ok(())
}

#[test]
fn account_checks_are_cached_between_openings() -> TestResult {
    let mut app = two_saved_accounts();

    handle_key_all(&mut app, press(KeyCode::Char('w')));
    handle_key_all(&mut app, press(KeyCode::Esc));
    let while_in_flight = checked_keys(handle_key_all(&mut app, press(KeyCode::Char('w'))))?;
    assert!(
        while_in_flight.is_empty(),
        "a check already in flight is not repeated"
    );

    apply_all(
        &mut app,
        Message::AccountChecked {
            workspace_key: "globex".into(),
            credential: Credential::PersonalKey("k".into()),
            outcome: CheckOutcome::Rejected,
        },
    );
    handle_key_all(&mut app, press(KeyCode::Esc));
    let fresh = checked_keys(handle_key_all(&mut app, press(KeyCode::Char('w'))))?;
    assert!(fresh.is_empty(), "a fresh result is served from the cache");
    assert_eq!(app.activity(), None);

    handle_key_all(&mut app, press(KeyCode::Esc));
    app.now = Timestamp::from_epoch(app.now.epoch() + CHECK_TTL_SECS);
    let expired = checked_keys(handle_key_all(&mut app, press(KeyCode::Char('w'))))?;
    assert_eq!(expired, vec!["globex"]);

    Ok(())
}

#[test]
fn removing_a_workspace_asks_first_then_forgets_it() -> TestResult {
    let mut app = two_saved_accounts();

    handle_key_all(&mut app, press(KeyCode::Char('w')));
    handle_key_all(&mut app, press(KeyCode::Char('j')));
    let first = handle_key_all(&mut app, press(KeyCode::Char('d')));

    assert!(first.is_empty(), "d only asks, it does not remove");
    assert_eq!(app.session.saved_accounts().len(), 2);

    let command = handle_key_all(&mut app, press(KeyCode::Char('y')));

    match command {
        Commands::Runtime(RuntimeCommand::ForgetAccount {
            account,
            was_active,
        }) => {
            assert_eq!(account.workspace_key, "globex");
            assert!(!was_active);
        }
        other => return Err(format!("expected ForgetAccount, got {other:?}").into()),
    }

    assert_eq!(workspace_names(&app), vec!["Acme"]);
    assert_eq!(app.session.active_workspace(), Some("acme"));
    assert_eq!(app.ui.status, Some(Status::WorkspaceRemoved));

    Ok(())
}

#[test]
fn removing_the_active_workspace_disconnects_it() -> TestResult {
    let mut app = two_saved_accounts();

    handle_key_all(&mut app, press(KeyCode::Char('w')));
    handle_key_all(&mut app, press(KeyCode::Char('d')));
    let command = handle_key_all(&mut app, press(KeyCode::Char('y')));

    assert!(matches!(
        command,
        Commands::Runtime(RuntimeCommand::ForgetAccount {
            was_active: true,
            ..
        })
    ));
    assert_eq!(app.session.active_workspace(), None);

    Ok(())
}

#[test]
fn keeping_a_workspace_backs_out_of_the_removal() -> TestResult {
    let mut app = two_saved_accounts();

    handle_key_all(&mut app, press(KeyCode::Char('w')));
    handle_key_all(&mut app, press(KeyCode::Char('d')));
    handle_key_all(&mut app, press(KeyCode::Char('n')));

    assert_eq!(app.session.saved_accounts().len(), 2);
    assert!(matches!(
        app.overlay(),
        Overlay::Workspaces(workspaces) if workspaces.removing().is_none()
    ));

    Ok(())
}

#[test]
fn the_command_line_account_cannot_be_removed() -> TestResult {
    let mut app = two_saved_accounts();
    app.session
        .add_command_line_account(account("scratch", "Scratch"));

    handle_key_all(&mut app, press(KeyCode::Char('w')));
    handle_key_all(&mut app, press(KeyCode::Char('k')));
    handle_key_all(&mut app, press(KeyCode::Char('d')));

    assert_eq!(app.ui.status, Some(Status::NotSaved));
    assert!(matches!(
        app.overlay(),
        Overlay::Workspaces(workspaces) if workspaces.removing().is_none()
    ));
    assert_eq!(
        app.session
            .account("scratch")
            .map(|account| account.org_name.as_str()),
        Some("Scratch")
    );

    Ok(())
}

#[test]
fn a_rejected_key_is_logged_as_a_fixable_problem() -> TestResult {
    let mut app = two_saved_accounts();

    apply(&mut app, unauthorised("Linear rejected the API key"))?;

    assert_eq!(app.session.auth(), AuthState::Unauthenticated);
    let problem = app.ui.problems.latest().ok_or("a logged problem")?;
    assert_eq!(problem.headline(), "Acme: Linear rejected the API key");
    assert_eq!(problem.remedy(), Remedy::Workspaces);
    assert_eq!(app.ui.problems.unread(), 1);

    Ok(())
}

#[test]
fn a_burst_of_identical_rejections_collapses_into_one_problem() -> TestResult {
    let mut app = two_saved_accounts();

    for _ in 0..4 {
        apply(&mut app, unauthorised("Linear rejected the API key"))?;
    }

    assert_eq!(app.ui.problems.len(), 1);
    assert_eq!(
        app.ui.problems.latest().map(|p| p.occurrences().count()),
        Some(4)
    );

    Ok(())
}

#[test]
fn a_rejection_that_triggers_a_token_refresh_is_not_logged() -> TestResult {
    let mut app = App::new();
    app.session.upsert_account(Account {
        workspace_key: "ws".into(),
        org_name: "Test".into(),
        credential: Credential::OAuth(OAuthToken::new(
            "access".into(),
            Some("refresh".into()),
            None,
        )),
    });
    assert!(app.session.activate("ws"));

    let command = apply_all(
        &mut app,
        unauthorised("Linear rejected the browser sign-in"),
    );

    assert!(matches!(
        command,
        Commands::Runtime(RuntimeCommand::RefreshToken { .. })
    ));
    assert!(
        app.ui.problems.is_empty(),
        "a self-healing refresh is not a problem"
    );

    Ok(())
}

#[test]
fn opening_problems_marks_them_read_and_enter_offers_workspaces() -> TestResult {
    let mut app = two_saved_accounts();
    apply(&mut app, unauthorised("Linear rejected the API key"))?;

    handle_key_all(&mut app, press(KeyCode::Char('!')));

    assert!(matches!(app.overlay(), Overlay::Problems(_)));
    assert_eq!(app.ui.problems.unread(), 0);

    handle_key_all(&mut app, press(KeyCode::Enter));

    assert!(matches!(app.overlay(), Overlay::Workspaces(_)));
    assert!(
        app.ui.problems.is_empty(),
        "acting on a problem resolves it"
    );

    Ok(())
}

#[test]
fn dismissing_a_problem_removes_only_that_one() -> TestResult {
    let mut app = two_saved_accounts();
    apply(&mut app, unauthorised("Linear rejected the API key"))?;
    apply(
        &mut app,
        Message::Failed {
            target: FailureTarget::Teams,
            error: RequestError::Other("Couldn't reach Linear".into()),
        },
    )?;

    handle_key_all(&mut app, press(KeyCode::Char('!')));
    handle_key_all(&mut app, press(KeyCode::Char('j')));
    handle_key_all(&mut app, press(KeyCode::Char('d')));

    let remaining: Vec<String> = app
        .ui
        .problems
        .entries()
        .iter()
        .map(|problem| problem.report().summary.clone())
        .collect();
    assert_eq!(remaining, vec!["Couldn't reach Linear"]);
    assert!(matches!(
        app.overlay(),
        Overlay::Problems(view) if view.state.selected() == Some(0)
    ));

    Ok(())
}

#[test]
fn enter_on_a_problem_without_a_fix_keeps_it() -> TestResult {
    let mut app = two_saved_accounts();
    apply(
        &mut app,
        Message::Failed {
            target: FailureTarget::Teams,
            error: RequestError::Other("Couldn't reach Linear".into()),
        },
    )?;

    handle_key_all(&mut app, press(KeyCode::Char('!')));
    handle_key_all(&mut app, press(KeyCode::Enter));

    assert_eq!(app.ui.problems.len(), 1);
    assert!(matches!(app.overlay(), Overlay::Problems(_)));

    Ok(())
}

#[test]
fn copying_a_problem_puts_its_detail_on_the_clipboard() -> TestResult {
    let mut app = two_saved_accounts();
    apply(
        &mut app,
        Message::Failed {
            target: FailureTarget::Teams,
            error: RequestError::Other(
                linear_tui::tui::problems::Report::new("Couldn't reach Linear")
                    .with_detail("connection refused"),
            ),
        },
    )?;

    handle_key_all(&mut app, press(KeyCode::Char('!')));
    let effect = handle_key(&mut app, press(KeyCode::Char('y')))?;

    match effect {
        Some(Effect::Platform(PlatformCommand::CopyToClipboard(text))) => {
            assert_eq!(text, "Acme: Couldn't reach Linear\n\nconnection refused");
        }
        other => return Err(format!("expected a clipboard copy, got {other:?}").into()),
    }

    Ok(())
}

#[test]
fn clearing_problems_empties_the_log() -> TestResult {
    let mut app = two_saved_accounts();
    apply(&mut app, unauthorised("Linear rejected the API key"))?;

    handle_key_all(&mut app, press(KeyCode::Char('!')));
    handle_key_all(&mut app, press(KeyCode::Char('c')));

    assert!(app.ui.problems.is_empty());
    assert!(matches!(app.overlay(), Overlay::Problems(_)));

    Ok(())
}

#[test]
fn a_failed_add_opens_the_picker_when_nothing_is_connected() -> TestResult {
    let mut app = App::new();

    apply(
        &mut app,
        Message::Failed {
            target: FailureTarget::AddAccount(AddedBy::User),
            error: RequestError::Unauthorised("Linear rejected the API key".into()),
        },
    )?;

    let problem = app.ui.problems.latest().ok_or("a logged problem")?;
    assert_eq!(
        problem.headline(),
        "Couldn't add workspace: Linear rejected the API key"
    );
    assert!(matches!(app.overlay(), Overlay::Workspaces(_)));
    assert_eq!(app.session.auth(), AuthState::Unauthenticated);

    Ok(())
}

#[test]
fn a_rejected_command_line_key_says_so() -> TestResult {
    let mut app = App::new();

    apply(
        &mut app,
        Message::Failed {
            target: FailureTarget::AddAccount(AddedBy::CommandLine),
            error: RequestError::Unauthorised("Linear rejected the API key".into()),
        },
    )?;

    assert_eq!(
        app.ui.problems.latest().map(|problem| problem.headline()),
        Some("Couldn't connect with --api-key: Linear rejected the API key".to_string())
    );

    Ok(())
}

#[test]
fn a_failed_add_does_not_expire_the_connected_workspace() -> TestResult {
    let mut app = two_saved_accounts();

    apply(
        &mut app,
        Message::Failed {
            target: FailureTarget::AddAccount(AddedBy::User),
            error: RequestError::Unauthorised("Linear rejected the API key".into()),
        },
    )?;

    assert_eq!(app.session.auth(), AuthState::Authenticated);
    assert!(matches!(app.overlay(), Overlay::None));

    Ok(())
}

#[test]
fn tick_is_idle_when_nothing_loads_or_expires() {
    let mut app = App::new();
    let now = app.now;

    assert_eq!(tick(&mut app, now), Redraw::Skipped);
}

#[test]
fn tick_advances_the_spinner_while_loading() {
    let mut app = list_app_with_issue();
    enter(&mut app);
    app.workspace.begin_detail();

    let before = app.ui.spinner.glyph();
    let now = app.now;

    assert_eq!(tick(&mut app, now), Redraw::Needed);
    assert_ne!(app.ui.spinner.glyph(), before);
}

#[test]
fn tick_redraws_when_a_timestamp_comes_due() {
    let mut app = App::new();
    app.now = Timestamp::from_epoch(30);
    app.workspace.inbox = Feed::ready(Page::single(vec![notification("n1", 0)]), app.now);

    assert_eq!(tick(&mut app, Timestamp::from_epoch(59)), Redraw::Skipped);
    assert_eq!(tick(&mut app, Timestamp::from_epoch(60)), Redraw::Needed);
}

#[tokio::test]
async fn in_progress_filter_returns_only_started() -> TestResult {
    let client = FixtureClient::sample();
    let page = client
        .issues(&filter("assignee:me type:started")?, None)
        .await?;
    assert_eq!(page.items.len(), 3);
    assert!(page
        .items
        .iter()
        .all(|i| i.state.state_type == linear_tui::api::StateType::Started));

    Ok(())
}

#[test]
fn a_failed_view_issues_fetch_is_recorded_and_can_be_retried() -> TestResult {
    let mut app = saved_view_app()?;

    apply(
        &mut app,
        Message::Failed {
            target: FailureTarget::Feed(FeedKey::View(ViewId::from_raw("v1"))),
            error: RequestError::Other("boom".into()),
        },
    )?;

    assert!(matches!(
        app.workspace
            .feeds
            .get(&FeedKey::View(ViewId::from_raw("v1")))
            .map(|feed| feed.status()),
        Some(CacheStatus::Failed(_))
    ));
    assert!(matches!(app.ui.status, Some(Status::Error(_))));

    // r on the open view refetches rather than leaving a permanent spinner
    let command = handle_key(&mut app, press(KeyCode::Char('r')))?;
    match command {
        Some(Effect::Api(ApiCommand::LoadFeed {
            key: FeedKey::View(id),
            ..
        })) if id.as_str() == "v1" => {}
        other => return Err(format!("expected a retry for v1, got {other:?}").into()),
    }

    Ok(())
}

#[tokio::test]
async fn the_fixture_serves_distinct_issues_per_view() -> TestResult {
    let client = FixtureClient::sample();

    let urgent = client
        .custom_view_issues(&ViewId::from_raw("v_urgent"), None)
        .await?
        .page
        .items;
    let oven = client
        .custom_view_issues(&ViewId::from_raw("v_oven"), None)
        .await?
        .page
        .items;

    assert_ne!(urgent.len(), oven.len());
    assert!(oven
        .iter()
        .all(|issue| issue.id.as_str() == "i1" || issue.id.as_str() == "i3"));

    Ok(())
}

#[test]
fn merging_recent_history_stays_within_the_cap() -> TestResult {
    let mut app = App::new();

    app.record_recent(sample_issue("live", "DAN-0"));

    let loaded: Vec<IssueSummary> = (0..RECENT_CAP + 10)
        .map(|n| sample_issue(&format!("i{n}"), &format!("DAN-{n}")))
        .collect();

    apply(&mut app, Message::RecentLoaded(loaded))?;

    assert_eq!(app.workspace.recently_viewed.len(), RECENT_CAP);
    assert_eq!(
        app.workspace
            .recently_viewed
            .first()
            .ok_or("recently viewed is empty")?
            .identifier,
        "DAN-0"
    );

    Ok(())
}

#[test]
fn clearing_recently_viewed_confirms_first() -> TestResult {
    let mut app = App::new();
    app.record_recent(sample_issue("i1", "DAN-1"));
    handle_key(&mut app, ctrl('o'))?;
    assert_eq!(app.here().show, Source::Recent);

    handle_key(&mut app, press(KeyCode::Char('x')))?;
    assert!(app.confirm().is_some());

    let command = handle_key(&mut app, press(KeyCode::Char('y')))?;
    match command {
        Some(Effect::Store(StoreCommand::ClearRecent)) => {}
        other => return Err(format!("expected ClearRecent, got {other:?}").into()),
    }

    apply(&mut app, Message::RecentCleared)?;
    assert!(app.workspace.recently_viewed.is_empty());
    assert!(
        app.activity().is_none(),
        "confirming a non-fetch command must not leave the view spinner stuck"
    );

    Ok(())
}

#[test]
fn react_in_reading_targets_the_issue() -> TestResult {
    let mut app = detail_app();

    handle_key(&mut app, press(KeyCode::Char('+')))?;

    match app.overlay() {
        Overlay::Reactions(reactions) => {
            assert_eq!(
                reactions.target,
                ReactionTarget::Issue(IssueId::from_raw("i1"))
            );
        }
        _ => return Err("expected the reactions overlay".into()),
    }

    Ok(())
}

#[test]
fn react_in_comments_targets_the_selected_comment() -> TestResult {
    let mut app = detail_app_with_comments()?;
    handle_key(&mut app, press(KeyCode::Char('m')))?;

    handle_key(&mut app, press(KeyCode::Char('+')))?;

    match app.overlay() {
        Overlay::Reactions(reactions) => {
            assert_eq!(
                reactions.target,
                ReactionTarget::Comment(CommentId::from_raw("c1"))
            );
        }
        _ => return Err("expected the reactions overlay".into()),
    }

    Ok(())
}

#[test]
fn toggling_reactions_deletes_your_own_and_creates_a_new_one() -> TestResult {
    let mut app = list_app_with_issue();
    enter(&mut app);
    let mut detail = sample_detail("i1", "DAN2-7");
    detail.reactions = vec![Reaction {
        id: ReactionId::from_raw("rx"),
        emoji: "+1".into(),
        mine: true,
    }];
    app.workspace.set_detail(detail, app.now);

    // Open, step up into the Current row (your +1), toggle it off.
    handle_key(&mut app, press(KeyCode::Char('+')))?;
    handle_key(&mut app, press(KeyCode::Char('k')))?;
    let deleted = handle_key(&mut app, press(KeyCode::Enter))?;
    match deleted {
        Some(Effect::Api(ApiCommand::DeleteReaction {
            reaction_id,
            issue_id,
        })) => {
            assert_eq!(reaction_id.as_str(), "rx");
            assert_eq!(issue_id.as_str(), "i1");
        }
        other => return Err(format!("expected DeleteReaction, got {other:?}").into()),
    }

    // Reopen: the highlight starts on the first Add item (heart), toggle it on.
    handle_key(&mut app, press(KeyCode::Char('+')))?;
    let created = handle_key(&mut app, press(KeyCode::Enter))?;
    match created {
        Some(Effect::Api(ApiCommand::CreateReaction {
            target,
            emoji,
            issue_id,
        })) => {
            assert_eq!(target, ReactionTarget::Issue(IssueId::from_raw("i1")));
            assert_eq!(emoji, "heart");
            assert_eq!(issue_id.as_str(), "i1");
        }
        other => return Err(format!("expected CreateReaction, got {other:?}").into()),
    }

    Ok(())
}

#[test]
fn a_custom_reaction_you_made_is_removable_from_the_current_section() -> TestResult {
    let mut app = list_app_with_issue();
    enter(&mut app);
    let mut detail = sample_detail("i1", "DAN2-7");
    detail.reactions = vec![Reaction {
        id: ReactionId::from_raw("re"),
        emoji: "eggplant".into(),
        mine: true,
    }];
    app.workspace.set_detail(detail, app.now);

    // The custom reaction sits in the Current row: step up, toggle it off.
    handle_key(&mut app, press(KeyCode::Char('+')))?;
    handle_key(&mut app, press(KeyCode::Char('k')))?;
    let removed = handle_key(&mut app, press(KeyCode::Enter))?;
    match removed {
        Some(Effect::Api(ApiCommand::DeleteReaction { reaction_id, .. })) => {
            assert_eq!(reaction_id.as_str(), "re")
        }
        other => {
            return Err(
                format!("expected DeleteReaction for the custom reaction, got {other:?}").into(),
            )
        }
    }

    Ok(())
}

#[test]
fn custom_reaction_routes_through_the_input_overlay() -> TestResult {
    let mut app = detail_app();

    handle_key(&mut app, press(KeyCode::Char('+')))?;
    handle_key(&mut app, press(KeyCode::Char('c')))?;

    match app.overlay() {
        Overlay::Input(input) => assert_eq!(
            input.purpose,
            InputPurpose::CustomReaction {
                issue_id: IssueId::from_raw("i1"),
                target: ReactionTarget::Issue(IssueId::from_raw("i1"))
            }
        ),
        _ => return Err("expected the input overlay".into()),
    }

    handle_key(&mut app, press(KeyCode::Char('🚀')))?;
    let command = handle_key(&mut app, press(KeyCode::Enter))?;
    match command {
        Some(Effect::Api(ApiCommand::CreateReaction { emoji, .. })) => assert_eq!(emoji, "🚀"),
        other => return Err(format!("expected CreateReaction, got {other:?}").into()),
    }

    Ok(())
}

#[test]
fn a_reaction_for_a_stale_issue_reports_rather_than_swallowing() -> TestResult {
    let mut app = detail_app();
    handle_key(&mut app, press(KeyCode::Char('+')))?;

    // The detail pane moves on to another issue while the overlay is open.
    app.workspace
        .set_detail(sample_detail("i2", "DAN-2"), app.now);
    app.workspace.show(Some(IssueId::from_raw("i2")));

    let command = handle_key(&mut app, press(KeyCode::Enter))?;

    assert!(command.is_none(), "a mismatched target must not fire");
    assert_eq!(app.ui.status, Some(Status::NeedHighlightedIssue));

    Ok(())
}

#[test]
fn reaction_toggled_reloads_the_detail() -> TestResult {
    let mut app = detail_app();

    let command = apply(
        &mut app,
        Message::ReactionToggled {
            id: IssueId::from_raw("i1"),
        },
    )?;
    match command {
        Some(Effect::Api(ApiCommand::LoadDetail { target, reveal })) => {
            assert_eq!(target.as_str(), "i1");
            assert_eq!(reveal, Reveal::Keep);
        }
        other => return Err(format!("expected LoadDetail, got {other:?}").into()),
    }
    assert!(app.workspace.detail().in_flight());

    Ok(())
}

#[test]
fn reveal_keep_preserves_the_comment_selection() -> TestResult {
    let mut app = detail_app_with_comments()?;
    handle_key(&mut app, press(KeyCode::Char('m')))?;
    app.reveal_focused(Some(2));

    let detail = app.workspace.detail().value().cloned().ok_or("detail")?;
    apply(
        &mut app,
        Message::DetailLoaded {
            detail: Box::new(detail),
            reveal: Reveal::Keep,
        },
    )?;

    assert_eq!(app.comment_cursor(), Some(2));

    Ok(())
}

#[test]
fn a_fresh_cached_view_is_not_refetched() -> TestResult {
    let mut app = App::new();
    let cycle = filter("assignee:me cycle:current")?;
    app.workspace.feeds.insert(
        FeedKey::Issues(cycle),
        Feed::ready(Page::single(vec![sample_issue("i1", "DAN-1")]), app.now),
    );

    let command = handle_key(&mut app, press(KeyCode::Char(']')))?;

    assert!(command.is_none(), "a fresh cached feed must not refetch");
    assert_eq!(app.workspace.issues_in(&app.here().show).len(), 1);

    Ok(())
}

#[test]
fn a_stale_cached_view_revalidates_but_keeps_its_rows() -> TestResult {
    let mut app = App::new();
    let cycle = filter("assignee:me cycle:current")?;
    app.workspace.feeds.insert(
        FeedKey::Issues(cycle),
        Feed::ready(
            Page::single(vec![sample_issue("i1", "DAN-1")]),
            Timestamp::from_epoch(0),
        ),
    );
    app.now = Timestamp::from_epoch(5 * 60);

    let command = handle_key(&mut app, press(KeyCode::Char(']')))?;

    assert!(matches!(
        command,
        Some(Effect::Api(ApiCommand::LoadFeed {
            request: FeedRequest::Refresh,
            ..
        }))
    ));
    assert_eq!(app.workspace.issues_in(&app.here().show).len(), 1);

    Ok(())
}

#[test]
fn a_cold_cached_view_busts_and_full_loads() -> TestResult {
    let mut app = App::new();
    let cycle = filter("assignee:me cycle:current")?;
    app.workspace.feeds.insert(
        FeedKey::Issues(cycle),
        Feed::ready(
            Page::single(vec![sample_issue("i1", "DAN-1")]),
            Timestamp::from_epoch(0),
        ),
    );
    app.now = Timestamp::from_epoch(8 * 24 * 60 * 60);

    let command = handle_key(&mut app, press(KeyCode::Char(']')))?;

    assert!(matches!(
        command,
        Some(Effect::Api(ApiCommand::LoadFeed {
            request: FeedRequest::Refresh,
            ..
        }))
    ));
    assert!(
        app.workspace.issues_in(&app.here().show).is_empty(),
        "a cold feed must clear its stale rows rather than flash them"
    );

    Ok(())
}

#[test]
fn scrolling_near_the_end_loads_the_next_page() -> TestResult {
    let mut app = App::new();
    let key = active_key(&app).ok_or("no active feed")?;
    let items: Vec<_> = (0..12)
        .map(|n| sample_issue(&format!("i{n}"), &format!("DAN-{n}")))
        .collect();
    app.workspace.feeds.insert(
        key,
        Feed::ready(
            Page {
                items,
                next: Some(Cursor("cursor-1".into())),
            },
            app.now,
        ),
    );
    app.reveal_focused(Some(5));

    let command = handle_key(&mut app, press(KeyCode::Char('j')))?;

    match command {
        Some(Effect::Api(ApiCommand::LoadFeed {
            key: FeedKey::Issues(_),
            request: FeedRequest::LoadMore { after },
        })) if after == Cursor("cursor-1".into()) => {}
        other => {
            return Err(format!("expected a LoadMore for the next page, got {other:?}").into())
        }
    }

    Ok(())
}

#[test]
fn jumping_to_the_bottom_of_a_truncated_feed_loads_the_next_page() -> TestResult {
    let mut app = App::new();
    let key = active_key(&app).ok_or("no active feed")?;
    let items: Vec<_> = (0..12)
        .map(|n| sample_issue(&format!("i{n}"), &format!("DAN-{n}")))
        .collect();
    app.workspace.feeds.insert(
        key,
        Feed::ready(
            Page {
                items,
                next: Some(Cursor("cursor-1".into())),
            },
            app.now,
        ),
    );

    let command = handle_key(&mut app, press(KeyCode::Char('G')))?;

    assert_eq!(selected(&app), Some("DAN-11"));
    match command {
        Some(Effect::Api(ApiCommand::LoadFeed {
            key: FeedKey::Issues(_),
            request: FeedRequest::LoadMore { after },
        })) if after == Cursor("cursor-1".into()) => {}
        other => return Err(format!("expected G to load the next page, got {other:?}").into()),
    }

    Ok(())
}

#[test]
fn feed_results_land_only_in_their_own_key() -> TestResult {
    let mut app = App::new();
    apply(
        &mut app,
        Message::FeedLoaded {
            request: FeedRequest::Refresh,
            feed: FeedPayload::Issues {
                filter: filter("assignee:me type:started")?,
                page: Page::single(vec![sample_issue("i1", "ENG-1")]),
            },
        },
    )?;

    assert!(app.workspace.issues_in(&app.here().show).is_empty());

    let own = Source::parse("assignee:me type:started").map_err(|error| format!("{error:?}"))?;
    let landed: Vec<&str> = app
        .workspace
        .issues_in(&own)
        .iter()
        .map(|issue| issue.identifier.as_str())
        .collect();
    assert_eq!(landed, ["ENG-1"]);

    Ok(())
}

#[test]
fn reconnect_reissues_an_in_flight_feed_rather_than_orphaning_it() -> TestResult {
    let mut app = App::new();
    let key = active_key(&app).ok_or("no active feed")?;
    app.workspace
        .feeds
        .get_or_default(&key)
        .begin(&FeedRequest::Refresh);
    assert!(app
        .workspace
        .feeds
        .get(&key)
        .ok_or("the feed cell exists")?
        .in_flight());

    let commands = linear_tui::tui::update::reconnect(&mut app);

    assert!(
        commands
            .iter()
            .any(|command| matches!(command, Effect::Api(ApiCommand::LoadFeed { key: k, .. }) if k == &key)),
        "an in-flight feed must be re-requested after reconnect, not left spinning forever"
    );

    Ok(())
}

#[test]
fn two_reloads_while_the_session_is_failed_issue_one_request() -> TestResult {
    let mut app = list_app_with_issue();
    app.workspace.session.fail("boom".into());

    let first = effects(handle_key_all(&mut app, press(KeyCode::Char('r'))))?;
    assert!(
        first
            .iter()
            .any(|command| matches!(command, Effect::Api(ApiCommand::LoadSession))),
        "a failed session cell is retried on reload"
    );

    let second = effects(handle_key_all(&mut app, press(KeyCode::Char('r'))))?;
    assert!(
        !second
            .iter()
            .any(|command| matches!(command, Effect::Api(ApiCommand::LoadSession))),
        "the retry is already in flight, so a second reload must not duplicate it"
    );

    Ok(())
}

#[test]
fn a_reconnect_leaves_no_cell_in_flight_without_a_pending_reply() {
    let mut app = App::new();
    app.workspace.show(Some(IssueId::from_raw("i1")));
    app.workspace.begin_detail();
    app.workspace.show(None);

    linear_tui::tui::update::reconnect(&mut app);

    assert!(
        !app.workspace.detail().in_flight(),
        "nothing reloads the detail after reconnect, so it must settle rather than orphan"
    );
}

#[test]
fn reconnect_reissues_a_loading_detail() {
    let mut app = detail_app();
    app.workspace.begin_detail();

    let commands = linear_tui::tui::update::reconnect(&mut app);

    assert!(
        commands.iter().any(|command| matches!(
            command,
            Effect::Api(ApiCommand::LoadDetail {
                reveal: Reveal::Keep,
                ..
            })
        )),
        "a focused detail must be re-requested after the cancel that dropped it"
    );
    assert!(app.workspace.detail().in_flight());
}

#[test]
fn reconnect_reissues_a_loading_image() -> TestResult {
    let mut app = list_app_with_issue();
    let url = upload("trace.png")?;
    let mut detail = sample_detail("i1", "DAN2-7");
    detail.description = Some(format!("look\n\n![trace]({url})"));

    enter(&mut app);
    apply_all(
        &mut app,
        Message::DetailLoaded {
            detail: Box::new(detail),
            reveal: Reveal::Keep,
        },
    );
    handle_key(&mut app, press(KeyCode::Char('t')))?;

    let commands = linear_tui::tui::update::reconnect(&mut app);

    assert!(
        commands.iter().any(|command| matches!(
            command,
            Effect::Image(ImageCommand::Fetch { url: requested }) if *requested == url
        )),
        "an image in flight when the reconnect cancelled it must be requested again"
    );
    assert!(
        app.workspace
            .image(&url)
            .is_some_and(|cell| cell.in_flight()),
        "the cell is loading again rather than stuck as not loaded"
    );

    Ok(())
}

#[test]
fn reconnect_reissues_a_loading_view_feed() -> TestResult {
    let mut app = saved_view_app()?;

    let key = active_key(&app).ok_or("the view has a feed")?;
    app.workspace
        .feeds
        .get_or_default(&key)
        .begin(&FeedRequest::Refresh);

    let commands = linear_tui::tui::update::reconnect(&mut app);

    assert!(
        commands
            .iter()
            .any(|command| matches!(command, Effect::Api(ApiCommand::LoadFeed { key: k, .. }) if k == &key)),
        "the focused view's feed must be re-requested after reconnect"
    );

    Ok(())
}

#[test]
fn a_reconnect_unwedges_a_searching_picker() -> TestResult {
    let mut app = detail_app();
    edit(&mut app, 'a')?;
    handle_key(&mut app, press(KeyCode::Char('/')))?;
    handle_key(&mut app, press(KeyCode::Char('d')))?;
    handle_key(&mut app, press(KeyCode::Enter))?;
    assert!(app.overlay_in_flight());

    linear_tui::tui::update::reconnect(&mut app);

    assert!(
        !app.overlay_in_flight(),
        "a cancelled search must settle rather than spin forever"
    );

    Ok(())
}

#[test]
fn an_unbound_key_inside_a_picker_keeps_an_async_error_visible() -> TestResult {
    let mut app = detail_app();
    edit(&mut app, 's')?;

    apply(
        &mut app,
        Message::Failed {
            target: FailureTarget::States {
                team_id: TeamId::from_raw("t_pizza"),
            },
            error: RequestError::Other("boom".into()),
        },
    )?;
    assert!(matches!(app.ui.status, Some(Status::Error(_))));

    handle_key(&mut app, press(KeyCode::F(5)))?;

    assert!(
        matches!(app.ui.status, Some(Status::Error(_))),
        "an unbound key has no opinion on the status, so it must not erase one"
    );

    Ok(())
}

#[test]
fn a_background_feed_refresh_does_not_clear_an_error_status() -> TestResult {
    let mut app = list_app_with_issue();
    let key = active_key(&app).ok_or("an active feed")?;
    app.ui.status = Some(Status::Error("boom".into()));

    apply(
        &mut app,
        Message::FeedLoaded {
            request: FeedRequest::Refresh,
            feed: FeedPayload::for_key(key, Page::single(vec![sample_issue("i1", "DAN-1")])),
        },
    )?;

    assert!(
        matches!(app.ui.status, Some(Status::Error(_))),
        "a background refresh must not wipe an unread error"
    );

    Ok(())
}

#[test]
fn cancelling_a_picker_replaces_a_stale_status() -> TestResult {
    let mut app = detail_app();

    handle_key(&mut app, press(KeyCode::Char('y')))?;
    assert_eq!(app.ui.status, Some(Status::CopiedUrl));

    edit(&mut app, 's')?;
    handle_key(&mut app, press(KeyCode::Esc))?;

    assert_eq!(
        app.ui.status,
        Some(Status::Cancelled),
        "closing a task-like overlay reports Cancelled rather than leaving a stale success"
    );

    Ok(())
}

#[test]
fn a_picker_opened_onto_an_in_flight_cell_shows_loading() -> TestResult {
    let mut app = detail_app();

    edit(&mut app, 's')?;
    handle_key(&mut app, press(KeyCode::Esc))?;

    let reopened = edit(&mut app, 's')?;

    assert!(
        reopened.is_none(),
        "the states cell is already in flight, so no second request goes out"
    );
    assert!(
        app.overlay_in_flight(),
        "the picker reads the in-flight cell rather than a bool of its own"
    );

    Ok(())
}

#[test]
fn switching_the_workspace_clears_the_ui_pointing_at_the_old_one() -> TestResult {
    let filter = linear_tui::api::IssueFilter::assigned_to_me();
    let mut app = detail_app();
    assert!(app.workspace.detail().value().is_some());

    handle_key(&mut app, press(KeyCode::Char('c')))?;
    assert!(
        app.editor().is_some(),
        "an editor targeting the old workspace's issue is open when the switch arrives"
    );

    app.workspace
        .recently_viewed
        .push(sample_issue("i9", "DAN-9"));
    app.workspace.feeds.insert(
        FeedKey::Issues(filter.clone()),
        Feed::ready(Page::single(vec![sample_issue("i1", "DAN-1")]), app.now),
    );

    app.session.upsert_account(Account {
        workspace_key: "acme".into(),
        org_name: "Acme".into(),
        credential: Credential::PersonalKey("k".into()),
    });
    assert!(app.session.activate("acme"));
    app.reset_workspace();

    assert!(app.workspace.session.value().is_none());
    assert!(app.workspace.detail().value().is_none());
    assert!(app.workspace.recently_viewed.is_empty());
    assert!(app.workspace.feeds.get(&FeedKey::Issues(filter)).is_none());

    assert!(
        matches!(app.overlay(), Overlay::None),
        "an overlay holding the old workspace's issue id must not survive the switch"
    );
    assert!(app.focus() == Focus::List);

    Ok(())
}

#[test]
fn s_opens_status_picker_once_issue_is_loaded() -> TestResult {
    let mut app = detail_app();

    let commands = edit(&mut app, 's')?;

    assert_eq!(app.picker().map(|p| &p.kind), Some(&PickerKind::Status));
    match commands {
        Some(Effect::Api(ApiCommand::LoadStates { team_id })) if team_id.as_str() == "t_pizza" => {}
        other => return Err(format!("expected LoadStates for t_pizza, got {other:?}").into()),
    }

    Ok(())
}

#[test]
fn j_moves_the_comment_selection_in_comments_mode() -> TestResult {
    let mut app = detail_app_with_comments()?;
    handle_key(&mut app, press(KeyCode::Char('m')))?;

    handle_key(&mut app, press(KeyCode::Char('j')))?;

    assert_eq!(app.comment_cursor(), Some(1));

    Ok(())
}

#[test]
fn r_replies_to_a_reply_using_the_thread_root_as_parent() -> TestResult {
    let mut app = detail_app_with_comments()?;
    handle_key(&mut app, press(KeyCode::Char('m')))?;
    handle_key(&mut app, press(KeyCode::Char('j')))?;

    handle_key(&mut app, press(KeyCode::Char('r')))?;

    let editor = app.editor().ok_or("reply editor open")?;
    assert!(matches!(&editor.compose, Compose::Reply { parent_id } if parent_id.as_str() == "c1"));

    Ok(())
}

#[test]
fn r_replies_to_a_root_using_its_own_id_as_parent() -> TestResult {
    let mut app = detail_app_with_comments()?;
    handle_key(&mut app, press(KeyCode::Char('m')))?;

    handle_key(&mut app, press(KeyCode::Char('r')))?;

    let editor = app.editor().ok_or("reply editor open")?;
    assert!(matches!(&editor.compose, Compose::Reply { parent_id } if parent_id.as_str() == "c1"));

    Ok(())
}

#[test]
fn submitting_a_reply_posts_with_the_thread_parent() -> TestResult {
    let mut app = detail_app_with_comments()?;
    handle_key(&mut app, press(KeyCode::Char('m')))?;
    handle_key(&mut app, press(KeyCode::Char('r')))?;
    handle_key(&mut app, press(KeyCode::Char('o')))?;
    handle_key(&mut app, press(KeyCode::Char('k')))?;

    let command = handle_key(&mut app, ctrl('s'))?;

    match command {
        Some(Effect::Api(ApiCommand::CreateComment {
            issue_id,
            body,
            parent_id: Some(parent),
            ..
        })) => {
            assert_eq!(issue_id.as_str(), "i1");
            assert_eq!(body, "ok");
            assert_eq!(parent.as_str(), "c1");
        }
        other => return Err(format!("expected a threaded CreateComment, got {other:?}").into()),
    }

    Ok(())
}

#[test]
fn e_opens_the_edit_editor_prefilled_with_my_comment_body() -> TestResult {
    let mut app = detail_app_with_comments()?;
    handle_key(&mut app, press(KeyCode::Char('m')))?;

    let command = handle_key(&mut app, press(KeyCode::Char('e')))?;

    let editor = app.editor().ok_or("edit editor open")?;
    assert!(matches!(&editor.compose, Compose::Edit { comment_id } if comment_id.as_str() == "c1"));
    assert_eq!(editor.text(), "root comment");
    match command {
        Some(Effect::Api(ApiCommand::LoadMembers { team_id })) if team_id.as_str() == "t_pizza" => {
        }
        other => {
            return Err(format!("expected LoadMembers for the mention popup, got {other:?}").into())
        }
    }

    Ok(())
}

#[test]
fn e_refuses_to_edit_someone_elses_comment() -> TestResult {
    let mut app = detail_app_with_comments()?;
    let mut detail = app.workspace.detail().value().cloned().ok_or("detail")?;
    detail
        .comments
        .first_mut()
        .ok_or("the detail has a comment")?
        .is_mine = false;
    app.workspace.set_detail(detail, app.now);
    handle_key(&mut app, press(KeyCode::Char('m')))?;

    let command = handle_key(&mut app, press(KeyCode::Char('e')))?;

    assert!(app.editor().is_none());
    assert_eq!(app.ui.status, Some(Status::NotYourComment));
    assert!(command.is_none());

    Ok(())
}

#[test]
fn submitting_an_edit_updates_the_comment() -> TestResult {
    let mut app = detail_app_with_comments()?;
    handle_key(&mut app, press(KeyCode::Char('m')))?;
    handle_key(&mut app, press(KeyCode::Char('e')))?;
    handle_key(&mut app, press(KeyCode::Char('!')))?;

    let command = handle_key(&mut app, ctrl('s'))?;

    match command {
        Some(Effect::Api(ApiCommand::UpdateComment {
            issue_id,
            comment_id,
            body,
            ..
        })) => {
            assert_eq!(issue_id.as_str(), "i1");
            assert_eq!(comment_id.as_str(), "c1");
            assert_eq!(body, "root comment!");
        }
        other => return Err(format!("expected UpdateComment, got {other:?}").into()),
    }
    assert!(app.editor().is_none());

    Ok(())
}

#[test]
fn comment_edited_refetches_the_thread_from_the_top() -> TestResult {
    let mut app = detail_app();

    let command = apply(
        &mut app,
        Message::CommentEdited {
            id: IssueId::from_raw("i1"),
        },
    )?;

    assert!(app.workspace.detail().in_flight());
    match command {
        Some(Effect::Api(ApiCommand::LoadDetail {
            target,
            reveal: Reveal::Keep,
        })) if target.as_str() == "i1" => {}
        other => {
            return Err(
                format!("expected LoadDetail for i1 revealing the top, got {other:?}").into(),
            )
        }
    }

    Ok(())
}

#[test]
fn d_confirms_before_deleting_my_comment() -> TestResult {
    let mut app = detail_app_with_comments()?;
    handle_key(&mut app, press(KeyCode::Char('m')))?;

    let no_command = handle_key(&mut app, press(KeyCode::Char('d')))?;
    assert!(no_command.is_none());

    let confirm = app.confirm().ok_or("delete confirm open")?;
    match &confirm.command {
        Effect::Api(ApiCommand::DeleteComment {
            issue_id,
            comment_id,
        }) => {
            assert_eq!(issue_id.as_str(), "i1");
            assert_eq!(comment_id.as_str(), "c1");
        }
        other => return Err(format!("expected DeleteComment, got {other:?}").into()),
    }

    let command = handle_key(&mut app, press(KeyCode::Char('y')))?;
    assert!(app.confirm().is_none());
    match command {
        Some(Effect::Api(ApiCommand::DeleteComment {
            issue_id,
            comment_id,
        })) if issue_id.as_str() == "i1" && comment_id.as_str() == "c1" => {}
        other => return Err(format!("expected DeleteComment on confirm, got {other:?}").into()),
    }

    Ok(())
}

#[test]
fn d_refuses_to_delete_someone_elses_comment() -> TestResult {
    let mut app = detail_app_with_comments()?;
    let mut detail = app.workspace.detail().value().cloned().ok_or("detail")?;
    detail
        .comments
        .first_mut()
        .ok_or("the detail has a comment")?
        .is_mine = false;
    app.workspace.set_detail(detail, app.now);
    handle_key(&mut app, press(KeyCode::Char('m')))?;

    let command = handle_key(&mut app, press(KeyCode::Char('d')))?;

    assert!(app.confirm().is_none());
    assert_eq!(app.ui.status, Some(Status::NotYourComment));
    assert!(command.is_none());

    Ok(())
}

#[test]
fn ctrl_d_still_pages_in_comments_mode() -> TestResult {
    let mut app = detail_app_with_comments()?;
    handle_key(&mut app, press(KeyCode::Char('m')))?;

    render_to_string(&mut app, 60, 8);

    let command = handle_key(&mut app, ctrl('d'))?;

    assert!(app.confirm().is_none());
    assert!(command.is_none());
    render_to_string(&mut app, 60, 8);
    assert!(app.conversation_top() > 0);

    Ok(())
}

#[test]
fn comment_deleted_stays_in_comments_and_refetches() -> TestResult {
    let mut app = detail_app_with_comments()?;
    handle_key(&mut app, press(KeyCode::Char('m')))?;

    let command = apply(
        &mut app,
        Message::CommentDeleted {
            id: IssueId::from_raw("i1"),
        },
    )?;

    assert!(app.workspace.detail().in_flight());
    assert_eq!(app.focus(), Focus::Main(Face::Conversation));
    match command {
        Some(Effect::Api(ApiCommand::LoadDetail {
            target,
            reveal: Reveal::Keep,
        })) if target.as_str() == "i1" => {}
        other => {
            return Err(
                format!("expected LoadDetail for i1 revealing the top, got {other:?}").into(),
            )
        }
    }

    Ok(())
}

fn talkative_app() -> TestResult<App> {
    let mut app = detail_app();
    app.workspace.set_detail(talkative_detail(12), app.now);

    Ok(app)
}

fn talkative_detail(count: usize) -> linear_tui::api::IssueDetail {
    let mut detail = sample_detail("i1", "DAN2-7");
    detail.comments = (1..=count)
        .map(|n| linear_tui::api::Comment {
            created_at: Timestamp::from_epoch(i64::try_from(n).unwrap_or_default() * 60),
            ..comment(&format!("c{n}"), None, &format!("remark {n} ends"))
        })
        .collect();

    detail
}

#[test]
fn a_comment_posted_while_only_the_ticket_shows_is_revealed_with_the_conversation() -> TestResult {
    let mut app = talkative_app()?;
    handle_key(&mut app, press(KeyCode::Char('m')))?;
    handle_key(&mut app, press(KeyCode::Char('G')))?;
    let bottom = render_to_string(&mut app, 100, 14);
    assert!(bottom.contains("remark 1 ends"), "{bottom}");
    handle_key(&mut app, press(KeyCode::Esc))?;
    render_to_string(&mut app, 100, 14);

    apply(
        &mut app,
        Message::DetailLoaded {
            detail: Box::new(talkative_detail(13)),
            reveal: Reveal::NewestComment,
        },
    )?;
    render_to_string(&mut app, 100, 14);
    assert!(app.ui.drawn.conversation.is_none());

    handle_key(&mut app, press(KeyCode::Char('m')))?;
    let shown = render_to_string(&mut app, 100, 14);

    assert!(shown.contains("█ remark 13 ends"), "{shown}");
    assert_eq!(app.comment_cursor(), Some(12));

    Ok(())
}

#[test]
fn a_revealed_comment_stays_in_view_through_a_resize() -> TestResult {
    let mut app = talkative_app()?;
    handle_key(&mut app, press(KeyCode::Char('m')))?;
    app.reveal_focused(Some(7));

    for (width, height) in [(100, 40), (100, 12), (60, 10), (160, 14), (100, 12)] {
        let shown = render_to_string(&mut app, width, height);
        assert!(
            shown.contains("█ remark 5 ends"),
            "{width}x{height}\n{shown}"
        );
    }

    Ok(())
}

#[test]
fn rendering_does_not_move_what_is_being_read() -> TestResult {
    let mut app = talkative_app()?;
    handle_key(&mut app, press(KeyCode::Char('m')))?;
    app.reveal_focused(Some(7));
    let reading = app.ui.reading.clone();

    let first = render_to_string(&mut app, 100, 12);
    let second = render_to_string(&mut app, 100, 12);

    assert_eq!(app.ui.reading, reading);
    assert_eq!(first, second);

    Ok(())
}

#[test]
fn stepping_back_to_a_comment_in_view_does_not_scroll() -> TestResult {
    let mut app = talkative_app()?;
    handle_key(&mut app, press(KeyCode::Char('m')))?;
    app.reveal_focused(Some(7));
    render_to_string(&mut app, 100, 14);
    let top = app.conversation_top();
    assert!(top > 0);

    handle_key(&mut app, press(KeyCode::Char('k')))?;
    render_to_string(&mut app, 100, 14);

    assert_eq!(app.comment_cursor(), Some(5));
    assert_eq!(app.conversation_top(), top);

    Ok(())
}

#[test]
fn the_conversation_keeps_its_place_while_the_ticket_is_shown() -> TestResult {
    let mut app = talkative_app()?;
    handle_key(&mut app, press(KeyCode::Char('m')))?;
    app.reveal_focused(Some(7));
    let before = render_to_string(&mut app, 80, 14);

    handle_key(&mut app, press(KeyCode::Char('m')))?;
    render_to_string(&mut app, 80, 14);
    handle_key(&mut app, press(KeyCode::Char('m')))?;

    assert_eq!(render_to_string(&mut app, 80, 14), before);

    Ok(())
}

#[test]
fn deleting_the_selected_comment_off_screen_brings_the_next_one_into_view() -> TestResult {
    let mut app = talkative_app()?;
    handle_key(&mut app, press(KeyCode::Char('m')))?;
    app.reveal_focused(Some(2));
    render_to_string(&mut app, 100, 14);
    app.scroll_face(Face::Conversation, Direction::Next, 25);
    let away = render_to_string(&mut app, 100, 14);
    assert!(!away.contains("remark 10 ends"), "{away}");

    let mut detail = talkative_detail(12);
    detail
        .comments
        .retain(|comment| comment.id.as_str() != "c10");
    apply(
        &mut app,
        Message::DetailLoaded {
            detail: Box::new(detail),
            reveal: Reveal::Keep,
        },
    )?;
    let shown = render_to_string(&mut app, 100, 14);

    assert!(shown.contains("█ remark 9 ends"), "{shown}");

    Ok(())
}

fn with_a_long_comment(id: &str, identifier: &str) -> linear_tui::api::IssueDetail {
    let mut detail = sample_detail(id, identifier);
    detail.comments = vec![
        comment("c1", None, &"a long line\n\n".repeat(30)),
        comment("c2", None, "short"),
    ];

    detail
}

#[test]
fn a_reload_forgets_how_tall_the_comments_were_drawn() -> TestResult {
    let mut app = detail_app();
    app.workspace
        .set_detail(with_a_long_comment("i1", "DAN2-7"), app.now);
    handle_key(&mut app, press(KeyCode::Char('m')))?;
    app.reveal_focused(Some(0));
    render_to_string(&mut app, 100, 14);
    let before = app.comment_cursor();

    let mut detail = with_a_long_comment("i1", "DAN2-7");
    for comment in &mut detail.comments {
        comment.body = "short".into();
    }
    apply(
        &mut app,
        Message::DetailLoaded {
            detail: Box::new(detail),
            reveal: Reveal::Keep,
        },
    )?;
    handle_key(&mut app, press(KeyCode::Char('j')))?;

    assert_ne!(app.comment_cursor(), before, "j steps rather than scrolls");

    Ok(())
}

#[test]
fn another_ticket_forgets_how_tall_the_comments_were_drawn() -> TestResult {
    let mut app = list_app_with_issues();
    app.follow_selection();
    let first = app.workspace.shown().cloned().ok_or("a ticket")?;
    app.workspace
        .set_detail(with_a_long_comment(first.as_str(), "DAN2-7"), app.now);
    handle_key(&mut app, press(KeyCode::Char('m')))?;
    render_to_string(&mut app, 100, 14);
    handle_key(&mut app, press(KeyCode::Esc))?;
    app.step_selection(Direction::Next);
    app.follow_selection();
    let second = app.workspace.shown().cloned().ok_or("a ticket")?;
    assert_ne!(second, first);

    let mut detail = sample_detail(second.as_str(), "DAN2-8");
    detail.comments = vec![comment("d1", None, "one"), comment("d2", None, "two")];
    app.workspace.set_detail(detail, app.now);
    app.enter_main(Face::Conversation);
    let before = app.comment_cursor();
    handle_key(&mut app, press(KeyCode::Char('j')))?;

    assert_ne!(app.comment_cursor(), before, "j steps rather than scrolls");

    Ok(())
}

#[test]
fn a_shrunk_thread_clamps_the_comment_selection() -> TestResult {
    let mut app = detail_app_with_comments()?;
    handle_key(&mut app, press(KeyCode::Char('m')))?;
    app.reveal_focused(Some(2));

    let mut detail = app.workspace.detail().value().cloned().ok_or("detail")?;
    detail.comments.pop();
    apply(
        &mut app,
        Message::DetailLoaded {
            detail: Box::new(detail),
            reveal: Reveal::Keep,
        },
    )?;

    assert_eq!(app.comment_cursor(), Some(1));
    assert_eq!(app.focus(), Focus::Main(Face::Conversation));

    Ok(())
}

#[test]
fn c_opens_the_comment_editor_once_issue_is_loaded() -> TestResult {
    let mut app = detail_app();

    let command = handle_key(&mut app, press(KeyCode::Char('c')))?;

    assert!(app.editor().is_some());
    match command {
        Some(Effect::Api(ApiCommand::LoadMembers { team_id })) if team_id.as_str() == "t_pizza" => {
        }
        other => {
            return Err(format!("expected LoadMembers for the mention popup, got {other:?}").into())
        }
    }

    Ok(())
}

#[test]
fn enter_inserts_a_newline_and_does_not_submit() -> TestResult {
    let mut app = detail_app();
    handle_key(&mut app, press(KeyCode::Char('c')))?;

    handle_key(&mut app, press(KeyCode::Char('a')))?;
    let command = handle_key(&mut app, press(KeyCode::Enter))?;
    handle_key(&mut app, press(KeyCode::Char('b')))?;

    assert!(command.is_none());
    assert_eq!(app.editor().map(|e| e.text()), Some("a\nb".to_string()));

    Ok(())
}

#[test]
fn ctrl_s_posts_the_multiline_comment_for_the_open_issue() -> TestResult {
    let mut app = detail_app();
    handle_key(&mut app, press(KeyCode::Char('c')))?;
    handle_key(&mut app, press(KeyCode::Char('a')))?;
    handle_key(&mut app, press(KeyCode::Enter))?;
    handle_key(&mut app, press(KeyCode::Char('b')))?;

    let command = handle_key(&mut app, ctrl('s'))?;

    match command {
        Some(Effect::Api(ApiCommand::CreateComment {
            issue_id,
            body,
            parent_id,
            ..
        })) => {
            assert_eq!(issue_id.as_str(), "i1");
            assert_eq!(body, "a\nb");
            assert_eq!(parent_id, None);
        }
        other => return Err(format!("expected CreateComment, got {other:?}").into()),
    }
    assert!(app.editor().is_none());

    Ok(())
}

#[test]
fn mention_autocomplete_inserts_the_profile_url() -> TestResult {
    let mut app = detail_app();
    handle_key(&mut app, press(KeyCode::Char('c')))?;
    apply(
        &mut app,
        Message::MembersLoaded {
            team_id: TeamId::from_raw("t_pizza"),
            members: vec![member("ash"), member("misty")],
        },
    )?;

    handle_key(&mut app, press(KeyCode::Char('@')))?;
    handle_key(&mut app, press(KeyCode::Char('a')))?;
    assert!(app.editor().is_some_and(|e| e.mention().is_some()));

    handle_key(&mut app, press(KeyCode::Enter))?;

    let editor = app.editor().ok_or("editor open")?;
    assert!(editor.mention().is_none());
    assert_eq!(editor.text(), "https://linear.app/dans-donuts/profiles/ash");

    Ok(())
}

#[test]
fn an_empty_comment_posts_nothing() -> TestResult {
    let mut app = detail_app();
    handle_key(&mut app, press(KeyCode::Char('c')))?;

    let command = handle_key(&mut app, ctrl('s'))?;

    assert!(command.is_none());

    Ok(())
}

#[test]
fn comment_posted_refetches_the_thread_and_reveals_the_bottom() -> TestResult {
    let mut app = detail_app();

    let command = apply(
        &mut app,
        Message::CommentPosted {
            id: IssueId::from_raw("i1"),
        },
    )?;

    assert!(app.workspace.detail().in_flight());
    match command {
        Some(Effect::Api(ApiCommand::LoadDetail {
            target,
            reveal: Reveal::NewestComment,
        })) if target.as_str() == "i1" => {}
        other => {
            return Err(
                format!("expected LoadDetail for i1 revealing the bottom, got {other:?}").into(),
            )
        }
    }

    Ok(())
}

#[test]
fn posting_from_comments_mode_stays_in_comments_and_reveals_the_new_comment() -> TestResult {
    let mut app = detail_app_with_comments()?;
    handle_key(&mut app, press(KeyCode::Char('m')))?;

    let command = apply(
        &mut app,
        Message::CommentPosted {
            id: IssueId::from_raw("i1"),
        },
    )?;

    assert!(app.workspace.detail().in_flight());
    assert_eq!(app.focus(), Focus::Main(Face::Conversation));
    match command {
        Some(Effect::Api(ApiCommand::LoadDetail {
            target,
            reveal: Reveal::NewestComment,
        })) if target.as_str() == "i1" => {}
        other => {
            return Err(format!(
                "expected LoadDetail for i1 revealing the newest comment, got {other:?}"
            )
            .into())
        }
    }

    Ok(())
}

#[test]
fn newest_comment_reveal_selects_the_new_comment() -> TestResult {
    let mut app = detail_app_with_comments()?;
    handle_key(&mut app, press(KeyCode::Char('m')))?;
    app.reveal_focused(Some(0));

    let mut detail = app.workspace.detail().value().cloned().ok_or("detail")?;
    detail.comments.push(linear_tui::api::Comment {
        id: CommentId::from_raw("c_new"),
        parent_id: None,
        author: Some("dan".into()),
        is_mine: true,
        body: "fresh".into(),
        created_at: linear_tui::api::Timestamp::from("2026-07-16T12:00:00Z"),
        reactions: vec![],
    });
    apply(
        &mut app,
        Message::DetailLoaded {
            detail: Box::new(detail),
            reveal: Reveal::NewestComment,
        },
    )?;

    assert_eq!(app.comment_cursor(), Some(3));

    Ok(())
}

#[test]
fn picker_enter_opens_confirmation_then_applies() -> TestResult {
    let mut app = detail_app();
    edit(&mut app, 's')?;
    apply(
        &mut app,
        Message::StatesLoaded {
            team_id: TeamId::from_raw("t_pizza"),
            states: vec![state_option("s_done", "Done")],
        },
    )?;

    let no_commands = handle_key(&mut app, press(KeyCode::Enter))?;
    assert!(app.picker().is_none());
    assert!(app.confirm().is_some());
    assert!(no_commands.is_none());

    let commands = handle_key(&mut app, press(KeyCode::Char('y')))?;
    assert!(app.confirm().is_none());
    match commands {
        Some(Effect::Api(ApiCommand::UpdateIssue {
            id,
            update: IssueUpdate::Status(state_id),
        })) if id.as_str() == "i1" && state_id.as_str() == "s_done" => {}
        other => return Err(format!("expected UpdateIssue with status, got {other:?}").into()),
    }

    Ok(())
}

#[test]
fn confirmation_cancel_does_not_write() -> TestResult {
    let mut app = detail_app();
    edit(&mut app, 's')?;
    apply(
        &mut app,
        Message::StatesLoaded {
            team_id: TeamId::from_raw("t_pizza"),
            states: vec![state_option("s_done", "Done")],
        },
    )?;
    handle_key(&mut app, press(KeyCode::Enter))?;

    let commands = handle_key(&mut app, press(KeyCode::Char('n')))?;

    assert!(app.confirm().is_none());
    assert!(commands.is_none());

    Ok(())
}

#[test]
fn priority_picker_sets_the_priority() -> TestResult {
    let mut app = detail_app();
    edit(&mut app, 'p')?;
    assert_eq!(app.picker().map(|p| &p.kind), Some(&PickerKind::Priority));

    handle_key(&mut app, press(KeyCode::Enter))?;
    assert!(app.confirm().is_some());

    let command = handle_key(&mut app, press(KeyCode::Char('y')))?;
    match command {
        Some(Effect::Api(ApiCommand::UpdateIssue {
            update: IssueUpdate::Priority(priority),
            ..
        })) => assert_eq!(priority, Priority::Urgent),
        other => return Err(format!("expected UpdateIssue priority, got {other:?}").into()),
    }

    Ok(())
}

fn label(id: &str, name: &str) -> Label {
    Label {
        id: LabelId::from_raw(id),
        name: name.into(),
        colour: Rgb::parse_hex("#ffffff"),
    }
}

#[test]
fn labels_overlay_toggles_a_batch_then_submits_once() -> TestResult {
    let mut app = detail_app();
    let command = edit(&mut app, 'l')?;

    assert!(matches!(
        command,
        Some(Effect::Api(ApiCommand::SearchLabels { query })) if query.is_empty()
    ));
    assert!(app.overlay_in_flight());

    apply(
        &mut app,
        Message::LabelsFound {
            query: String::new(),
            labels: vec![label("lbl_oven", "oven"), label("lbl_bug", "bug")],
        },
    )?;

    assert!(!app.overlay_in_flight());

    let overlay = app.labels().ok_or("labels overlay")?;
    assert_eq!(overlay.results().len(), 2);

    assert!(handle_key(&mut app, press(KeyCode::Char(' ')))?.is_none());
    handle_key(&mut app, press(KeyCode::Down))?;
    assert!(handle_key(&mut app, press(KeyCode::Char(' ')))?.is_none());

    assert!(
        app.labels()
            .is_some_and(|l| l.is_selected(&LabelId::from_raw("lbl_oven"))
                && l.is_selected(&LabelId::from_raw("lbl_bug"))),
        "both toggles held while the overlay stays open"
    );

    let command = handle_key(&mut app, press(KeyCode::Enter))?;
    match command {
        Some(Effect::Api(ApiCommand::UpdateIssue {
            update: IssueUpdate::Labels(change),
            ..
        })) => assert_eq!(
            change,
            LabelChange {
                added: vec![LabelId::from_raw("lbl_oven"), LabelId::from_raw("lbl_bug")],
                removed: Vec::new(),
            }
        ),
        other => return Err(format!("expected UpdateIssue labels, got {other:?}").into()),
    }

    assert!(app.labels().is_none(), "submit closes the overlay");

    Ok(())
}

#[test]
fn submitting_labels_names_only_what_changed() -> TestResult {
    let mut labels = Labels::new(
        IssueId::from_raw("i1"),
        "DAN-1".into(),
        vec![label("lbl_kept", "kept"), label("lbl_oven", "oven")],
    );
    assert_eq!(labels.change(), None);

    labels.results = LabelResults::Loaded(vec![label("lbl_oven", "oven"), label("lbl_bug", "bug")]);
    labels.toggle_highlighted();
    labels.state.select(Some(1));
    labels.toggle_highlighted();

    assert_eq!(
        labels.change(),
        Some(LabelChange {
            added: vec![LabelId::from_raw("lbl_bug")],
            removed: vec![LabelId::from_raw("lbl_oven")],
        })
    );

    Ok(())
}

#[test]
fn labels_typing_reissues_the_search() -> TestResult {
    let mut app = detail_app();
    edit(&mut app, 'l')?;
    apply(
        &mut app,
        Message::LabelsFound {
            query: String::new(),
            labels: vec![label("lbl_oven", "oven")],
        },
    )?;

    let command = handle_key(&mut app, press(KeyCode::Char('b')))?;

    assert!(matches!(
        command,
        Some(Effect::Api(ApiCommand::SearchLabels { query })) if query == "b"
    ));
    assert!(app.overlay_in_flight());
    assert!(app.labels().is_some_and(|l| l.results().is_empty()));

    Ok(())
}

#[test]
fn assign_picker_can_unassign() -> TestResult {
    let mut app = detail_app();
    edit(&mut app, 'a')?;

    handle_key(&mut app, press(KeyCode::Enter))?;
    assert!(app.confirm().is_some());

    let command = handle_key(&mut app, press(KeyCode::Char('y')))?;
    match command {
        Some(Effect::Api(ApiCommand::UpdateIssue {
            id,
            update: IssueUpdate::Assignee(None),
        })) if id.as_str() == "i1" => {}
        other => return Err(format!("expected an unassign UpdateIssue, got {other:?}").into()),
    }

    Ok(())
}

#[test]
fn a_warm_status_picker_opens_from_cache_without_refetching() -> TestResult {
    let mut app = detail_app();

    let first = edit(&mut app, 's')?;
    assert!(matches!(
        first,
        Some(Effect::Api(ApiCommand::LoadStates { .. }))
    ));
    apply(
        &mut app,
        Message::StatesLoaded {
            team_id: TeamId::from_raw("t_pizza"),
            states: vec![state_option("s_done", "Done")],
        },
    )?;
    handle_key(&mut app, press(KeyCode::Esc))?;

    let second = edit(&mut app, 's')?;
    assert!(second.is_none(), "a fresh states cache must not refetch");
    assert!(!app.overlay_in_flight());

    let picker = app.picker().ok_or("picker open")?;
    assert!(!picker.items.is_empty());

    Ok(())
}

#[test]
fn a_failed_detail_fetch_marks_the_cell_and_shows_an_error() -> TestResult {
    let mut app = list_app_with_issue();
    enter(&mut app);
    assert!(app.workspace.detail().in_flight());

    apply(
        &mut app,
        Message::Failed {
            target: FailureTarget::Detail(IssueRef::Id(IssueId::from_raw("i1"))),
            error: RequestError::Other("boom".into()),
        },
    )?;

    assert!(matches!(
        app.workspace.detail().status(),
        CacheStatus::Failed(_)
    ));
    assert!(matches!(app.ui.status, Some(Status::Error(_))));

    Ok(())
}

#[test]
fn a_failed_states_fetch_stops_the_spinner_and_retries_next_time() -> TestResult {
    let mut app = detail_app();

    edit(&mut app, 's')?;
    assert!(app.overlay_in_flight());

    apply(
        &mut app,
        Message::Failed {
            target: FailureTarget::States {
                team_id: TeamId::from_raw("t_pizza"),
            },
            error: RequestError::Other("boom".into()),
        },
    )?;

    assert!(matches!(
        app.workspace
            .states
            .get(&TeamId::from_raw("t_pizza"))
            .map(Remote::status),
        Some(CacheStatus::Failed(_))
    ));
    assert!(!app.overlay_in_flight());
    assert!(matches!(app.ui.status, Some(Status::Error(_))));

    handle_key(&mut app, press(KeyCode::Esc))?;
    let retry = edit(&mut app, 's')?;
    match retry {
        Some(Effect::Api(ApiCommand::LoadStates { team_id })) if team_id.as_str() == "t_pizza" => {}
        other => {
            return Err(format!("expected a retry LoadStates after failure, got {other:?}").into())
        }
    }

    Ok(())
}

#[test]
fn the_assign_picker_offers_yourself_without_fetching_everyone() -> TestResult {
    let mut app = detail_app();
    app.workspace.session = Remote::ready(session("dan"), app.now);

    let command = edit(&mut app, 'a')?;

    assert!(
        command.is_none(),
        "opening the assign picker must not fetch the whole account"
    );

    let labels: Vec<&str> = app
        .picker()
        .ok_or("assign picker open")?
        .items
        .iter()
        .map(|item| item.label.as_str())
        .collect();

    assert_eq!(labels, vec!["Unassigned", "dan"]);

    Ok(())
}

#[test]
fn slash_in_the_assign_picker_searches_for_people() -> TestResult {
    let mut app = detail_app();
    edit(&mut app, 'a')?;

    handle_key(&mut app, press(KeyCode::Char('/')))?;
    for c in "cha".chars() {
        handle_key(&mut app, press(KeyCode::Char(c)))?;
    }
    let command = handle_key(&mut app, press(KeyCode::Enter))?;

    match command {
        Some(Effect::Api(ApiCommand::SearchUsers { query })) if query == "cha" => {}
        other => return Err(format!("expected SearchUsers(cha), got {other:?}").into()),
    }
    assert!(app.overlay_in_flight());

    apply(
        &mut app,
        Message::UsersFound {
            query: "cha".into(),
            users: vec![member("charlieh")],
        },
    )?;

    assert!(!app.overlay_in_flight());

    let picker = app.picker().ok_or("assign picker open")?;
    assert_eq!(
        picker
            .items
            .iter()
            .map(|item| item.label.as_str())
            .collect::<Vec<_>>(),
        vec!["charlieh"]
    );

    Ok(())
}

#[test]
fn results_for_a_stale_search_are_ignored() -> TestResult {
    let mut app = detail_app();
    edit(&mut app, 'a')?;
    handle_key(&mut app, press(KeyCode::Char('/')))?;
    for c in "cha".chars() {
        handle_key(&mut app, press(KeyCode::Char(c)))?;
    }
    handle_key(&mut app, press(KeyCode::Enter))?;

    apply(
        &mut app,
        Message::UsersFound {
            query: "ch".into(),
            users: vec![member("someone-else")],
        },
    )?;

    assert!(
        app.overlay_in_flight(),
        "the current search is still in flight"
    );

    let picker = app.picker().ok_or("assign picker open")?;
    assert!(picker.items.is_empty(), "a superseded search must not fill");

    Ok(())
}

#[test]
fn a_failed_user_search_stops_the_picker_spinner() -> TestResult {
    let mut app = detail_app();
    edit(&mut app, 'a')?;
    handle_key(&mut app, press(KeyCode::Char('/')))?;
    handle_key(&mut app, press(KeyCode::Char('d')))?;
    handle_key(&mut app, press(KeyCode::Enter))?;
    assert!(app.overlay_in_flight());

    apply(
        &mut app,
        Message::Failed {
            target: FailureTarget::UserSearch,
            error: RequestError::Other("boom".into()),
        },
    )?;

    assert!(!app.overlay_in_flight());
    assert!(matches!(app.ui.status, Some(Status::Error(_))));

    Ok(())
}

#[test]
fn o_opens_url_from_highlighted_issue() -> TestResult {
    let mut app = list_app_with_issue();
    let commands = handle_key(&mut app, press(KeyCode::Char('o')))?;

    match commands {
        Some(Effect::Platform(PlatformCommand::OpenUrl(url)))
            if url.as_str().contains("DAN2-7") => {}
        other => return Err(format!("expected OpenUrl, got {other:?}").into()),
    }

    Ok(())
}

#[test]
fn y_copies_url_from_highlighted_issue() -> TestResult {
    let mut app = list_app_with_issue();
    let commands = handle_key(&mut app, press(KeyCode::Char('y')))?;

    assert!(app.ui.status.is_some());
    match commands {
        Some(Effect::Platform(PlatformCommand::CopyToClipboard(url))) if url.contains("DAN2-7") => {
        }
        other => return Err(format!("expected CopyToClipboard, got {other:?}").into()),
    }

    Ok(())
}

#[test]
fn esc_closes_picker_without_updating() -> TestResult {
    let mut app = detail_app();
    edit(&mut app, 'a')?;
    assert!(app.picker().is_some());

    let commands = handle_key(&mut app, press(KeyCode::Esc))?;

    assert!(app.picker().is_none());
    assert!(commands.is_none());

    Ok(())
}

#[test]
fn open_and_yank_do_nothing_without_a_selected_issue() -> TestResult {
    let mut app = App::new();
    app.reveal_focused(None);

    for key in ['o', 'y'] {
        let commands = handle_key(&mut app, press(KeyCode::Char(key)))?;
        assert!(
            commands.is_none(),
            "{key} should not act without a selection"
        );
    }

    Ok(())
}

#[test]
fn go_prefix_then_g_jumps_to_the_top() -> TestResult {
    let mut app = list_app_with_issues();
    app.reveal_focused(Some(3));

    handle_key(&mut app, press(KeyCode::Char('g')))?;
    assert!(app.prefix().is_some());

    let commands = handle_key(&mut app, press(KeyCode::Char('g')))?;

    assert!(app.prefix().is_none());
    assert!(commands.is_none());
    assert_eq!(selected(&app), Some("DAN-1"));

    Ok(())
}

#[test]
fn capital_g_jumps_to_the_bottom() -> TestResult {
    let mut app = list_app_with_issues();

    handle_key(&mut app, press(KeyCode::Char('G')))?;

    assert_eq!(selected(&app), Some("DAN-3"));

    Ok(())
}

#[test]
fn go_prefix_cancels_on_an_unbound_key() -> TestResult {
    let mut app = App::new();

    handle_key(&mut app, press(KeyCode::Char('g')))?;
    assert!(app.prefix().is_some());

    let commands = handle_key(&mut app, press(KeyCode::Char('z')))?;

    assert!(app.prefix().is_none());
    assert!(commands.is_none());

    Ok(())
}

#[test]
fn input_backspace_edits_the_buffer() -> TestResult {
    let mut app = App::new();
    handle_key(&mut app, press(KeyCode::Char('g')))?;
    handle_key(&mut app, press(KeyCode::Char('s')))?;

    for c in "ovenX".chars() {
        handle_key(&mut app, press(KeyCode::Char(c)))?;
    }
    handle_key(&mut app, press(KeyCode::Backspace))?;

    assert_eq!(app.input().map(|i| i.buffer.as_str()), Some("oven"));

    Ok(())
}

#[test]
fn esc_cancels_the_input_without_a_command() -> TestResult {
    let mut app = App::new();
    handle_key(&mut app, press(KeyCode::Char('g')))?;
    handle_key(&mut app, press(KeyCode::Char('s')))?;
    assert!(app.input().is_some());

    let commands = handle_key(&mut app, press(KeyCode::Esc))?;

    assert!(app.input().is_none());
    assert!(commands.is_none());

    Ok(())
}

#[test]
fn slash_filters_the_current_list_in_place() -> TestResult {
    let mut app = list_app_with_issues();

    handle_key(&mut app, press(KeyCode::Char('/')))?;
    assert!(app.find().is_some());

    for c in "dan-2".chars() {
        handle_key(&mut app, press(KeyCode::Char(c)))?;
    }
    assert_eq!(selected(&app), Some("DAN-2"));

    handle_key(&mut app, press(KeyCode::Enter))?;
    assert!(app.find().is_none());
    assert_eq!(app.ui.find_query.as_deref(), Some("dan-2"));

    Ok(())
}

#[test]
fn slash_finds_comments_in_comments_mode() -> TestResult {
    let mut app = detail_app_with_comments()?;
    handle_key(&mut app, press(KeyCode::Char('m')))?;
    assert_eq!(app.comment_cursor(), Some(0));

    handle_key(&mut app, press(KeyCode::Char('/')))?;
    assert!(app.find().is_some(), "/ must open find in comments mode");

    for c in "another".chars() {
        handle_key(&mut app, press(KeyCode::Char(c)))?;
    }

    assert_eq!(app.comment_cursor(), Some(2));

    Ok(())
}

#[test]
fn slash_scrolls_the_reading_pane_to_a_match() -> TestResult {
    let mut app = tall_reading_app()?;
    render_to_string(&mut app, 100, 16);

    assert_eq!(scroll_line(&app)?, 0);

    handle_key(&mut app, press(KeyCode::Char('/')))?;
    assert!(app.find().is_some(), "/ must open find in the reading pane");

    for c in "needle".chars() {
        handle_key(&mut app, press(KeyCode::Char(c)))?;
    }

    assert!(
        scroll_line(&app)? > 0,
        "the reading pane should scroll to the matching line"
    );

    let matched = scroll_line(&app)?;
    handle_key(&mut app, press(KeyCode::Esc))?;
    assert_eq!(
        scroll_line(&app)?,
        0,
        "esc should restore the original scroll position"
    );
    assert!(matched > 0);

    Ok(())
}

#[test]
fn n_steps_between_matches_in_the_reading_pane() -> TestResult {
    let mut app = detail_app();
    let mut detail = app.workspace.detail().value().cloned().ok_or("detail")?;
    detail.description = Some(["needle", "x", "x", "needle"].join("\n\n") + &"\n\nx".repeat(40));
    app.workspace.set_detail(detail, app.now);
    render_to_string(&mut app, 100, 16);
    app.ui.find_query = Some("needle".into());

    handle_key(&mut app, press(KeyCode::Char('n')))?;
    let first = scroll_line(&app)?;
    assert!(first > 0, "expected to land on the first match");

    handle_key(&mut app, press(KeyCode::Char('n')))?;
    assert!(
        scroll_line(&app)? > first,
        "n should advance to the next match"
    );

    handle_key(&mut app, press(KeyCode::Char('N')))?;
    assert_eq!(scroll_line(&app)?, first, "N should step back");

    Ok(())
}

#[test]
fn n_and_capital_n_cycle_matches() -> TestResult {
    let mut app = list_app_with_issues();
    seed_active(
        &mut app,
        vec![
            sample_issue("i1", "DAN-1"),
            sample_issue("i2", "DAN-2"),
            sample_issue("i3", "DAN-3"),
            sample_issue("i4", "DAN-2B"),
        ],
    );
    app.ui.find_query = Some("dan-2".into());

    handle_key(&mut app, press(KeyCode::Char('n')))?;
    assert_eq!(selected(&app), Some("DAN-2"));

    handle_key(&mut app, press(KeyCode::Char('n')))?;
    assert_eq!(selected(&app), Some("DAN-2B"));

    handle_key(&mut app, press(KeyCode::Char('N')))?;
    assert_eq!(selected(&app), Some("DAN-2"));

    Ok(())
}

#[test]
fn esc_cancels_find_and_restores_selection() -> TestResult {
    let mut app = list_app_with_issues();
    app.reveal_focused(Some(3));

    handle_key(&mut app, press(KeyCode::Char('/')))?;
    for c in "dan-1".chars() {
        handle_key(&mut app, press(KeyCode::Char(c)))?;
    }
    assert_eq!(selected(&app), Some("DAN-1"));

    handle_key(&mut app, press(KeyCode::Esc))?;
    assert!(app.find().is_none());
    assert_eq!(selected(&app), Some("DAN-3"));

    Ok(())
}

#[test]
fn find_matches_on_state_name_and_esc_exits_search() -> TestResult {
    let mut app = list_app_with_issues();
    seed_active(
        &mut app,
        vec![
            sample_issue("i1", "DAN-1"),
            {
                let mut issue = sample_issue("i2", "DAN-2");
                issue.state.name = "In Progress".into();
                issue
            },
            sample_issue("i3", "DAN-3"),
        ],
    );

    handle_key(&mut app, press(KeyCode::Char('/')))?;
    for c in "in progress".chars() {
        handle_key(&mut app, press(KeyCode::Char(c)))?;
    }
    handle_key(&mut app, press(KeyCode::Enter))?;

    assert_eq!(app.ui.find_query.as_deref(), Some("in progress"));
    assert_eq!(selected(&app), Some("DAN-2"));

    handle_key(&mut app, press(KeyCode::Esc))?;
    assert!(app.ui.find_query.is_none());

    Ok(())
}

#[test]
fn transient_status_clears_on_the_next_key() -> TestResult {
    let mut app = list_app_with_issue();
    app.ui.status = Some(Status::Cancelled);

    handle_key(&mut app, press(KeyCode::Char('j')))?;

    assert!(app.ui.status.is_none());

    Ok(())
}

#[test]
fn ctrl_d_and_ctrl_u_scroll_the_detail_by_half_a_page() -> TestResult {
    let mut app = detail_app();
    app.ui.drawn.ticket = Pane {
        rows: 20,
        scroll_max: 40,
    };

    handle_key(
        &mut app,
        KeyEvent::new(KeyCode::Char('d'), KeyModifiers::CONTROL),
    )?;
    assert_eq!(scroll_line(&app)?, 10);

    handle_key(
        &mut app,
        KeyEvent::new(KeyCode::Char('u'), KeyModifiers::CONTROL),
    )?;
    assert_eq!(scroll_line(&app)?, 0);

    Ok(())
}

#[test]
fn ctrl_d_pages_the_focused_list_without_wrapping() -> TestResult {
    let mut app = list_app_with_issues();
    app.ui.drawn.list_rows = 4;

    handle_key(
        &mut app,
        KeyEvent::new(KeyCode::Char('d'), KeyModifiers::CONTROL),
    )?;
    assert_eq!(selected(&app), Some("DAN-3"));

    handle_key(
        &mut app,
        KeyEvent::new(KeyCode::Char('d'), KeyModifiers::CONTROL),
    )?;
    assert_eq!(selected(&app), Some("DAN-3"));

    Ok(())
}

fn seed_active(app: &mut App, issues: Vec<IssueSummary>) {
    let Some(key) = active_key(app) else {
        return;
    };
    app.workspace
        .feeds
        .insert(key, Feed::ready(Page::single(issues), app.now));
}

#[test]
fn states_for_another_team_do_not_fill_the_status_picker() -> TestResult {
    let mut app = detail_app();
    edit(&mut app, 's')?;
    assert_eq!(app.picker().map(|p| &p.kind), Some(&PickerKind::Status));
    assert!(app.overlay_in_flight());

    apply(
        &mut app,
        Message::StatesLoaded {
            team_id: TeamId::from_raw("t_other"),
            states: vec![state_option("s_done", "Done")],
        },
    )?;

    assert!(app.overlay_in_flight());

    let picker = app.picker().ok_or("picker still open")?;
    assert!(
        picker.items.is_empty(),
        "states for another team must not fill this issue's picker"
    );

    Ok(())
}

#[test]
fn the_spinner_ticks_while_a_status_picker_fetches() -> TestResult {
    let mut app = detail_app();
    edit(&mut app, 's')?;
    assert!(app.overlay_in_flight());
    assert!(
        !app.workspace.detail().in_flight(),
        "the background detail is settled, so only the picker can drive the spinner"
    );

    let before = app.ui.spinner.glyph();
    let now = app.now;

    assert_eq!(tick(&mut app, now), Redraw::Needed);
    assert_ne!(app.ui.spinner.glyph(), before);

    Ok(())
}

#[test]
fn members_for_another_team_do_not_fill_the_editor() -> TestResult {
    let mut app = detail_app();
    handle_key(&mut app, press(KeyCode::Char('c')))?;
    assert!(app.editor().is_some());

    apply(
        &mut app,
        Message::MembersLoaded {
            team_id: TeamId::from_raw("t_other"),
            members: vec![member("sam")],
        },
    )?;

    assert!(
        app.editor().ok_or("editor open")?.candidates("").is_empty(),
        "members for another team must not fill this issue's editor"
    );

    Ok(())
}

#[test]
fn a_failed_comment_post_reopens_the_editor_with_the_draft() -> TestResult {
    let mut app = detail_app();
    handle_key(&mut app, press(KeyCode::Char('c')))?;
    for c in "hello".chars() {
        handle_key(&mut app, press(KeyCode::Char(c)))?;
    }

    let command = handle_key(&mut app, ctrl('s'))?.ok_or("the post goes out")?;
    let Effect::Api(posted) = command else {
        return Err("expected an api command".into());
    };
    assert!(app.editor().is_none(), "the editor closes while posting");

    apply(
        &mut app,
        Message::Failed {
            target: posted.failure_target(),
            error: RequestError::Other("boom".into()),
        },
    )?;

    assert_eq!(
        app.editor().map(|editor| editor.text()),
        Some("hello".to_string()),
        "a rejected draft comes back rather than being thrown away"
    );
    assert!(matches!(app.ui.status, Some(Status::Error(_))));

    Ok(())
}

#[test]
fn opening_an_issue_fetches_no_image_until_asked() -> TestResult {
    let mut app = list_app_with_issue();
    let url = upload("trace.png")?;

    let mut detail = sample_detail("i1", "DAN2-7");
    detail.description = Some(format!("look\n\n![trace]({url})"));

    enter(&mut app);

    let opened = effects(apply_all(
        &mut app,
        Message::DetailLoaded {
            detail: Box::new(detail.clone()),
            reveal: Reveal::Keep,
        },
    ))?;

    assert!(
        !opened
            .iter()
            .any(|command| matches!(command, Effect::Image(ImageCommand::Fetch { .. }))),
        "a collapsed image costs nothing until t or I"
    );

    let shown = handle_key(&mut app, press(KeyCode::Char('t')))?;

    assert!(
        matches!(&shown, Some(Effect::Image(ImageCommand::Fetch { url: requested })) if *requested == url),
        "t fetches the image it shows, got {shown:?}"
    );

    let again = effects(apply_all(
        &mut app,
        Message::DetailLoaded {
            detail: Box::new(detail),
            reveal: Reveal::Keep,
        },
    ))?;

    assert!(
        !again
            .iter()
            .any(|command| matches!(command, Effect::Image(ImageCommand::Fetch { .. }))),
        "a cell already in flight is not requested twice"
    );

    Ok(())
}

#[test]
fn capital_i_opens_the_description_image_and_requests_it() -> TestResult {
    let mut app = list_app_with_issue();
    let url = upload("trace.png")?;

    let mut detail = sample_detail("i1", "DAN2-7");
    detail.description = Some(format!("look\n\n![trace]({url})"));

    enter(&mut app);
    apply_all(
        &mut app,
        Message::DetailLoaded {
            detail: Box::new(detail),
            reveal: Reveal::Keep,
        },
    );
    handle_key(&mut app, press(KeyCode::Char('t')))?;

    apply(
        &mut app,
        Message::ImageFailed {
            url: url.clone(),
            reason: ImageFailure::Undecodable,
        },
    )?;

    assert!(
        matches!(
            app.workspace.image(&url).map(Remote::status),
            Some(CacheStatus::Failed(_))
        ),
        "the failure must land on a real cell for the retry to mean anything"
    );

    let opened = handle_key(&mut app, press(KeyCode::Char('I')))?;

    assert!(matches!(app.overlay(), Overlay::Image(_)));
    assert!(
        matches!(opened, Some(Effect::Image(ImageCommand::Fetch { url: u })) if u == url),
        "opening the viewer retries a failed image"
    );

    handle_key(&mut app, press(KeyCode::Esc))?;

    assert!(matches!(app.overlay(), Overlay::None));

    Ok(())
}

#[test]
fn t_toggles_an_image_between_collapsed_and_expanded() -> TestResult {
    let mut app = list_app_with_issue();
    let url = upload("trace.png")?;

    let mut detail = sample_detail("i1", "DAN2-7");
    detail.description = Some(format!("look\n\n![trace]({url})"));

    enter(&mut app);
    apply_all(
        &mut app,
        Message::DetailLoaded {
            detail: Box::new(detail),
            reveal: Reveal::Keep,
        },
    );

    assert!(
        !app.workspace.expanded_images().contains(&url),
        "images start collapsed"
    );

    handle_key(&mut app, press(KeyCode::Char('t')))?;
    assert!(app.workspace.expanded_images().contains(&url), "t expands");

    handle_key(&mut app, press(KeyCode::Char('t')))?;
    assert!(
        !app.workspace.expanded_images().contains(&url),
        "t again collapses"
    );

    Ok(())
}

#[test]
fn expanding_an_image_is_forgotten_on_a_workspace_switch() -> TestResult {
    let mut app = detail_app();
    let url = upload("trace.png")?;

    app.workspace.toggle_images(std::slice::from_ref(&url));
    assert!(app.workspace.expanded_images().contains(&url));

    app.reset_workspace();

    assert!(
        app.workspace.expanded_images().is_empty(),
        "expansion is workspace-scoped state"
    );

    Ok(())
}

#[test]
fn stepping_through_the_popover_fetches_each_image() -> TestResult {
    let mut app = list_app_with_issue();
    let first = upload("one.png")?;
    let second = upload("two.png")?;

    let mut detail = sample_detail("i1", "DAN2-7");
    detail.description = Some(format!("![one]({first})\n\n![two]({second})"));

    enter(&mut app);
    apply_all(
        &mut app,
        Message::DetailLoaded {
            detail: Box::new(detail),
            reveal: Reveal::Keep,
        },
    );

    handle_key(&mut app, press(KeyCode::Char('I')))?;
    assert!(matches!(app.overlay(), Overlay::Image(_)));

    app.workspace.cancel_in_flight();

    let stepped = handle_key(&mut app, press(KeyCode::Char('j')))?;

    match &stepped {
        Some(Effect::Image(ImageCommand::Fetch { url })) => assert_eq!(*url, second),
        other => {
            return Err(format!("stepping to the next image must request it, got {other:?}").into())
        }
    }

    Ok(())
}

#[test]
fn capital_i_reports_when_there_is_no_image() -> TestResult {
    let mut app = detail_app();

    assert!(handle_key(&mut app, press(KeyCode::Char('I')))?.is_none());
    assert_eq!(app.ui.status, Some(Status::NoImages));
    assert!(matches!(app.overlay(), Overlay::None));

    Ok(())
}

#[test]
fn a_failed_image_settles_its_cell() -> TestResult {
    let mut app = list_app_with_issue();
    let url = upload("trace.png")?;
    let mut detail = sample_detail("i1", "DAN2-7");
    detail.description = Some(format!("look\n\n![trace]({url})"));

    enter(&mut app);
    apply_all(
        &mut app,
        Message::DetailLoaded {
            detail: Box::new(detail),
            reveal: Reveal::Keep,
        },
    );
    handle_key(&mut app, press(KeyCode::Char('t')))?;

    apply(
        &mut app,
        Message::ImageFailed {
            url: url.clone(),
            reason: ImageFailure::Undecodable,
        },
    )?;

    assert!(matches!(
        app.workspace.image(&url).map(Remote::status),
        Some(CacheStatus::Failed(_))
    ));

    Ok(())
}

#[test]
fn a_forbidden_image_never_signs_the_viewer_out() -> TestResult {
    let mut app = signed_in();
    let url = upload("trace.png")?;

    assert_eq!(app.session.auth(), AuthState::Authenticated);

    let reply = apply_all(
        &mut app,
        Message::ImageFailed {
            url,
            reason: ImageFailure::Fetch(ImageFetchError::Status(403)),
        },
    );

    assert!(reply.is_empty(), "no token refresh either, got {reply:?}");
    assert_eq!(
        app.session.auth(),
        AuthState::Authenticated,
        "an image host's 403 must not expire the session"
    );

    Ok(())
}

#[test]
fn t_in_reading_mode_shows_only_the_description_images() -> TestResult {
    let mut app = list_app_with_issue();
    let described = upload("described.png")?;
    let commented = upload("commented.png")?;

    let mut detail = sample_detail("i1", "DAN2-7");
    detail.description = Some(format!("look\n\n![shot]({described})"));
    detail.comments = vec![linear_tui::api::Comment {
        id: CommentId::from_raw("c1"),
        parent_id: None,
        author: Some("dan".into()),
        is_mine: true,
        body: format!("![later]({commented})"),
        created_at: Default::default(),
        reactions: Vec::new(),
    }];

    enter(&mut app);
    apply_all(
        &mut app,
        Message::DetailLoaded {
            detail: Box::new(detail),
            reveal: Reveal::Keep,
        },
    );

    handle_key(&mut app, press(KeyCode::Char('t')))?;

    assert!(app.workspace.expanded_images().contains(&described));
    assert!(
        !app.workspace.expanded_images().contains(&commented),
        "comment images wait for that comment to be selected"
    );

    Ok(())
}

#[test]
fn opening_another_issue_frees_the_previous_issues_images() -> TestResult {
    let mut app = list_app_with_issues();
    let url = upload("trace.png")?;

    let mut first = sample_detail("i1", "DAN2-7");
    first.description = Some(format!("look\n\n![trace]({url})"));

    enter(&mut app);
    apply_all(
        &mut app,
        Message::DetailLoaded {
            detail: Box::new(first),
            reveal: Reveal::Keep,
        },
    );
    handle_key(&mut app, press(KeyCode::Char('t')))?;

    assert!(app.workspace.image(&url).is_some());

    move_reading(&mut app, Direction::Next);
    app.workspace
        .set_detail(sample_detail("i2", "DAN2-8"), app.now);

    assert!(
        app.workspace.image(&url).is_none(),
        "only the open issue's images stay in memory"
    );

    Ok(())
}

#[test]
fn expansion_does_not_follow_a_url_into_another_issue() -> TestResult {
    let mut app = list_app_with_issues();
    let url = upload("pixel.gif")?;
    let mut first = sample_detail("i1", "DAN2-7");
    first.description = Some(format!("![shot]({url})"));
    let mut second = sample_detail("i2", "DAN2-8");
    second.description = Some("nothing to see".into());

    enter(&mut app);
    apply_all(
        &mut app,
        Message::DetailLoaded {
            detail: Box::new(first.clone()),
            reveal: Reveal::Keep,
        },
    );
    handle_key(&mut app, press(KeyCode::Char('t')))?;

    assert!(app.workspace.expanded_images().contains(&url));

    move_reading(&mut app, Direction::Next);
    apply_all(
        &mut app,
        Message::DetailLoaded {
            detail: Box::new(second),
            reveal: Reveal::Keep,
        },
    );

    assert!(
        !app.workspace.expanded_images().contains(&url),
        "leaving the issue forgets the consent"
    );

    move_reading(&mut app, Direction::Prev);
    let reopened = effects(apply_all(
        &mut app,
        Message::DetailLoaded {
            detail: Box::new(first),
            reveal: Reveal::Keep,
        },
    ))?;

    assert_eq!(
        app.open_detail().map(|detail| detail.identifier.as_str()),
        Some("DAN2-7")
    );
    assert!(
        !app.workspace.expanded_images().contains(&url),
        "coming back does not restore the consent"
    );
    assert!(
        !reopened
            .iter()
            .any(|command| matches!(command, Effect::Image(ImageCommand::Fetch { .. }))),
        "coming back fetches nothing without a keypress"
    );

    Ok(())
}

#[test]
fn a_reply_for_an_image_nobody_asked_for_is_dropped() -> TestResult {
    let mut app = list_app_with_issue();
    let url = upload("stray.png")?;

    apply(
        &mut app,
        Message::ImageFailed {
            url: url.clone(),
            reason: ImageFailure::Undecodable,
        },
    )?;

    assert!(
        app.workspace.image(&url).is_none(),
        "a late or foreign reply must not grow the cache"
    );

    Ok(())
}

#[test]
fn a_comment_rejected_with_a_401_reopens_the_editor_without_wedging_members() -> TestResult {
    let mut app = detail_app();
    let team = TeamId::from_raw("t_pizza");

    app.session.upsert_account(Account {
        workspace_key: "ws".into(),
        org_name: "Dan".into(),
        credential: Credential::OAuth(OAuthToken::new(
            "access".into(),
            Some("refresh".into()),
            None,
        )),
    });
    assert!(app.session.activate("ws"));

    handle_key(&mut app, press(KeyCode::Char('c')))?;
    apply(
        &mut app,
        Message::Failed {
            target: FailureTarget::Members {
                team_id: team.clone(),
            },
            error: RequestError::Other("members boom".into()),
        },
    )?;

    for c in "hello".chars() {
        handle_key(&mut app, press(KeyCode::Char(c)))?;
    }

    let posted = match handle_key(&mut app, ctrl('s'))? {
        Some(Effect::Api(command)) => command,
        other => return Err(format!("expected the post to go out, got {other:?}").into()),
    };

    let command = apply_all(
        &mut app,
        Message::Failed {
            target: posted.failure_target(),
            error: RequestError::Unauthorised("401".into()),
        },
    );

    assert_eq!(
        app.editor().map(|editor| editor.text()),
        Some("hello".to_string())
    );
    assert!(matches!(
        command,
        Commands::Runtime(RuntimeCommand::RefreshToken { .. })
    ));
    assert!(
        !app.workspace
            .members
            .get(&team)
            .is_some_and(Remote::in_flight),
        "a runtime step cannot carry the paired LoadMembers, so the arm must not begin the cell"
    );

    Ok(())
}

#[test]
fn a_failed_comment_post_is_dropped_once_the_user_has_moved_on() -> TestResult {
    let mut app = detail_app();
    handle_key(&mut app, press(KeyCode::Char('c')))?;
    handle_key(&mut app, press(KeyCode::Char('h')))?;

    let command = handle_key(&mut app, ctrl('s'))?.ok_or("the post goes out")?;
    let Effect::Api(posted) = command else {
        return Err("expected an api command".into());
    };

    handle_key(&mut app, press(KeyCode::Char('?')))?;

    apply(
        &mut app,
        Message::Failed {
            target: posted.failure_target(),
            error: RequestError::Other("boom".into()),
        },
    )?;

    assert!(app.editor().is_none(), "the user has moved on");
    assert!(matches!(app.ui.status, Some(Status::Error(_))));

    Ok(())
}

#[test]
fn a_members_reply_landing_mid_mention_resets_the_selection() -> TestResult {
    let mut app = detail_app();
    handle_key(&mut app, press(KeyCode::Char('c')))?;
    apply(
        &mut app,
        Message::MembersLoaded {
            team_id: TeamId::from_raw("t_pizza"),
            members: vec![member("dan"), member("sam")],
        },
    )?;

    handle_key(&mut app, press(KeyCode::Char('@')))?;
    handle_key(&mut app, press(KeyCode::Down))?;
    assert_eq!(mention_selection(&app), Some(1));

    apply(
        &mut app,
        Message::MembersLoaded {
            team_id: TeamId::from_raw("t_pizza"),
            members: vec![member("sam"), member("dan")],
        },
    )?;

    assert_eq!(
        mention_selection(&app),
        Some(0),
        "a swapped candidate list must not leave the old index pointing at a new person"
    );

    Ok(())
}

fn mention_selection(app: &App) -> Option<usize> {
    app.editor()?.mention()?.state.selected()
}

#[test]
fn a_reply_to_a_reply_is_shown_and_actionable() -> TestResult {
    let mut app = detail_app();
    let mut detail = app.workspace.detail().value().cloned().ok_or("detail")?;
    detail.comments = vec![
        comment("c1", None, "root"),
        comment("c1a", Some("c1"), "reply"),
        comment("c1a1", Some("c1a"), "reply to a reply"),
    ];
    app.workspace.set_detail(detail, app.now);

    let threaded = app.open_detail().ok_or("detail")?.threaded_comments();
    assert_eq!(threaded.len(), 3, "a reply to a reply must be shown");
    let nested = threaded.get(2).ok_or("the nested reply")?;
    assert_eq!(nested.depth, 2);
    assert_eq!(nested.comment.id.as_str(), "c1a1");

    handle_key(&mut app, press(KeyCode::Char('m')))?;
    handle_key(&mut app, press(KeyCode::Char('G')))?;
    handle_key(&mut app, press(KeyCode::Char('r')))?;

    let editor = app
        .editor()
        .ok_or("reply editor open for the deepest comment")?;
    assert!(matches!(&editor.compose, Compose::Reply { parent_id } if parent_id.as_str() == "c1a"));

    Ok(())
}

#[test]
fn updating_an_issue_revalidates_the_list_in_place_without_blanking_it() -> TestResult {
    let mut app = App::new();
    let key = active_key(&app).ok_or("no active feed")?;
    app.workspace.feeds.insert(
        key.clone(),
        Feed::ready(Page::single(vec![sample_issue("i1", "DAN-1")]), app.now),
    );

    apply_all(
        &mut app,
        Message::IssueUpdated {
            id: IssueId::from_raw("i1"),
        },
    );

    assert_eq!(
        app.workspace.issues_in(&app.here().show).len(),
        1,
        "invalidation must revalidate in place, not blank the visible list"
    );
    assert!(
        app.workspace
            .feeds
            .get(&key)
            .ok_or("the feed cell exists")?
            .in_flight(),
        "the feed should be revalidating"
    );

    Ok(())
}

#[test]
fn a_second_refresh_does_not_race_a_first_still_in_flight() -> TestResult {
    let mut app = list_app_with_issue();
    app.follow_selection();

    let first = effects(handle_key_all(&mut app, press(KeyCode::Char('r'))))?;
    assert!(first.iter().any(|command| matches!(
        command,
        Effect::Api(ApiCommand::LoadFeed {
            request: FeedRequest::Refresh,
            ..
        })
    )));

    let second = handle_key(&mut app, press(KeyCode::Char('r')))?;
    assert!(
        second.is_none(),
        "a second refresh while one is in flight must not put a second request on the wire, got {second:?}"
    );

    Ok(())
}

#[test]
fn updating_another_issue_leaves_the_open_detail_untouched() -> TestResult {
    let mut app = detail_app();
    assert!(!app.workspace.detail().in_flight());

    let command = effects(apply_all(
        &mut app,
        Message::IssueUpdated {
            id: IssueId::from_raw("i2"),
        },
    ))?;

    assert!(
        !app.workspace.detail().in_flight(),
        "updating a different issue must not revalidate the open detail"
    );
    assert!(
        !reloads_detail(&command),
        "an unrelated update must not fetch the open detail"
    );

    Ok(())
}

#[test]
fn a_comment_result_for_another_issue_does_not_reload_the_open_detail() -> TestResult {
    let mut app = detail_app();

    let command = effects(apply_all(
        &mut app,
        Message::CommentPosted {
            id: IssueId::from_raw("i2"),
        },
    ))?;

    assert!(!app.workspace.detail().in_flight());
    assert!(!reloads_detail(&command));

    Ok(())
}

#[test]
fn a_reply_for_an_issue_you_left_is_kept_for_your_return() -> TestResult {
    let mut app = list_app_with_issues();
    enter(&mut app);
    app.workspace
        .set_detail(sample_detail("i1", "DAN-1"), app.now);
    app.workspace.begin_detail();

    move_reading(&mut app, Direction::Next);
    app.workspace.begin_detail();

    let mut reply = sample_detail("i1", "DAN-1");
    reply.description = Some("Revalidated".into());
    apply(
        &mut app,
        Message::DetailLoaded {
            detail: Box::new(reply),
            reveal: Reveal::Keep,
        },
    )?;

    assert_eq!(selected(&app), Some("DAN-2"));
    assert!(app.workspace.detail().value().is_none());
    assert!(
        app.workspace.detail().in_flight(),
        "a reply for another issue leaves this one loading"
    );

    move_reading(&mut app, Direction::Prev);

    assert_eq!(
        app.open_detail()
            .and_then(|detail| detail.description.as_deref()),
        Some("Revalidated")
    );

    Ok(())
}

fn filter(text: &str) -> TestResult<linear_tui::api::IssueFilter> {
    Ok(Query::parse(text)
        .map_err(|error| format!("{error:?}"))?
        .filter()
        .clone())
}

fn reloads_detail(commands: &Effects) -> bool {
    commands
        .iter()
        .any(|command| matches!(command, Effect::Api(ApiCommand::LoadDetail { .. })))
}

fn saved_view_app() -> TestResult<App> {
    let mut app = App::new();
    apply_all(
        &mut app,
        Message::CustomViewsLoaded(vec![
            saved_view("v1", "Urgent"),
            saved_view("v2", "Menu ideas"),
        ]),
    );
    let source = Source::parse("view/v1slug").map_err(|error| format!("{error:?}"))?;
    app.visit(|panels, left| panels.peek(source, left));
    app.follow_selection();

    Ok(app)
}

fn listed(app: &App) -> Vec<String> {
    app.listing()
        .rows
        .iter()
        .filter_map(|row| match row {
            linear_tui::tui::panels::Row::Issue(row) => Some(row.issue.identifier.clone()),
            _ => None,
        })
        .collect()
}

fn view_reply(grouping: GroupBy, ordering: Order) -> Message {
    let mut urgent = sample_issue("i2", "DAN-2");
    urgent.priority = linear_tui::api::Priority::Urgent;

    Message::FeedLoaded {
        request: FeedRequest::Refresh,
        feed: FeedPayload::View {
            id: ViewId::from_raw("v1"),
            loaded: linear_tui::api::ViewPage {
                page: Page::single(vec![sample_issue("i1", "DAN-1"), urgent]),
                preferences: linear_tui::api::ViewPreferences { grouping, ordering },
            },
        },
    }
}

fn cycle_sort_until_listed(app: &mut App) {
    for _ in 0..4 {
        handle_key_all(app, press(KeyCode::Char('v')));
        handle_key_all(app, press(KeyCode::Char('s')));

        if app.here().sort == Some(SortBy::Manual) {
            return;
        }
    }
}

#[test]
fn a_view_tab_starts_from_the_views_own_ordering_and_keeps_it_over_a_restart() -> TestResult {
    let mut app = saved_view_app()?;
    let by_priority = Order::Priority(OrderDirection::Usual);

    apply_all(&mut app, view_reply(GroupBy::None, by_priority));
    assert_eq!(listed(&app), ["DAN-2", "DAN-1"]);

    let restored = app.persisted_cache();
    let mut restarted = saved_view_app()?;
    linear_tui::tui::update::restore_feeds(&mut restarted, restored);
    assert_eq!(listed(&restarted), ["DAN-2", "DAN-1"]);

    apply_all(
        &mut app,
        view_reply(GroupBy::None, Order::Priority(OrderDirection::Reversed)),
    );
    assert_eq!(listed(&app), ["DAN-1", "DAN-2"]);

    Ok(())
}

#[test]
fn a_choice_made_before_a_view_loads_survives_its_preferences() -> TestResult {
    let mut app = saved_view_app()?;

    cycle_sort_until_listed(&mut app);
    for _ in 0..5 {
        handle_key_all(&mut app, press(KeyCode::Char('v')));
        handle_key_all(&mut app, press(KeyCode::Char('g')));
    }
    apply_all(
        &mut app,
        view_reply(GroupBy::None, Order::Priority(OrderDirection::Usual)),
    );

    assert_eq!(app.here().group, Some(GroupBy::Status));
    assert_eq!(app.here().sort, Some(SortBy::Manual));
    assert_eq!(listed(&app), ["DAN-1", "DAN-2"]);

    Ok(())
}

#[test]
fn a_choice_equal_to_the_views_own_survives_the_view_changing() -> TestResult {
    let mut app = saved_view_app()?;
    apply_all(&mut app, view_reply(GroupBy::None, Order::Listed));

    cycle_sort_until_listed(&mut app);
    apply_all(
        &mut app,
        view_reply(GroupBy::None, Order::Priority(OrderDirection::Usual)),
    );

    assert_eq!(listed(&app), ["DAN-1", "DAN-2"]);

    Ok(())
}

#[test]
fn a_feed_cut_short_on_disk_is_loaded_again_at_startup() -> TestResult {
    for source in ["view/v1slug", "ENG-1"] {
        let open = || -> TestResult<App> {
            let mut app = saved_view_app()?;
            let source = Source::parse(source).map_err(|error| format!("{error:?}"))?;
            app.visit(|panels, left| panels.peek(source, left));
            app.follow_selection();
            Ok(app)
        };
        let mut app = open()?;
        let key = active_key(&app).ok_or("a feed")?;
        let mut items: Vec<IssueSummary> = (0..150)
            .map(|n| sample_issue(&format!("i{n}"), &format!("DAN-{n}")))
            .collect();
        items.last_mut().ok_or("an issue")?.priority = Priority::Urgent;

        apply_all(
            &mut app,
            Message::FeedLoaded {
                request: FeedRequest::Refresh,
                feed: FeedPayload::for_key(key.clone(), Page::single(items)),
            },
        );

        let mut restarted = open()?;
        linear_tui::tui::update::restore_feeds(&mut restarted, app.persisted_cache());
        let commands = linear_tui::tui::update::initial_commands(&mut restarted);

        assert!(
            commands.iter().any(|command| matches!(
                command,
                Effect::Api(ApiCommand::LoadFeed { key: loaded, .. }) if *loaded == key
            )),
            "{source} is not loaded again"
        );
    }

    Ok(())
}

#[test]
fn a_negated_state_term_still_hides_finished_tickets() -> TestResult {
    let mut app = App::new();
    let source = Source::parse("assignee:me -state:todo").map_err(|error| format!("{error:?}"))?;
    app.visit(|panels, left| panels.peek(source, left));
    app.follow_selection();
    let key = active_key(&app).ok_or("a feed")?;
    let mut closed = sample_issue("i2", "DAN-2");
    closed.state.state_type = StateType::Completed;

    apply_all(
        &mut app,
        Message::FeedLoaded {
            request: FeedRequest::Refresh,
            feed: FeedPayload::for_key(
                key,
                Page::single(vec![sample_issue("i1", "DAN-1"), closed]),
            ),
        },
    );

    assert_eq!(listed(&app), ["DAN-1"]);

    Ok(())
}

fn move_reading(app: &mut App, direction: Direction) {
    app.leave_main();
    app.step_selection(direction);
    enter(app);
}

fn selected(app: &App) -> Option<&str> {
    app.selected_issue().map(|issue| issue.identifier.as_str())
}

fn active_key(app: &App) -> Option<FeedKey> {
    app.workspace.feed_key(&app.here().show)
}

fn enter(app: &mut App) {
    app.follow_selection();
    let _ = handle_key_all(app, press(KeyCode::Enter));
}

fn list_app_with_issue() -> App {
    let mut app = App::new();
    seed_active(&mut app, vec![sample_issue("i1", "DAN2-7")]);
    app
}

fn list_app_with_issues() -> App {
    let mut app = App::new();
    seed_active(
        &mut app,
        vec![
            sample_issue("i1", "DAN-1"),
            sample_issue("i2", "DAN-2"),
            sample_issue("i3", "DAN-3"),
        ],
    );
    app
}

fn tall_reading_app() -> TestResult<App> {
    let mut app = detail_app();
    let mut detail = app.workspace.detail().value().cloned().ok_or("detail")?;
    detail.description = Some(format!("{}needle", "filler\n\n".repeat(40)));
    app.workspace.set_detail(detail, app.now);

    Ok(app)
}

fn detail_app() -> App {
    let mut app = list_app_with_issue();
    enter(&mut app);
    app.workspace
        .set_detail(sample_detail("i1", "DAN2-7"), app.now);
    app
}

fn saved_view(id: &str, name: &str) -> linear_tui::api::SavedView {
    linear_tui::api::SavedView {
        id: ViewId::from_raw(id),
        name: name.into(),
        slug: format!("{id}slug"),
    }
}

fn sample_issue(id: &str, identifier: &str) -> linear_tui::api::IssueSummary {
    linear_tui::api::IssueSummary {
        title: Some("Title".into()),
        url: format!("https://linear.app/dans-donuts/issue/{identifier}"),
        branch_name: format!("dan/{}", identifier.to_lowercase()),
        team_id: TeamId::from_raw("t_pizza"),
        ..base_issue(id, identifier)
    }
}

fn sample_detail(id: &str, identifier: &str) -> linear_tui::api::IssueDetail {
    linear_tui::api::IssueDetail {
        id: IssueId::from_raw(id),
        identifier: identifier.into(),
        title: Some("Title".into()),
        description: Some("Body".into()),
        url: format!("https://linear.app/dans-donuts/issue/{identifier}"),
        state: linear_tui::api::WorkflowState {
            name: "Todo".into(),
            state_type: linear_tui::api::StateType::Unstarted,
        },
        priority: linear_tui::api::Priority::None,
        assignee: None,
        labels: vec![],
        comments: vec![],
        reactions: vec![],
        branch_name: format!("dan/{}", identifier.to_lowercase()),
        team_id: TeamId::from_raw("t_pizza"),
        updated_at: linear_tui::api::Timestamp::default(),
        parent: None,
        children: vec![],
        pull_requests: vec![],
    }
}

fn comment(id: &str, parent: Option<&str>, body: &str) -> linear_tui::api::Comment {
    linear_tui::api::Comment {
        id: CommentId::from_raw(id),
        parent_id: parent.map(CommentId::from_raw),
        author: Some("dan".into()),
        is_mine: true,
        body: body.into(),
        created_at: linear_tui::api::Timestamp::from("2026-07-16T09:00:00Z"),
        reactions: vec![],
    }
}

#[test]
fn an_auth_failure_prompts_reauth_until_the_session_recovers() -> TestResult {
    let mut app = signed_in();

    apply(
        &mut app,
        Message::Failed {
            target: FailureTarget::CustomViews,
            error: RequestError::Unauthorised("Linear returned HTTP 401".into()),
        },
    )?;
    assert_eq!(
        app.session.auth(),
        AuthState::Unauthenticated,
        "an auth failure should prompt re-auth"
    );

    apply(&mut app, Message::SessionLoaded(session("dan")))?;
    assert_eq!(
        app.session.auth(),
        AuthState::Authenticated,
        "a successful session means auth is healthy again"
    );

    Ok(())
}

#[test]
fn a_non_auth_failure_leaves_us_authenticated() -> TestResult {
    let mut app = signed_in();

    apply(
        &mut app,
        Message::Failed {
            target: FailureTarget::CustomViews,
            error: RequestError::Other("Linear returned HTTP 500".into()),
        },
    )?;

    assert_eq!(app.session.auth(), AuthState::Authenticated);

    Ok(())
}

#[test]
fn a_failed_session_load_is_retryable_rather_than_ephemeral() -> TestResult {
    assert!(
        matches!(
            ApiCommand::LoadSession.failure_target(),
            FailureTarget::Session
        ),
        "a session load must route its failure to a named, retryable target"
    );

    let mut app = list_app_with_issue();
    assert!(app.workspace.session.value().is_none());

    apply(
        &mut app,
        Message::Failed {
            target: ApiCommand::LoadSession.failure_target(),
            error: RequestError::Other("Linear returned HTTP 500".into()),
        },
    )?;
    assert!(app.workspace.session.is_failed());
    assert!(matches!(app.ui.status, Some(Status::Error(_))));

    let command = effects(handle_key_all(&mut app, press(KeyCode::Char('r'))))?;
    let retried = command
        .iter()
        .any(|c| matches!(c, Effect::Api(ApiCommand::LoadSession)));
    assert!(
        retried,
        "a failed session must be retried by reload, not stranded on 'connecting…'"
    );

    Ok(())
}

fn oauth_app(refresh_token: Option<&str>, expires_at: Option<i64>) -> App {
    let mut app = App::new();
    app.now = Timestamp::from_epoch(1_000);
    app.session.upsert_account(Account {
        workspace_key: "ws".into(),
        org_name: "Dan".into(),
        credential: Credential::OAuth(OAuthToken::new(
            "access".into(),
            refresh_token.map(String::from),
            expires_at,
        )),
    });
    assert!(app.session.activate("ws"));
    app
}

fn auth_failure() -> Message {
    Message::Failed {
        target: FailureTarget::CustomViews,
        error: RequestError::Unauthorised("Linear returned HTTP 401".into()),
    }
}

#[test]
fn an_auth_failure_with_a_refresh_token_refreshes_rather_than_prompting() {
    let mut app = oauth_app(Some("refresh"), None);

    let command = apply_all(&mut app, auth_failure());

    assert!(matches!(app.session.auth(), AuthState::Refreshing { .. }));
    assert!(matches!(
        command,
        Commands::Runtime(RuntimeCommand::RefreshToken { .. })
    ));
}

#[test]
fn a_token_refreshed_after_a_workspace_switch_updates_the_old_account_without_reconnecting(
) -> TestResult {
    let mut app = oauth_app(Some("refresh"), None);
    app.session.upsert_account(Account {
        workspace_key: "other".into(),
        org_name: "Other".into(),
        credential: Credential::PersonalKey("k".into()),
    });
    app.session.begin_refresh(app.now);
    assert!(app.session.activate("other"));

    let command = apply_all(
        &mut app,
        Message::TokenRefreshed {
            workspace_key: "ws".into(),
            refreshed: Credential::OAuth(OAuthToken::new(
                "access".into(),
                Some("refresh".into()),
                None,
            )),
            credential: Credential::OAuth(OAuthToken::new(
                "new-access".into(),
                Some("new-refresh".into()),
                Some(9_999),
            )),
        },
    );

    assert!(
        matches!(command, Commands::Runtime(RuntimeCommand::SaveAccounts)),
        "a refresh for a workspace we have left is saved and must not reconnect"
    );

    let refreshed = app
        .session
        .account("ws")
        .ok_or("the old account is still known")?;

    assert!(
        matches!(&refreshed.credential, Credential::OAuth(token) if token.access_token == "new-access"),
        "the new token belongs to the workspace that asked for it"
    );
    assert_eq!(
        app.session.active_workspace(),
        Some("other"),
        "the active workspace is untouched"
    );

    Ok(())
}

#[test]
fn a_refresh_failure_for_an_inactive_workspace_does_not_expire_the_active_one() -> TestResult {
    let mut app = oauth_app(Some("refresh"), None);
    app.session.upsert_account(Account {
        workspace_key: "other".into(),
        org_name: "Other".into(),
        credential: Credential::PersonalKey("k".into()),
    });
    assert!(app.session.activate("other"));

    apply(
        &mut app,
        Message::SignInExpired {
            workspace_key: "ws".into(),
        },
    )?;

    assert_eq!(app.session.auth(), AuthState::Authenticated);

    Ok(())
}

#[test]
fn further_auth_failures_while_refreshing_do_not_refresh_again() -> TestResult {
    let mut app = oauth_app(Some("refresh"), None);
    apply_all(&mut app, auth_failure());

    let command = apply(&mut app, auth_failure())?;

    assert!(matches!(app.session.auth(), AuthState::Refreshing { .. }));
    assert!(command.is_none());

    Ok(())
}

#[test]
fn an_auth_failure_without_a_refresh_token_prompts_reauth() -> TestResult {
    let mut app = oauth_app(None, None);

    apply(&mut app, auth_failure())?;

    assert_eq!(app.session.auth(), AuthState::Unauthenticated);

    Ok(())
}

#[test]
fn a_refreshed_token_updates_the_account_and_reconnects() -> TestResult {
    let mut app = oauth_app(Some("refresh"), None);
    app.session.begin_refresh(app.now);

    let command = apply_all(
        &mut app,
        Message::TokenRefreshed {
            workspace_key: "ws".into(),
            refreshed: Credential::OAuth(OAuthToken::new(
                "access".into(),
                Some("refresh".into()),
                None,
            )),
            credential: Credential::OAuth(OAuthToken::new(
                "new-access".into(),
                Some("new-refresh".into()),
                Some(9_999),
            )),
        },
    );

    assert_eq!(app.session.auth(), AuthState::Authenticated);
    assert!(matches!(
        command,
        Commands::Runtime(RuntimeCommand::Reconnect)
    ));
    match &app
        .session
        .saved_accounts()
        .first()
        .ok_or("an account is stored")?
        .credential
    {
        Credential::OAuth(token) => assert_eq!(token.access_token, "new-access"),
        other => return Err(format!("expected OAuth, got {other:?}").into()),
    }

    Ok(())
}

#[test]
fn a_failed_refresh_prompts_reauth() -> TestResult {
    let mut app = oauth_app(Some("refresh"), None);
    app.session.begin_refresh(app.now);

    apply(
        &mut app,
        Message::SignInExpired {
            workspace_key: "ws".into(),
        },
    )?;

    assert_eq!(app.session.auth(), AuthState::Unauthenticated);

    Ok(())
}

#[test]
fn a_refresh_whose_reply_never_lands_expires_on_tick_and_forces_a_repaint() {
    let mut app = oauth_app(Some("refresh"), None);
    app.session.begin_refresh(Timestamp::from_epoch(0));
    assert!(matches!(app.session.auth(), AuthState::Refreshing { .. }));

    let redraw = tick(&mut app, Timestamp::from_epoch(10_000));

    assert_eq!(
        app.session.auth(),
        AuthState::Unauthenticated,
        "a refresh with no settling reply must not stay Refreshing forever"
    );
    assert_eq!(
        redraw,
        Redraw::Needed,
        "expiring a stuck refresh must repaint so 'press w' appears without a keypress"
    );
}

#[test]
fn proactive_refresh_fires_only_when_the_token_is_near_expiry() {
    let mut not_expiring = oauth_app(Some("refresh"), Some(1_000 + 3_600));
    assert!(not_expiring.maybe_refresh_token().is_empty());
    assert_eq!(not_expiring.session.auth(), AuthState::Authenticated);

    let mut expiring = oauth_app(Some("refresh"), Some(1_000 + 30));
    let command = expiring.maybe_refresh_token();
    assert!(matches!(
        command,
        Commands::Runtime(RuntimeCommand::RefreshToken { .. })
    ));
    assert!(matches!(
        expiring.session.auth(),
        AuthState::Refreshing { .. }
    ));
}

#[test]
fn an_async_error_survives_an_unrelated_keystroke() -> TestResult {
    let mut app = list_app_with_issue();

    apply(
        &mut app,
        Message::Failed {
            target: FailureTarget::CustomViews,
            error: RequestError::Other("boom".into()),
        },
    )?;
    assert!(matches!(app.ui.status, Some(Status::Error(_))));

    handle_key(&mut app, press(KeyCode::Insert))?;

    assert!(
        matches!(app.ui.status, Some(Status::Error(_))),
        "a no-op keystroke must not wipe an async error"
    );

    Ok(())
}

fn session(name: &str) -> linear_tui::api::Session {
    linear_tui::api::Session {
        user: linear_tui::api::User {
            is_me: true,
            ..member(name)
        },
        org_name: "Dan's Donuts".into(),
        org_url_key: "dans-donuts".into(),
    }
}

fn member(name: &str) -> linear_tui::api::User {
    linear_tui::api::User {
        id: UserId::from_raw(format!("u_{name}")),
        name: name.into(),
        display_name: name.into(),
        url: format!("https://linear.app/dans-donuts/profiles/{name}"),
        is_me: false,
    }
}

fn state_option(id: &str, name: &str) -> linear_tui::api::StateOption {
    linear_tui::api::StateOption {
        id: StateId::from_raw(id),
        name: name.into(),
        state_type: linear_tui::api::StateType::Completed,
    }
}

fn detail_app_with_comments() -> TestResult<App> {
    let mut app = detail_app();
    let mut detail = app.workspace.detail().value().cloned().ok_or("detail")?;
    detail.comments = vec![
        comment("c1", None, "root comment"),
        comment("c1a", Some("c1"), "a reply"),
        comment("c2", None, "another root"),
    ];
    app.workspace.set_detail(detail, app.now);

    Ok(app)
}

#[test]
fn a_ticket_only_the_open_detail_knows_is_recorded_at_its_newest() {
    let mut app = App::new();
    app.workspace.show(Some(IssueId::from_raw("i1")));
    let mut detail = sample_detail("i1", "DAN2-7");
    detail.updated_at = Timestamp::from_epoch(20);
    app.workspace.set_detail(detail, app.now);

    app.record_recent(sample_issue("i1", "DAN2-7"));

    assert_eq!(
        app.workspace
            .recently_viewed
            .first()
            .map(|issue| issue.updated_at),
        Some(Timestamp::from_epoch(20))
    );
}
