pub(crate) mod format;
pub mod image;
pub(crate) mod overlays;
pub(crate) mod page;
mod snapshot;
pub(crate) mod surfaces;
pub mod theme;
pub(crate) mod widgets;

pub use snapshot::{render_styled_to_string, render_to_string};

use std::collections::HashMap;

use image::DrawnImage;
use ratatui::{
    layout::{Constraint, Layout, Rect},
    Frame,
};

use super::accounts::{Active, SessionState};
use super::app::{App, Zoom};
use super::focus::{Face, Focus};
use super::overlay::Overlay;
use super::panels::{arrivals, Source};
use super::problems::{Problems, Remedy};
use super::spinner::Spinner;
use super::workspace::ImageStore;
use super::{action, search};
use crate::api::Timestamp;

const NARROW: u16 = 84;
const SHORT: u16 = 46;

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Pane {
    pub rows: usize,
    pub scroll_max: usize,
}

#[derive(Debug, Default)]
pub struct Drawn {
    pub list_rows: usize,
    pub offsets: HashMap<Source, usize>,
    pub ticket: Pane,
    pub ticket_text: Vec<String>,
    pub conversation: Pane,
    pub comments: Vec<(usize, usize)>,
}

impl Drawn {
    pub fn pane(&self, face: Face) -> Pane {
        match face {
            Face::Ticket => self.ticket,
            Face::Conversation => self.conversation,
        }
    }
}

enum Arrangement {
    ListOnly(Rect),
    MainOnly(Rect),
    Both { list: Rect, main: Rect },
}

fn arrange(app: &App, body: Rect) -> Arrangement {
    let narrow = body.width < NARROW;

    if app.ui.zoom == Zoom::Full || (narrow && body.height < SHORT) {
        return match app.focus() {
            Focus::List => Arrangement::ListOnly(body),
            Focus::Main(_) => Arrangement::MainOnly(body),
        };
    }

    let [list, main] = if narrow {
        Layout::vertical([Constraint::Percentage(45), Constraint::Min(1)]).areas(body)
    } else {
        Layout::horizontal([
            Constraint::Length((body.width / 3).clamp(38, 78)),
            Constraint::Min(1),
        ])
        .areas(body)
    };

    Arrangement::Both { list, main }
}

pub fn render(app: &mut App, frame: &mut Frame) {
    let [body, footer] =
        Layout::vertical([Constraint::Min(1), Constraint::Length(1)]).areas(frame.area());

    match arrange(app, body) {
        Arrangement::ListOnly(list) => surfaces::panels::render(app, frame, list),
        Arrangement::MainOnly(main) => surfaces::main_pane::render(app, frame, main),
        Arrangement::Both { list, main } => {
            surfaces::panels::render(app, frame, list);
            surfaces::main_pane::render(app, frame, main);
        }
    }

    render_footer(app, frame, footer);

    let in_flight = app.overlay_in_flight();
    let mut overlay = app.take_overlay();
    let drawn = render_overlay(&mut overlay, &OverlayData::new(app, in_flight), frame);

    app.set_overlay(overlay);
    app.ui.drawn_images.extend(drawn);
}

pub(crate) struct OverlayData<'a> {
    pub(crate) images: &'a ImageStore,
    pub(crate) problems: &'a Problems,
    pub(crate) session: &'a SessionState,
    pub(crate) now: Timestamp,
    pub(crate) spinner: Spinner,
    pub(crate) in_flight: bool,
}

impl<'a> OverlayData<'a> {
    fn new(app: &'a App, in_flight: bool) -> Self {
        Self {
            images: app.workspace.images(),
            problems: &app.ui.problems,
            session: &app.session,
            now: app.now,
            spinner: app.ui.spinner,
            in_flight,
        }
    }
}

fn render_overlay(
    overlay: &mut Overlay,
    data: &OverlayData,
    frame: &mut Frame,
) -> Option<DrawnImage> {
    overlay_view_mut(overlay).and_then(|view| view.draw(data, frame))
}

pub(crate) trait OverlayView {
    fn hints(&self, data: &OverlayData) -> String;
    fn draw(&mut self, data: &OverlayData, frame: &mut Frame) -> Option<DrawnImage>;
}

pub(crate) fn clear(frame: &mut Frame, area: Rect) -> Rect {
    frame.render_widget(ratatui::widgets::Clear, area);

    area
}

