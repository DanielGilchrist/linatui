use super::Report;
use crate::tui::app::App;
use crate::tui::message::{Effect, Effects, PlatformCommand, StoreCommand};
use crate::tui::overlay::{Confirm, Overlay};
use crate::tui::status::Status;

pub(crate) fn clear_recent(app: &mut App) {
    if !app.workspace.recently_viewed.is_empty() {
        app.set_overlay(Overlay::Confirm(Confirm {
            message: "Clear recently viewed?".into(),
            command: Effect::Store(StoreCommand::ClearRecent),
        }));
    }
}

pub(crate) fn open_in_browser(app: &mut App) -> Report {
    match app.action_target() {
        Some(target) => Effects::one(Effect::Platform(PlatformCommand::OpenUrl(target.url))).into(),
        None => Report::status(Status::NeedHighlightedIssue),
    }
}

pub(crate) fn yank_url(app: &mut App) -> Report {
    match app.action_target() {
        Some(target) => Report::with_status(
            Effects::one(Effect::Platform(PlatformCommand::CopyToClipboard(
                target.url,
            ))),
            Status::CopiedUrl,
        ),
        None => Report::status(Status::NeedHighlightedIssue),
    }
}

pub(crate) fn require<T>(target: Option<T>, status: Status) -> Result<T, Status> {
    target.ok_or(status)
}
