use ratatui::widgets::ListState;

#[derive(Debug, Clone)]
pub struct Search {
    pub query: String,
    pub state: ListState,
}

impl Search {
    pub fn new(query: String) -> Self {
        Self {
            query,
            state: ListState::default().with_selected(Some(0)),
        }
    }
}

pub struct Find {
    pub query: String,
    pub origin: Option<usize>,
}
