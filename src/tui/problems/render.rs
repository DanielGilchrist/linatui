use ratatui::{
    layout::{Constraint, Layout, Rect},
    text::{Line, Span, Text},
    widgets::{Block, List, ListItem, Padding, Paragraph, Wrap},
    Frame,
};

use super::{
    Problem, Problems, ProblemsView, Remedy, PROBLEMS, PROBLEMS_FIX_HINTS, PROBLEMS_HINTS,
};
use crate::api::Timestamp;
use crate::tui::layout;
use crate::tui::render::image::DrawnImage;
use crate::tui::render::theme::{self, Emphasis};
use crate::tui::render::{clear, format, OverlayData, OverlayView};

const LIST_ROWS: usize = 6;

fn area(frame_area: Rect) -> Rect {
    layout::centred_rect(frame_area, 70, 70)
}

fn render(
    view: &mut ProblemsView,
    problems: &Problems,
    now: Timestamp,
    frame: &mut Frame,
    area: Rect,
) {
    let position = view
        .state
        .selected()
        .filter(|_| !problems.is_empty())
        .map(|selected| format!(" {} of {} ", selected + 1, problems.len()));

    let mut block = Block::bordered()
        .title(Span::styled(" Problems ", Emphasis::Focused.title()))
        .border_style(theme::accent());

    if let Some(position) = position {
        block = block.title_bottom(Line::from(position).right_aligned());
    }

    let inner = block.inner(area);
    frame.render_widget(block, area);

    if problems.is_empty() {
        render_empty(frame, inner);
        return;
    }

    let list_rows = problems.len().min(LIST_ROWS) as u16;
    let [list_area, rule_area, detail_area] = Layout::vertical([
        Constraint::Length(list_rows),
        Constraint::Length(1),
        Constraint::Min(1),
    ])
    .areas(inner);

    let width = list_area.width as usize;
    let items: Vec<ListItem> = problems
        .entries()
        .iter()
        .map(|problem| ListItem::new(row(problem, now, width)))
        .collect();

    let list = List::new(items)
        .highlight_style(Emphasis::Focused.highlight())
        .scroll_padding(1);

    frame.render_stateful_widget(list, list_area, &mut view.state);

    frame.render_widget(
        Paragraph::new(Line::styled(
            "─".repeat(rule_area.width as usize),
            theme::dim(),
        )),
        rule_area,
    );

    let selected = view.state.selected().and_then(|index| problems.get(index));

    if let Some(problem) = selected {
        frame.render_widget(
            Paragraph::new(detail(problem))
                .wrap(Wrap { trim: false })
                .block(Block::new().padding(Padding::horizontal(1))),
            detail_area,
        );
    }
}

fn render_empty(frame: &mut Frame, area: Rect) {
    let [_, middle, _] = Layout::vertical([
        Constraint::Fill(1),
        Constraint::Length(1),
        Constraint::Fill(1),
    ])
    .areas(area);

    frame.render_widget(
        Paragraph::new(Line::styled("Nothing has gone wrong", theme::dim()).centered()),
        middle,
    );
}

fn row(problem: &Problem, now: Timestamp, width: usize) -> Line<'static> {
    let age = problem.at().age_short(now);
    let parts: Vec<String> = [problem.occurrences().to_string(), age]
        .into_iter()
        .filter(|part| !part.is_empty())
        .collect();
    let trailer = format!("  {} ", parts.join("  "));
    let room = width.saturating_sub(format::width(&trailer) + 4);
    let headline = format::fit(&problem.headline(), room);
    let gap = width
        .saturating_sub(3 + format::width(&headline) + format::width(&trailer))
        .max(1);

    Line::from(vec![
        Span::styled(" ✗ ", theme::error()),
        Span::styled(headline, theme::TEXT),
        Span::raw(" ".repeat(gap)),
        Span::styled(trailer, theme::dim()),
    ])
}

fn detail(problem: &Problem) -> Text<'static> {
    let mut lines = vec![Line::styled(problem.headline(), theme::TITLE)];

    if let Some(remedy) = remedy_text(problem.remedy()) {
        lines.push(Line::styled(remedy, theme::accent()));
    }

    if let Some(detail) = &problem.report().detail {
        lines.push(Line::default());
        lines.extend(
            detail
                .lines()
                .map(|line| Line::styled(line.to_string(), theme::dim())),
        );
    }

    Text::from(lines)
}

fn remedy_text(remedy: Remedy) -> Option<&'static str> {
    match remedy {
        Remedy::Workspaces => Some("Press enter to switch workspace or sign in again"),
        Remedy::None => None,
    }
}

impl OverlayView for ProblemsView {
    fn hints(&self, data: &OverlayData) -> String {
        let fixable = self
            .state
            .selected()
            .and_then(|index| data.problems.get(index))
            .is_some_and(|problem| problem.remedy() == Remedy::Workspaces);

        let hints = if fixable {
            PROBLEMS_FIX_HINTS
        } else {
            PROBLEMS_HINTS
        };

        PROBLEMS.hint_bar(hints)
    }

    fn draw(&mut self, data: &OverlayData, frame: &mut Frame) -> Option<DrawnImage> {
        let area = clear(frame, area(frame.area()));
        render(self, data.problems, data.now, frame, area);

        None
    }
}
