use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use KeyCode::{Backspace, Char, Down, Enter, Esc, Left, Right, Up};

use crate::tui::action::{Binding, Hint, Keymap};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EditorInput {
    Newline,
    Erase,
    Cancel,
    MoveLeft,
    MoveRight,
    MoveUp,
    MoveDown,
}

impl EditorInput {
    pub fn from_key(key: KeyEvent) -> Option<EditorInput> {
        EDITOR.resolve(key)
    }
}

pub fn is_editor_submit(key: KeyEvent) -> bool {
    key.code == Char('s') && key.modifiers.contains(KeyModifiers::CONTROL)
}

pub const EDITOR: Keymap<EditorInput> = Keymap {
    bindings: &[
        Binding {
            action: EditorInput::Newline,
            keys: &[Enter],
            label: "newline",
        },
        Binding {
            action: EditorInput::Cancel,
            keys: &[Esc],
            label: "cancel",
        },
        Binding {
            action: EditorInput::Erase,
            keys: &[Backspace],
            label: "erase",
        },
        Binding {
            action: EditorInput::MoveLeft,
            keys: &[Left],
            label: "move",
        },
        Binding {
            action: EditorInput::MoveRight,
            keys: &[Right],
            label: "move",
        },
        Binding {
            action: EditorInput::MoveUp,
            keys: &[Up],
            label: "move",
        },
        Binding {
            action: EditorInput::MoveDown,
            keys: &[Down],
            label: "move",
        },
    ],
};

pub const EDITOR_HINTS: &[Hint<EditorInput>] = &[
    Hint::Literal {
        keys: "C-s",
        label: "post",
    },
    Hint::Bound(EditorInput::Newline),
    Hint::Literal {
        keys: "↑/↓/←/→",
        label: "move",
    },
    Hint::Bound(EditorInput::Cancel),
];
