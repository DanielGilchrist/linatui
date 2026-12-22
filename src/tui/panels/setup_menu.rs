use crossterm::event::KeyCode::{Char, Esc};

use crate::tui::action::{Binding, Keymap};

pub struct SetupMenu {
    pub tab: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SetupInput {
    AddTab,
    AddPanel,
    AddSubIssues,
    Rename,
    Remove,
    MoveLeft,
    MoveRight,
    MoveDown,
    MoveUp,
    PanelDown,
    PanelUp,
    Undo,
    EditFile,
    Close,
}

const fn key(
    action: SetupInput,
    keys: &'static [crossterm::event::KeyCode],
    label: &'static str,
) -> Binding<SetupInput> {
    Binding {
        action,
        keys,
        label,
    }
}

pub const SETUP: Keymap<SetupInput> = Keymap {
    bindings: &[
        key(SetupInput::AddTab, &[Char('a')], "add a tab here"),
        key(SetupInput::AddPanel, &[Char('n')], "add a panel"),
        key(
            SetupInput::AddSubIssues,
            &[Char('t')],
            "add this ticket's sub-issues as a tab",
        ),
        key(SetupInput::Rename, &[Char('r')], "rename tab"),
        key(SetupInput::Remove, &[Char('x')], "remove tab"),
        key(SetupInput::MoveLeft, &[Char('<')], "move tab left"),
        key(SetupInput::MoveRight, &[Char('>')], "move tab right"),
        key(
            SetupInput::MoveDown,
            &[Char('j')],
            "move tab to the panel below",
        ),
        key(
            SetupInput::MoveUp,
            &[Char('k')],
            "move tab to the panel above",
        ),
        key(SetupInput::PanelDown, &[Char('J')], "move panel down"),
        key(SetupInput::PanelUp, &[Char('K')], "move panel up"),
        key(SetupInput::Undo, &[Char('u')], "undo"),
        key(SetupInput::EditFile, &[Char('e')], "edit the file"),
        key(SetupInput::Close, &[Esc], "close"),
    ],
};
