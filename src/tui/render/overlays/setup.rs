use ratatui::{
    text::{Line, Span},
    widgets::Paragraph,
    Frame,
};

use super::super::format::fit;
use super::super::page::saturating_u16;
use super::super::surfaces::padded_block;
use super::super::theme::{self, Emphasis};
use crate::tui::layout;
use crate::tui::panels::{SetupMenu, SETUP};
use crate::tui::render::image::DrawnImage;
use crate::tui::render::{clear, OverlayData, OverlayView};

const WIDTH: u16 = 48;

impl OverlayView for SetupMenu {
    fn hints(&self, _: &OverlayData) -> String {
        "Your tabs and panels, saved as you change them   esc close".into()
    }

    fn draw(&mut self, _: &OverlayData, frame: &mut Frame) -> Option<DrawnImage> {
        let lines: Vec<Line> = SETUP
            .bindings
            .iter()
            .filter_map(|binding| SETUP.describe(binding.action))
            .map(|(keys, label)| {
                Line::from(vec![theme::key(format!("{keys:<6}")), Span::raw(label)])
            })
            .collect();
        let area = frame.area();
        let height = saturating_u16(lines.len() + 2).min(area.height);
        let area = clear(
            frame,
            layout::centred_box(area, WIDTH.min(area.width), height),
        );
        let block = padded_block(Emphasis::Focused).title(Span::styled(
            format!("Tab: {}", fit(&self.tab, 30)),
            Emphasis::Focused.title(),
        ));

        frame.render_widget(Paragraph::new(lines).block(block), area);

        None
    }
}
