use linear_tui::api::fixture::FixtureClient;
use linear_tui::api::Timestamp;
use linear_tui::tui::app::App;
use linear_tui::tui::run::settle;
use linear_tui::tui::update::{initial_commands, show_current};

use crate::support::sign_in;

pub fn clock() -> Timestamp {
    Timestamp::from("2026-07-16T21:00:00Z")
}

pub async fn settle_shown(app: &mut App, client: &FixtureClient) {
    let shown = show_current(app);
    settle(app, client, shown).await;
}

pub async fn open_home(client: &FixtureClient) -> App {
    let mut app = App::new();
    app.now = clock();
    sign_in(&mut app);

    let commands = initial_commands(&mut app);
    settle(&mut app, client, commands.into()).await;
    settle_shown(&mut app, client).await;

    app
}