fn overlay_view(overlay: &Overlay) -> Option<&dyn OverlayView> {
    match overlay {
        Overlay::Picker(view) => Some(view),
        Overlay::Confirm(view) => Some(view),
        Overlay::Help(view) => Some(view),
        Overlay::Prefix(view) => Some(view),
        Overlay::Input(view) => Some(view),
        Overlay::Editor(view) => Some(view),
        Overlay::Open(view) => Some(view),
        Overlay::Setup(view) => Some(view),
        Overlay::Reactions(view) => Some(view),
        Overlay::Workspaces(view) => Some(view),
        Overlay::Problems(view) => Some(view),
        Overlay::Labels(view) => Some(view),
        Overlay::Image(view) => Some(view),
        Overlay::Find(_) | Overlay::None => None,
    }
}

fn overlay_view_mut(overlay: &mut Overlay) -> Option<&mut dyn OverlayView> {
    match overlay {
        Overlay::Picker(view) => Some(view),
        Overlay::Confirm(view) => Some(view),
        Overlay::Help(view) => Some(view),
        Overlay::Prefix(view) => Some(view),
        Overlay::Input(view) => Some(view),
        Overlay::Editor(view) => Some(view),
        Overlay::Open(view) => Some(view),
        Overlay::Setup(view) => Some(view),
        Overlay::Reactions(view) => Some(view),
        Overlay::Workspaces(view) => Some(view),
        Overlay::Problems(view) => Some(view),
        Overlay::Labels(view) => Some(view),
        Overlay::Image(view) => Some(view),
        Overlay::Find(_) | Overlay::None => None,
    }
}

fn render_footer(app: &App, frame: &mut Frame, area: Rect) {
    surfaces::footer::render(frame, area, footer_state(app));
}

fn footer_state(app: &App) -> surfaces::footer::Footer {
    use surfaces::footer::{Footer, FooterLeft, FooterRight};

    if let Some(find) = search::find_bar(app) {
        return Footer::Find(find);
    }

    let one_of_many = app.session.logins().count() > 1;
    let workspace = match (app.workspace.session.value(), app.session.active_label()) {
        (Some(session), _) => one_of_many.then(|| session.org_name.clone()),
        (None, Some(label)) if app.workspace.session.is_failed() => Some(label.to_string()),
        (None, Some(label)) => Some(format!("{label} · connecting…")),
        (None, None) => None,
    };

    let error = app
        .ui
        .status
        .as_ref()
        .filter(|status| status.is_error())
        .map(ToString::to_string);

    let left = match (app.session.active(), error) {
        (Active::None, _) => FooterLeft::Status {
            text: "Not connected  ·  press w to add a workspace".to_string(),
        },
        (Active::Unauthenticated { .. }, _) => FooterLeft::Error {
            text: rejection_text(app),
            hint: "w workspaces  ! details".to_string(),
        },
        (_, Some(text)) => FooterLeft::Error {
            text,
            hint: "! details".to_string(),
        },
        (Active::Refreshing { .. }, None) => FooterLeft::Status {
            text: "Refreshing your session…".to_string(),
        },
        (Active::Authenticated { .. }, None) => match &app.ui.status {
            Some(status) => FooterLeft::Status {
                text: status.to_string(),
            },
            None => footer_hint(app),
        },
    };

    let browsing = matches!(app.overlay(), Overlay::None);

    Footer::Normal {
        left,
        right: FooterRight {
            arrival: arrival_elsewhere(app).filter(|_| browsing),
            problems: app.ui.problems.unread(),
            workspace,
            offers_help: browsing,
        },
    }
}

fn rejection_text(app: &App) -> String {
    let latest = app
        .ui
        .problems
        .entries()
        .iter()
        .find(|problem| problem.remedy() == Remedy::Workspaces);

    match latest {
        Some(problem) => problem.headline(),
        None => match app.session.active_label() {
            Some(label) => format!("{label}: Linear rejected the credentials"),
            None => "Linear rejected the credentials".to_string(),
        },
    }
}

fn arrival_elsewhere(app: &App) -> Option<String> {
    let here = &app.here().show;

    arrivals(&app.workspace)
        .into_iter()
        .find(|arrival| arrival.source != Source::Inbox && arrival.source != *here)
        .map(|arrival| arrival.text)
}

fn footer_hint(app: &App) -> surfaces::footer::FooterLeft {
    use surfaces::footer::FooterLeft;

    match overlay_view(app.overlay()) {
        Some(view) => FooterLeft::Hint {
            text: view.hints(&OverlayData::new(app, app.overlay_in_flight())),
        },
        None => FooterLeft::Keys(
            action::here(app)
                .entries
                .into_iter()
                .filter(|entry| entry.in_footer)
                .collect(),
        ),
    }
}
