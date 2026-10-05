use ratatui::{
    layout::Rect,
    text::{Line, Span, Text},
    widgets::{Block, Paragraph, Wrap},
    Frame,
};

use super::super::theme;
use crate::tui::overlay::Confirm;
use crate::tui::render::image::DrawnImage;
use crate::tui::render::{clear, OverlayData, OverlayView};
use crate::tui::{action, layout};

fn area(frame_area: Rect) -> Rect {
    layout::centred_rect_fixed(frame_area, 50, 6)
}

fn render(confirm: &Confirm, frame: &mut Frame, area: Rect) {
    let block = Block::bordered()
        .title("Confirm")
        .border_style(theme::accent());

    let text = Text::from(vec![
        Line::from(confirm.message.clone()),
        Line::from(""),
        Line::from(Span::styled("[y] yes    [n] no", theme::dim())),
    ]);

    frame.render_widget(
        Paragraph::new(text).block(block).wrap(Wrap { trim: true }),
        area,
    );
}

impl OverlayView for Confirm {
    fn hints(&self, data: &OverlayData) -> String {
        let _ = data;

        action::CONFIRM.hint_bar(action::CONFIRM_HINTS)
    }

    fn draw(&mut self, data: &OverlayData, frame: &mut Frame) -> Option<DrawnImage> {
        let _ = data;
        let area = clear(frame, area(frame.area()));
        render(self, frame, area);

        None
    }
}
