use ratatui::widgets::ListState;

use crate::api::{IssueId, Label, LabelChange, LabelId};

pub enum LabelResults {
    Loading,
    Loaded(Vec<Label>),
}

impl LabelResults {
    pub fn is_loading(&self) -> bool {
        matches!(self, LabelResults::Loading)
    }

    fn items(&self) -> &[Label] {
        match self {
            LabelResults::Loading => &[],
            LabelResults::Loaded(labels) => labels,
        }
    }
}

pub struct Labels {
    pub target_issue: IssueId,
    pub target_label: String,
    pub query: String,
    pub results: LabelResults,
    original: Vec<LabelId>,
    pub selected: Vec<Label>,
    pub state: ListState,
}

impl Labels {
    pub fn new(target_issue: IssueId, target_label: String, current: Vec<Label>) -> Self {
        Self {
            target_issue,
            target_label,
            query: String::new(),
            results: LabelResults::Loading,
            original: current.iter().map(|label| label.id.clone()).collect(),
            selected: current,
            state: ListState::default().with_selected(Some(0)),
        }
    }

    pub fn results(&self) -> &[Label] {
        self.results.items()
    }

    pub fn settle(&mut self) {
        if self.results.is_loading() {
            self.results = LabelResults::Loaded(Vec::new());
        }
    }

    pub fn is_selected(&self, id: &LabelId) -> bool {
        self.selected.iter().any(|label| &label.id == id)
    }

    pub fn toggle_highlighted(&mut self) {
        let Some(label) = self
            .state
            .selected()
            .and_then(|i| self.results().get(i))
            .cloned()
        else {
            return;
        };

        match self.selected.iter().position(|l| l.id == label.id) {
            Some(pos) => {
                self.selected.remove(pos);
            }
            None => self.selected.push(label),
        }
    }

    pub fn change(&self) -> Option<LabelChange> {
        let added: Vec<LabelId> = self
            .selected
            .iter()
            .map(|label| label.id.clone())
            .filter(|id| !self.original.contains(id))
            .collect();
        let removed: Vec<LabelId> = self
            .original
            .iter()
            .filter(|id| !self.is_selected(id))
            .cloned()
            .collect();

        (!added.is_empty() || !removed.is_empty()).then_some(LabelChange { added, removed })
    }
}
