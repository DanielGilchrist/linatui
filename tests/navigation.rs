#[path = "support/home.rs"]
mod home;
#[path = "support/items.rs"]
mod items;
mod support;

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use home::{clock, open_home, settle_shown};
use items::{base_issue, base_notification};
use linear_tui::api::fixture::FixtureClient;
use linear_tui::api::PullRequestState;
use linear_tui::api::{
    Credential, Cursor, IssueId, IssueRef, IssueSummary, NotificationId, NotificationItem,
    OAuthToken, Page, ParentIssue, Priority, SortBy, StateType, Timestamp, WorkflowState,
};
use linear_tui::github::{Checks, PullAddress, PullDetails, PullFailure};
use linear_tui::store::Account;
use linear_tui::tui::action::{Action, Entry, GO_GROUP};
use linear_tui::tui::app::App;
use linear_tui::tui::feed::FeedRequest;
use linear_tui::tui::focus::{Direction, Face, Focus, Reveal};
use linear_tui::tui::message::{
    ApiCommand, Commands, Effect, FailureTarget, FeedPayload, ImageCommand, Message,
    PlatformCommand, RequestError, StoreCommand,
};
use linear_tui::tui::overlay::{Help, Overlay};
use linear_tui::tui::panels::{arrivals, unseen, Memory, Panels, RowKey, Setup, Source};
use linear_tui::tui::related::Relative;
use linear_tui::tui::render_to_string;
use linear_tui::tui::run::settle;
use linear_tui::tui::status::Status;
use linear_tui::tui::update::{apply, handle_key, reconnect, tick};

type TestResult<T = ()> = Result<T, Box<dyn std::error::Error>>;

struct Driver {
    app: App,
    client: FixtureClient,
    stored: Vec<StoreCommand>,
}

impl Driver {
    async fn start() -> Self {
        Self::with(FixtureClient::sample()).await
    }

    async fn with_related_tickets() -> Self {
        let donuts = FixtureClient::from_path("fixtures/dans-donuts.json").expect("the fixture");

        Self::with(donuts).await
    }

    async fn with(client: FixtureClient) -> Self {
        Self {
            app: open_home(&client).await,
            client,
            stored: Vec::new(),
        }
    }

    async fn settle_shown(&mut self) {
        settle_shown(&mut self.app, &self.client).await;
    }

    async fn press(&mut self, keys: &str) {
        for c in keys.chars() {
            let code = match c {
                '\n' => KeyCode::Enter,
                '\t' => KeyCode::Tab,
                '~' => KeyCode::Esc,
                _ => KeyCode::Char(c),
            };
            let pressed = handle_key(&mut self.app, KeyEvent::new(code, KeyModifiers::NONE));

            let mut remaining = linear_tui::tui::message::Effects::default();
            if let Commands::Effects(effects) = pressed {
                for effect in effects {
                    match effect {
                        Effect::Store(command) => self.stored.push(command),
                        other => remaining.push(other),
                    }
                }
            }

            settle(&mut self.app, &self.client, remaining.into()).await;
            self.settle_shown().await;
        }
    }

    fn selected(&self) -> Option<&str> {
        self.app
            .selected_issue()
            .map(|issue| issue.identifier.as_str())
    }

    fn frame(&mut self) -> String {
        render_to_string(&mut self.app, 160, 44)
    }

    fn footer(&mut self) -> String {
        self.frame().lines().last().unwrap_or_default().to_string()
    }

    fn arrive(&mut self, identifier: &str) -> TestResult {
        let source = self.app.here().show.clone();
        let key = self.app.workspace.feed_key(&source).ok_or("a feed")?;
        let mut items: Vec<IssueSummary> = self.app.workspace.issues_in(&source).to_vec();
        let mut arrival = items.first().cloned().ok_or("an issue to copy")?;
        arrival.id = IssueId::from_raw("arrival");
        arrival.identifier = identifier.into();
        items.push(arrival);

        apply(
            &mut self.app,
            Message::FeedLoaded {
                request: FeedRequest::Refresh,
                feed: FeedPayload::for_key(key, Page::single(items)),
            },
        );

        Ok(())
    }
}

#[tokio::test]
async fn the_main_panel_follows_the_list_and_the_panel() {
    let mut driver = Driver::start().await;
    assert_eq!(driver.selected(), Some("DAN2-7"));

    driver.press("j").await;
    assert_eq!(driver.selected(), Some("DAN-10"));
    assert!(driver.frame().contains("enter DAN-10"));

    driver.press("3").await;
    assert_eq!(driver.selected(), Some("DAN2-7"));
    assert_eq!(driver.app.facing(), Face::Conversation);
}

#[tokio::test]
async fn enter_reads_the_ticket_and_m_the_conversation_from_every_panel() {
    for panel in ["1", "3"] {
        for (key, face) in [("\n", Face::Ticket), ("m", Face::Conversation)] {
            let mut driver = Driver::start().await;
            driver.press(panel).await;
            assert!(driver.frame().contains("enter DAN2-7 │ m Conversation"));

            driver.press(key).await;
            assert_eq!(driver.app.focus(), Focus::Main(face), "{panel} {key:?}");
        }
    }
}

#[tokio::test]
async fn j_and_k_stop_at_the_ends_of_a_panel() {
    let mut driver = Driver::start().await;

    driver.press("k").await;
    assert_eq!(driver.selected(), Some("DAN2-7"));

    driver.press("jjjjjjjjjjjj").await;
    assert_eq!(driver.selected(), Some("DAN-15"));

    driver.press("j").await;
    assert_eq!(driver.selected(), Some("DAN-15"));
}

#[tokio::test]
async fn tab_cycles_the_left_panels_and_never_enters_the_main_one() {
    let mut driver = Driver::start().await;
    let mut visited = Vec::new();

    for _ in 0..3 {
        driver.press("\t").await;
        assert_eq!(driver.app.focus(), Focus::List);
        visited.push(driver.app.workspace.panels.current());
    }

    assert_eq!(visited, [1, 2, 0]);
}

#[tokio::test]
async fn esc_lands_exactly_where_you_were() {
    let mut driver = Driver::start().await;
    driver.press("j").await;
    let before = driver.frame();

    driver.press("\n").await;
    assert_eq!(driver.app.focus(), Focus::Main(Face::Ticket));

    driver.press("m").await;
    assert_eq!(driver.app.focus(), Focus::Main(Face::Conversation));

    driver.press("m").await;
    assert_eq!(driver.app.focus(), Focus::Main(Face::Ticket));

    driver.press("~").await;
    assert_eq!(driver.app.focus(), Focus::List);
    assert_eq!(driver.frame(), before);
}

#[tokio::test]
async fn a_tab_remembers_its_place() {
    let mut driver = Driver::start().await;
    driver.press("jj").await;
    let place = driver.selected().map(String::from);

    driver.press("][3\t").await;

    assert_eq!(driver.selected().map(String::from), place);
}

#[tokio::test]
async fn an_arrival_leaves_the_selection_alone_and_a_goes_to_it() -> TestResult {
    let mut driver = Driver::start().await;
    driver.press("j").await;

    driver.arrive("DAN-99")?;

    assert_eq!(driver.selected(), Some("DAN-10"));
    assert!(driver.frame().contains("Assigned +1"));

    driver.press("a").await;
    assert_eq!(driver.selected(), Some("DAN-99"));
    assert!(
        !driver.frame().contains("Assigned +"),
        "looking at it clears the badge"
    );

    Ok(())
}

#[tokio::test]
async fn an_arrival_keeps_its_badge_until_you_look() -> TestResult {
    let mut driver = Driver::start().await;
    driver.arrive("DAN-99")?;

    driver.press("3").await;
    assert!(driver.frame().contains("Assigned +1"));

    driver.press("1U").await;
    assert!(!driver.frame().contains("Assigned +"));

    Ok(())
}

#[tokio::test]
async fn u_marks_an_inbox_item_read_and_moves_to_the_next_unread() {
    let mut driver = Driver::start().await;
    driver.press("3").await;
    assert!(driver.frame().contains("Inbox +2"));

    driver.press("u").await;

    assert_eq!(driver.selected(), Some("DAN-10"));
    assert!(driver.frame().contains("Inbox +1"));
}

#[tokio::test]
async fn the_queue_is_ordered_by_hand() {
    let mut driver = Driver::start().await;
    driver.press(" j 2").await;
    assert_eq!(driver.selected(), Some("DAN2-7"));

    driver.press("j<").await;
    assert_eq!(driver.selected(), Some("DAN-10"));

    let queued: Vec<&str> = driver
        .app
        .workspace
        .panels
        .memory()
        .queue
        .iter()
        .map(|issue| issue.identifier.as_str())
        .collect();
    assert_eq!(queued, ["DAN-10", "DAN2-7"]);

    driver.press(" ").await;
    assert_eq!(driver.app.workspace.panels.memory().queue.len(), 1);
}

