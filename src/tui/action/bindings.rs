use crossterm::event::KeyCode;
use KeyCode::{BackTab, Backspace, Char, Down, Enter, Esc, Left, PageDown, PageUp, Right, Tab, Up};

use super::keymap::{Binding, Hint, Keymap};
use super::keys::{Action, ConfirmInput, InputInput, PickerInput};

pub const PANEL_KEYS: [char; 9] = ['1', '2', '3', '4', '5', '6', '7', '8', '9'];

pub type Layer = &'static [(Action, &'static [KeyCode])];

pub const COMMON: Layer = &[
    (Action::SelectNext, &[Char('j'), Down]),
    (Action::SelectPrev, &[Char('k'), Up]),
    (Action::HalfPageDown, &[PageDown]),
    (Action::HalfPageUp, &[PageUp]),
    (Action::GoPrefix, &[Char('g')]),
    (Action::JumpToBottom, &[Char('G')]),
    (Action::SwapFace, &[Char('m')]),
    (Action::ToggleQueued, &[Char(' ')]),
    (Action::GoToNew, &[Char('a')]),
    (Action::Edit, &[Char('e')]),
    (Action::Comment, &[Char('c')]),
    (Action::OpenInBrowser, &[Char('o')]),
    (Action::YankUrl, &[Char('y')]),
    (Action::Reload, &[Char('r')]),
    (Action::ToggleZoom, &[Char('z')]),
    (Action::SetUp, &[Char('T')]),
    (Action::Find, &[Char('/')]),
    (Action::FindNext, &[Char('n')]),
    (Action::FindPrev, &[Char('N')]),
    (Action::Workspaces, &[Char('w')]),
    (Action::Problems, &[Char('!')]),
    (Action::ViewImage, &[Char('I')]),
    (Action::ToggleImages, &[Char('t')]),
    (Action::Help, &[Char('?')]),
    (Action::Quit, &[Char('q')]),
];

pub const LIST_KEYS: Layer = &[
    (Action::EnterMain, &[Enter, Char('l'), Right]),
    (Action::NextPanel, &[Tab]),
    (Action::PrevPanel, &[BackTab]),
    (Action::NextTab, &[Char(']')]),
    (Action::PrevTab, &[Char('[')]),
    (Action::ScrollMainDown, &[Char('J')]),
    (Action::ScrollMainUp, &[Char('K')]),
    (Action::ToggleDone, &[Char('u')]),
    (Action::SeeAll, &[Char('U')]),
    (Action::ToggleClosed, &[Char('.')]),
    (Action::Fold, &[Char('-')]),
    (Action::Unfold, &[Char('=')]),
    (Action::Display, &[Char('v')]),
    (Action::QueueEarlier, &[Char('<')]),
    (Action::QueueLater, &[Char('>')]),
    (Action::KeepTab, &[Char('p')]),
    (Action::Back, &[Esc, Backspace]),
    (Action::ClearRecent, &[Char('x')]),
];

pub const MAIN_KEYS: Layer = &[
    (Action::Back, &[Esc, Char('h'), Left, Backspace]),
    (Action::SwapFace, &[Char('m'), Char(']'), Char('[')]),
    (Action::React, &[Char('+')]),
];

pub const RELATED_KEYS: Layer = &[(Action::EnterMain, &[Enter, Char('l'), Right])];

pub const CONVERSATION_KEYS: Layer = &[
    (Action::Reply, &[Char('r')]),
    (Action::EditComment, &[Char('e')]),
    (Action::DeleteComment, &[Char('d')]),
];

pub const GO_GROUP: Keymap<Action> = Keymap {
    bindings: &[
        Binding {
            action: Action::JumpToTop,
            keys: &[Char('g')],
            label: "top",
        },
        Binding {
            action: Action::Open,
            keys: &[Char('o'), Char('i')],
            label: "open anything",
        },
        Binding {
            action: Action::Search,
            keys: &[Char('s')],
            label: "search",
        },
    ],
};

pub const EDIT_GROUP: Keymap<Action> = Keymap {
    bindings: &[
        Binding {
            action: Action::SetStatus,
            keys: &[Char('s')],
            label: "status",
        },
        Binding {
            action: Action::Assign,
            keys: &[Char('a')],
            label: "assign",
        },
        Binding {
            action: Action::SetPriority,
            keys: &[Char('p')],
            label: "priority",
        },
        Binding {
            action: Action::SetLabels,
            keys: &[Char('l')],
            label: "labels",
        },
    ],
};

pub const CTRL: Layer = &[
    (Action::HalfPageDown, &[Char('d')]),
    (Action::HalfPageUp, &[Char('u')]),
    (Action::BrowseRecent, &[Char('o')]),
];

pub const VIEW_GROUP: Keymap<Action> = Keymap {
    bindings: &[
        Binding {
            action: Action::CycleGroup,
            keys: &[Char('g')],
            label: "group",
        },
        Binding {
            action: Action::CycleSort,
            keys: &[Char('s')],
            label: "sort",
        },
    ],
};

pub const PICKER: Keymap<PickerInput> = Keymap {
    bindings: &[
        Binding {
            action: PickerInput::Next,
            keys: &[Char('j'), Down],
            label: "move",
        },
        Binding {
            action: PickerInput::Prev,
            keys: &[Char('k'), Up],
            label: "move",
        },
        Binding {
            action: PickerInput::Accept,
            keys: &[Enter],
            label: "select",
        },
        Binding {
            action: PickerInput::Cancel,
            keys: &[Esc],
            label: "cancel",
        },
    ],
};

pub const CONFIRM: Keymap<ConfirmInput> = Keymap {
    bindings: &[
        Binding {
            action: ConfirmInput::Accept,
            keys: &[Enter, Char('y')],
            label: "confirm",
        },
        Binding {
            action: ConfirmInput::Reject,
            keys: &[Esc, Char('n')],
            label: "cancel",
        },
    ],
};

pub const INPUT: Keymap<InputInput> = Keymap {
    bindings: &[
        Binding {
            action: InputInput::MoveLeft,
            keys: &[Left],
            label: "move",
        },
        Binding {
            action: InputInput::MoveRight,
            keys: &[Right],
            label: "move",
        },
        Binding {
            action: InputInput::Submit,
            keys: &[Enter],
            label: "go",
        },
        Binding {
            action: InputInput::Cancel,
            keys: &[Esc],
            label: "cancel",
        },
        Binding {
            action: InputInput::Erase,
            keys: &[Backspace],
            label: "erase",
        },
    ],
};

pub const PICKER_HINTS: &[Hint<PickerInput>] = &[
    Hint::Bound(PickerInput::Next),
    Hint::Bound(PickerInput::Accept),
    Hint::Bound(PickerInput::Cancel),
];

pub const SEARCHABLE_PICKER_HINTS: &[Hint<PickerInput>] = &[
    Hint::Bound(PickerInput::Next),
    Hint::Bound(PickerInput::Accept),
    Hint::Literal {
        keys: "/",
        label: "search",
    },
    Hint::Bound(PickerInput::Cancel),
];

pub const CONFIRM_HINTS: &[Hint<ConfirmInput>] = &[
    Hint::Bound(ConfirmInput::Accept),
    Hint::Bound(ConfirmInput::Reject),
];

pub const INPUT_HINTS: &[Hint<InputInput>] = &[
    Hint::Literal {
        keys: "←/→",
        label: "move",
    },
    Hint::Bound(InputInput::Submit),
    Hint::Bound(InputInput::Cancel),
];
