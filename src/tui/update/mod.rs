pub(crate) mod input;
pub(crate) mod issue;
pub(crate) mod message;
pub(crate) mod nav;
mod outcome;

pub use crate::tui::feed::{initial_commands, restore_feeds, window_focused};
pub(crate) use outcome::{Outcome, Report, StatusEdit};

use crossterm::event::KeyEvent;
use input::{apply_confirm, apply_help, apply_input, apply_outcome, apply_prefix, browse};

use super::action::ConfirmInput;
use super::app::{App, Settling};
use super::event::Redraw;
use super::focus::Reveal;
use super::message::{ApiCommand, Commands, Effect, Effects, ImageCommand, Message};
use super::overlay::Overlay;
use super::{accounts, comments, feed, problems};
use crate::api::Timestamp;
use crate::tui::images::apply_image;
use crate::tui::issue_edit::{apply_labels, apply_picker};
use crate::tui::panels::update::{apply_open, apply_setup};
use crate::tui::reactions::apply_reactions;
use crate::tui::search::apply_find;

pub fn reconnect(app: &mut App) -> Effects {
    let loading_images = app.workspace.loading_images();

    app.workspace.cancel_in_flight();
    app.cancel_overlay_in_flight();

    let mut effects = initial_commands(app);

    for url in loading_images {
        if app.workspace.begin_image(&url, app.now) {
            effects.push(Effect::Image(ImageCommand::Fetch { url }));
        }
    }

    for (target, read) in app.workspace.resend_marks() {
        effects.push(Effect::Api(ApiCommand::MarkNotifications { target, read }));
    }

    if let Some(target) = app.workspace.begin_detail() {
        effects.push(Effect::Api(ApiCommand::LoadDetail {
            target,
            reveal: Reveal::Keep,
        }));
    }

    effects
}

pub fn handle_key(app: &mut App, key: KeyEvent) -> Commands {
    let commands = keeping_place(app, |app| route_key(app, key));
    app.follow_selection();

    commands
}

pub fn apply(app: &mut App, message: Message) -> Commands {
    let commands = keeping_place(app, |app| message::apply(app, message));
    app.follow_selection();

    commands
}

fn keeping_place<T>(app: &mut App, change: impl FnOnce(&mut App) -> T) -> T {
    let shown = app.workspace.shown().cloned();
    let before = app.whereabouts();
    let changed = change(app);

    if app.workspace.shown() == shown.as_ref() {
        app.keep_spot(before);
    }

    changed
}

pub fn show_current(app: &mut App) -> Commands {
    app.follow_selection();
    let mut effects = feed::access_here(app);
    effects.extend(nav::access_detail(app));

    effects.into()
}

fn route_key(app: &mut App, key: KeyEvent) -> Commands {
    if super::action::is_quit(&key) {
        app.should_quit = true;
        return Commands::default();
    }

    let outcome = match app.take_overlay() {
        Overlay::Confirm(confirm) => apply_confirm(confirm, ConfirmInput::from_key(key)),
        Overlay::Picker(picker) => apply_picker(picker, key),
        Overlay::Help(help) => apply_help(help, key),
        Overlay::Prefix(prefix) => apply_prefix(prefix, key),
        Overlay::Input(input) => apply_input(app, input, key),
        Overlay::Editor(editor) => comments::apply_editor(editor, key),
        Overlay::Open(picker) => apply_open(app, picker, key),
        Overlay::Setup(menu) => apply_setup(app, menu, key),
        Overlay::Find(find) => apply_find(app, find, key),
        Overlay::Reactions(reactions) => apply_reactions(app, reactions, key),
        Overlay::Labels(labels) => apply_labels(labels, key),
        Overlay::Workspaces(workspaces) => accounts::apply_picker(app, workspaces, key),
        Overlay::Problems(view) => problems::apply(app, view, key),
        Overlay::Image(view) => apply_image(app, view, key),
        Overlay::None => {
            return browse(app, key).into();
        }
    };

    apply_outcome(app, outcome)
}

pub fn tick(app: &mut App, now: Timestamp) -> Redraw {
    let timestamp_due = earliest_time_refresh(app).is_some_and(|due| now >= due);

    app.now = now;

    let auth_changed = app.expire_stuck_refresh();

    if auth_changed && app.workspace.drop_held_marks() {
        message::report_sign_in_lost(app, message::MARKS_LOST);
    }

    let spinner_advanced = app.activity().is_some();
    if spinner_advanced {
        app.ui.spinner.tick();
    }

    if spinner_advanced || timestamp_due || auth_changed {
        Redraw::Needed
    } else {
        Redraw::Skipped
    }
}

pub fn due(app: &mut App) -> Effects {
    let mut effects = feed::poll(app);

    if app.ui.settling.advance() {
        effects.extend(nav::access_detail(app));
    }

    effects
}

pub(crate) fn memory_is_due(app: &App) -> bool {
    app.ui.settling == Settling::Settled && app.workspace.panels.memory_is_due(app.now)
}

fn earliest_time_refresh(app: &App) -> Option<Timestamp> {
    let now = app.now;

    let inbox_stamps = app
        .workspace
        .inbox
        .items()
        .iter()
        .map(|item| item.created_at);

    let comment_stamps = app
        .workspace
        .detail()
        .value()
        .into_iter()
        .flat_map(|detail| {
            detail
                .comments
                .iter()
                .map(|comment| comment.created_at)
                .chain([detail.updated_at])
        });

    inbox_stamps
        .chain(comment_stamps)
        .filter_map(|stamp| stamp.next_change(now))
        .min()
}
