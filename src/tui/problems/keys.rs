use crossterm::event::{KeyCode, KeyEvent};
use KeyCode::{Char, Down, Enter, Esc, Up};

use crate::tui::action::{Binding, Hint, Keymap};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProblemsInput {
    Next,
    Prev,
    Act,
    Copy,
    Dismiss,
    Clear,
    Close,
}

impl ProblemsInput {
    pub fn from_key(key: KeyEvent) -> Option<ProblemsInput> {
        PROBLEMS.resolve(key)
    }
}

pub const PROBLEMS: Keymap<ProblemsInput> = Keymap {
    bindings: &[
        Binding {
            action: ProblemsInput::Next,
            keys: &[Char('j'), Down],
            label: "move",
        },
        Binding {
            action: ProblemsInput::Prev,
            keys: &[Char('k'), Up],
            label: "move",
        },
        Binding {
            action: ProblemsInput::Act,
            keys: &[Enter],
            label: "fix",
        },
        Binding {
            action: ProblemsInput::Copy,
            keys: &[Char('y')],
            label: "copy",
        },
        Binding {
            action: ProblemsInput::Dismiss,
            keys: &[Char('d')],
            label: "dismiss",
        },
        Binding {
            action: ProblemsInput::Clear,
            keys: &[Char('c')],
            label: "clear all",
        },
        Binding {
            action: ProblemsInput::Close,
            keys: &[Esc, Char('q'), Char('!')],
            label: "close",
        },
    ],
};

pub const PROBLEMS_FIX_HINTS: &[Hint<ProblemsInput>] = &[
    Hint::Bound(ProblemsInput::Act),
    Hint::Bound(ProblemsInput::Next),
    Hint::Bound(ProblemsInput::Copy),
    Hint::Bound(ProblemsInput::Dismiss),
    Hint::Bound(ProblemsInput::Clear),
    Hint::Bound(ProblemsInput::Close),
];

pub const PROBLEMS_HINTS: &[Hint<ProblemsInput>] = &[
    Hint::Bound(ProblemsInput::Next),
    Hint::Bound(ProblemsInput::Copy),
    Hint::Bound(ProblemsInput::Dismiss),
    Hint::Bound(ProblemsInput::Clear),
    Hint::Bound(ProblemsInput::Close),
];
