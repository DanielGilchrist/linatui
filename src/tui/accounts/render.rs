use ratatui::{
    layout::Rect,
    text::{Line, Span},
    widgets::{Block, Paragraph},
    Frame,
};

use super::{
    AccountOrigin, CheckOutcome, Health, SessionState, WorkspaceRow, Workspaces, REMOVE,
    REMOVE_HINTS, WORKSPACES, WORKSPACES_HINTS,
};
use crate::tui::layout;
use crate::tui::render::image::DrawnImage;
use crate::tui::render::theme::{self, Emphasis};
use crate::tui::render::{clear, format, OverlayData, OverlayView};
use crate::tui::spinner::Spinner;

const WIDTH: u16 = 64;
const NAME_CAP: usize = 24;
const HEADER_INDENT: &str = "  ";
const INDENT: &str = "    ";

fn area(workspaces: &Workspaces, frame_area: Rect) -> Rect {
    let height = body_height(workspaces) + 2;
    let width = WIDTH.min(frame_area.width.saturating_sub(4));

    layout::centred_box(
        frame_area,
        width,
        height.min(frame_area.height.saturating_sub(2)),
    )
}

fn body_height(workspaces: &Workspaces) -> u16 {
    let accounts = workspaces
        .rows
        .iter()
        .filter(|row| row.is_account())
        .count();
    let adds = workspaces.rows.len() - accounts;
    let account_lines = accounts.max(1);

    (1 + 1 + account_lines + 1 + 1 + adds + 1) as u16
}

fn render(
    workspaces: &Workspaces,
    session: &SessionState,
    spinner: Spinner,
    frame: &mut Frame,
    area: Rect,
) {
    let block = Block::bordered()
        .title(Span::styled(" Workspaces ", Emphasis::Focused.title()))
        .border_style(theme::accent());

    let inner = block.inner(area);

    frame.render_widget(block, area);

    let width = inner.width as usize;
    let selected = workspaces.state.selected();
    let name_width = name_column(workspaces);

    let mut lines: Vec<Line<'static>> = vec![Line::default(), section("Accounts")];
    let mut adds = Vec::new();
    let mut selected_line = 0;

    let mut push = |lines: &mut Vec<Line<'static>>, index: usize, line: Line<'static>| {
        if selected == Some(index) {
            selected_line = lines.len();
            lines.push(highlight(line, width));
        } else {
            lines.push(line);
        }
    };

    for (index, row) in workspaces.rows.iter().enumerate() {
        let (key, columns) = match row {
            WorkspaceRow::Account {
                key,
                name,
                detail,
                origin,
            } => (
                key,
                Columns {
                    name,
                    detail,
                    origin: *origin,
                },
            ),
            WorkspaceRow::AddBrowser => {
                adds.push((index, "Sign in with the browser"));
                continue;
            }
            WorkspaceRow::AddKey => {
                adds.push((index, "Paste an API key"));
                continue;
            }
            WorkspaceRow::AddEnvVar => {
                adds.push((index, "Read a key from an environment variable"));
                continue;
            }
        };

        let line = if workspaces.removing() == Some(key.as_str()) {
            removal_prompt(columns.name, width)
        } else {
            let health = session.health(key);
            account_line(columns, health, spinner, name_width, width)
        };

        push(&mut lines, index, line);
    }

    if !workspaces.rows.iter().any(WorkspaceRow::is_account) {
        lines.push(empty_state());
    }

    lines.push(Line::default());
    lines.push(section("Add a workspace"));

    for (index, label) in adds {
        push(&mut lines, index, add_line(label));
    }

    lines.push(Line::default());

    let visible = inner.height as usize;
    let scroll = (selected_line + 2).saturating_sub(visible) as u16;

    frame.render_widget(Paragraph::new(lines).scroll((scroll, 0)), inner);
}

fn name_column(workspaces: &Workspaces) -> usize {
    workspaces
        .rows
        .iter()
        .filter_map(|row| match row {
            WorkspaceRow::Account { name, .. } => Some(format::width(name)),
            WorkspaceRow::AddBrowser | WorkspaceRow::AddKey | WorkspaceRow::AddEnvVar => None,
        })
        .max()
        .unwrap_or(0)
        .min(NAME_CAP)
}

fn section(title: &'static str) -> Line<'static> {
    Line::from(vec![
        Span::raw(HEADER_INDENT),
        Span::styled(title, theme::section()),
    ])
}

fn empty_state() -> Line<'static> {
    Line::from(vec![
        Span::raw(INDENT),
        Span::styled("No workspaces yet", theme::dim()),
    ])
}

