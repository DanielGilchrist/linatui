use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

use super::bindings::{
    Layer, COMMON, CONFIRM, CONVERSATION_KEYS, CTRL, GO_GROUP, INPUT, LIST_KEYS, MAIN_KEYS,
    PANEL_KEYS, PICKER, RELATED_KEYS,
};
use super::keymap::{key_name, key_symbol};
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

fn layers(focus: Focus) -> &'static [Layer] {
    match focus {
        Focus::List => &[LIST_KEYS, COMMON],
        Focus::Main(Face::Ticket) => &[MAIN_KEYS, COMMON],
        Focus::Main(Face::Conversation) => &[CONVERSATION_KEYS, MAIN_KEYS, COMMON],
        Focus::Related => &[RELATED_KEYS, MAIN_KEYS, COMMON],
    }
}

fn resolve(layer: Layer, code: KeyCode) -> Option<Action> {
    layer
        .iter()
        .find(|(_, keys)| keys.contains(&code))
        .map(|(action, _)| *action)
}

fn keys_of(layer: Layer, action: Action) -> impl Iterator<Item = KeyCode> {
    layer
        .iter()
        .filter(move |(bound, _)| *bound == action)
        .flat_map(|(_, keys)| keys.iter().copied())
}

impl Action {
    pub fn from_key(focus: Focus, key: KeyEvent) -> Option<Action> {
        if key.modifiers.contains(KeyModifiers::CONTROL) {
            return resolve(CTRL, key.code);
        }

        if key.modifiers.contains(KeyModifiers::ALT) {
            return None;
        }

        if let KeyCode::Char(c) = key.code {
            if let Some(panel) = PANEL_KEYS.iter().position(|key| *key == c) {
                return Some(Action::JumpToPanel(panel));
            }
        }

        layers(focus)
            .iter()
            .find_map(|layer| resolve(layer, key.code))
    }

    pub fn keys(self, focus: Focus) -> Option<String> {
        self.single_key(focus)
            .map(key_name)
            .or_else(|| self.after_go(focus))
    }

    fn single_key(self, focus: Focus) -> Option<KeyEvent> {
        let panel = match self {
            Action::JumpToPanel(panel) => PANEL_KEYS.get(panel).copied().map(KeyCode::Char),
            _ => None,
        };
        let plain = layers(focus)
            .iter()
            .flat_map(|layer| keys_of(layer, self))
            .chain(panel)
            .map(|code| KeyEvent::new(code, KeyModifiers::NONE));
        let with_ctrl = keys_of(CTRL, self).map(|code| KeyEvent::new(code, KeyModifiers::CONTROL));

        plain
            .chain(with_ctrl)
            .find(|key| Action::from_key(focus, *key) == Some(self))
    }

    fn after_go(self, focus: Focus) -> Option<String> {
        let go = Action::GoPrefix.single_key(focus)?;
        let then = GO_GROUP.first_key(self)?;

        Some(format!("{}{}", key_name(go), key_symbol(then)))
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
