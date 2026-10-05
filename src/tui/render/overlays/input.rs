use ratatui::{
    layout::Rect,
    widgets::{Block, Paragraph},
    Frame,
};

use super::super::widgets::cursor_line;
use super::super::{format, theme};
use crate::tui::overlay::Input;
use crate::tui::render::image::DrawnImage;
use crate::tui::render::{clear, OverlayData, OverlayView};
use crate::tui::{action, layout};

fn area(frame_area: Rect) -> Rect {
    layout::centred_rect_fixed(frame_area, 60, 3)
}

fn render(input: &Input, frame: &mut Frame, area: Rect) {
    let block = Block::bordered()
        .title(input.prompt)
        .border_style(theme::accent());

    let before: String = input.buffer.chars().take(input.cursor).collect();
    let cursor_column = 1 + format::width(&before) as u16;
    let inner_width = area.width.saturating_sub(2);
    let scroll_x = cursor_column.saturating_sub(inner_width.saturating_sub(1));
    let paragraph = Paragraph::new(cursor_line(&input.buffer, input.cursor))
        .block(block)
        .scroll((0, scroll_x));

    frame.render_widget(paragraph, area);
}

impl OverlayView for Input {
    fn hints(&self, data: &OverlayData) -> String {
        let _ = data;

        action::INPUT.hint_bar(action::INPUT_HINTS)
    }

    fn draw(&mut self, data: &OverlayData, frame: &mut Frame) -> Option<DrawnImage> {
        let _ = data;
        let area = clear(frame, area(frame.area()));
        render(self, frame, area);

        None
    }
}
