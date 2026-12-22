use crossterm::event::KeyCode;
use KeyCode::{BackTab, Backspace, Char, Down, Enter, Esc, Left, PageDown, PageUp, Right, Tab, Up};

use super::keymap::{Binding, Hint, Keymap};
use super::keys::{Action, ConfirmInput, InputInput, PickerInput};

pub const COMMON: Keymap<Action> = Keymap {
    bindings: &[
        Binding {
            action: Action::SelectNext,
            keys: &[Char('j'), Down],
            label: "move",
        },
        Binding {
            action: Action::SelectPrev,
            keys: &[Char('k'), Up],
            label: "move",
        },
        Binding {
            action: Action::HalfPageDown,
            keys: &[PageDown],
            label: "page down",
        },
        Binding {
            action: Action::HalfPageUp,
            keys: &[PageUp],
            label: "page up",
        },
        Binding {
            action: Action::GoPrefix,
            keys: &[Char('g')],
            label: "go to",
        },
        Binding {
            action: Action::JumpToBottom,
            keys: &[Char('G')],
            label: "bottom",
        },
        Binding {
            action: Action::SwapFace,
            keys: &[Char('m')],
            label: "ticket or conversation",
        },
        Binding {
            action: Action::ToggleQueued,
            keys: &[Char(' ')],
            label: "queue",
        },
        Binding {
            action: Action::GoToNew,
            keys: &[Char('a')],
            label: "next new thing",
        },
        Binding {
            action: Action::Edit,
            keys: &[Char('e')],
            label: "edit",
        },
        Binding {
            action: Action::Comment,
            keys: &[Char('c')],
            label: "comment",
        },
        Binding {
            action: Action::OpenInBrowser,
            keys: &[Char('o')],
            label: "open in browser",
        },
        Binding {
            action: Action::YankUrl,
            keys: &[Char('y')],
            label: "copy link",
        },
        Binding {
            action: Action::Reload,
            keys: &[Char('r')],
            label: "reload",
        },
        Binding {
            action: Action::ToggleZoom,
            keys: &[Char('z')],
            label: "full screen",
        },
        Binding {
            action: Action::SetUp,
            keys: &[Char('T')],
            label: "set up tabs and panels",
        },
        Binding {
            action: Action::Find,
            keys: &[Char('/')],
            label: "find",
        },
        Binding {
            action: Action::FindNext,
            keys: &[Char('n')],
            label: "next match",
        },
        Binding {
            action: Action::FindPrev,
            keys: &[Char('N')],
            label: "previous match",
        },
        Binding {
            action: Action::Workspaces,
            keys: &[Char('w')],
            label: "workspaces",
        },
        Binding {
            action: Action::Problems,
            keys: &[Char('!')],
            label: "problems",
        },
        Binding {
            action: Action::ViewImage,
            keys: &[Char('I')],
            label: "view image",
        },
        Binding {
            action: Action::ToggleImages,
            keys: &[Char('t')],
            label: "show or hide images",
        },
        Binding {
            action: Action::Help,
            keys: &[Char('?')],
            label: "all keys",
        },
        Binding {
            action: Action::Quit,
            keys: &[Char('q')],
            label: "quit",
        },
    ],
};

pub const LIST_KEYS: Keymap<Action> = Keymap {
    bindings: &[
        Binding {
            action: Action::EnterMain,
            keys: &[Enter, Char('l'), Right],
            label: "read",
        },
        Binding {
            action: Action::NextPanel,
            keys: &[Tab],
            label: "next panel",
        },
        Binding {
            action: Action::PrevPanel,
            keys: &[BackTab],
            label: "previous panel",
        },
        Binding {
            action: Action::NextTab,
            keys: &[Char(']')],
            label: "next tab",
        },
        Binding {
            action: Action::PrevTab,
            keys: &[Char('[')],
            label: "previous tab",
        },
        Binding {
            action: Action::ScrollMainDown,
            keys: &[Char('J')],
            label: "scroll the main panel",
        },
        Binding {
            action: Action::ScrollMainUp,
            keys: &[Char('K')],
            label: "scroll the main panel",
        },
        Binding {
            action: Action::ToggleDone,
            keys: &[Char('u')],
            label: "done",
        },
        Binding {
            action: Action::SeeAll,
            keys: &[Char('U')],
            label: "mark all here as seen",
        },
        Binding {
            action: Action::ToggleClosed,
            keys: &[Char('.')],
            label: "show or hide finished",
        },
        Binding {
            action: Action::Fold,
            keys: &[Char('-')],
            label: "fold",
        },
        Binding {
            action: Action::Unfold,
            keys: &[Char('=')],
            label: "unfold",
        },
        Binding {
            action: Action::Display,
            keys: &[Char('v')],
            label: "grouping and sorting",
        },
        Binding {
            action: Action::QueueEarlier,
            keys: &[Char('<')],
            label: "earlier",
        },
        Binding {
            action: Action::QueueLater,
            keys: &[Char('>')],
            label: "later",
        },
        Binding {
            action: Action::KeepTab,
            keys: &[Char('p')],
            label: "keep this tab",
        },
        Binding {
            action: Action::Back,
            keys: &[Esc, Backspace],
            label: "back",
        },
        Binding {
            action: Action::ClearRecent,
            keys: &[Char('x')],
            label: "clear all",
        },
    ],
};

pub const MAIN_KEYS: Keymap<Action> = Keymap {
    bindings: &[
        Binding {
            action: Action::Back,
            keys: &[Esc, Char('h'), Left, Backspace],
            label: "back",
        },
        Binding {
            action: Action::SwapFace,
            keys: &[Char('m'), Char(']'), Char('[')],
            label: "ticket or conversation",
        },
        Binding {
            action: Action::React,
            keys: &[Char('+')],
            label: "react",
        },
    ],
};

pub const CONVERSATION_KEYS: Keymap<Action> = Keymap {
    bindings: &[
        Binding {
            action: Action::Reply,
            keys: &[Char('r')],
            label: "reply",
        },
        Binding {
            action: Action::EditComment,
            keys: &[Char('e')],
            label: "edit your comment",
        },
        Binding {
            action: Action::DeleteComment,
            keys: &[Char('d')],
            label: "delete your comment",
        },
    ],
};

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

pub const CTRL: Keymap<Action> = Keymap {
    bindings: &[
        Binding {
            action: Action::HalfPageDown,
            keys: &[Char('d')],
            label: "page down",
        },
        Binding {
            action: Action::HalfPageUp,
            keys: &[Char('u')],
            label: "page up",
        },
        Binding {
            action: Action::BrowseRecent,
            keys: &[Char('o')],
            label: "recently viewed",
        },
    ],
};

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