#[tokio::test]
async fn an_opened_tab_is_saved_only_when_kept() {
    let mut driver = Driver::start().await;

    driver.press("goteam:dan\n").await;
    assert_eq!(driver.app.here().show.to_string(), "team:dan");
    assert!(!saves_setup(&driver));

    driver.press("p").await;
    assert!(saves_setup(&driver));

    driver.press("~").await;
    assert_eq!(
        driver.app.here().show.to_string(),
        "team:dan",
        "a kept tab no longer closes"
    );
}

#[tokio::test]
async fn esc_closes_an_opened_tab_and_returns() {
    let mut driver = Driver::start().await;
    driver.press("jgoteam:dan\n~").await;

    assert_eq!(driver.app.here().show.to_string(), "assignee:me");
    assert_eq!(driver.selected(), Some("DAN-10"));
}

#[tokio::test]
async fn a_bad_filter_keeps_the_picker_open() {
    let mut driver = Driver::start().await;
    driver.press("gocolour:red\n").await;

    let frame = driver.frame();
    assert!(frame.contains("Unknown filter \"colour\""), "{frame}");
}

#[tokio::test]
async fn setup_changes_can_be_undone() {
    let mut driver = Driver::start().await;

    driver.press("Tx~").await;
    assert_eq!(driver.app.workspace.panels.tabs(0).len(), 1);

    driver.press("Tu~").await;
    assert_eq!(driver.app.workspace.panels.tabs(0).len(), 2);
}

#[tokio::test]
async fn removing_a_panel_keeps_the_rest() {
    let mut driver = Driver::start().await;
    driver.press("2Tx~").await;

    assert_eq!(driver.app.workspace.panels.count(), 2);
    assert!(driver.frame().contains("2 Inbox") || driver.frame().contains("2 [ Inbox"));
}

#[tokio::test]
async fn a_key_that_does_nothing_says_so() {
    let mut driver = Driver::start().await;
    driver.press("h").await;

    assert_eq!(driver.app.ui.status, Some(Status::DeadKey("h".into())));
    assert!(driver.footer().contains("h does nothing here"));
}

#[tokio::test]
async fn help_runs_the_key_it_found() {
    let mut driver = Driver::start().await;
    driver.press("?queue\n").await;

    assert_eq!(driver.app.workspace.panels.memory().queue.len(), 1);
}

#[tokio::test]
async fn opening_a_ticket_puts_it_in_recently_viewed() {
    let mut driver = Driver::start().await;
    driver.press("\n~").await;

    handle_key(
        &mut driver.app,
        KeyEvent::new(KeyCode::Char('o'), KeyModifiers::CONTROL),
    );

    assert_eq!(driver.app.here().show, Source::Recent);
    assert_eq!(driver.selected(), Some("DAN2-7"));
}

fn presses(keys: &str) -> Vec<KeyEvent> {
    let plain = |code| KeyEvent::new(code, KeyModifiers::NONE);

    match keys {
        "enter" => vec![plain(KeyCode::Enter)],
        "esc" => vec![plain(KeyCode::Esc)],
        "tab" => vec![plain(KeyCode::Tab)],
        "space" => vec![plain(KeyCode::Char(' '))],
        "ctrl-o" => vec![KeyEvent::new(KeyCode::Char('o'), KeyModifiers::CONTROL)],
        letters => letters.chars().map(|c| plain(KeyCode::Char(c))).collect(),
    }
}

fn action_of(focus: Focus, keys: &str) -> Option<Action> {
    match presses(keys).as_slice() {
        [only] => Action::from_key(focus, *only),
        [first, then] if Action::from_key(focus, *first) == Some(Action::GoPrefix) => {
            GO_GROUP.resolve(*then)
        }
        _ => None,
    }
}

const PLACES: [&str; 14] = [
    "",
    "j",
    "2",
    "3",
    "3u",
    " j 2",
    "\n",
    "m",
    "3\n",
    "z",
    "goteam:dan\n",
    "gorecent\n",
    "\n~gorecent\n",
    "goDAN-10\n",
];

const RELATED_PLACES: [&str; 4] = ["mgg", "jjmgg", "jjmgg\n", "jjmgg\nm"];

#[tokio::test]
async fn every_key_the_help_lists_does_something() {
    listed_keys_act(&PLACES, Driver::start).await;
}

#[tokio::test]
async fn every_key_listed_among_related_tickets_does_something() {
    listed_keys_act(&RELATED_PLACES, Driver::with_related_tickets).await;
}

async fn listed_keys_act(places: &[&str], start: impl AsyncFn() -> Driver) {
    for place in places {
        let mut driver = start().await;
        driver.press(place).await;
        driver.frame();

        let focus = driver.app.focus();
        let help = Help::new(&driver.app);

        for choice in help.entries().flat_map(Entry::choices) {
            let keys = choice.keys.as_str();
            assert_eq!(
                action_of(focus, keys),
                Some(choice.action),
                "{place:?}: {keys}"
            );

            let mut driver = start().await;
            driver.press(place).await;
            driver.frame();
            driver.app.ui.status = None;

            for key in presses(keys) {
                handle_key(&mut driver.app, key);
            }

            assert!(
                !matches!(
                    driver.app.ui.status,
                    Some(
                        Status::DeadKey(_)
                            | Status::NeedHighlightedIssue
                            | Status::NoComments
                            | Status::NoImages
                            | Status::NoPanel(_)
                            | Status::NotYourComment
                            | Status::NothingToSearch
                            | Status::MainHidden
                            | Status::QueueSorted(_)
                    )
                ),
                "{place:?}: {keys} is listed but says {:?}",
                driver.app.ui.status
            );
        }
    }
}

fn listed(app: &App) -> Vec<(String, String)> {
    Help::new(app)
        .entries()
        .map(|entry| (entry.keys(), entry.label().to_string()))
        .collect()
}

#[tokio::test]
async fn help_while_reading_leaves_out_the_list_keys() {
    let mut driver = Driver::start().await;
    driver.press("\n").await;

    let keys: Vec<String> = listed(&driver.app)
        .into_iter()
        .map(|(keys, _)| keys)
        .collect();

    for list_only in ["enter", "tab", "J K", "[ ]", "U", "."] {
        assert!(!keys.iter().any(|key| key == list_only), "{list_only}");
    }

    assert!(keys.iter().any(|key| key == "1-9"));
}

#[tokio::test]
async fn an_empty_conversation_offers_only_what_works_there() {
    let mut driver = Driver::start().await;

    while driver.app.has_comments() {
        let before = driver.selected().map(String::from);
        driver.press("j").await;
        assert_ne!(driver.selected().map(String::from), before);
    }

    driver.press("m").await;
    assert_eq!(driver.app.focus(), Focus::Main(Face::Conversation));

    let listed = listed(&driver.app);

    for absent in ["e", "+", "r", "d"] {
        assert!(!listed.iter().any(|(keys, _)| keys == absent), "{absent}");
    }

    assert!(listed.contains(&("c".into(), "comment".into())));
}

#[tokio::test]
async fn help_search_offers_each_direction_on_its_own() {
    let mut driver = Driver::start().await;

    driver.press("?] next\n").await;
    assert_eq!(driver.app.workspace.panels.active_index(0), 1);

    driver.press("?[ previous\n").await;
    assert_eq!(driver.app.workspace.panels.active_index(0), 0);

    driver.press("?panel 3\n").await;
    assert_eq!(driver.app.workspace.panels.current(), 2);
}

#[tokio::test]
async fn finished_rows_cannot_be_hidden_where_they_always_show() {
    let mut driver = Driver::start().await;
    driver.press("\n~gorecent\n").await;
    assert_eq!(driver.app.here().show, Source::Recent);

    driver.press(".").await;

    assert_eq!(driver.app.ui.status, Some(Status::DeadKey(".".into())));
    assert!(!driver.app.workspace.panels.shows_closed(&Source::Recent));
}

#[tokio::test]
async fn seeing_everything_is_only_for_ticket_feeds() {
    for place in ["2", "3"] {
        let mut driver = Driver::start().await;
        driver.press(place).await;
        assert!(!listed(&driver.app).iter().any(|(keys, _)| keys == "U"));

        driver.press("U").await;
        assert_eq!(driver.app.ui.status, Some(Status::DeadKey("U".into())));
    }
}

#[tokio::test]
async fn a_view_loaded_while_the_open_picker_is_up_appears_in_it() {
    let mut driver = Driver::start().await;
    let views = std::mem::take(&mut driver.app.workspace.saved_views);
    let name = views
        .value()
        .and_then(|views| views.first())
        .map(|view| view.name.clone())
        .unwrap_or_default();
    assert!(!name.is_empty());

    for key in presses("go") {
        handle_key(&mut driver.app, key);
    }
    for _ in 0..20 {
        handle_key(
            &mut driver.app,
            KeyEvent::new(KeyCode::Down, KeyModifiers::NONE),
        );
    }
    let highlighted = picked(&driver.app);
    assert!(highlighted.is_some());
    assert!(!driver.frame().contains(&name));

    driver.app.workspace.saved_views = views;

    assert!(driver.frame().contains(&name));
    assert_eq!(picked(&driver.app), highlighted);
}

