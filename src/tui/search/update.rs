use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

use super::Find;
use crate::tui::app::App;
use crate::tui::focus::Direction;
use crate::tui::message::Effects;
use crate::tui::overlay::Overlay;
use crate::tui::status::Status;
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
