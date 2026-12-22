#[path = "support/home.rs"]
mod home;
mod support;

use home::open_home;
use linear_tui::api::fixture::FixtureClient;
use linear_tui::tui::render::theme::{self, ColourMode, Overrides};
use linear_tui::tui::render_styled_to_string;

type TestResult<T = ()> = Result<T, Box<dyn std::error::Error>>;

#[tokio::test]
async fn styled_themed_assigned_view() -> TestResult {
    let client = FixtureClient::sample();
    theme::init(ColourMode::Ansi);
    let overrides = Overrides::parse(
        r##"{
            "accent": "#e69875",
            "dim": "#3b4252",
            "selection_bg": "#2f3540"
        }"##,
    )?;
    theme::init_overrides(overrides);
    let mut app = open_home(&client).await;

    let frame = render_styled_to_string(&mut app, 110, 16);

    assert!(
        frame.contains("Rgb(230, 152, 117)"),
        "the accent override colours the focused border"
    );
    assert!(
        frame.contains("Rgb(59, 66, 82)"),
        "the dim override replaces the DIM modifier with a real colour"
    );
    assert!(
        frame.contains("Rgb(47, 53, 64)"),
        "the selection override paints a background instead of reversing"
    );

    Ok(())
}