fn picked(app: &App) -> Option<Source> {
    match app.overlay() {
        Overlay::Open(picker) => picker
            .selected(&app.workspace)
            .map(|candidate| candidate.source),
        _ => None,
    }
}

fn saves_setup(driver: &Driver) -> bool {
    driver
        .stored
        .iter()
        .any(|command| matches!(command, StoreCommand::SaveSetup(_)))
}

const ASSIGNED: &str = "[[panel]]\ntab = [{ show = \"assignee:me\" }]\n";

fn app_with(setup: &str) -> TestResult<App> {
    let mut app = App::new();
    app.now = clock();
    app.workspace.panels = Panels::new(Setup::parse(setup)?, Memory::default());

    Ok(app)
}

fn issue(number: u32) -> IssueSummary {
    base_issue(&format!("i{number}"), &format!("ENG-{number}"))
}

fn child_of(parent: &IssueSummary, number: u32) -> IssueSummary {
    IssueSummary {
        parent: Some(ParentIssue {
            id: parent.id.clone(),
            identifier: parent.identifier.clone(),
            title: None,
        }),
        ..issue(number)
    }
}

fn finished(issue: IssueSummary) -> IssueSummary {
    IssueSummary {
        state: WorkflowState {
            name: "Done".into(),
            state_type: StateType::Completed,
        },
        ..issue
    }
}

fn load(
    app: &mut App,
    request: FeedRequest,
    items: Vec<IssueSummary>,
    next: Option<&str>,
) -> TestResult {
    let key = app
        .workspace
        .feed_key(&app.here().show)
        .ok_or("a feed here")?;
    app.workspace.feeds.get_or_default(&key).begin(&request);
    let page = Page {
        items,
        next: next.map(|cursor| Cursor(cursor.into())),
    };

    apply(
        app,
        Message::FeedLoaded {
            request,
            feed: FeedPayload::for_key(key, page),
        },
    );

    Ok(())
}

fn press(app: &mut App, key: char) {
    handle_key(app, KeyEvent::new(KeyCode::Char(key), KeyModifiers::NONE));
}

fn unseen_here(app: &App) -> usize {
    unseen(&app.workspace, &app.here().show)
}

fn selected(app: &App) -> Option<&str> {
    app.selected_issue().map(|issue| issue.identifier.as_str())
}

#[test]
fn a_later_page_holds_nothing_new() -> TestResult {
    let mut app = app_with(ASSIGNED)?;
    load(
        &mut app,
        FeedRequest::Refresh,
        vec![issue(1), issue(2)],
        Some("c1"),
    )?;
    load(
        &mut app,
        FeedRequest::Refresh,
        vec![issue(9), issue(1), issue(2)],
        Some("c1"),
    )?;

    let more = FeedRequest::LoadMore {
        after: Cursor("c1".into()),
    };
    load(&mut app, more, vec![issue(3), issue(4)], None)?;

    assert_eq!(unseen_here(&app), 1, "only the arrival on the first page");

    Ok(())
}

#[test]
fn an_arrival_in_a_tab_with_more_pages_is_new() -> TestResult {
    let mut app = app_with(ASSIGNED)?;
    load(
        &mut app,
        FeedRequest::Refresh,
        vec![issue(1), issue(2)],
        Some("c1"),
    )?;
    load(
        &mut app,
        FeedRequest::Refresh,
        vec![issue(9), issue(1), issue(2)],
        Some("c1"),
    )?;

    assert_eq!(unseen_here(&app), 1);

    Ok(())
}

#[test]
fn a_ticket_that_moved_up_because_others_left_is_not_new() -> TestResult {
    for next in [Some("c1"), None] {
        let mut app = app_with(ASSIGNED)?;
        load(
            &mut app,
            FeedRequest::Refresh,
            vec![issue(1), issue(2)],
            Some("c1"),
        )?;
        load(
            &mut app,
            FeedRequest::Refresh,
            vec![issue(2), issue(3)],
            next,
        )?;

        assert_eq!(unseen_here(&app), 0, "next page {next:?}");
    }

    Ok(())
}

#[test]
fn a_month_away_does_not_make_everything_new() -> TestResult {
    let mut app = app_with(ASSIGNED)?;
    let items = vec![issue(1), issue(2), issue(3)];
    load(&mut app, FeedRequest::Refresh, items.clone(), None)?;

    let memory = app.workspace.panels.memory().clone();
    app.now = Timestamp::from("2026-08-30T09:00:00Z");
    let now = app.now;
    app.visit(|panels, left| panels.restore(Setup::parse(ASSIGNED), memory, now, left));
    load(&mut app, FeedRequest::Refresh, items, None)?;

    assert_eq!(unseen_here(&app), 0);

    Ok(())
}

#[test]
fn a_goes_to_an_arrival_under_a_folded_ticket() -> TestResult {
    let mut app = app_with("[[panel]]\ntab = [{ show = \"ENG-1\" }]\n")?;
    let parent = issue(2);
    let nested = child_of(&parent, 3);
    let before = vec![parent.clone(), nested.clone(), child_of(&nested, 4)];
    load(&mut app, FeedRequest::Refresh, before.clone(), None)?;

    press(&mut app, 'j');
    press(&mut app, '-');
    press(&mut app, 'k');
    press(&mut app, '-');
    assert_eq!(app.listing().rows.len(), 1);

    let mut after = before;
    after.push(child_of(&nested, 5));
    load(&mut app, FeedRequest::Refresh, after, None)?;
    assert_eq!(arrivals(&app.workspace).len(), 1);

    press(&mut app, 'a');

    assert_eq!(selected(&app), Some("ENG-5"));
    assert!(arrivals(&app.workspace).is_empty());

    Ok(())
}

#[test]
fn a_goes_to_an_arrival_whose_parent_is_hidden_as_finished() -> TestResult {
    let mut app = app_with("[[panel]]\ntab = [{ show = \"ENG-1\" }]\n")?;
    let parent = finished(issue(2));
    let arrival = child_of(&parent, 3);
    let done = finished(child_of(&arrival, 4));
    load(
        &mut app,
        FeedRequest::Refresh,
        vec![issue(6), parent.clone(), done.clone()],
        None,
    )?;
    load(
        &mut app,
        FeedRequest::Refresh,
        vec![issue(6), parent, arrival, done],
        None,
    )?;
    assert_eq!(arrivals(&app.workspace).len(), 1);

    press(&mut app, 'a');

    assert_eq!(selected(&app), Some("ENG-3"));

    Ok(())
}

#[test]
fn a_leaves_a_tab_as_it_was_when_the_arrival_is_too_deep_to_show() -> TestResult {
    let mut app = app_with("[[panel]]\ntab = [{ show = \"ENG-1\" }]\n")?;
    let mut nested = vec![issue(2)];

    for number in 3..=13 {
        let parent = nested.last().ok_or("a parent")?;
        nested.push(child_of(parent, number));
    }

    let deepest = nested.last().ok_or("a parent")?;
    let arrival = child_of(deepest, 14);
    let hidden = finished(issue(20));
    nested.push(hidden);
    load(&mut app, FeedRequest::Refresh, nested.clone(), None)?;
    press(&mut app, '-');
    let before = shown(&app);
    assert_eq!(before.len(), 1);

    nested.push(arrival);
    load(&mut app, FeedRequest::Refresh, nested, None)?;
    assert_eq!(arrivals(&app.workspace).len(), 1);

    press(&mut app, 'a');

    assert_eq!(shown(&app), before);

    Ok(())
}

fn shown(app: &App) -> Vec<RowKey> {
    app.listing()
        .rows
        .iter()
        .filter_map(|row| row.key())
        .collect()
}

#[test]
fn reordering_the_queue_moves_past_hidden_finished_tickets() -> TestResult {
    let mut app = app_with("[[panel]]\ntab = [{ show = \"queue\" }]\n")?;
    app.workspace.panels.memory_mut().queue = vec![issue(1), finished(issue(2)), issue(3)];
    app.follow_selection();
    let before = shown(&app);

    press(&mut app, '>');

    let mut reversed = before.clone();
    reversed.reverse();
    assert_eq!(shown(&app), reversed);

    press(&mut app, '<');
    assert_eq!(shown(&app), before);

    Ok(())
}

fn row(number: u32) -> RowKey {
    RowKey::Issue(issue(number).id)
}

