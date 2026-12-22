use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

use super::bindings::{
    COMMON, CONFIRM, CONVERSATION_KEYS, CTRL, INPUT, LIST_KEYS, MAIN_KEYS, PICKER,
};
use crate::tui::focus::{Face, Focus};

pub fn is_quit(key: &KeyEvent) -> bool {
    matches!(
        (key.modifiers, key.code),
        (KeyModifiers::CONTROL, KeyCode::Char('c'))
    )
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Quit,
    Help,
    SelectNext,
    SelectPrev,
    HalfPageDown,
    HalfPageUp,
    JumpToTop,
    JumpToBottom,
    NextPanel,
    PrevPanel,
    JumpToPanel(usize),
    NextTab,
    PrevTab,
    EnterMain,
    SwapFace,
    Back,
    ScrollMainDown,
    ScrollMainUp,
    ToggleZoom,
    GoPrefix,
    Open,
    KeepTab,
    GoToNew,
    SeeAll,
    ToggleDone,
    ToggleQueued,
    QueueEarlier,
    QueueLater,
    Fold,
    Unfold,
    ToggleClosed,
    Display,
    CycleGroup,
    CycleSort,
    SetUp,
    Search,
    Find,
    FindNext,
    FindPrev,
    BrowseRecent,
    ClearRecent,
    Reload,
    OpenInBrowser,
    YankUrl,
    Edit,
    SetStatus,
    Assign,
    SetPriority,
    SetLabels,
    Comment,
    Reply,
    EditComment,
    DeleteComment,
    React,
    ViewImage,
    ToggleImages,
    Workspaces,
    Problems,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PickerInput {
    Next,
    Prev,
    Accept,
    Cancel,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConfirmInput {
    Accept,
    Reject,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InputInput {
    MoveLeft,
    MoveRight,
    Submit,
    Cancel,
    Erase,
}

impl Action {
    pub fn from_key(focus: Focus, key: KeyEvent) -> Option<Action> {
        if key.modifiers.contains(KeyModifiers::CONTROL) {
            return CTRL.resolve(key);
        }

        if key.modifiers.contains(KeyModifiers::ALT) {
            return None;
        }

        if let KeyCode::Char(c @ '1'..='9') = key.code {
            return Some(Action::JumpToPanel(c as usize - '1' as usize));
        }

        let own = match focus {
            Focus::List => LIST_KEYS.resolve(key),
            Focus::Main(Face::Ticket) => MAIN_KEYS.resolve(key),
            Focus::Main(Face::Conversation) => CONVERSATION_KEYS
                .resolve(key)
                .or_else(|| MAIN_KEYS.resolve(key)),
        };

        own.or_else(|| COMMON.resolve(key))
    }
}

impl PickerInput {
    pub fn from_key(key: KeyEvent) -> Option<PickerInput> {
        PICKER.resolve(key)
    }
}

impl ConfirmInput {
    pub fn from_key(key: KeyEvent) -> Option<ConfirmInput> {
        CONFIRM.resolve(key)
    }
}

impl InputInput {
    pub fn from_key(key: KeyEvent) -> Option<InputInput> {
        INPUT.resolve(key)
    }
}
