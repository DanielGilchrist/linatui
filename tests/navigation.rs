use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use linear_tui::api::fixture::FixtureClient;
use linear_tui::api::{
    Credential, Cursor, IssueId, IssueSummary, Page, ParentIssue, Priority, SortBy, StateType,
    Timestamp, WorkflowState,
};
use linear_tui::store::Account;
use linear_tui::tui::app::App;
use linear_tui::tui::feed::FeedRequest;
use linear_tui::tui::focus::{Face, Focus};
use linear_tui::tui::message::{Commands, Effect, FeedPayload, Message, StoreCommand};
use linear_tui::tui::panels::{arrivals, unseen, Memory, Panels, RowKey, Setup, Source};
use linear_tui::tui::render_to_string;
use linear_tui::tui::run::settle;
use linear_tui::tui::status::Status;
use linear_tui::tui::update::{apply, handle_key, initial_commands, show_current};

type TestResult<T = ()> = Result<T, Box<dyn std::error::Error>>;

struct Driver {
    app: App,
    client: FixtureClient,
    stored: Vec<StoreCommand>,
}

impl Driver {
    async fn start() -> Self {
        let mut app = App::new();
        app.now = Timestamp::from("2026-07-16T21:00:00Z");
        app.session.upsert_account(Account {
            workspace_key: "ws".into(),
            org_name: "Test".into(),
            credential: Credential::PersonalKey("k".into()),
        });
        assert!(app.session.activate("ws"));

        let mut driver = Self {
            app,
            client: FixtureClient::sample(),
            stored: Vec::new(),
        };
        let commands = initial_commands(&mut driver.app);
        settle(&mut driver.app, &driver.client, commands.into()).await;
        driver.settle_shown().await;

        driver
    }

    async fn settle_shown(&mut self) {
        let shown = show_current(&mut self.app);
        settle(&mut self.app, &self.client, shown).await;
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
    assert_eq!(driver.app.front(), Face::Conversation);
}

#[tokio::test]
async fn j_and_k_stop_at_the_ends_of_a_panel() {
    let mut driver = Driver::start().await;

    driver.press("k").await;
    assert_eq!(driver.selected(), Some("DAN2-7"));

    driver.press("jjjjjjjjjjjj").await;
    assert_eq!(driver.app.here().show.to_string(), "assignee:me");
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

#[tokio::test]
async fn every_key_the_help_lists_does_something() {
    for place in ["", "2", "3", "\n", "m"] {
        let mut driver = Driver::start().await;
        driver.press(place).await;

        for entry in linear_tui::tui::action::here(&driver.app).entries {
            assert!(
                linear_tui::tui::action::applies(&driver.app, entry.action),
                "{place:?}: {} is listed but does nothing",
                entry.keys
            );
        }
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
    app.now = Timestamp::from("2026-07-16T21:00:00Z");
    app.workspace.panels = Panels::new(Setup::parse(setup)?, Memory::default());

    Ok(app)
}

fn issue(number: u32) -> IssueSummary {
    IssueSummary {
        id: IssueId::from_raw(format!("i{number}")),
        identifier: format!("ENG-{number}"),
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
        team_id: Default::default(),
        updated_at: Default::default(),
        parent: None,
    }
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
    app.workspace
        .panels
        .restore(Setup::parse(ASSIGNED), memory, app.now);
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
    driver.app.workspace.panels.adopt(Err("bad".into()));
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
