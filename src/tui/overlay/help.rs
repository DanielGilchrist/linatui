use crate::tui::action::{self, Entry, Here};
use crate::tui::app::App;

pub struct Help {
    pub query: String,
    pub at: usize,
    pub here: Here,
}

impl Help {
    pub fn new(app: &App) -> Self {
        Self {
            query: String::new(),
            at: 0,
            here: action::here(app),
        }
    }

    pub fn found(&self) -> Vec<Entry> {
        let words: Vec<String> = self
            .query
            .to_lowercase()
            .split_whitespace()
            .map(str::to_string)
            .collect();
        let mut found: Vec<Entry> = Vec::new();

        let entries = self
            .here
            .entries
            .iter()
            .cloned()
            .chain(action::getting_around())
            .chain(action::anywhere());

        for entry in entries {
            let text = format!("{} {}", entry.keys, entry.label).to_lowercase();
            let is_known = found.iter().any(|known| known.keys == entry.keys);

            if !is_known && words.iter().all(|word| text.contains(word)) {
                found.push(entry);
            }
        }

        found
    }

    pub fn chosen(&self) -> Option<Entry> {
        (!self.query.trim().is_empty())
            .then(|| self.found().into_iter().nth(self.at))
            .flatten()
    }
}
