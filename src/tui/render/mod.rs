pub(crate) mod format;
pub mod image;
pub(crate) mod overlays;
mod snapshot;
pub(crate) mod surfaces;
pub mod theme;
pub(crate) mod widgets;

pub use snapshot::{render_styled_to_string, render_to_string};

use image::DrawnImage;
use ratatui::{
    layout::{Constraint, Direction, Layout, Rect},
    text::Text,
    widgets::ListState,
    Frame,
};
use surfaces::Viewport;
use theme::Emphasis;
use widgets::text_panel;

use super::accounts::{Active, SessionState};
use super::app::{App, Ui, Zoom};
use super::feed::FeedStore;
use super::focus::{DetailView, Focus, LeftPanel, Scroll, PANELS};
use super::overlay::Overlay;
use super::problems::{Problems, Remedy};
use super::spinner::Spinner;
use super::view::{ViewKind, Views};
use super::workspace::{ImageStore, WorkspaceData};
use super::{action, layout, search};
use crate::api::{IssueDetail, IssueSummary, Timestamp};

const LEFT_PCT: u16 = 38;
const COLLAPSED_PEEK: usize = 2;

pub fn detail_line_texts(
    detail: &IssueDetail,
    rendered: &super::workspace::RenderedDetail,
    now: Timestamp,
    selected: Option<usize>,
) -> Vec<String> {
    surfaces::detail::detail_text(detail, rendered, now, selected, None).line_texts()
}

pub fn render(app: &mut App, frame: &mut Frame) {
    let [body, footer] = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Min(1), Constraint::Length(1)])
        .areas(frame.area());

    match app.ui.zoom {
        Zoom::Full => render_zoomed(app, frame, body),
        Zoom::Normal => {
            let [left, right] = layout::split_horizontal(body, LEFT_PCT);

            render_left(app, frame, left);
            render_right(app, frame, right);
        }
    }

    render_footer(app, frame, footer);

    let in_flight = app.overlay_in_flight();
    let mut overlay = app.take_overlay();
    let drawn = render_overlay(&mut overlay, &OverlayData::new(app, in_flight), frame);

    app.set_overlay(overlay);
    app.ui.drawn_images.extend(drawn);
}

fn render_zoomed(app: &mut App, frame: &mut Frame, area: Rect) {
    let Viewport(rows) = match app.focus().clone() {
        Focus::MyWork => render_panel(app, frame, area, LeftPanel::MyWork, Emphasis::Focused),
        Focus::Recent => render_panel(app, frame, area, LeftPanel::Recent, Emphasis::Focused),
        Focus::SavedViews => {
            render_panel(app, frame, area, LeftPanel::SavedViews, Emphasis::Focused)
        }
        Focus::View(_) => render_view_surface(app, frame, area, Emphasis::Focused),
        Focus::Teams => render_panel(app, frame, area, LeftPanel::Teams, Emphasis::Focused),
        Focus::Detail(..) => render_detail_pane(app, frame, area, Emphasis::Focused),
    };

    app.ui.viewport = rows;
}

pub(crate) struct OverlayData<'a> {
    pub(crate) feeds: &'a FeedStore,
    pub(crate) images: &'a ImageStore,
    pub(crate) problems: &'a Problems,
    pub(crate) session: &'a SessionState,
    pub(crate) now: Timestamp,
    pub(crate) spinner: Spinner,
    pub(crate) in_flight: bool,
}

impl<'a> OverlayData<'a> {
    fn new(app: &'a App, in_flight: bool) -> Self {
        let (feeds, images) = app.workspace.overlay_render_parts();

        Self {
            feeds,
            images,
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
        Overlay::Menu(view) => Some(view),
        Overlay::Prefix(view) => Some(view),
        Overlay::Input(view) => Some(view),
        Overlay::Editor(view) => Some(view),
        Overlay::Search(view) => Some(view),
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
        Overlay::Menu(view) => Some(view),
        Overlay::Prefix(view) => Some(view),
        Overlay::Input(view) => Some(view),
        Overlay::Editor(view) => Some(view),
        Overlay::Search(view) => Some(view),
        Overlay::Reactions(view) => Some(view),
        Overlay::Workspaces(view) => Some(view),
        Overlay::Problems(view) => Some(view),
        Overlay::Labels(view) => Some(view),
        Overlay::Image(view) => Some(view),
        Overlay::Find(_) | Overlay::None => None,
    }
}

fn selected_issue<'w>(
    workspace: &'w WorkspaceData,
    views: &Views,
    view_state: &ListState,
    list_state: &ListState,
) -> Option<&'w IssueSummary> {
    let view = views.active(view_state);

    match &view.kind {
        ViewKind::Issues(_) => list_state
            .selected()
            .and_then(|index| workspace.issues_for(view).get(index)),
        ViewKind::Inbox => None,
    }
}

