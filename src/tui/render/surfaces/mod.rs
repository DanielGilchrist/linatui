pub mod footer;
pub mod main_pane;
pub mod panels;
pub(crate) mod window;

use ratatui::widgets::{Block, BorderType, Padding};

use super::theme::Emphasis;

pub(crate) fn frame_block(emphasis: Emphasis) -> Block<'static> {
    Block::bordered()
        .border_type(BorderType::Rounded)
        .border_style(emphasis.border())
}

pub(crate) fn padded_block(emphasis: Emphasis) -> Block<'static> {
    frame_block(emphasis).padding(Padding::horizontal(1))
}
