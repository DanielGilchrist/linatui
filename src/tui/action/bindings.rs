use crossterm::event::KeyCode;
use KeyCode::{BackTab, Backspace, Char, Down, Enter, Esc, Left, PageDown, PageUp, Right, Tab, Up};

use super::keymap::{Binding, Keymap};
use super::keys::{Action, ConfirmInput, InputInput, MenuInput, PickerInput};

pub const BROWSE: Keymap<Action> = Keymap {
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
            action: Action::NextView,
            keys: &[Char(']')],
            label: "view",
        },
        Binding {
            action: Action::PrevView,
            keys: &[Char('[')],
            label: "view",
        },
        Binding {
            action: Action::NextPanel,
            keys: &[Tab],
            label: "panel",
        },
        Binding {
            action: Action::PrevPanel,
            keys: &[BackTab],
            label: "panel",
        },
        Binding {
            action: Action::Descend,
            keys: &[Enter, Char('l'), Right],
            label: "open",
        },
        Binding {
            action: Action::Ascend,
            keys: &[Esc, Char('h'), Left, Backspace],
            label: "back",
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
            label: "browser",
        },
        Binding {
            action: Action::YankUrl,
            keys: &[Char('y')],
            label: "yank",
        },
        Binding {
            action: Action::Reload,
            keys: &[Char('r')],
            label: "reload",
        },
        Binding {
            action: Action::ToggleZoom,
            keys: &[Char('z')],
            label: "zoom",
        },
        Binding {
            action: Action::ClearRecent,
            keys: &[Char('x')],
            label: "clear all",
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
            label: "prev match",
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
            label: "open",
        },
        Binding {
            action: Action::ToggleImages,
            keys: &[Char('t')],
            label: "show/hide",
        },
        Binding {
            action: Action::Help,
            keys: &[Char('?')],
            label: "help",
        },
        Binding {
            action: Action::Quit,
            keys: &[Char('q')],
            label: "quit",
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
            action: Action::JumpToBottom,
            keys: &[Char('G')],
            label: "bottom",
        },
        Binding {
            action: Action::GoToIssue,
            keys: &[Char('i')],
            label: "issue",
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
            action: Action::HistoryBack,
            keys: &[Char('o')],
            label: "prev issue",
        },
    ],
};

pub const DETAIL_KEYS: Keymap<Action> = Keymap {
    bindings: &[
        Binding {
            action: Action::EnterComments,
            keys: &[Char('m')],
            label: "comments",
        },
        Binding {
            action: Action::React,
            keys: &[Char('+')],
            label: "react",
        },
        Binding {
            action: Action::HistoryForward,
            keys: &[Tab],
            label: "next issue",
        },
        Binding {
            action: Action::HistoryBack,
            keys: &[BackTab],
            label: "prev issue",
        },
    ],
};

pub const COMMENTS_KEYS: Keymap<Action> = Keymap {
    bindings: &[
        Binding {
            action: Action::Reply,
            keys: &[Char('r')],
            label: "reply",
        },
        Binding {
            action: Action::EditComment,
            keys: &[Char('e')],
            label: "edit",
        },
        Binding {
            action: Action::DeleteComment,
            keys: &[Char('d')],
            label: "delete",
        },
        Binding {
            action: Action::React,
            keys: &[Char('+')],
            label: "react",
        },
        Binding {
            action: Action::HistoryForward,
            keys: &[Tab],
            label: "next issue",
        },
        Binding {
            action: Action::HistoryBack,
            keys: &[BackTab],
            label: "prev issue",
        },
    ],
};

pub const VIEW_KEYS: Keymap<Action> = Keymap {
    bindings: &[Binding {
        action: Action::ViewDisplay,
        keys: &[Char('v')],
        label: "display",
    }],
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

pub const GO_MODAL: Keymap<Action> = Keymap {
    bindings: &[
        Binding {
            action: Action::JumpToTop,
            keys: &[Char('g')],
            label: "top",
        },
        Binding {
            action: Action::JumpToBottom,
            keys: &[Char('G')],
            label: "bottom",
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

pub const MENU: Keymap<MenuInput> = Keymap {
    bindings: &[
        Binding {
            action: MenuInput::Next,
            keys: &[Char('j'), Down],
            label: "move",
        },
        Binding {
            action: MenuInput::Prev,
            keys: &[Char('k'), Up],
            label: "move",
        },
        Binding {
            action: MenuInput::SectionNext,
            keys: &[Tab],
            label: "section",
        },
        Binding {
            action: MenuInput::SectionPrev,
            keys: &[BackTab],
            label: "section",
        },
        Binding {
            action: MenuInput::Run,
            keys: &[Enter],
            label: "run",
        },
        Binding {
            action: MenuInput::Close,
            keys: &[Esc, Char('q'), Char('?')],
            label: "close",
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
