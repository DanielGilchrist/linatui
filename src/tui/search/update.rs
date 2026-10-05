use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

use super::{Find, Search};
use crate::tui::action::PickerInput;
use crate::tui::app::App;
use crate::tui::feed::{load_more, FeedKey};
use crate::tui::focus::{navigate_list, select_edge, Direction, Edge, Origin};
use crate::tui::message::Effects;
use crate::tui::overlay::Overlay;
use crate::tui::status::Status;
use crate::tui::update::input::open_prefix;
use crate::tui::update::issue::open_issue;
use crate::tui::update::{Outcome, Report};

pub(crate) fn apply_find(app: &mut App, mut find: Find, key: KeyEvent) -> Outcome {
    match key.code {
        KeyCode::Esc => {
            app.reveal_focused(find.origin);
            Outcome::close()
        }
        KeyCode::Enter => {
            app.ui.find_query = (!find.query.is_empty()).then(|| find.query.clone());
            Outcome::close()
        }
        KeyCode::Backspace => {
            find.query.pop();
            refresh_find(app, &find.query);
            Outcome::set(Overlay::Find(find))
        }
        KeyCode::Char(c)
            if !key
                .modifiers
                .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT) =>
        {
            find.query.push(c);
            refresh_find(app, &find.query);
            Outcome::set(Overlay::Find(find))
        }
        _ => Outcome::set(Overlay::Find(find)),
    }
}

pub(crate) fn refresh_find(app: &mut App, query: &str) {
    if query.is_empty() {
        return;
    }

    if let Some(&first) = app.focused_matches(query).first() {
        app.reveal_focused(Some(first));
    }
}

pub(crate) fn find_step(app: &mut App, direction: Direction) -> Report {
    let Some(query) = app.ui.find_query.clone() else {
        return Report::status(Status::NoActiveSearch);
    };

    let matches = app.focused_matches(&query);

    let (Some(&first), Some(&last)) = (matches.first(), matches.last()) else {
        return Effects::default().into();
    };

    let current = app.focused_selection().unwrap_or(0);

    let target = match direction {
        Direction::Next => matches
            .iter()
            .find(|&&i| i > current)
            .copied()
            .unwrap_or(first),
        Direction::Prev => matches
            .iter()
            .rev()
            .find(|&&i| i < current)
            .copied()
            .unwrap_or(last),
    };

    app.reveal_focused(Some(target));

    Effects::default().into()
}

pub(crate) fn open_find(app: &mut App) -> Report {
    if app.focused_row_texts().is_empty() {
        return Report::status(Status::NothingToSearch);
    }

    app.set_overlay(Overlay::Find(Find {
        query: String::new(),
        origin: app.focused_selection(),
    }));

    Effects::default().into()
}

pub(crate) fn apply_search(app: &mut App, mut search: Search, key: KeyEvent) -> Outcome {
    let feed_key = FeedKey::Search(search.query.clone());
    let len = app.search_results(&search.query).len();

    let input = PickerInput::from_key(key);

    if key.code == KeyCode::Char('g') {
        return Outcome::set(open_prefix(Overlay::Search(search)));
    }

    match input {
        Some(PickerInput::Accept) => return accept_search(app, search),
        Some(PickerInput::Cancel) => {
            return Outcome::close();
        }
        _ => {}
    }

    let command = match key.code {
        KeyCode::Char('G') => {
            select_edge(&mut search.state, len, Edge::Bottom);
            load_more(app, &feed_key, search.state.selected(), len)
        }
        _ => match input {
            Some(PickerInput::Next) => {
                navigate_list(&mut search.state, len, Direction::Next);
                load_more(app, &feed_key, search.state.selected(), len)
            }
            Some(PickerInput::Prev) => {
                navigate_list(&mut search.state, len, Direction::Prev);
                Effects::default()
            }
            _ => Effects::default(),
        },
    };

    Outcome::with(Overlay::Search(search), command)
}

fn accept_search(app: &mut App, search: Search) -> Outcome {
    let selected = search
        .state
        .selected()
        .and_then(|i| app.search_results(&search.query).get(i))
        .cloned();

    match selected {
        Some(issue) => {
            let command = open_issue(
                app,
                issue.id.clone().into(),
                Some(issue),
                Origin::Search(Box::new(search)),
            );
            Outcome::dismiss(command)
        }
        None => Outcome::set(Overlay::Search(search)),
    }
}