#[test]
fn a_grouped_queue_is_reordered_within_a_group() -> TestResult {
    let mut app = app_with("[[panel]]\ntab = [{ show = \"queue\", group = \"priority\" }]\n")?;
    let urgent = |number| IssueSummary {
        priority: Priority::Urgent,
        ..issue(number)
    };
    app.workspace.panels.memory_mut().queue = vec![urgent(1), issue(2), urgent(3), issue(4)];
    app.follow_selection();
    assert_eq!(shown(&app), [row(1), row(3), row(2), row(4)]);

    press(&mut app, '>');
    assert_eq!(shown(&app), [row(3), row(1), row(2), row(4)]);

    let queue = app.workspace.panels.memory().queue.clone();
    press(&mut app, '>');
    assert_eq!(app.workspace.panels.memory().queue, queue);
    assert_eq!(selected(&app), Some("ENG-1"));

    Ok(())
}

#[test]
fn a_sorted_queue_says_it_cannot_be_reordered() -> TestResult {
    let mut app = app_with("[[panel]]\ntab = [{ show = \"queue\", sort = \"title\" }]\n")?;
    let queue = vec![issue(1), issue(2)];
    app.workspace.panels.memory_mut().queue = queue.clone();
    app.follow_selection();

    press(&mut app, '>');

    assert_eq!(app.ui.status, Some(Status::QueueSorted(SortBy::Title)));
    assert_eq!(app.workspace.panels.memory().queue, queue);

    Ok(())
}

#[test]
fn a_skips_an_arrival_it_cannot_show_and_leaves_that_tab_alone() -> TestResult {
    let mut app = app_with(
        "[[panel]]\ntab = [{ show = \"ENG-1\" }]\n[[panel]]\ntab = [{ show = \"assignee:me\" }]\n",
    )?;
    let tree = Source::parse("ENG-1")?;
    let unreachable = IssueSummary {
        priority: Priority::Urgent,
        ..child_of(&issue(8), 7)
    };
    let its_parent = finished(child_of(&unreachable, 8));
    load(&mut app, FeedRequest::Refresh, vec![issue(6)], None)?;
    load(
        &mut app,
        FeedRequest::Refresh,
        vec![issue(6), unreachable, its_parent],
        None,
    )?;

    press(&mut app, '2');
    load(&mut app, FeedRequest::Refresh, vec![issue(2)], None)?;
    load(
        &mut app,
        FeedRequest::Refresh,
        vec![issue(2), issue(3)],
        None,
    )?;
    press(&mut app, '1');
    let arrived: Vec<RowKey> = arrivals(&app.workspace)
        .into_iter()
        .map(|arrival| arrival.row)
        .collect();
    assert_eq!(arrived, [row(7), row(3)]);

    press(&mut app, 'a');

    assert_eq!(selected(&app), Some("ENG-3"));
    assert!(!app.workspace.panels.shows_closed(&tree));

    Ok(())
}

#[tokio::test]
async fn a_refused_new_tab_leaves_no_feed_loading() -> TestResult {
    let mut driver = Driver::start().await;
    driver.app.workspace.panels.cannot_read("bad".into());
    let source = Source::parse("assignee:me type:started")?;

    driver.press("Taassignee:me type:started\n").await;

    assert_eq!(driver.app.workspace.panels.setup().find(&source), None);
    assert!(driver
        .app
        .workspace
        .feed_for(&source)
        .is_none_or(|feed| !feed.in_flight()));

    Ok(())
}

#[tokio::test]
async fn a_panel_key_chosen_from_help_leaves_the_open_ticket() {
    for (query, focus) in [("panel 2", 1), ("panel 1", 0)] {
        let mut driver = Driver::start().await;
        driver.press("\n").await;
        assert_eq!(driver.app.focus(), Focus::Main(Face::Ticket));

        driver.press(&format!("?{query}\n")).await;

        assert_eq!(driver.app.focus(), Focus::List, "{query}");
        assert_eq!(driver.app.workspace.panels.current(), focus, "{query}");
        let listed = driver.app.selected_row().and_then(|row| row.key());
        let open = driver.app.selected_issue().map(|issue| issue.id.clone());
        assert_eq!(listed, open.map(RowKey::Issue), "{query}");
    }
}

const INBOX: &str = "[[panel]]\ntab = [{ show = \"inbox\" }]\n";

fn notification(number: u32, is_read: bool) -> NotificationItem {
    NotificationItem {
        title: format!("Message {number}"),
        issue: Some(issue(number)),
        is_read,
        grouping_key: format!("g{number}"),
        ..base_notification(&format!("n{number}"), 1000 - i64::from(number))
    }
}

fn load_inbox(app: &mut App, items: Vec<NotificationItem>) {
    apply(
        app,
        Message::InboxLoaded {
            request: FeedRequest::Refresh,
            page: Page::single(items),
        },
    );
}

fn marks_sent(commands: Commands) -> Vec<bool> {
    match commands {
        Commands::Effects(effects) => effects
            .into_iter()
            .filter_map(|effect| match effect {
                Effect::Api(ApiCommand::MarkNotifications { read, .. }) => Some(read),
                _ => None,
            })
            .collect(),
        Commands::Runtime(_) => Vec::new(),
    }
}

fn toggle_done(app: &mut App) -> Vec<bool> {
    marks_sent(handle_key(
        app,
        KeyEvent::new(KeyCode::Char('u'), KeyModifiers::NONE),
    ))
}

fn marked(app: &mut App, number: u32) -> Vec<bool> {
    marks_sent(apply(
        app,
        Message::NotificationsMarked(notification(number, false).target()),
    ))
}

fn mark_failed(app: &mut App, number: u32) -> Vec<bool> {
    marks_sent(apply(
        app,
        Message::Failed {
            target: FailureTarget::MarkNotifications(notification(number, false).target()),
            error: RequestError::Other("offline".into()),
        },
    ))
}

#[test]
fn u_on_the_last_unread_goes_to_the_remaining_unread() -> TestResult {
    let mut app = app_with(INBOX)?;
    load_inbox(
        &mut app,
        vec![
            notification(1, false),
            notification(2, false),
            notification(3, true),
        ],
    );
    press(&mut app, 'j');

    press(&mut app, 'u');

    assert_eq!(selected(&app), Some("ENG-1"));

    Ok(())
}

#[test]
fn a_refresh_sent_before_the_mark_does_not_undo_it() -> TestResult {
    let mut app = app_with(INBOX)?;
    load_inbox(&mut app, vec![notification(1, false)]);
    app.workspace.inbox.begin(&FeedRequest::Refresh);
    toggle_done(&mut app);
    marked(&mut app, 1);

    load_inbox(&mut app, vec![notification(1, false)]);

    assert!(app.workspace.inbox.items().iter().all(|item| item.is_read));
    assert_eq!(unseen_here(&app), 0);

    app.workspace.inbox.begin(&FeedRequest::Refresh);
    load_inbox(&mut app, vec![notification(1, false)]);

    assert_eq!(unseen_here(&app), 1, "a later refresh is believed");

    Ok(())
}

#[test]
fn a_failed_mark_returns_to_unread() -> TestResult {
    let mut app = app_with(INBOX)?;
    load_inbox(&mut app, vec![notification(1, false)]);

    assert_eq!(toggle_done(&mut app), [true]);
    assert_eq!(unseen_here(&app), 0);
    mark_failed(&mut app, 1);

    assert_eq!(unseen_here(&app), 1);

    Ok(())
}

#[test]
fn a_second_toggle_waits_for_the_first_so_the_last_one_wins() -> TestResult {
    let mut app = app_with(INBOX)?;
    load_inbox(&mut app, vec![notification(1, false)]);

    assert_eq!(toggle_done(&mut app), [true]);
    assert!(toggle_done(&mut app).is_empty());
    assert_eq!(unseen_here(&app), 1);

    assert_eq!(marked(&mut app, 1), [false]);
    assert_eq!(unseen_here(&app), 1);
    assert!(marked(&mut app, 1).is_empty());

    assert_eq!(unseen_here(&app), 1);

    Ok(())
}

#[test]
fn a_failed_mark_that_was_already_toggled_back_sends_nothing() -> TestResult {
    let mut app = app_with(INBOX)?;
    load_inbox(&mut app, vec![notification(1, false)]);
    toggle_done(&mut app);
    toggle_done(&mut app);

    assert!(mark_failed(&mut app, 1).is_empty());

    assert_eq!(unseen_here(&app), 1);

    Ok(())
}

fn updated_at(issue: IssueSummary, seconds: i64) -> IssueSummary {
    IssueSummary {
        updated_at: Timestamp::from_epoch(seconds),
        ..issue
    }
}

