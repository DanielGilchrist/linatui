use crossterm::event::KeyEvent;

use super::message::Message;
use crate::api::Timestamp;

pub enum Event {
    Input(KeyEvent),
    Resize,
    WindowFocused(bool),
    Message { lane: Lane, message: Box<Message> },
    Tick(Timestamp),
    Ignored,
    Closed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Redraw {
    Needed,
    Skipped,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lane {
    Workspace(Generation),
    Host,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Generation(u64);

impl Generation {
    pub const START: Generation = Generation(0);

    pub fn next(self) -> Self {
        Generation(self.0 + 1)
    }
}
