use super::Report;
use crate::tui::app::App;
use crate::tui::message::{Effect, Effects, PlatformCommand, StoreCommand};
use crate::tui::overlay::{Confirm, Overlay};
use crate::tui::status::Status;

pub(crate) fn clear_recent(app: &mut App) {
    app.set_overlay(Overlay::Confirm(Confirm {
        message: "Clear recently viewed?".into(),
        command: Effect::Store(StoreCommand::ClearRecent),
    }));
}

pub(crate) fn open_in_browser(app: &App) -> Effects {
    app.target_url()
        .map(|url| Effect::Platform(PlatformCommand::OpenUrl(url.to_string())))
        .into()
}

pub(crate) fn yank_url(app: &App) -> Report {
    match app.target_url() {
        Some(url) => Report::with_status(
            Effects::one(Effect::Platform(PlatformCommand::CopyToClipboard(
                url.to_string(),
            ))),
            Status::CopiedUrl,
        ),
        None => Effects::default().into(),
    }
}
