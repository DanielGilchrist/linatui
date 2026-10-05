use crossterm::event::KeyCode;
use KeyCode::{BackTab, Backspace, Char, Down, Enter, Esc, Left, PageDown, PageUp, Right, Tab, Up};

use super::keymap::{Binding, Keymap};
use super::keys::{
    Action, ConfirmInput, EditorInput, ImageInput, InputInput, LabelsInput, MenuInput, PickerInput,
    ProblemsInput, ReactionInput, RemoveInput, WorkspacesInput,
};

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
