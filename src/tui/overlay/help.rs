use crate::tui::action::{Choice, Entry, Guide, Here};
use crate::tui::app::App;

pub struct Help {
    pub query: String,
    pub at: usize,
    pub here: Here,
    pub around: Vec<Entry>,
    pub anywhere: Vec<Entry>,
}

impl Help {
    pub fn new(app: &App) -> Self {
        let guide = Guide::new(app);
        let here = guide.here();
        let elsewhere = |entries: Vec<Entry>| {
            entries
                .into_iter()
                .filter(|entry| !here.entries.iter().any(|known| known.reads_like(entry)))
                .collect()
        };

        Self {
            query: String::new(),
            at: 0,
            around: elsewhere(guide.getting_around()),
            anywhere: elsewhere(guide.anywhere()),
            here,
        }
    }

    pub fn entries(&self) -> impl Iterator<Item = &Entry> {
        self.here
            .entries
            .iter()
            .chain(&self.around)
            .chain(&self.anywhere)
    }

    pub fn found(&self) -> Vec<Choice> {
        let words: Vec<String> = self
            .query
            .to_lowercase()
            .split_whitespace()
            .map(str::to_string)
            .collect();
        let holds = |text: String| {
            let text = text.to_lowercase();

            words.iter().all(|word| text.contains(word))
        };
        let mut by_name: Vec<Choice> = Vec::new();
        let mut by_row: Vec<Choice> = Vec::new();

        for entry in self.entries() {
            for choice in entry.choices() {
                let name = format!("{} {}", choice.keys, choice.label);

                if holds(name.clone()) {
                    by_name.push(choice.clone());
                } else if holds(format!("{} {} {name}", entry.keys(), entry.label())) {
                    by_row.push(choice.clone());
                }
            }
        }

        let mut found: Vec<Choice> = Vec::new();

        for choice in by_name.into_iter().chain(by_row) {
            if !found.iter().any(|known| known.keys == choice.keys) {
                found.push(choice);
            }
        }

        found
    }

    pub fn chosen(&self) -> Option<Choice> {
        (!self.query.trim().is_empty())
            .then(|| self.found().into_iter().nth(self.at))
            .flatten()
    }
}
