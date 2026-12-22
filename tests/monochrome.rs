use linear_tui::api::fixture::FixtureClient;
use linear_tui::api::{Credential, Timestamp};
use linear_tui::store::Account;
use linear_tui::tui::app::App;
use linear_tui::tui::render::theme::{self, ColourMode};
use linear_tui::tui::render_styled_to_string;
use linear_tui::tui::run::settle;
use linear_tui::tui::update::{initial_commands, show_current};

type TestResult<T = ()> = Result<T, Box<dyn std::error::Error>>;

async fn monochrome_app(client: &FixtureClient) -> TestResult<App> {
    theme::init(ColourMode::Monochrome);

    let mut app = App::new();
    app.session.upsert_account(Account {
        workspace_key: "ws".into(),
        org_name: "Test".into(),
        credential: Credential::PersonalKey("k".into()),
    });
    assert!(app.session.activate("ws"));

    app.now = Timestamp::from("2026-07-16T21:00:00Z");
    let commands = initial_commands(&mut app);
    settle(&mut app, client, commands.into()).await;
    let shown = show_current(&mut app);
    settle(&mut app, client, shown).await;

    Ok(app)
}

#[tokio::test]
async fn styled_monochrome_assigned_view() -> TestResult {
    let client = FixtureClient::sample();
    let mut app = monochrome_app(&client).await?;

    let frame = render_styled_to_string(&mut app, 110, 16);

    assert!(
        !frame.contains("Rgb("),
        "NO_COLOR collapses even the label-chip colours"
    );
    for colour in ["Yellow", "Blue", "Cyan", "Red", "Green", "Magenta"] {
        assert!(
            !frame.contains(&format!("Some({colour})")),
            "NO_COLOR leaves no palette colour behind, found {colour}"
        );
    }
    assert!(
        frame.contains("REVERSED"),
        "modifiers survive, so the selection is still visible"
    );

    insta::with_settings!({prepend_module_to_snapshot => false}, {
        insta::assert_snapshot!("render__styled_monochrome_assigned_view", frame);
    });

    Ok(())
}