#[test]
fn recent_and_a_tabs_root_keep_the_newest_copy_of_a_ticket() -> TestResult {
    let mut app = app_with("[[panel]]\ntab = [{ show = \"ENG-1\" }, { show = \"recent\" }]\n")?;
    let root = Source::parse("ENG-1")?;
    let old = updated_at(issue(1), 10);
    let new = updated_at(finished(issue(1)), 20);
    app.record_recent(old.clone());

    app.workspace.absorb(std::slice::from_ref(&new));
    app.workspace.absorb(std::slice::from_ref(&old));

    assert_eq!(
        app.workspace.issues_in(&Source::Recent),
        std::slice::from_ref(&new)
    );
    assert_eq!(app.workspace.root_of(&root), Some(&new));

    app.record_recent(old);

    assert_eq!(app.workspace.issues_in(&Source::Recent), [new]);

    Ok(())
}

fn marks_resent(app: &mut App) -> Vec<bool> {
    marks_sent(reconnect(app).into())
}

#[test]
fn a_reconnect_sends_an_unconfirmed_mark_again() -> TestResult {
    let mut app = app_with(INBOX)?;
    load_inbox(&mut app, vec![notification(1, false)]);
    toggle_done(&mut app);

    assert_eq!(marks_resent(&mut app), [true]);
    load_inbox(&mut app, vec![notification(1, false)]);
    assert_eq!(unseen_here(&app), 0);

    assert!(marked(&mut app, 1).is_empty());
    assert_eq!(unseen_here(&app), 0);

    Ok(())
}

#[test]
fn a_reconnect_sends_the_last_of_two_toggles() -> TestResult {
    let mut app = app_with(INBOX)?;
    load_inbox(&mut app, vec![notification(1, false)]);
    toggle_done(&mut app);
    toggle_done(&mut app);

    assert_eq!(marks_resent(&mut app), [false]);
    assert!(marked(&mut app, 1).is_empty());

    assert_eq!(unseen_here(&app), 1);

    Ok(())
}

#[test]
fn another_workspace_starts_with_no_marks() -> TestResult {
    let mut app = app_with(INBOX)?;
    load_inbox(&mut app, vec![notification(1, false)]);
    toggle_done(&mut app);

    app.reset_workspace();

    assert!(marks_resent(&mut app).is_empty());
    load_inbox(&mut app, vec![notification(1, false)]);
    assert_eq!(unseen(&app.workspace, &Source::Inbox), 1);

    Ok(())
}

#[test]
fn queueing_a_ticket_keeps_the_newest_copy_seen() -> TestResult {
    let mut app = app_with(ASSIGNED)?;
    let new = updated_at(issue(1), 20);
    app.record_recent(new.clone());
    load(
        &mut app,
        FeedRequest::Refresh,
        vec![updated_at(issue(1), 10)],
        None,
    )?;

    press(&mut app, ' ');

    assert_eq!(app.workspace.issues_in(&Source::Queue), [new]);

    Ok(())
}

#[test]
fn a_tabs_root_starts_as_the_newest_copy_seen() -> TestResult {
    let mut app = app_with("[[panel]]\ntab = [{ show = \"ENG-1\" }]\n")?;
    let new = updated_at(issue(1), 20);
    app.record_recent(new.clone());

    app.workspace.absorb(&[updated_at(issue(1), 10)]);

    assert_eq!(app.workspace.root_of(&Source::parse("ENG-1")?), Some(&new));

    Ok(())
}

const QUEUE: &str = "[[panel]]\ntab = [{ show = \"queue\" }]\n";

fn lists(app: &App, keys: &str) -> bool {
    listed(app).iter().any(|(listed, _)| listed == keys)
}

#[test]
fn moving_past_either_end_of_the_queue_says_so() -> TestResult {
    let mut app = app_with(QUEUE)?;
    app.workspace.panels.memory_mut().queue = vec![issue(1), issue(2)];

    press(&mut app, '<');
    assert_eq!(app.ui.status, Some(Status::AtQueueEdge(Direction::Prev)));
    assert!(lists(&app, "< >"));

    press(&mut app, '>');
    assert_eq!(app.ui.status, None);
    assert_eq!(shown(&app), [row(2), row(1)]);

    press(&mut app, '>');
    assert_eq!(app.ui.status, Some(Status::AtQueueEdge(Direction::Next)));
    assert_eq!(shown(&app), [row(2), row(1)]);

    Ok(())
}

#[test]
fn scrolling_the_ticket_from_the_list_needs_it_on_screen() -> TestResult {
    let mut app = app_with(ASSIGNED)?;
    load(&mut app, FeedRequest::Refresh, vec![issue(1)], None)?;

    render_to_string(&mut app, 160, 44);
    assert!(lists(&app, "J K"));
    press(&mut app, 'J');
    assert_eq!(app.ui.status, None);

    render_to_string(&mut app, 60, 20);
    assert!(!lists(&app, "J K"));
    press(&mut app, 'J');
    assert_eq!(app.ui.status, Some(Status::MainHidden));

    Ok(())
}

#[test]
fn help_teaches_the_new_keys_when_nothing_is_new() -> TestResult {
    let mut app = app_with(ASSIGNED)?;
    load(&mut app, FeedRequest::Refresh, vec![issue(1)], None)?;
    assert_eq!(unseen_here(&app), 0);

    for key in ['a', 'U'] {
        assert!(lists(&app, &key.to_string()), "{key}");
        press(&mut app, key);
        assert_eq!(app.ui.status, Some(Status::NothingNew), "{key}");
    }

    Ok(())
}

fn found(app: &App, query: &str) -> Vec<String> {
    let mut help = Help::new(app);
    help.query = query.into();

    help.found().into_iter().map(|choice| choice.keys).collect()
}

#[test]
fn help_finds_a_row_by_any_words_on_it() -> TestResult {
    let mut app = app_with(QUEUE)?;
    app.workspace.panels.memory_mut().queue = vec![issue(1), issue(2)];

    assert_eq!(found(&app, "reorder"), ["<", ">"]);
    assert_eq!(found(&app, "< > reorder"), ["<", ">"]);
    assert_eq!(found(&app, "with that number"), ["1"]);
    assert_eq!(found(&app, "scroll it from the list"), ["J", "K"]);

    Ok(())
}

#[test]
fn an_edit_with_no_ticket_is_refused_before_a_menu_opens() -> TestResult {
    let mut app = app_with(ASSIGNED)?;

    press(&mut app, 'e');

    assert!(matches!(app.overlay(), Overlay::None));
    assert_eq!(app.ui.status, Some(Status::NeedHighlightedIssue));

    Ok(())
}

#[test]
fn a_menu_choice_that_stopped_applying_is_refused() -> TestResult {
    let mut app = app_with(ASSIGNED)?;
    load(&mut app, FeedRequest::Refresh, vec![issue(1)], None)?;
    press(&mut app, 'e');
    assert!(matches!(app.overlay(), Overlay::Prefix(_)));
    load(&mut app, FeedRequest::Refresh, Vec::new(), None)?;

    press(&mut app, 's');

    assert!(matches!(app.overlay(), Overlay::None));
    assert_eq!(app.ui.status, Some(Status::NeedHighlightedIssue));

    Ok(())
}

#[tokio::test]
async fn help_says_the_way_back_once() {
    let mut driver = Driver::start().await;
    driver.press("\n").await;

    let back = listed(&driver.app)
        .into_iter()
        .filter(|(keys, _)| keys == "esc")
        .count();

    assert_eq!(back, 1);
}

fn signed_in_inbox(items: Vec<NotificationItem>) -> TestResult<App> {
    let mut app = app_with(INBOX)?;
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
    load_inbox(&mut app, items);

    Ok(app)
}

fn mark_rejected(app: &mut App, number: u32) {
    apply(
        app,
        Message::Failed {
            target: FailureTarget::MarkNotifications(notification(number, false).target()),
            error: RequestError::Unauthorised("401".into()),
        },
    );
}

fn said(app: &App) -> String {
    app.ui
        .status
        .as_ref()
        .map(ToString::to_string)
        .unwrap_or_default()
}

#[test]
fn a_mark_rejected_for_an_old_token_is_sent_again_after_the_refresh() -> TestResult {
    let mut app = signed_in_inbox(vec![notification(1, false)])?;
    toggle_done(&mut app);

    mark_rejected(&mut app, 1);

    assert_eq!(unseen_here(&app), 0);
    assert!(marked(&mut app, 1).is_empty());
    assert_eq!(unseen_here(&app), 0);
    assert_eq!(marks_resent(&mut app), [true]);
    assert!(marked(&mut app, 1).is_empty());
    assert_eq!(unseen_here(&app), 0);

    Ok(())
}

#[test]
fn a_mark_that_fails_for_another_reason_during_a_refresh_is_not_sent_again() -> TestResult {
    let mut app = signed_in_inbox(vec![notification(1, false), notification(2, false)])?;
    toggle_done(&mut app);
    toggle_done(&mut app);
    mark_rejected(&mut app, 1);

    apply(
        &mut app,
        Message::Failed {
            target: FailureTarget::MarkNotifications(notification(2, false).target()),
            error: RequestError::Other("no such notification".into()),
        },
    );

    assert_eq!(unseen_here(&app), 1);
    assert_eq!(marks_resent(&mut app), [true]);

    Ok(())
}

