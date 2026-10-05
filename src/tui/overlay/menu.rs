use std::num::NonZeroUsize;

use ratatui::widgets::ListState;

use crate::tui::action::{self, Action};
use crate::tui::focus::{Direction, Edge, Focus};

pub enum MenuRow {
    Header(&'static str),
    Item {
        action: Action,
        keys: String,
        label: &'static str,
    },
}

pub struct Menu {
    pub rows: Vec<MenuRow>,
    pub state: ListState,
}

impl Menu {
    pub fn new(rows: Vec<MenuRow>) -> Self {
        let first = rows
            .iter()
            .position(|row| matches!(row, MenuRow::Item { .. }));

        Self {
            rows,
            state: ListState::default().with_selected(first),
        }
    }

    pub fn for_focus(focus: &Focus) -> Self {
        let local = match focus {
            Focus::MyWork => action::MY_WORK_MENU,
            Focus::Recent => action::RECENT_MENU,
            Focus::SavedViews => action::SAVED_VIEWS_MENU,
            Focus::View(_) => action::VIEW_MENU,
            Focus::Detail(..) => action::DETAIL_MENU,
            Focus::Teams => action::TEAMS_MENU,
        };

        let mut rows = vec![MenuRow::Header("Local")];
        Self::push_items(&mut rows, local);
        rows.push(MenuRow::Header("Global"));
        Self::push_items(&mut rows, action::GLOBAL_MENU);

        Menu::new(rows)
    }

    fn push_items(rows: &mut Vec<MenuRow>, actions: &[Action]) {
        for &action in actions {
            if let Some((keys, label)) = action::BROWSE.describe(action) {
                rows.push(MenuRow::Item {
                    action,
                    keys,
                    label,
                });
            }
        }
    }

    pub fn selected_action(&self) -> Option<Action> {
        match self.rows.get(self.state.selected()?)? {
            MenuRow::Item { action, .. } => Some(*action),
            MenuRow::Header(_) => None,
        }
    }

    pub fn move_selection(&mut self, direction: Direction) {
        let items: Vec<usize> = self
            .rows
            .iter()
            .enumerate()
            .filter(|(_, row)| matches!(row, MenuRow::Item { .. }))
            .map(|(index, _)| index)
            .collect();

        let (Some(&first), Some(len)) = (items.first(), NonZeroUsize::new(items.len())) else {
            return;
        };

        let current = self.state.selected().unwrap_or(first);
        let position = items.iter().position(|&i| i == current).unwrap_or(0);

        if let Some(&target) = items.get(direction.wrap(position, len)) {
            self.state.select(Some(target));
        }
    }

    pub fn jump_section(&mut self, direction: Direction) {
        let headers: Vec<usize> = self
            .rows
            .iter()
            .enumerate()
            .filter(|(_, row)| matches!(row, MenuRow::Header(_)))
            .map(|(index, _)| index)
            .collect();

        let Some(len) = NonZeroUsize::new(headers.len()) else {
            return;
        };

        let current = self.state.selected().unwrap_or(0);
        let section = headers.iter().rposition(|&h| h <= current).unwrap_or(0);
        let Some(&header) = headers.get(direction.wrap(section, len)) else {
            return;
        };

        let first_item = self
            .rows
            .iter()
            .enumerate()
            .skip(header + 1)
            .find(|(_, row)| matches!(row, MenuRow::Item { .. }))
            .map(|(index, _)| index);
        if let Some(index) = first_item {
            self.state.select(Some(index));
        }
    }

    pub fn jump_edge(&mut self, edge: Edge) {
        let mut items = self
            .rows
            .iter()
            .enumerate()
            .filter(|(_, row)| matches!(row, MenuRow::Item { .. }))
            .map(|(index, _)| index);

        let target = match edge {
            Edge::Bottom => items.next_back(),
            Edge::Top => items.next(),
        };

        if let Some(index) = target {
            self.state.select(Some(index));
        }
    }
}
