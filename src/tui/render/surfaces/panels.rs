use crate::api::display_title;
use ratatui::{
    layout::Rect,
    style::Style,
    text::{Line, Span},
    widgets::{List, ListItem, ListState, Paragraph, Wrap},
    Frame,
};

use super::super::format::{column, fit, width};
use super::super::theme::{self, Emphasis};
use super::super::widgets::{placeholder, PlaceholderText};
use super::frame_block;
use crate::api::{IssueSummary, NotificationItem, Timestamp};
use crate::tui::app::App;
use crate::tui::focus::Focus;
use crate::tui::panels::{is_new, listing, unseen, IssueRow, Listing, Row, Source, Tab};

const COLLAPSED: usize = 3;
const LINE: usize = 1;
const WIDEST_NAME: usize = 40;
const NARROWEST_NAME: usize = 6;
const ACTIVE_NAME: usize = 26;
const NARROWEST_TITLE: usize = 12;

fn heights(needs: &[usize], focus: usize, room: usize) -> Vec<usize> {
    let count = needs.len();
    let others = count.saturating_sub(1);

    if room < (28 * count / 5).clamp(9, 28) + 6 {
        let rest = if room >= COLLAPSED * others + 6 {
            COLLAPSED
        } else {
            LINE
        };

        return (0..count)
            .map(|index| {
                if index == focus {
                    room.saturating_sub(rest * others)
                } else {
                    rest
                }
            })
            .collect();
    }

    let mut panels: Vec<(usize, usize)> = needs.iter().map(|&need| (COLLAPSED, need)).collect();

    for _ in 0..room.saturating_sub(COLLAPSED * count) {
        let hungry = panels
            .iter()
            .enumerate()
            .filter(|(_, (height, need))| *height < need + 2)
            .min_by_key(|(_, (height, _))| *height)
            .map(|(index, _)| index);
        let neediest = panels
            .iter()
            .enumerate()
            .rev()
            .max_by_key(|(_, (_, need))| *need)
            .map(|(index, _)| index);

        if let Some((height, _)) = hungry.or(neediest).and_then(|index| panels.get_mut(index)) {
            *height += 1;
        }
    }

    panels.into_iter().map(|(height, _)| height).collect()
}

pub fn render(app: &mut App, frame: &mut Frame, area: Rect) {
    let current = app.workspace.panels.current();
    let needs: Vec<usize> = (0..app.workspace.panels.count())
        .map(|panel| {
            app.workspace
                .panels
                .tabs(panel)
                .into_iter()
                .map(|tab| listing(&app.workspace, tab).rows.len())
                .max()
                .unwrap_or(1)
                .max(1)
        })
        .collect();

    let shown: Vec<Tab> = app.workspace.panels.shown().cloned().collect();
    let mut y = area.y;

    for (panel, (height, tab)) in heights(&needs, current, usize::from(area.height))
        .into_iter()
        .zip(shown)
        .enumerate()
    {
        let height = super::super::page::saturating_u16(height);

        if y.saturating_add(height) > area.bottom() {
            break;
        }

        render_panel(
            app,
            frame,
            panel,
            tab,
            Rect::new(area.x, y, area.width, height),
        );
        y += height;
    }
}

fn render_panel(app: &mut App, frame: &mut Frame, panel: usize, tab: Tab, area: Rect) {
    let current = panel == app.workspace.panels.current();
    let focused = current && app.focus() == Focus::List;
    let emphasis = Emphasis::of_focus(focused);
    let title = tab_names(
        app,
        panel,
        usize::from(area.width.saturating_sub(4)),
        focused,
    );

    if usize::from(area.height) < COLLAPSED {
        frame.render_widget(title, area);
        return;
    }

    let listing = listing(&app.workspace, &tab);
    let selected = listing.locate(&app.workspace.panels, &tab.show);
    let block = frame_block(emphasis)
        .title(title)
        .title_bottom(position(app, &tab.show, &listing, selected).right_aligned());
    let inner = block.inner(area);

    frame.render_widget(block, area);

    if listing.rows.is_empty() {
        frame.render_widget(
            Paragraph::new(empty_text(app, &tab.show, listing.hidden())).wrap(Wrap { trim: false }),
            inner,
        );
    } else {
        let width = usize::from(inner.width);
        let items: Vec<ListItem> = listing
            .rows
            .iter()
            .map(|row| ListItem::new(row_line(app, &tab.show, row, width)))
            .collect();
        let highlight = match (focused, current) {
            (true, _) => theme::selected(),
            (false, true) => theme::resting(),
            (false, false) => Style::default(),
        };
        let offset = app.ui.drawn.offsets.get(&tab.show).copied().unwrap_or(0);
        let mut state = ListState::default()
            .with_offset(offset)
            .with_selected(selected);

        frame.render_stateful_widget(
            List::new(items)
                .highlight_style(highlight)
                .scroll_padding(1),
            inner,
            &mut state,
        );

        app.ui.drawn.offsets.insert(tab.show, state.offset());
    }

    if current {
        app.ui.drawn.list_rows = usize::from(inner.height);
    }
}