#[test]
fn a_failed_refresh_returns_the_held_mark_to_unread_and_says_so() -> TestResult {
    let mut app = signed_in_inbox(vec![notification(1, false)])?;
    toggle_done(&mut app);
    mark_rejected(&mut app, 1);

    apply(
        &mut app,
        Message::SignInExpired {
            workspace_key: "ws".into(),
        },
    );

    assert_eq!(unseen_here(&app), 1);
    assert!(
        said(&app).contains("read marks weren't saved"),
        "{}",
        said(&app)
    );
    assert!(marks_resent(&mut app).is_empty());

    Ok(())
}

#[test]
fn a_refresh_that_never_answers_returns_the_held_mark_to_unread_and_says_so() -> TestResult {
    let mut app = signed_in_inbox(vec![notification(1, false)])?;
    toggle_done(&mut app);
    mark_rejected(&mut app, 1);
    let later = Timestamp::from_epoch(app.now.epoch() + 10_000);

    tick(&mut app, later);

    assert_eq!(unseen_here(&app), 1);
    assert!(
        said(&app).contains("read marks weren't saved"),
        "{}",
        said(&app)
    );

    Ok(())
}

#[test]
fn marking_a_tickets_messages_is_listed_only_while_some_are_unread() -> TestResult {
    let mut app = app_with(ASSIGNED)?;
    load(&mut app, FeedRequest::Refresh, vec![issue(1)], None)?;

    load_inbox(&mut app, vec![notification(1, false)]);
    assert!(lists(&app, "u"));

    load_inbox(&mut app, vec![notification(1, true)]);
    assert!(!lists(&app, "u"));
    press(&mut app, 'u');
    assert_eq!(app.ui.status, Some(Status::NothingUnread));

    Ok(())
}

#[test]
fn a_group_edge_is_told_apart_from_the_end_of_the_queue() -> TestResult {
    let mut app = app_with("[[panel]]\ntab = [{ show = \"queue\", group = \"status\" }]\n")?;
    let mut other = issue(2);
    other.state.name = "Other".into();
    app.workspace.panels.memory_mut().queue = vec![issue(1), other, issue(3)];

    press(&mut app, '<');
    assert_eq!(app.ui.status, Some(Status::AtQueueEdge(Direction::Prev)));

    press(&mut app, 'j');
    press(&mut app, '>');
    assert_eq!(
        app.selected_issue().map(|i| i.identifier.as_str()),
        Some("ENG-3")
    );
    assert_eq!(app.ui.status, Some(Status::AtGroupEdge(Direction::Next)));
    assert!(lists(&app, "< >"));

    press(&mut app, 'j');
    assert_eq!(
        app.selected_issue().map(|i| i.identifier.as_str()),
        Some("ENG-2")
    );
    assert!(!lists(&app, "< >"));
    press(&mut app, '<');
    assert_eq!(app.ui.status, Some(Status::AtGroupEdge(Direction::Prev)));
    press(&mut app, '>');
    assert_eq!(app.ui.status, Some(Status::AtQueueEdge(Direction::Next)));

    Ok(())
}

fn find(app: &mut App, query: &str) {
    press(app, '/');
    for key in query.chars() {
        press(app, key);
    }
    handle_key(app, KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));
}

fn footer_line(app: &mut App) -> String {
    render_to_string(app, 160, 44)
        .lines()
        .last()
        .unwrap_or_default()
        .to_string()
}

#[test]
fn a_refusal_shows_beside_an_active_find() -> TestResult {
    let mut app = app_with(QUEUE)?;
    app.workspace.panels.memory_mut().queue = vec![issue(1), issue(2)];
    find(&mut app, "ENG");

    press(&mut app, '<');
    let footer = footer_line(&mut app);
    assert!(footer.contains("'ENG'"), "{footer}");
    assert!(footer.contains("Already first"), "{footer}");
    assert!(!footer.contains("exit"), "{footer}");

    Ok(())
}

#[test]
fn stepping_through_no_matches_says_so_once() -> TestResult {
    let mut app = app_with(QUEUE)?;
    app.workspace.panels.memory_mut().queue = vec![issue(1)];
    find(&mut app, "zzz");

    press(&mut app, 'n');
    let footer = footer_line(&mut app);
    let said = footer.to_lowercase().matches("no matches").count();
    assert_eq!(said, 1, "{footer}");

    Ok(())
}

#[test]
fn an_unread_message_comes_before_a_newer_read_one() -> TestResult {
    let mut app = app_with(INBOX)?;
    load_inbox(
        &mut app,
        vec![notification(1, true), notification(2, false)],
    );

    assert_eq!(shown(&app), [row(2), row(1)]);

    Ok(())
}

#[test]
fn the_latest_message_about_a_ticket_is_the_newest() -> TestResult {
    let mut app = app_with(INBOX)?;
    let newer = notification(1, false);
    let mut older = newer.clone();
    older.id = NotificationId::from_raw("older");
    older.created_at = Timestamp::from_epoch(1);
    load_inbox(&mut app, vec![older, newer.clone()]);

    assert_eq!(app.workspace.latest_about(&issue(1).id), Some(&newer));

    Ok(())
}

#[test]
fn a_way_back_that_leads_nowhere_only_clears_the_status() -> TestResult {
    let mut app = app_with(ASSIGNED)?;
    app.ui.status = Some(Status::NothingNew);

    handle_key(&mut app, KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE));

    assert_eq!(app.ui.status, None);

    Ok(())
}

#[test]
fn a_cancelled_inbox_load_stops_overriding_later_ones() -> TestResult {
    let mut app = app_with(INBOX)?;
    load_inbox(&mut app, vec![notification(1, false)]);
    app.workspace.inbox.begin(&FeedRequest::Refresh);
    toggle_done(&mut app);
    marked(&mut app, 1);

    app.workspace.cancel_in_flight();
    load_inbox(&mut app, vec![notification(1, false)]);

    assert_eq!(unseen_here(&app), 1);

    Ok(())
}

#[test]
fn merging_saved_recents_keeps_the_newest_copy_seen() -> TestResult {
    let mut app = app_with(ASSIGNED)?;
    let new = updated_at(issue(1), 20);
    load(&mut app, FeedRequest::Refresh, vec![new.clone()], None)?;

    app.merge_recent(vec![updated_at(issue(1), 10)]);

    assert_eq!(app.workspace.issues_in(&Source::Recent), [new]);

    Ok(())
}

async fn reading(identifier: &str) -> Driver {
    let mut driver = Driver::with_related_tickets().await;

    while driver.selected() != Some(identifier) {
        let before = driver.selected().map(String::from);
        driver.press("j").await;
        assert_ne!(driver.selected().map(String::from), before, "{identifier}");
    }

    driver.press("m").await;

    driver
}

fn highlighted(driver: &Driver) -> Option<String> {
    driver.app.highlighted().map(Relative::name)
}

fn queued(driver: &Driver) -> Vec<&str> {
    driver
        .app
        .workspace
        .issues_in(&Source::Queue)
        .iter()
        .map(|issue| issue.identifier.as_str())
        .collect()
}

#[tokio::test]
async fn m_lands_on_the_comments_and_k_goes_up_through_the_related_tickets() {
    let mut driver = reading("DAN-10").await;
    assert_eq!(driver.app.focus(), Focus::Main(Face::Conversation));

    for expected in ["DAN2-7", "DAN-12", "DAN-13", "DAN-14", "DAN-11", "DAN-11"] {
        driver.press("k").await;
        assert_eq!(highlighted(&driver).as_deref(), Some(expected));
    }
}

#[tokio::test]
async fn esc_retraces_each_opened_ticket_to_the_row_it_came_from() {
    let mut driver = reading("DAN-10").await;
    driver.press("gg").await;
    assert_eq!(highlighted(&driver).as_deref(), Some("DAN-11"));

    driver.press("\nmG").await;
    assert_eq!(driver.selected(), Some("DAN-11"));
    let row = highlighted(&driver);
    assert!(row.is_some());

    driver.press("gg").await;
    assert_eq!(highlighted(&driver).as_deref(), Some("DAN-10"));

    driver.press("~").await;
    assert_eq!(driver.selected(), Some("DAN-10"));
    assert_eq!(highlighted(&driver).as_deref(), Some("DAN-11"));

    driver.press("~").await;
    assert_eq!(driver.app.focus(), Focus::List);
    assert_eq!(driver.selected(), Some("DAN-10"));
}

