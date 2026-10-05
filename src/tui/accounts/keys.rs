use crossterm::event::{KeyCode, KeyEvent};
use KeyCode::{Char, Down, Enter, Esc, Up};

use crate::tui::action::{Binding, Hint, Keymap};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WorkspacesInput {
    Next,
    Prev,
    Accept,
    Remove,
    Cancel,
}

impl WorkspacesInput {
    pub fn from_key(key: KeyEvent) -> Option<WorkspacesInput> {
        WORKSPACES.resolve(key)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RemoveInput {
    Confirm,
    Keep,
}

impl RemoveInput {
    pub fn from_key(key: KeyEvent) -> Option<RemoveInput> {
        REMOVE.resolve(key)
    }
}

pub const WORKSPACES: Keymap<WorkspacesInput> = Keymap {
    bindings: &[
        Binding {
            action: WorkspacesInput::Next,
            keys: &[Char('j'), Down],
            label: "move",
        },
        Binding {
            action: WorkspacesInput::Prev,
            keys: &[Char('k'), Up],
            label: "move",
        },
        Binding {
            action: WorkspacesInput::Accept,
            keys: &[Enter],
            label: "switch",
        },
        Binding {
            action: WorkspacesInput::Remove,
            keys: &[Char('d')],
            label: "remove",
        },
        Binding {
            action: WorkspacesInput::Cancel,
            keys: &[Esc, Char('q')],
            label: "close",
        },
    ],
};

pub const REMOVE: Keymap<RemoveInput> = Keymap {
    bindings: &[
        Binding {
            action: RemoveInput::Confirm,
            keys: &[Char('y'), Char('d')],
            label: "remove",
        },
        Binding {
            action: RemoveInput::Keep,
            keys: &[Char('n'), Esc],
            label: "keep",
        },
    ],
};

pub const WORKSPACES_HINTS: &[Hint<WorkspacesInput>] = &[
    Hint::Bound(WorkspacesInput::Accept),
    Hint::Bound(WorkspacesInput::Remove),
    Hint::Bound(WorkspacesInput::Cancel),
];

pub const REMOVE_HINTS: &[Hint<RemoveInput>] = &[
    Hint::Bound(RemoveInput::Confirm),
    Hint::Bound(RemoveInput::Keep),
];
