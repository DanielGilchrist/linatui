use ratatui::{
    layout::{Constraint, Layout},
    text::{Line, Span},
    widgets::{List, ListItem, ListState},
    Frame,
};

use super::super::format::{column, fit};
use super::super::surfaces::padded_block;
use super::super::theme::{self, Emphasis};
use crate::tui::layout;
use crate::tui::panels::{OpenPicker, Placement};
use crate::tui::render::image::DrawnImage;
use crate::tui::render::{clear, OverlayData, OverlayView};

const WIDTH: u16 = 84;
const HEIGHT: u16 = 18;
const KIND: usize = 28;

pub(super) fn query_line(query: &str) -> Line<'static> {
    Line::from(vec![
        Span::styled("> ", theme::dim()),
        Span::raw(format!("{query}█")),
    ])
}

impl OverlayView for OpenPicker {
    fn hints(&self, _: &OverlayData) -> String {
        "↑↓ move   enter open   esc cancel".into()
    }

    fn draw(&mut self, data: &OverlayData, frame: &mut Frame) -> Option<DrawnImage> {
        let area = frame.area();
        let area = clear(
            frame,
            layout::centred_box(area, WIDTH.min(area.width), HEIGHT.min(area.height)),
        );
        let doing = match self.placement {
            Placement::Peek => "Open",
            Placement::Tab => "Add a tab",
            Placement::Panel => "Add a panel",
        };
        let block = padded_block(Emphasis::Focused).title(Span::styled(
            format!("{doing}: search, or paste a Linear link"),
            Emphasis::Focused.title(),
        ));
        let inner = block.inner(area);
        frame.render_widget(block, area);

        let [query, note, list] = Layout::vertical([
            Constraint::Length(1),
            Constraint::Length(1),
            Constraint::Min(1),
        ])
        .areas(inner);

        frame.render_widget(query_line(self.query()), query);

        if let Some(text) = self.note() {
            frame.render_widget(Line::styled(text, theme::dim()), note);
        }

        let found = self.found(data.workspace);

        if found.is_empty() {
            frame.render_widget(Line::styled("No match", theme::dim()), list);
            return None;
        }

        let width = usize::from(inner.width);
        let kind_width = KIND.min(width / 3);
        let items: Vec<ListItem> = found
            .iter()
            .map(|candidate| {
                let kind = fit(candidate.kind, kind_width);

                ListItem::new(Line::from(vec![
                    Span::raw(column(&candidate.name, width - kind_width)),
                    Span::styled(format!("{kind:>kind_width$}"), theme::dim()),
                ]))
            })
            .collect();

        frame.render_stateful_widget(
            List::new(items).highlight_style(theme::selected()),
            list,
            &mut ListState::default().with_selected(Some(self.position(&found))),
        );

        None
    }
}