#[tokio::test]
async fn opening_a_neighbouring_sub_issue_keeps_the_parent_one_esc_away() {
    let mut driver = reading("DAN-10").await;
    driver.press("gg\n").await;

    for expected in ["DAN-14", "DAN-13", "DAN-12"] {
        driver.press("mgg").await;

        while highlighted(&driver).as_deref() != Some(expected) {
            let before = highlighted(&driver);
            driver.press("j").await;
            assert_ne!(highlighted(&driver), before, "{expected}");
        }

        driver.press("\n").await;
        assert_eq!(driver.selected(), Some(expected));
        assert_eq!(driver.app.focus(), Focus::Main(Face::Ticket));
    }

    driver.press("~").await;
    assert_eq!(driver.selected(), Some("DAN-10"));
    assert_eq!(highlighted(&driver).as_deref(), Some("DAN-12"));

    driver.press("~").await;
    assert_eq!(driver.app.focus(), Focus::List);
}

#[tokio::test]
async fn opening_a_ticket_already_left_open_goes_back_to_it() {
    let mut driver = reading("DAN-10").await;
    driver.press("ggj\nmgg").await;
    assert_eq!(driver.selected(), Some("DAN-14"));
    assert_eq!(highlighted(&driver).as_deref(), Some("DAN-10"));

    driver.press("\n").await;
    assert_eq!(driver.selected(), Some("DAN-10"));
    assert_eq!(highlighted(&driver).as_deref(), Some("DAN-14"));
    assert!(driver.app.previous_ticket().is_none());
}

#[tokio::test]
async fn the_open_sub_issue_is_listed_among_its_neighbours_but_never_highlighted() {
    let mut driver = reading("DAN-10").await;
    driver.press("ggj\nmgg").await;
    let frame = render_to_string(&mut driver.app, 173, 40);
    assert!(frame.contains("Alongside"), "{frame}");
    assert!(frame.contains("› ◌ DAN-14"), "{frame}");
    assert!(frame.contains("DAN-14 2 of 4"), "{frame}");

    let mut seen = Vec::new();
    while seen.last() != highlighted(&driver).as_ref() {
        seen.extend(highlighted(&driver));
        driver.press("j").await;
    }
    assert!(!seen.iter().any(|name| name == "DAN-14"), "{seen:?}");
    assert!(seen.iter().any(|name| name == "DAN-13"), "{seen:?}");
}

#[tokio::test]
async fn a_panel_key_leaves_every_opened_ticket_at_once() {
    let mut driver = reading("DAN-10").await;
    driver.press("gg\nm\n1").await;

    assert_eq!(driver.app.focus(), Focus::List);
    assert_eq!(driver.selected(), Some("DAN-10"));

    driver.press("\n").await;
    assert!(driver.app.previous_ticket().is_none());
}

#[tokio::test]
async fn keys_act_on_the_highlighted_ticket_and_not_the_open_one() {
    let mut driver = reading("DAN-10").await;
    driver.press("ggj ").await;

    assert_eq!(queued(&driver), ["DAN-14"]);
    assert_eq!(driver.selected(), Some("DAN-10"));

    let target = driver.app.action_target().map(|target| target.identifier);
    assert_eq!(target.as_deref(), Some("DAN-14"));

    driver.app.ui.status = None;
    let footer = driver.footer();
    assert!(footer.contains("take off queue DAN-14"), "{footer}");
}

#[tokio::test]
async fn a_message_shows_its_thread_before_the_related_tickets() {
    let mut driver = Driver::with_related_tickets().await;
    driver.press("3").await;

    while driver.selected() != Some("DAN-10") {
        let before = driver.selected().map(String::from);
        driver.press("j").await;
        assert_ne!(driver.selected().map(String::from), before);
    }

    driver.press("m").await;
    assert_eq!(driver.app.focus(), Focus::Main(Face::Conversation));

    driver.press("j").await;
    assert_eq!(highlighted(&driver).as_deref(), Some("DAN-11"));
}

#[tokio::test]
async fn a_changed_sub_issue_is_updated_in_the_ticket_that_lists_it() -> TestResult {
    let mut driver = reading("DAN-10").await;
    driver.press("gg").await;
    let mut child = driver
        .app
        .highlighted()
        .and_then(Relative::ticket)
        .cloned()
        .ok_or("a highlighted ticket")?;
    child.state.name = "Done".into();
    child.state.state_type = StateType::Completed;
    child.updated_at = Timestamp::from_epoch(i64::from(u32::MAX));

    driver.app.workspace.absorb(std::slice::from_ref(&child));
    driver.app.follow_selection();

    let row = driver.app.target_issue().ok_or("still highlighted")?;
    assert_eq!(row.identifier, "DAN-11");
    assert_eq!(row.state.name, "Done");

    Ok(())
}

fn opened_urls(app: &mut App, key: KeyCode) -> Vec<String> {
    match handle_key(app, KeyEvent::new(key, KeyModifiers::NONE)) {
        Commands::Effects(effects) => effects
            .into_iter()
            .filter_map(|effect| match effect {
                Effect::Platform(PlatformCommand::OpenUrl(url)) => Some(url.to_string()),
                _ => None,
            })
            .collect(),
        Commands::Runtime(_) => Vec::new(),
    }
}

#[tokio::test]
async fn enter_shows_and_hides_a_pull_request_and_only_o_leaves_for_the_browser() {
    let mut driver = reading("DAN2-7").await;
    driver.press("gg").await;
    assert_eq!(highlighted(&driver).as_deref(), Some("#7"));
    assert!(!driver.frame().contains("dans-donuts/oven"));

    assert!(opened_urls(&mut driver.app, KeyCode::Enter).is_empty());
    let shown = driver.frame();
    assert!(shown.contains("dans-donuts/oven"), "{shown}");
    assert!(shown.contains("hide #7"), "{shown}");

    assert_eq!(
        opened_urls(&mut driver.app, KeyCode::Char('o')),
        ["https://github.com/dans-donuts/oven/pull/7"]
    );

    driver.press("\n").await;
    assert!(!driver.frame().contains("dans-donuts/oven"));
    assert_eq!(highlighted(&driver).as_deref(), Some("#7"));
}

#[tokio::test]
async fn a_ticket_key_on_a_pull_request_never_reaches_the_open_ticket() {
    let mut driver = reading("DAN2-7").await;
    driver.press("gg ").await;

    assert_eq!(driver.app.ui.status, Some(Status::NotATicket));
    assert!(queued(&driver).is_empty());
    assert!(driver.app.action_target().is_none());
}

#[tokio::test]
async fn breadcrumbs_say_how_the_open_ticket_was_reached() {
    let mut driver = reading("DAN-10").await;
    let crumbs = |driver: &mut Driver, width: u16| -> String {
        let frame = render_to_string(&mut driver.app, width, 30);
        frame.lines().nth(1).unwrap_or_default().to_string()
    };
    assert!(!crumbs(&mut driver, 173).contains('›'));

    driver.press("ggj\n").await;
    let sub_issue = crumbs(&mut driver, 173);
    assert!(sub_issue.contains("› DAN-10 Sprinkle"), "{sub_issue}");
    assert!(sub_issue.contains(" › DAN-14"), "{sub_issue}");
    let tight = crumbs(&mut driver, 60);
    assert!(tight.contains("DAN-10 "), "{tight}");
    assert!(tight.contains(" › DAN-14"), "{tight}");

    driver.press("~Gk\n").await;
    let mention = crumbs(&mut driver, 173);
    assert!(mention.contains("› DAN-10 Sprinkle"), "{mention}");
    assert!(mention.contains(" · mentions DAN2-7"), "{mention}");
}

#[tokio::test]
async fn a_ticket_opened_from_another_floats_in_one_window_of_a_fixed_size() {
    let corners = |driver: &mut Driver, width: u16, height: u16| -> Vec<(usize, usize)> {
        let frame = render_to_string(&mut driver.app, width, height);

        frame
            .lines()
            .enumerate()
            .skip(1)
            .flat_map(|(row, line)| {
                line.chars()
                    .enumerate()
                    .filter(|(_, c)| "╭╮╰╯".contains(*c))
                    .map(move |(column, _)| (row, column))
            })
            .filter(|(row, _)| *row < usize::from(height) - 2)
            .collect()
    };

    for (width, height) in [(173, 47), (120, 40), (80, 24), (60, 60)] {
        let mut driver = reading("DAN-10").await;
        let right = usize::from(width) - 3;
        let bottom = usize::from(height) - 3;
        let window = [(1, 2), (1, right), (bottom, 2), (bottom, right)];

        for keys in ["ggj\n", "m", "ggj\n", "~Gk\n"] {
            driver.press(keys).await;
            assert_eq!(
                corners(&mut driver, width, height),
                window,
                "{width} {keys}"
            );
        }
    }
}

#[tokio::test]
async fn zooming_a_floating_ticket_fills_the_screen_and_keeps_its_breadcrumbs() {
    let mut driver = reading("DAN-10").await;
    driver.press("ggj\nz").await;
    let frame = render_to_string(&mut driver.app, 173, 40);
    let top = frame.lines().next().unwrap_or_default();

    assert!(top.starts_with("╭"), "{top}");
    assert!(top.contains(" › DAN-14"), "{top}");
}

