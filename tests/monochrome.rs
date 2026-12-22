#[path = "support/home.rs"]
mod home;
mod support;

use home::open_home;
use linear_tui::api::fixture::FixtureClient;
use linear_tui::tui::render::theme::{self, ColourMode};
use linear_tui::tui::render_styled_to_string;

type TestResult<T = ()> = Result<T, Box<dyn std::error::Error>>;

#[tokio::test]
async fn styled_monochrome_assigned_view() -> TestResult {
    let client = FixtureClient::sample();
    theme::init(ColourMode::Monochrome);
    let mut app = open_home(&client).await;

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
