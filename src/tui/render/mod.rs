pub(crate) mod format;
pub mod image;
pub(crate) mod overlays;
pub(crate) mod page;
mod snapshot;
pub(crate) mod surfaces;
pub mod theme;
pub(crate) mod widgets;

pub use snapshot::{render_ansi_to_string, render_styled_to_string, render_to_string};

use std::collections::HashMap;

use image::DrawnImage;
use ratatui::{
    layout::{Constraint, Layout, Rect},
    Frame,
};

use super::accounts::{Active, SessionState};
use super::action::{Action, Entry, Guide};
use super::app::App;
use super::focus::{Face, Focus};
use super::overlay::Overlay;
use super::panels::Source;
use super::problems::{Problems, Remedy};
use super::search;
use super::spinner::Spinner;
use super::workspace::WorkspaceData;
use crate::api::Timestamp;
use surfaces::main_pane::Setting;

const NARROW: u16 = 84;
const SHORT: u16 = 46;

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Pane {
    pub rows: usize,
    pub scroll_max: usize,
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum Fits {
    #[default]
    Both,
    One,
}

impl Fits {
    fn within(body: Rect) -> Self {
        if body.width < NARROW && body.height < SHORT {
            Fits::One
        } else {
            Fits::Both
        }
    }
}

#[derive(Debug, Default)]
pub struct Drawn {
    pub fits: Fits,
    pub list_rows: usize,
    pub offsets: HashMap<Source, usize>,
    pub ticket: Pane,
    pub ticket_text: Vec<String>,
    pub conversation: Option<DrawnConversation>,
    pub images: Vec<DrawnImage>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DrawnConversation {
    pub pane: Pane,
    pub spots: Vec<(usize, usize)>,
}

impl Drawn {
    pub fn pane(&self, face: Face) -> Pane {
        match face {
            Face::Ticket => self.ticket,
            Face::Conversation => self
                .conversation
                .as_ref()
                .map_or_else(Pane::default, |drawn| drawn.pane),
        }
    }
}

enum Arrangement {
    ListOnly(Rect),
    MainOnly(Rect),
    Both { list: Rect, main: Rect },
}

fn arrange(app: &App, body: Rect) -> Arrangement {
    if !app.shows_both() {
        return match app.focus() {
            Focus::List => Arrangement::ListOnly(body),
            Focus::Main(_) | Focus::Related => Arrangement::MainOnly(body),
        };
    }

    let [list, main] = if body.width < NARROW {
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

    app.ui.drawn.conversation = None;
    app.ui.drawn.fits = Fits::within(body);

    match arrange(app, body) {
        Arrangement::ListOnly(list) => surfaces::panels::render(app, frame, list),
        Arrangement::MainOnly(main) => render_main(app, frame, body, main),
        Arrangement::Both { list, main } => {
            surfaces::panels::render(app, frame, list);
            render_main(app, frame, body, main);
        }
    }

    render_footer(app, frame, footer);

    if app.previous_ticket().is_some() && overlay_view(app.overlay()).is_some() {
        frame.buffer_mut().set_style(body, theme::receded());
    }

    let in_flight = app.overlay_in_flight();
    let mut overlay = app.take_overlay();
    let drawn = render_overlay(&mut overlay, &OverlayData::new(app, in_flight), frame);

    app.set_overlay(overlay);
    app.ui.drawn.images.extend(drawn);
}

fn render_main(app: &mut App, frame: &mut Frame, body: Rect, main: Rect) {
    match surfaces::window::float(app, frame, body, main) {
        Some(window) => surfaces::main_pane::render(app, frame, window, Setting::Floating),
        None => surfaces::main_pane::render(app, frame, main, Setting::Docked),
    }
}

pub(crate) struct OverlayData<'a> {
    pub(crate) workspace: &'a WorkspaceData,
    pub(crate) problems: &'a Problems,
    pub(crate) session: &'a SessionState,
    pub(crate) now: Timestamp,
    pub(crate) spinner: Spinner,
    pub(crate) in_flight: bool,
}

impl<'a> OverlayData<'a> {
    fn new(app: &'a App, in_flight: bool) -> Self {
        Self {
            workspace: &app.workspace,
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

    if let Some(edge) = area.x.checked_sub(1) {
        for y in area.top()..area.bottom() {
            let cut = frame
                .buffer_mut()
                .cell_mut((edge, y))
                .filter(|cell| format::width(cell.symbol()) > 1);

            if let Some(cell) = cut {
                cell.set_symbol(" ");
            }
        }
    }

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

    let guide = Guide::new(app);

    if let Some(find) = search::find_bar(app, &guide) {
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
            text: match Action::Workspaces.keys(app.focus()) {
                Some(keys) => format!("Not connected  ·  press {keys} to add a workspace"),
                None => "Not connected".to_string(),
            },
        },
        (Active::Unauthenticated { .. }, _) => FooterLeft::Error {
            text: rejection_text(app),
            hint: [
                guide.entry(Action::Workspaces, "workspaces"),
                guide.entry(Action::Problems, "details"),
            ]
            .into_iter()
            .flatten()
            .collect(),
        },
        (_, Some(text)) => FooterLeft::Error {
            text,
            hint: guide
                .entry(Action::Problems, "details")
                .into_iter()
                .collect(),
        },
        (Active::Refreshing { .. }, None) => FooterLeft::Status {
            text: "Refreshing your session…".to_string(),
        },
        (Active::Authenticated { .. }, None) => match &app.ui.status {
            Some(status) => FooterLeft::Status {
                text: status.to_string(),
            },
            None => footer_hint(app, &guide),
        },
    };

    let browsing = matches!(app.overlay(), Overlay::None);

    Footer::Normal {
        left,
        right: Box::new(FooterRight {
            arrival: arrival_elsewhere(app, &guide)
                .filter(|_| browsing)
                .zip(guide.entry(Action::GoToNew, "go")),
            problems: app.ui.problems.unread(),
            workspace,
            help: guide.entry(Action::Help, "all keys").filter(|_| browsing),
        }),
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

fn arrival_elsewhere(app: &App, guide: &Guide) -> Option<String> {
    let here = &app.here().show;

    guide
        .arrivals()
        .iter()
        .find(|arrival| arrival.source != Source::Inbox && arrival.source != *here)
        .map(|arrival| arrival.text.clone())
}

fn footer_hint(app: &App, guide: &Guide) -> surfaces::footer::FooterLeft {
    use surfaces::footer::FooterLeft;

    match overlay_view(app.overlay()) {
        Some(view) => FooterLeft::Hint {
            text: view.hints(&OverlayData::new(app, app.overlay_in_flight())),
        },
        None => FooterLeft::Keys(
            guide
                .here()
                .entries
                .into_iter()
                .filter(Entry::in_footer)
                .collect(),
        ),
    }
}

#[cfg(test)]
mod tests {
    use ratatui::{backend::TestBackend, Terminal};

    use super::*;

    #[test]
    fn a_wide_character_cut_by_a_box_leaves_no_half_behind(
    ) -> Result<(), Box<dyn std::error::Error>> {
        let mut terminal = Terminal::new(TestBackend::new(6, 1))?;

        terminal.draw(|frame| {
            frame.buffer_mut().set_string(0, 0, "a🚀🚀", theme::TEXT);
            clear(frame, Rect::new(4, 0, 2, 1));
        })?;

        let shown: Vec<&str> = (0..6)
            .filter_map(|x| terminal.backend().buffer().cell((x, 0)))
            .map(ratatui::buffer::Cell::symbol)
            .collect();
        assert_eq!(shown.first(), Some(&"a"));
        assert_eq!(shown.get(1), Some(&"🚀"));
        assert_eq!(shown.get(3..), Some([" ", " ", " "].as_slice()));

        Ok(())
    }
}
