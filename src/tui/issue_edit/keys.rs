use crossterm::event::{KeyCode, KeyEvent};
use KeyCode::{Backspace, Char, Down, Enter, Esc, Tab, Up};

use crate::tui::action::{Binding, Hint, Keymap};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LabelsInput {
    Next,
    Prev,
    Toggle,
    Submit,
    Cancel,
    Erase,
}

impl LabelsInput {
    pub fn from_key(key: KeyEvent) -> Option<LabelsInput> {
        LABELS.resolve(key)
    }
}

pub const LABELS: Keymap<LabelsInput> = Keymap {
    bindings: &[
        Binding {
            action: LabelsInput::Next,
            keys: &[Down],
            label: "move",
        },
        Binding {
            action: LabelsInput::Prev,
            keys: &[Up],
            label: "move",
        },
        Binding {
            action: LabelsInput::Toggle,
            keys: &[Char(' '), Tab],
            label: "toggle",
        },
        Binding {
            action: LabelsInput::Submit,
            keys: &[Enter],
            label: "submit",
        },
        Binding {
            action: LabelsInput::Cancel,
            keys: &[Esc],
            label: "cancel",
        },
        Binding {
            action: LabelsInput::Erase,
            keys: &[Backspace],
            label: "erase",
        },
    ],
};

pub const LABELS_HINTS: &[Hint<LabelsInput>] = &[
    Hint::Literal {
        keys: "type",
        label: "search",
    },
    Hint::Bound(LabelsInput::Toggle),
    Hint::Bound(LabelsInput::Submit),
    Hint::Bound(LabelsInput::Cancel),
];

#[cfg(test)]
mod tests {
    use crossterm::event::KeyModifiers;

    use super::*;

    fn key(code: KeyCode) -> KeyEvent {
        KeyEvent::new(code, KeyModifiers::NONE)
    }

    #[test]
    fn labels_keymap_resolves_navigation_and_commit() {
        assert_eq!(LABELS.resolve(key(KeyCode::Tab)), Some(LabelsInput::Toggle));
        assert_eq!(
            LABELS.resolve(key(KeyCode::Char(' '))),
            Some(LabelsInput::Toggle)
        );
        assert_eq!(
            LABELS.resolve(key(KeyCode::Enter)),
            Some(LabelsInput::Submit)
        );
        assert_eq!(LABELS.resolve(key(KeyCode::Down)), Some(LabelsInput::Next));
        assert_eq!(LABELS.resolve(key(KeyCode::Esc)), Some(LabelsInput::Cancel));
        assert_eq!(LABELS.resolve(key(KeyCode::Char('x'))), None);
    }
}
