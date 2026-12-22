use ratatui::{
    layout::{Alignment, Rect},
    style::{Modifier, Style},
    text::{Line, Span},
    widgets::Paragraph,
    Frame,
};

use super::super::format;
use super::super::page::saturating_u16;
use super::super::theme;
use crate::tui::action::Entry;
use crate::tui::layout;

const LONGEST_ARRIVAL: usize = 70;
const LONGEST_LABEL: usize = 34;

pub enum Footer {
    Find(FindBar),
    Normal {
        left: FooterLeft,
        right: Box<FooterRight>,
    },
}

pub struct FooterRight {
    pub arrival: Option<(String, Entry)>,
    pub problems: usize,
    pub workspace: Option<String>,
    pub help: Option<Entry>,
}

pub enum FindBar {
    Typing {
        query: String,
        total: usize,
    },
    NoMatches {
        query: String,
        tail: FindTail,
    },
    Matches {
        query: String,
        tail: FindTail,
        position: usize,
        total: usize,
    },
}

pub enum FindTail {
    Keys(Vec<Entry>),
    Status { text: String, is_error: bool },
}

pub enum FooterLeft {
    Status { text: String },
    Error { text: String, hint: Vec<Entry> },
    Hint { text: String },
    Keys(Vec<Entry>),
}

pub fn render(frame: &mut Frame, area: Rect, footer: Footer) {
    match footer {
        Footer::Find(find) => {
            frame.render_widget(Paragraph::new(find_bar(find)), area);
        }
        Footer::Normal { left, right } => {
            let right = right_line(*right, usize::from(area.width));
            let [left_area, right_area] =
                layout::split_footer(area, saturating_u16(right.width() + 1));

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

fn right_line(right: FooterRight, width: usize) -> Line<'static> {
    let mut spans = Vec::new();

    if let Some((text, go)) = right.arrival {
        spans.push(Span::styled(
            format::fit(&text, (width / 3).min(LONGEST_ARRIVAL)),
            theme::unread(),
        ));
        spans.push(Span::raw("  "));
        spans.push(theme::key(go.keys()));
        spans.push(Span::styled(format!(" {}   ", go.label()), theme::dim()));
    }

    if right.problems > 0 {
        spans.push(Span::styled(
            format!(" ✗ {} ", right.problems),
            theme::error().add_modifier(Modifier::REVERSED),
        ));
        spans.push(Span::raw("  "));
    }

    if let Some(workspace) = right.workspace {
        spans.push(Span::styled(workspace, theme::workspace()));
        spans.push(Span::raw("   "));
    }

    if let Some(help) = right.help {
        spans.push(theme::key(help.keys()));
        spans.push(Span::styled(format!(" {}", help.label()), theme::dim()));
    }

    Line::from(spans)
}

fn key_line(entries: Vec<Entry>, width: usize) -> Line<'static> {
    let mut room = width.saturating_sub(1);
    let mut spans = vec![Span::raw(" ")];

    for entry in entries {
        let label = format!(" {}   ", format::fit(entry.label(), LONGEST_LABEL));
        let taken = format::width(&entry.keys()) + format::width(label.trim_end());

        if taken > room {
            break;
        }

        room = room.saturating_sub(format::width(&entry.keys()) + format::width(&label));
        spans.push(theme::key(entry.keys()));
        spans.push(Span::styled(label, theme::dim()));
    }

    Line::from(spans)
}

fn left_line(left: FooterLeft, width: usize) -> Line<'static> {
    match left {
        FooterLeft::Status { text } => Line::from(Span::styled(
            format::fit(&format!(" {text}"), width),
            theme::accent(),
        )),
        FooterLeft::Error { text, hint } => {
            let hint: String = hint
                .iter()
                .map(|entry| format!("  {} {}", entry.keys(), entry.label()))
                .collect();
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
        FooterLeft::Keys(entries) => key_line(entries, width),
    }
}

fn find_tail(tail: FindTail) -> Span<'static> {
    match tail {
        FindTail::Keys(keys) => Span::styled(
            keys.iter()
                .map(|entry| format!("   {} {}", entry.keys(), entry.label()))
                .collect::<String>(),
            theme::dim(),
        ),
        FindTail::Status { text, is_error } => Span::styled(
            format!("   {text}"),
            if is_error {
                theme::error()
            } else {
                theme::accent()
            },
        ),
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
        FindBar::NoMatches { query, tail } => Line::from(vec![
            label,
            Span::styled(format!(" no matches for '{query}'"), theme::error()),
            find_tail(tail),
        ]),
        FindBar::Matches {
            query,
            tail,
            position,
            total,
        } => Line::from(vec![
            label,
            Span::styled(format!(" '{query}'  {position} of {total}"), theme::TEXT),
            find_tail(tail),
        ]),
    }
}