fn work_preview<'a>(
    workspace: &'a WorkspaceData,
    views: &Views,
    view_state: &ListState,
    list_state: &ListState,
) -> surfaces::detail::Preview<'a> {
    use surfaces::detail::Preview;

    match &views.active(view_state).kind {
        ViewKind::Issues(_) => {
            Preview::Issue(selected_issue(workspace, views, view_state, list_state))
        }
        ViewKind::Inbox => Preview::Notification(
            list_state
                .selected()
                .and_then(|index| workspace.inbox.items().get(index)),
        ),
    }
}

fn ready_detail<'w>(
    workspace: &'w WorkspaceData,
    views: &Views,
    view_state: &ListState,
    list_state: &ListState,
) -> Option<&'w IssueDetail> {
    let detail = workspace.detail().value()?;
    let selected = selected_issue(workspace, views, view_state, list_state)?;

    (detail.id == selected.id).then_some(detail)
}

fn render_panel(
    app: &mut App,
    frame: &mut Frame,
    rect: Rect,
    panel: LeftPanel,
    emphasis: Emphasis,
) -> Viewport {
    match panel {
        LeftPanel::MyWork => {
            let App {
                workspace,
                ui:
                    Ui {
                        views,
                        view_state,
                        list_state,
                        spinner,
                        ..
                    },
                ..
            } = &mut *app;
            let active = view_state.selected().unwrap_or(0);
            let view = views.active(view_state);

            let content = match &view.kind {
                ViewKind::Issues(_) => surfaces::my_work::MyWorkContent::Issues {
                    issues: workspace.issues_for(view),
                },
                ViewKind::Inbox => surfaces::my_work::MyWorkContent::Inbox {
                    items: workspace.inbox.items(),
                },
            };

            let status = workspace.feed_status_for(view);
            let appending = workspace.appending_for(view);

            surfaces::my_work::render(
                frame,
                rect,
                surfaces::my_work::MyWorkProps {
                    views: views.as_slice(),
                    active,
                    content,
                    status,
                    appending,
                    list_state,
                    emphasis,
                    spinner: *spinner,
                },
            );
        }
        LeftPanel::Recent => surfaces::recent::render(
            frame,
            rect,
            &app.workspace.recently_viewed,
            &mut app.workspace.recent_state,
            emphasis,
        ),
        LeftPanel::SavedViews => {
            let spinner = app.ui.spinner;
            surfaces::saved_views::render(
                frame,
                rect,
                &mut app.workspace.saved_views,
                emphasis,
                spinner,
            )
        }
        LeftPanel::Teams => {
            let spinner = app.ui.spinner;
            surfaces::teams::render(frame, rect, &mut app.workspace.teams, emphasis, spinner)
        }
    }

    Viewport(usize::from(rect.height).saturating_sub(2))
}

fn render_view_surface(
    app: &mut App,
    frame: &mut Frame,
    area: Rect,
    emphasis: Emphasis,
) -> Viewport {
    let spinner = app.ui.spinner;
    let now = app.now;
    let (view, feeds) = app.view_render_parts();

    match view {
        Some(view) => surfaces::view::render(frame, area, feeds, view, spinner, emphasis, now),
        None => Viewport(usize::from(area.height).saturating_sub(2)),
    }
}

fn render_detail_pane(
    app: &mut App,
    frame: &mut Frame,
    area: Rect,
    emphasis: Emphasis,
) -> Viewport {
    let selected = app.comment_cursor();
    let scroll = app.reading_scroll().unwrap_or_default();

    let spinner = app.ui.spinner;
    let now = app.now;
    let Ui {
        views,
        view_state,
        list_state,
        comment_scroll,
        ..
    } = &mut app.ui;
    let (views, view_state, list_state) = (&*views, &*view_state, &*list_state);
    let expanded = app.workspace.expanded_images();
    let comment_scroll = *comment_scroll;

    let measured = surfaces::detail::render_pane(
        frame,
        area,
        &app.workspace,
        spinner,
        |workspace| work_preview(workspace, views, view_state, list_state),
        surfaces::detail::ReadingProps {
            now,
            selected,
            scroll,
            emphasis,
            expanded,
            comment_scroll,
            spinner,
        },
    );

    app.ui.detail_scroll_max = measured.scroll_max;
    app.ui.comment_scroll_max = measured.comment_scroll_max;
    app.ui.drawn_images.extend(measured.drawn_images);

    Viewport(usize::from(area.height).saturating_sub(2))
}

