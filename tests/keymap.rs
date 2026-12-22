use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use linear_tui::tui::action::{
    is_quit, Action, ConfirmInput, PickerInput, EDIT_GROUP, GO_GROUP, VIEW_GROUP,
};
use linear_tui::tui::focus::{Face, Focus};

const EVERYWHERE: [Focus; 3] = [
    Focus::List,
    Focus::Main(Face::Ticket),
    Focus::Main(Face::Conversation),
];

fn key(code: KeyCode) -> KeyEvent {
    KeyEvent::new(code, KeyModifiers::NONE)
}

fn char(c: char) -> KeyEvent {
    key(KeyCode::Char(c))
}

fn ctrl(c: char) -> KeyEvent {
    KeyEvent::new(KeyCode::Char(c), KeyModifiers::CONTROL)
}

#[test]
fn common_keys_mean_the_same_everywhere() {
    for focus in EVERYWHERE {
        for (event, action) in [
            (char('j'), Action::SelectNext),
            (key(KeyCode::Down), Action::SelectNext),
            (char('k'), Action::SelectPrev),
            (char('m'), Action::SwapFace),
            (char('a'), Action::GoToNew),
            (char(' '), Action::ToggleQueued),
            (char('g'), Action::GoPrefix),
            (char('G'), Action::JumpToBottom),
            (char('/'), Action::Find),
            (char('n'), Action::FindNext),
            (char('N'), Action::FindPrev),
            (char('o'), Action::OpenInBrowser),
            (char('z'), Action::ToggleZoom),
            (char('?'), Action::Help),
            (char('q'), Action::Quit),
            (char('2'), Action::JumpToPanel(1)),
            (ctrl('d'), Action::HalfPageDown),
            (ctrl('u'), Action::HalfPageUp),
            (key(KeyCode::PageDown), Action::HalfPageDown),
            (key(KeyCode::Esc), Action::Back),
        ] {
            assert_eq!(
                Action::from_key(focus, event),
                Some(action),
                "{focus:?} {event:?}"
            );
        }
    }
}

#[test]
fn tab_moves_between_panels_only_from_the_list() {
    let tab = key(KeyCode::Tab);

    assert_eq!(Action::from_key(Focus::List, tab), Some(Action::NextPanel));
    assert_eq!(Action::from_key(Focus::Main(Face::Ticket), tab), None);
    assert_eq!(Action::from_key(Focus::Main(Face::Conversation), tab), None);
}

#[test]
fn enter_goes_in_and_does_nothing_once_inside() {
    let enter = key(KeyCode::Enter);

    assert_eq!(
        Action::from_key(Focus::List, enter),
        Some(Action::EnterMain)
    );
    assert_eq!(Action::from_key(Focus::Main(Face::Ticket), enter), None);
}

#[test]
fn reply_belongs_to_the_conversation() {
    assert_eq!(
        Action::from_key(Focus::Main(Face::Conversation), char('r')),
        Some(Action::Reply)
    );
    assert_eq!(
        Action::from_key(Focus::Main(Face::Ticket), char('r')),
        Some(Action::Reload)
    );
}

#[test]
fn react_is_bound_wherever_you_read() {
    for face in [Face::Ticket, Face::Conversation] {
        assert_eq!(
            Action::from_key(Focus::Main(face), char('+')),
            Some(Action::React)
        );
    }
}

#[test]
fn quit_is_ctrl_c_globally_and_q_while_browsing() {
    assert!(is_quit(&ctrl('c')));
    assert!(!is_quit(&char('q')));
}

#[test]
fn modal_keymaps() {
    assert_eq!(
        PickerInput::from_key(key(KeyCode::Down)),
        Some(PickerInput::Next)
    );
    assert_eq!(
        PickerInput::from_key(key(KeyCode::Enter)),
        Some(PickerInput::Accept)
    );
    assert_eq!(
        PickerInput::from_key(key(KeyCode::Esc)),
        Some(PickerInput::Cancel)
    );
    assert_eq!(PickerInput::from_key(char('x')), None);

    assert_eq!(
        ConfirmInput::from_key(char('y')),
        Some(ConfirmInput::Accept)
    );
    assert_eq!(
        ConfirmInput::from_key(char('n')),
        Some(ConfirmInput::Reject)
    );
    assert_eq!(ConfirmInput::from_key(char('q')), None);
}

#[test]
fn prefix_groups_resolve_the_second_key() {
    for (keymap, c, action) in [
        (&EDIT_GROUP, 's', Action::SetStatus),
        (&EDIT_GROUP, 'a', Action::Assign),
        (&EDIT_GROUP, 'p', Action::SetPriority),
        (&EDIT_GROUP, 'l', Action::SetLabels),
        (&GO_GROUP, 'g', Action::JumpToTop),
        (&GO_GROUP, 'o', Action::Open),
        (&GO_GROUP, 'i', Action::Open),
        (&GO_GROUP, 's', Action::Search),
        (&VIEW_GROUP, 'g', Action::CycleGroup),
        (&VIEW_GROUP, 's', Action::CycleSort),
    ] {
        assert_eq!(keymap.resolve(char(c)), Some(action));
    }

    assert_eq!(GO_GROUP.resolve(char('x')), None);
}
