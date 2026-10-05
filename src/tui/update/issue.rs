use super::Report;
use crate::api::{IssueRef, IssueSummary};
use crate::tui::app::App;
use crate::tui::focus::{DetailFocus, DetailView, Focus, Origin, Reveal};
use crate::tui::message::{ApiCommand, Effect, Effects, PlatformCommand, StoreCommand};
use crate::tui::overlay::{Confirm, Overlay};
use crate::tui::status::Status;

pub(crate) fn open_issue(
    app: &mut App,
    target: IssueRef,
    summary: Option<IssueSummary>,
    origin: Origin,
) -> Effects {
    app.open_detail_focus(DetailFocus {
        issue: target.clone(),
        origin,
        view: DetailView::reading(),
        summary: summary.map(Box::new),
    });

    let already_loaded = app
        .workspace
        .detail()
        .value()
        .is_some_and(|detail| target.matches_detail(detail));

    if already_loaded {
        return Effects::default();
    }

    app.workspace.bust_detail();
    app.workspace.begin_detail();

    Effects::one(Effect::Api(ApiCommand::LoadDetail {
        target,
        reveal: Reveal::Top,
    }))
}

pub(crate) fn clear_recent(app: &mut App) {
    match app.focus() {
        Focus::Recent if !app.workspace.recently_viewed.is_empty() => {
            app.set_overlay(Overlay::Confirm(Confirm {
                message: "Clear recently viewed?".into(),
                command: Effect::Store(StoreCommand::ClearRecent),
            }));
        }
        Focus::MyWork
        | Focus::Recent
        | Focus::SavedViews
        | Focus::View(_)
        | Focus::Teams
        | Focus::Detail(..) => {}
    }
}

pub(crate) fn open_in_browser(app: &mut App) -> Report {
    let target = match require(app.open_target(), Status::NeedHighlightedIssue) {
        Ok(target) => target,
        Err(status) => return Report::status(status),
    };

    Effects::one(Effect::Platform(PlatformCommand::OpenUrl(target.url))).into()
}

pub(crate) fn yank_url(app: &mut App) -> Report {
    let target = match require(app.open_target(), Status::NeedHighlightedIssue) {
        Ok(target) => target,
        Err(status) => return Report::status(status),
    };

    Report::with_status(
        Effects::one(Effect::Platform(PlatformCommand::CopyToClipboard(
            target.url,
        ))),
        Status::CopiedUrl,
    )
}

pub(crate) fn require<T>(target: Option<T>, status: Status) -> Result<T, Status> {
    target.ok_or(status)
}
