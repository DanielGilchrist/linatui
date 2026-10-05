use ratatui::widgets::ListState;

#[derive(Debug, Default)]
pub struct ProblemsView {
    pub state: ListState,
}

impl ProblemsView {
    pub fn new() -> Self {
        Self {
            state: ListState::default().with_selected(Some(0)),
        }
    }

    pub fn clamp(&mut self, len: usize) {
        let selected = self.state.selected().unwrap_or(0);
        self.state.select(Some(selected.min(len.saturating_sub(1))));
    }

    pub fn follow_new_entry(&mut self) {
        if let Some(selected) = self.state.selected() {
            self.state.select(Some(selected + 1));
        }
    }
}
