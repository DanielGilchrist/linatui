use ratatui::{
    layout::{Alignment, Rect},
    style::{Modifier, Style},
    text::{Line, Span},
    widgets::Paragraph,
    Frame,
};

use super::super::format;
use super::super::theme;
use crate::tui::layout;

pub enum Footer {
    Find(FindBar),
    Normal {
        left: FooterLeft,
        unread: usize,
        workspace: String,
    },
}

pub enum FindBar {
    Typing {
        query: String,
        total: usize,
    },
    NoMatches {
        query: String,
    },
    Matches {
        query: String,
        position: usize,
        total: usize,
    },
}

pub enum FooterLeft {
    Status { text: String },
    Error { text: String, hint: String },
    Hint { text: String },
}

pub fn render(frame: &mut Frame, area: Rect, footer: Footer) {
    match footer {
        Footer::Find(find) => {
            frame.render_widget(Paragraph::new(find_bar(find)), area);
        }
        Footer::Normal {
            left,
            unread,
            workspace,
        } => {
            let right = right_line(unread, workspace);
            let [left_area, right_area] = layout::split_footer(area, right.width() as u16 + 1);

            frame.render_widget(
                Paragraph::new(left_line(left, left_area.width as usize)),
                left_area,
            );

            frame.render_widget(
                Paragraph::new(right).alignment(Alignment::Right),
                right_area,
            );
        }
    }
}

fn right_line(unread: usize, workspace: String) -> Line<'static> {
    let mut spans = Vec::new();

    if unread > 0 {
        spans.push(Span::styled(
            format!(" ✗ {unread} "),
            theme::error().add_modifier(Modifier::REVERSED),
        ));
        spans.push(Span::raw(" "));
    }

    spans.push(Span::styled(workspace, theme::workspace()));

    Line::from(spans)
}

fn left_line(left: FooterLeft, width: usize) -> Line<'static> {
    match left {
        FooterLeft::Status { text } => Line::from(Span::styled(
            format::fit(&format!(" {text}"), width),
            theme::accent(),
        )),
        FooterLeft::Error { text, hint } => {
            let hint = format!("  {hint}");
            let room = width.saturating_sub(format::width(&hint));
            let text = format::fit(&format!(" ✗ {text}"), room);

            Line::from(vec![
                Span::styled(text, theme::error()),
                Span::styled(hint, theme::dim()),
            ])
        }
        FooterLeft::Hint { text } => Line::from(Span::styled(
            format::fit(&format!(" {text}"), width),
            theme::dim(),
        )),
    }
}

fn find_bar(find: FindBar) -> Line<'static> {
    let label = Span::styled(" Search ", theme::find_label());

    match find {
        FindBar::Typing { query, total } => Line::from(vec![
            label,
            Span::styled(format!(" {query}"), theme::TEXT),
            Span::styled(" ", Style::default().add_modifier(Modifier::REVERSED)),
            Span::styled(
                format!("   {total} matches   enter select   esc cancel"),
                theme::dim(),
            ),
        ]),
        FindBar::NoMatches { query } => Line::from(vec![
            label,
            Span::styled(format!(" no matches for '{query}'"), theme::error()),
            Span::styled("   esc exit", theme::dim()),
        ]),
        FindBar::Matches {
            query,
            position,
            total,
        } => Line::from(vec![
            label,
            Span::styled(format!(" '{query}'  {position} of {total}"), theme::TEXT),
            Span::styled("   n next   N prev   esc exit", theme::dim()),
        ]),
    }
}
