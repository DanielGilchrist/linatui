use ratatui::{
    layout::{Constraint, Layout, Rect},
    text::{Line, Span},
    widgets::{List, ListItem, ListState, Paragraph},
    Frame,
};

use super::super::format::fit;
use super::super::page::saturating_u16;
use super::super::surfaces::padded_block;
use super::super::theme::{self, Emphasis};
use crate::tui::action::Entry;
use crate::tui::layout;
use crate::tui::overlay::Help;
use crate::tui::render::image::DrawnImage;
use crate::tui::render::{clear, OverlayData, OverlayView};

const WIDTH: u16 = 84;
const STACKED_BELOW: u16 = 60;

fn key_line(keys: &str, label: &str) -> Line<'static> {
    Line::from(vec![
        theme::key(format!("{keys:>6}")),
        Span::raw(format!("  {label}")),
    ])
}

fn titled(title: String, entries: &[Entry]) -> Vec<Line<'static>> {
    let mut lines = vec![Line::styled(title, theme::section())];
    lines.extend(
        entries
            .iter()
            .map(|entry| key_line(&entry.keys(), entry.label())),
    );

    lines
}

fn draw_groups(help: &Help, frame: &mut Frame, area: Rect) {
    let mut general = titled("Getting around".into(), &help.around);
    general.extend(titled("Anywhere".into(), &help.anywhere));

    if area.width < STACKED_BELOW {
        let mut lines = titled(format!("On {}", help.here.name), &help.here.entries);
        lines.extend(general);
        frame.render_widget(Paragraph::new(lines), area);

        return;
    }

    let [left, right] =
        Layout::horizontal([Constraint::Percentage(48), Constraint::Percentage(52)]).areas(area);
    let title = fit(&format!("On {}", help.here.name), usize::from(left.width));

    frame.render_widget(Paragraph::new(titled(title, &help.here.entries)), left);
    frame.render_widget(Paragraph::new(general), right);
}

fn draw_found(help: &Help, frame: &mut Frame, area: Rect) {
    let found = help.found();

    if found.is_empty() {
        frame.render_widget(Line::styled("Nothing does that", theme::dim()), area);
        return;
    }

    let items: Vec<ListItem> = found
        .iter()
        .map(|choice| ListItem::new(key_line(&choice.keys, &choice.label)))
        .collect();

    frame.render_stateful_widget(
        List::new(items).highlight_style(theme::selected()),
        area,
        &mut ListState::default().with_selected(Some(help.at)),
    );
}

impl OverlayView for Help {
    fn hints(&self, _: &OverlayData) -> String {
        if self.query.is_empty() {
            "type to search   esc close".into()
        } else {
            "↑↓ move   enter do it   esc clear".into()
        }
    }

    fn draw(&mut self, _: &OverlayData, frame: &mut Frame) -> Option<DrawnImage> {
        let general = self.around.len() + self.anywhere.len() + 2;
        let rows = general.max(self.here.entries.len() + 1);
        let area = frame.area();
        let height = saturating_u16(rows + 4).min(area.height);
        let area = clear(
            frame,
            layout::centred_box(area, WIDTH.min(area.width), height),
        );

        let block =
            padded_block(Emphasis::Focused).title(Span::styled("Keys", Emphasis::Focused.title()));
        let inner = block.inner(area);
        frame.render_widget(block, area);

        let [query, _, body] = Layout::vertical([
            Constraint::Length(1),
            Constraint::Length(1),
            Constraint::Min(1),
        ])
        .areas(inner);

        frame.render_widget(super::open::query_line(&self.query), query);

        if self.query.trim().is_empty() {
            draw_groups(self, frame, body);
        } else {
            draw_found(self, frame, body);
        }

        None
    }
}