fn render_my_work_right(app: &mut App, frame: &mut Frame, area: Rect) {
    match ready_detail(
        &app.workspace,
        &app.ui.views,
        &app.ui.view_state,
        &app.ui.list_state,
    ) {
        Some(_) => {
            let now = app.now;
            let collapsed = std::collections::HashSet::new();
            let (detail, rendered, images) = app.workspace.detail_render_parts();

            if let Some(detail) = detail.value() {
                surfaces::detail::render_reading(
                    frame,
                    area,
                    detail,
                    rendered,
                    images,
                    surfaces::detail::ReadingProps {
                        now,
                        selected: None,
                        scroll: Scroll::Top,
                        emphasis: Emphasis::Blurred,
                        expanded: &collapsed,
                        comment_scroll: 0,
                        spinner: app.ui.spinner,
                    },
                );
            }
        }
        None => {
            let preview = work_preview(
                &app.workspace,
                &app.ui.views,
                &app.ui.view_state,
                &app.ui.list_state,
            );
            surfaces::detail::render_work_preview(frame, area, preview, Emphasis::Blurred);
        }
    }
}

fn render_left(app: &mut App, frame: &mut Frame, area: Rect) {
    let expanded = app.focus().left();
    let constraints: Vec<Constraint> = PANELS
        .iter()
        .map(|&panel| {
            if panel == expanded {
                Constraint::Min(5)
            } else {
                let rows = app.panel(panel).len.clamp(1, COLLAPSED_PEEK);
                Constraint::Length(widgets::saturating_u16(rows).saturating_add(2))
            }
        })
        .collect();

    let rects = Layout::vertical(constraints).split(area);

    for (rect, panel) in rects.iter().zip(PANELS) {
        let focused = app.focus().is_panel(panel);
        let Viewport(rows) = render_panel(app, frame, *rect, panel, Emphasis::of_focus(focused));

        if focused {
            app.ui.viewport = rows;
        }
    }
}

fn render_right(app: &mut App, frame: &mut Frame, area: Rect) {
    match app.focus() {
        Focus::Teams => surfaces::teams::render_preview(
            frame,
            area,
            app.teams(),
            &app.workspace.feeds,
            app.ui.spinner,
        ),
        Focus::Recent => surfaces::recent::render_preview(frame, area, app.selected_recent()),
        Focus::SavedViews => {
            let spinner = app.ui.spinner;
            let now = app.now;
            match app.workspace.saved_views.selected_view() {
                Some(view) => {
                    let id = view.id.clone();
                    let name = view.name.clone();
                    surfaces::saved_views::render_preview(
                        frame,
                        area,
                        &app.workspace.feeds,
                        &id,
                        &name,
                        spinner,
                        now,
                    );
                }
                None => text_panel(
                    frame,
                    area,
                    "Saved Views",
                    Text::from("No saved views"),
                    Emphasis::Blurred,
                ),
            }
        }
        Focus::View(_) => {
            app.ui.viewport = render_view_surface(app, frame, area, Emphasis::Focused).0;
        }
        Focus::MyWork => render_my_work_right(app, frame, area),
        Focus::Detail(..) => {
            app.ui.viewport = render_detail_pane(app, frame, area, Emphasis::Focused).0;
        }
    }
}

fn render_footer(app: &App, frame: &mut Frame, area: Rect) {
    surfaces::footer::render(frame, area, footer_state(app));
}

fn footer_state(app: &App) -> surfaces::footer::Footer {
    use surfaces::footer::{Footer, FooterLeft};

    if let Some(find) = search::find_bar(app) {
        return Footer::Find(find);
    }

    let workspace = match (app.workspace.session.value(), app.session.active_label()) {
        (Some(session), _) => format!("{} · @{} ", session.org_name, session.user.display_name),
        (None, Some(label)) if app.workspace.session.is_failed() => format!("{label} "),
        (None, Some(label)) => format!("{label} · connecting… "),
        (None, None) => String::new(),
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
            None => FooterLeft::Hint {
                text: footer_hint(app),
            },
        },
    };

    Footer::Normal {
        left,
        unread: app.ui.problems.unread(),
        workspace,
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

fn footer_hint(app: &App) -> String {
    if let Some(view) = overlay_view(app.overlay()) {
        return view.hints(&OverlayData::new(app, app.overlay_in_flight()));
    }

    let specs = match app.focus() {
        Focus::MyWork => action::MY_WORK_HINTS,
        Focus::Recent => action::RECENT_HINTS,
        Focus::SavedViews => action::SAVED_VIEWS_HINTS,
        Focus::View(surface) => match surface.mode() {
            Some(_) => action::TEAM_VIEW_HINTS,
            None => action::VIEW_HINTS,
        },
        Focus::Teams => action::TEAMS_HINTS,
        Focus::Detail(detail) => match detail.view {
            DetailView::Reading { .. } => action::DETAIL_HINTS,
            DetailView::Comments { .. } => action::COMMENTS_HINTS,
        },
    };
    action::BROWSE.hint_bar(specs)
}
