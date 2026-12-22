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
use super::app::App;
use super::event::Redraw;
use super::focus::Reveal;
use super::message::{ApiCommand, Commands, Effect, Effects, ImageCommand, Message, StoreCommand};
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

    if let Some(target) = app.workspace.begin_detail() {
        effects.push(Effect::Api(ApiCommand::LoadDetail {
            target,
            reveal: Reveal::Keep,
        }));
    }

    effects
}

pub fn handle_key(app: &mut App, key: KeyEvent) -> Commands {
    let commands = route_key(app, key);
    app.follow_selection();

    commands
}

pub fn apply(app: &mut App, message: Message) -> Commands {
    let commands = message::apply(app, message);
    app.follow_selection();

    commands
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

const SETTLED_AFTER: u8 = 2;

pub fn due(app: &mut App) -> Effects {
    let mut effects = feed::poll(app);

    if let Some(ticks) = app.ui.settling {
        if ticks + 1 >= SETTLED_AFTER {
            effects.extend(nav::access_detail(app));
        } else {
            app.ui.settling = Some(ticks + 1);
        }
    }

    if app.ui.settling.is_none() {
        effects.extend(save_memory(app));
    }

    effects
}

pub fn save_memory(app: &mut App) -> Effects {
    app.workspace
        .panels
        .take_unsaved()
        .map(|memory| Effect::Store(StoreCommand::SaveMemory(memory)))
        .into()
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