struct Columns<'a> {
    name: &'a str,
    detail: &'a str,
    origin: AccountOrigin,
}

fn account_line(
    columns: Columns,
    health: Health,
    spinner: Spinner,
    name_width: usize,
    width: usize,
) -> Line<'static> {
    let Columns {
        name,
        detail,
        origin,
    } = columns;

    let marker = match health {
        Health::Connected | Health::Refreshing => Span::styled("● ", theme::accent()),
        Health::Rejected => Span::styled("✗ ", theme::error()),
        Health::Unknown | Health::Checking | Health::Checked(_) => Span::raw("  "),
    };

    let badge = match health {
        Health::Unknown => None,
        Health::Connected => Some(Span::styled("connected", theme::done())),
        Health::Refreshing => Some(Span::styled("refreshing…", theme::dim())),
        Health::Rejected | Health::Checked(CheckOutcome::Rejected) => {
            Some(Span::styled("rejected", theme::error()))
        }
        Health::Checking => Some(Span::styled(
            format!("{} checking", spinner.glyph()),
            theme::dim(),
        )),
        Health::Checked(CheckOutcome::Reachable) => Some(Span::styled("ok", theme::dim())),
        Health::Checked(CheckOutcome::NotSet) => Some(Span::styled("not set", theme::error())),
        Health::Checked(CheckOutcome::Unreachable) => {
            Some(Span::styled("unreachable", theme::error()))
        }
        Health::Checked(CheckOutcome::Failed) => Some(Span::styled("failed", theme::error())),
    };

    let name = format::fit(name, name_width);
    let padded = format!("{name:<name_width$}");
    let name_style = match origin {
        AccountOrigin::Saved => theme::TEXT,
        AccountOrigin::RemovedElsewhere | AccountOrigin::CommandLine => theme::TITLE,
    };

    let badge_width = badge
        .as_ref()
        .map_or(0, |badge| format::width(&badge.content) + 1);

    let used = INDENT.len() + 2 + name_width + 3;
    let detail_room = width.saturating_sub(used + badge_width + 1);
    let detail = format::fit(detail, detail_room);
    let gap = width
        .saturating_sub(used + format::width(&detail) + badge_width)
        .max(1);

    let mut spans = vec![
        Span::raw(INDENT),
        marker,
        Span::styled(padded, name_style),
        Span::raw("   "),
        Span::styled(detail, theme::dim()),
    ];

    if let Some(badge) = badge {
        spans.push(Span::raw(" ".repeat(gap)));
        spans.push(badge);
    }

    Line::from(spans)
}

fn add_line(label: &'static str) -> Line<'static> {
    Line::from(vec![
        Span::raw(INDENT),
        Span::styled("+ ", theme::accent()),
        Span::styled(label, theme::TEXT),
    ])
}

fn removal_prompt(name: &str, width: usize) -> Line<'static> {
    let keys = format!("  {}", REMOVE.hint_bar(REMOVE_HINTS));
    let room = width.saturating_sub(INDENT.len() + format::width(&keys));
    let question = format::fit(&format!("Remove {name}?"), room);

    Line::from(vec![
        Span::raw(INDENT),
        Span::styled(question, theme::error()),
        Span::styled(keys, theme::dim()),
    ])
}

fn highlight(line: Line<'static>, width: usize) -> Line<'static> {
    let style = Emphasis::Focused.highlight();
    let pad = width.saturating_sub(line.width());
    let mut spans: Vec<Span<'static>> = line
        .spans
        .into_iter()
        .map(|span| {
            let patched = span.style.patch(style);
            Span::styled(span.content, patched)
        })
        .collect();

    spans.push(Span::styled(" ".repeat(pad), style));

    Line::from(spans)
}

impl OverlayView for Workspaces {
    fn hints(&self, data: &OverlayData) -> String {
        let _ = data;

        match self.removing() {
            Some(_) => REMOVE.hint_bar(REMOVE_HINTS),
            None => WORKSPACES.hint_bar(WORKSPACES_HINTS),
        }
    }

    fn draw(&mut self, data: &OverlayData, frame: &mut Frame) -> Option<DrawnImage> {
        let area = clear(frame, area(self, frame.area()));
        render(self, data.session, data.spinner, frame, area);

        None
    }
}