fn pull_details() -> PullDetails {
    PullDetails {
        title: "Replace the flue damper".into(),
        body: (1..60)
            .map(|step| format!("Step {step}\n\n"))
            .collect::<String>(),
        author: "ash".into(),
        base: "main".into(),
        head: "flue-damper".into(),
        state: PullRequestState::Merged,
        has_conflicts: false,
        approved_by: vec!["misty".into()],
        changes_requested_by: Vec::new(),
        waiting_on: vec!["brock".into()],
        checks: Ok(Checks {
            passed: 4,
            running: 1,
            failed: vec!["bake".into()],
        }),
        additions: 12,
        deletions: 3,
        changed_files: 3,
        updated_at: Timestamp::from_epoch(0),
    }
}

fn asked_github(app: &mut App, key: KeyCode) -> Vec<PullAddress> {
    match handle_key(app, KeyEvent::new(key, KeyModifiers::NONE)) {
        Commands::Effects(effects) => effects
            .into_iter()
            .filter_map(|effect| match effect {
                Effect::LoadPullRequest(address) => Some(address),
                _ => None,
            })
            .collect(),
        Commands::Runtime(_) => Vec::new(),
    }
}

#[tokio::test]
async fn an_expanded_pull_request_fills_in_from_github_and_reads_to_its_end() -> TestResult {
    let mut driver = reading("DAN2-7").await;
    driver.press("gg").await;

    let asked = asked_github(&mut driver.app, KeyCode::Enter);
    let address = asked.first().cloned().ok_or("asks github")?;
    assert!(driver.frame().contains("Loading from GitHub"));

    apply(
        &mut driver.app,
        Message::PullRequestLoaded {
            address,
            outcome: Ok(Box::new(pull_details())),
        },
    );

    let frame = driver.frame();
    for shown in [
        "▾ merged",
        "ash · flue-damper → main",
        "1 of 5 checks failed: bake",
        "1 check running",
        "approved by misty",
        "waiting on brock",
        "3 files changed +12 -3",
        "▸ Description",
    ] {
        assert!(frame.contains(shown), "{shown}: {frame}");
    }
    assert!(!frame.contains("Loading"), "{frame}");

    assert!(!frame.contains("Step 1"), "{frame}");

    driver.press("j").await;
    assert_eq!(highlighted(&driver).as_deref(), Some("#7 description"));
    let frame = driver.frame();
    assert!(frame.contains("show #7 description"), "{frame}");

    driver.press("\n").await;
    assert!(driver.frame().contains("Step 1"));
    assert_eq!(
        opened_urls(&mut driver.app, KeyCode::Char('o')),
        ["https://github.com/dans-donuts/oven/pull/7"]
    );

    let mut steps = 0;
    while !driver.frame().contains("Step 59") {
        driver.press("j").await;
        steps += 1;
        assert!(steps < 20, "{}", driver.frame());
    }
    assert_eq!(highlighted(&driver).as_deref(), Some("#7 description"));

    driver.press("\n").await;
    let frame = driver.frame();
    assert!(frame.contains("▸ Description"), "{frame}");
    assert!(!frame.contains("Step 59"), "{frame}");

    driver.press("gg\n").await;
    assert_eq!(highlighted(&driver).as_deref(), Some("#7"));
    assert!(!driver.frame().contains("Description"));
    assert!(asked_github(&mut driver.app, KeyCode::Enter).is_empty());
    assert_eq!(asked_github(&mut driver.app, KeyCode::Char('r')).len(), 1);

    Ok(())
}

#[tokio::test]
async fn a_pull_request_github_would_not_give_keeps_what_linear_knows() -> TestResult {
    let mut driver = reading("DAN2-7").await;
    driver.press("gg").await;
    let asked = asked_github(&mut driver.app, KeyCode::Enter);

    apply(
        &mut driver.app,
        Message::PullRequestLoaded {
            address: asked.first().cloned().ok_or("asks github")?,
            outcome: Err(PullFailure::SignedOut),
        },
    );

    let frame = driver.frame();
    assert!(frame.contains("dans-donuts/oven"), "{frame}");
    assert!(frame.contains("gh auth login"), "{frame}");

    driver.press("\n").await;
    assert_eq!(asked_github(&mut driver.app, KeyCode::Enter).len(), 1);

    Ok(())
}

fn reloaded(commands: Commands) -> Vec<IssueRef> {
    match commands {
        Commands::Effects(effects) => effects
            .into_iter()
            .filter_map(|effect| match effect {
                Effect::Api(ApiCommand::LoadDetail { target, .. }) => Some(target),
                _ => None,
            })
            .collect(),
        Commands::Runtime(_) => Vec::new(),
    }
}

#[tokio::test]
async fn an_edited_neighbour_is_fetched_again_for_the_row_that_shows_it() -> TestResult {
    let mut driver = reading("DAN-10").await;
    driver.press("ggj\nmggjj").await;
    assert_eq!(highlighted(&driver).as_deref(), Some("DAN-13"));
    let id = driver.app.target_issue().ok_or("a ticket")?.id.clone();

    let commands = apply(&mut driver.app, Message::IssueUpdated { id: id.clone() });

    assert!(reloaded(commands).contains(&IssueRef::from(id)));

    Ok(())
}

#[tokio::test]
async fn editing_the_parent_keeps_the_neighbours_on_screen() -> TestResult {
    let mut driver = reading("DAN-10").await;
    driver.press("ggj\nmgg").await;
    assert_eq!(highlighted(&driver).as_deref(), Some("DAN-10"));
    let id = driver.app.target_issue().ok_or("a ticket")?.id.clone();

    apply(&mut driver.app, Message::IssueUpdated { id: id.clone() });
    let frame = render_to_string(&mut driver.app, 173, 40);
    assert!(frame.contains("DAN-14 2 of 4"), "{frame}");

    let back = handle_key(
        &mut driver.app,
        KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE),
    );
    assert_eq!(reloaded(back), [IssueRef::from(id)]);
    let frame = render_to_string(&mut driver.app, 173, 40);
    assert!(frame.contains("Sub-issues"), "{frame}");

    Ok(())
}

#[tokio::test]
async fn a_highlighted_row_that_goes_away_leaves_the_highlight_beside_it() -> TestResult {
    let mut driver = reading("DAN-10").await;
    let mut detail = driver.app.open_detail().ok_or("a ticket")?.clone();
    detail.children.retain(|child| child.identifier != "DAN-11");
    driver.press("ggj\nmggj").await;
    assert_eq!(highlighted(&driver).as_deref(), Some("DAN-11"));

    apply(
        &mut driver.app,
        Message::DetailLoaded {
            detail: Box::new(detail),
            reveal: Reveal::Keep,
        },
    );
    assert_eq!(highlighted(&driver).as_deref(), Some("DAN-13"));

    Ok(())
}

#[tokio::test]
async fn a_description_that_empties_leaves_the_highlight_on_its_pull_request() -> TestResult {
    let mut driver = reading("DAN2-7").await;
    driver.press("gg").await;
    let asked = asked_github(&mut driver.app, KeyCode::Enter);
    let address = asked.first().cloned().ok_or("asks github")?;
    let answer = |body: &str| Message::PullRequestLoaded {
        address: address.clone(),
        outcome: Ok(Box::new(PullDetails {
            body: body.into(),
            ..pull_details()
        })),
    };
    apply(&mut driver.app, answer("Fits a damper."));
    driver.press("j").await;
    assert_eq!(highlighted(&driver).as_deref(), Some("#7 description"));

    apply(&mut driver.app, answer(""));
    assert_eq!(highlighted(&driver).as_deref(), Some("#7"));

    Ok(())
}

#[tokio::test]
async fn the_image_key_fetches_what_the_highlighted_pull_request_shows() -> TestResult {
    let mut driver = reading("DAN2-7").await;
    driver.press("gg").await;
    let asked = asked_github(&mut driver.app, KeyCode::Enter);
    apply(
        &mut driver.app,
        Message::PullRequestLoaded {
            address: asked.first().cloned().ok_or("asks github")?,
            outcome: Ok(Box::new(PullDetails {
                body: "![damper](https://example.com/damper.png)".into(),
                ..pull_details()
            })),
        },
    );
    driver.press("j\n").await;

    let fetched = |app: &mut App| -> Vec<String> {
        match handle_key(app, KeyEvent::new(KeyCode::Char('t'), KeyModifiers::NONE)) {
            Commands::Effects(effects) => effects
                .into_iter()
                .filter_map(|effect| match effect {
                    Effect::Image(ImageCommand::Fetch { url }) => Some(url.to_string()),
                    _ => None,
                })
                .collect(),
            Commands::Runtime(_) => Vec::new(),
        }
    };
    assert_eq!(fetched(&mut driver.app), ["https://example.com/damper.png"]);

    Ok(())
}
