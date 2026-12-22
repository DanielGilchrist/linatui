use crossterm::event::{KeyCode, KeyEvent};
use KeyCode::{Char, Down, Enter, Esc, Left, Right, Up};

use crate::tui::action::{Binding, Hint, Keymap};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReactionInput {
    Left,
    Right,
    Up,
    Down,
    Toggle,
    Custom,
    Cancel,
}

impl ReactionInput {
    pub fn from_key(key: KeyEvent) -> Option<ReactionInput> {
        REACTIONS.resolve(key)
    }
}

pub const REACTIONS: Keymap<ReactionInput> = Keymap {
    bindings: &[
        Binding {
            action: ReactionInput::Left,
            keys: &[Char('h'), Left],
            label: "move",
        },
        Binding {
            action: ReactionInput::Right,
            keys: &[Char('l'), Right],
            label: "move",
        },
        Binding {
            action: ReactionInput::Up,
            keys: &[Char('k'), Up],
            label: "row",
        },
        Binding {
            action: ReactionInput::Down,
            keys: &[Char('j'), Down],
            label: "row",
        },
        Binding {
            action: ReactionInput::Toggle,
            keys: &[Enter],
            label: "toggle",
        },
        Binding {
            action: ReactionInput::Custom,
            keys: &[Char('c')],
            label: "custom",
        },
        Binding {
            action: ReactionInput::Cancel,
            keys: &[Esc],
            label: "cancel",
        },
    ],
};

pub const REACTIONS_HINTS: &[Hint<ReactionInput>] = &[
    Hint::Pair {
        forward: ReactionInput::Left,
        back: ReactionInput::Right,
        label: "move",
    },
    Hint::Pair {
        forward: ReactionInput::Down,
        back: ReactionInput::Up,
        label: "row",
    },
    Hint::Bound(ReactionInput::Toggle),
    Hint::Bound(ReactionInput::Custom),
    Hint::Bound(ReactionInput::Cancel),
];

#[cfg(test)]
mod tests {
    use crossterm::event::KeyModifiers;

    use super::*;

    fn key(code: KeyCode) -> KeyEvent {
        KeyEvent::new(code, KeyModifiers::NONE)
    }

    #[test]
    fn reactions_overlay_keymap() {
        assert_eq!(
            ReactionInput::from_key(key(KeyCode::Char('h'))),
            Some(ReactionInput::Left)
        );
        assert_eq!(
            ReactionInput::from_key(key(KeyCode::Char('l'))),
            Some(ReactionInput::Right)
        );
        assert_eq!(
            ReactionInput::from_key(key(KeyCode::Char('k'))),
            Some(ReactionInput::Up)
        );
        assert_eq!(
            ReactionInput::from_key(key(KeyCode::Char('j'))),
            Some(ReactionInput::Down)
        );
        assert_eq!(
            ReactionInput::from_key(key(KeyCode::Enter)),
            Some(ReactionInput::Toggle)
        );
        assert_eq!(
            ReactionInput::from_key(key(KeyCode::Char('c'))),
            Some(ReactionInput::Custom)
        );
        assert_eq!(
            ReactionInput::from_key(key(KeyCode::Esc)),
            Some(ReactionInput::Cancel)
        );
        assert_eq!(ReactionInput::from_key(key(KeyCode::Char('z'))), None);
    }
}
