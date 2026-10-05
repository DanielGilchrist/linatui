use crossterm::event::{KeyCode, KeyEvent};
use KeyCode::{Char, Down, Esc, Left, Right, Up};

use crate::tui::action::{Binding, Hint, Keymap};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImageInput {
    Next,
    Prev,
    Close,
}

impl ImageInput {
    pub fn from_key(key: KeyEvent) -> Option<ImageInput> {
        IMAGE.resolve(key)
    }
}

pub const IMAGE: Keymap<ImageInput> = Keymap {
    bindings: &[
        Binding {
            action: ImageInput::Next,
            keys: &[Char('j'), Char('l'), Down, Right],
            label: "next",
        },
        Binding {
            action: ImageInput::Prev,
            keys: &[Char('k'), Char('h'), Up, Left],
            label: "prev",
        },
        Binding {
            action: ImageInput::Close,
            keys: &[Esc, Char('q'), Char('I')],
            label: "close",
        },
    ],
};

pub const IMAGE_HINTS: &[Hint<ImageInput>] = &[
    Hint::Pair {
        forward: ImageInput::Next,
        back: ImageInput::Prev,
        label: "next/prev",
    },
    Hint::Every(ImageInput::Close),
];