fn position(
    app: &App,
    source: &Source,
    listing: &Listing,
    selected: Option<usize>,
) -> Line<'static> {
    let total = listing.selectable();
    let mut parts = Vec::new();

    if listing.hidden() > 0 {
        parts.push(format!("{} done", listing.hidden()));
    }

    if let Some(selected) = selected {
        let more = if app.workspace.is_truncated(source) {
            "+"
        } else {
            ""
        };

        parts.push(format!("{} of {total}{more}", listing.ordinal(selected)));
    }

    Line::styled(parts.join(" · "), theme::dim())
}

fn empty_text(app: &App, source: &Source, hidden: usize) -> Line<'static> {
    let status = app.workspace.status_of(source);

    placeholder(
        Some(status),
        PlaceholderText {
            empty: match source {
                Source::Queue => "space on any ticket puts it here",
                _ if hidden > 0 => "all done",
                _ => "nothing here",
            },
            loading: "Loading…",
        },
        app.ui.spinner,
    )
}

struct TabName {
    text: String,
    badge: String,
    active: bool,
}

impl TabName {
    fn cap(&self, cap: usize) -> usize {
        if self.active {
            cap.max(ACTIVE_NAME)
        } else {
            cap
        }
    }
}

fn tab_names(app: &App, panel: usize, room: usize, focused: bool) -> Line<'static> {
    let active = app.workspace.panels.active_index(panel);
    let names: Vec<TabName> = app
        .workspace
        .panels
        .tabs(panel)
        .into_iter()
        .enumerate()
        .map(|(index, tab)| TabName {
            text: app.workspace.title_of(tab),
            badge: badge(app, tab),
            active: index == active,
        })
        .collect();

    let fixed = 8 + names
        .iter()
        .map(|name| width(&name.badge) + 3)
        .sum::<usize>();
    let taken = |cap: usize| {
        fixed
            + names
                .iter()
                .map(|name| width(&name.text).min(name.cap(cap)))
                .sum::<usize>()
    };
    let cap = (NARROWEST_NAME..=WIDEST_NAME)
        .rev()
        .find(|&cap| taken(cap) <= room)
        .unwrap_or(NARROWEST_NAME);

    let bracketed = focused && names.len() > 1;
    let mut spans = vec![theme::key(format!("{} ", panel + 1))];

    if bracketed {
        spans.push(theme::key("[ "));
    }

    for (index, name) in names.iter().enumerate() {
        if index > 0 {
            spans.push(Span::styled(" │ ", theme::dim()));
        }

        let style = match (name.active, focused) {
            (true, true) => Emphasis::Focused.title(),
            (true, false) => theme::TITLE,
            (false, _) => theme::dim(),
        };

        spans.push(Span::styled(fit(&name.text, name.cap(cap)), style));

        if !name.badge.is_empty() {
            spans.push(Span::styled(name.badge.clone(), theme::unread_count()));
        }
    }

    if bracketed {
        spans.push(theme::key(" ]"));
    }

    Line::from(spans)
}

fn badge(app: &App, tab: &Tab) -> String {
    match unseen(&app.workspace, &tab.show) {
        0 => String::new(),
        count => format!(" +{count}"),
    }
}

fn row_line(app: &App, source: &Source, row: &Row, width: usize) -> Line<'static> {
    match row {
        Row::Heading { label, count } => Line::from(vec![
            Span::styled(label.clone(), theme::dim_title()),
            Span::styled(format!(" {count}"), theme::dim()),
        ]),
        Row::Notification { item, unread } => notification_line(item, *unread, width, app.now),
        Row::Issue(row) => issue_line(app, source, row, width),
    }
}

fn notification_line(
    item: &NotificationItem,
    unread: bool,
    room: usize,
    now: Timestamp,
) -> Line<'static> {
    let identifier = item
        .issue
        .as_ref()
        .map_or("", |issue| issue.identifier.as_str());
    let identifier_width = identifier_columns(identifier);
    let age = item.created_at.age_compact(now);
    let age_width = 5;
    let fixed = 2 + identifier_width + 1;
    let free = room.saturating_sub(fixed + age_width);
    let (who, title) = if free < NARROWEST_TITLE + 1 + 16 {
        (free, 0)
    } else {
        let who = (free / 3).clamp(16, 24);

        (who, free - who - 1)
    };
    let (signal, who_style, title_style) = if unread {
        (
            Span::styled("● ", theme::unread()),
            theme::TITLE,
            theme::TEXT,
        )
    } else {
        (Span::raw("  "), theme::dim(), theme::dim())
    };

    Line::from(vec![
        signal,
        Span::styled(column(identifier, identifier_width), theme::dim()),
        Span::raw(" "),
        Span::styled(column(&item.what, who), who_style),
        Span::raw(if title > 0 { " " } else { "" }),
        Span::styled(column(&item.title, title), title_style),
        Span::styled(format!("{age:>age_width$}"), theme::dim()),
    ])
}

fn identifier_columns(identifier: &str) -> usize {
    if width(identifier) > 8 {
        12
    } else {
        9
    }
}

fn issue_line(app: &App, source: &Source, row: &IssueRow, room: usize) -> Line<'static> {
    let IssueRow {
        issue,
        depth,
        branch,
    } = *row;
    let IssueSummary {
        identifier,
        title,
        state,
        priority,
        assignee,
        ..
    } = issue;

    let mine = assignee.as_ref().is_some_and(|user| user.is_me);
    let new = source.is_feed_of_issues()
        && app.workspace.panels.memory().knows(source)
        && is_new(&app.workspace, issue);
    let queued = *source != Source::Queue && app.workspace.panels.memory().is_queued(&issue.id);

    let signal = if app.workspace.is_unread(&issue.id) {
        Span::styled("●", theme::unread())
    } else if new {
        Span::styled("*", theme::fresh())
    } else if queued {
        Span::styled("+", theme::done())
    } else {
        Span::raw(" ")
    };

    let right = match (branch, assignee) {
        (Some(branch), _) => format!(" {}/{}", branch.progress.done, branch.progress.total),
        (None, Some(user)) if !mine => format!(" {}", fit(&user.display_name, 8)),
        (None, _) => String::new(),
    };
    let arrow = match branch {
        Some(branch) if branch.open => "▾ ",
        Some(_) => "▸ ",
        None => "",
    };
    let nesting = "  ".repeat(depth);
    let identifier_width = identifier_columns(identifier);
    let title_width = room.saturating_sub(5 + nesting.len() + identifier_width + width(&right));
    let title_style = if branch.is_some() {
        theme::TITLE
    } else if mine || new {
        theme::TEXT
    } else {
        theme::dim()
    };
    let title = display_title(title.as_deref());

    Line::from(vec![
        signal,
        theme::priority_mark(*priority),
        Span::raw(nesting),
        theme::state_glyph(state),
        Span::raw(" "),
        Span::styled(column(identifier, identifier_width), theme::dim()),
        Span::styled(column(&format!("{arrow}{title}"), title_width), title_style),
        Span::styled(right, theme::dim()),
    ])
}

#[cfg(test)]
mod tests {
    use super::heights;

    #[test]
    fn heights_fill_the_column_and_feed_the_needy() {
        let tall = heights(&[4, 30, 2], 0, 50);

        assert_eq!(tall.iter().sum::<usize>(), 50);
        assert_eq!(tall.first(), Some(&6));
        assert_eq!(tall.last(), Some(&4));
    }

    #[test]
    fn a_short_column_gives_the_focused_panel_the_room() {
        assert_eq!(heights(&[9, 9, 9], 1, 20), vec![3, 14, 3]);
        assert_eq!(heights(&[9, 9, 9], 1, 10), vec![1, 8, 1]);
    }
}
