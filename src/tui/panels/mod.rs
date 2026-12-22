mod arrivals;
mod memory;
mod open;
mod rows;
mod setup;
mod setup_menu;
mod source;
pub(crate) mod update;

pub use arrivals::{arrivals, is_new, unseen, Arrival};
pub use memory::{Memory, Place, RowKey};
pub use open::{Candidate, OpenPicker, Placement};
pub use rows::{
    default_grouping, default_order, listing, Branch, IssueRow, Listing, Progress, Row,
};
pub use setup::{Panel, Position, Setup, Tab};
pub use setup_menu::{SetupInput, SetupMenu, SETUP};
pub use source::{Query, Source, SourceError, ViewHandle};

use std::collections::HashSet;

use super::focus::Direction;
use crate::api::{IssueId, IssueSummary, Timestamp};

const UNDO_DEPTH: usize = 50;

#[derive(Debug, Clone)]
struct Peek {
    panel: usize,
    tab: Tab,
    from: Source,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SetupRefusal {
    Unreadable(String),
    Temporary,
    OnlyTab,
}

#[derive(Default)]
pub struct Panels {
    setup: Setup,
    undo: Vec<Setup>,
    unreadable: Option<String>,
    memory: Memory,
    unsaved: bool,
    peek: Option<Peek>,
    showing_closed: HashSet<Source>,
}

impl Panels {
    pub fn new(setup: Setup, memory: Memory) -> Self {
        Self {
            setup,
            memory,
            ..Default::default()
        }
    }

    pub fn restore(&mut self, setup: Result<Setup, String>, memory: Memory, now: Timestamp) {
        self.memory = memory;
        self.memory.forget_old(now);
        self.adopt(setup);
        self.memory.forget_others(&self.setup);
    }

    pub fn adopt(&mut self, setup: Result<Setup, String>) {
        match setup {
            Ok(setup) => {
                self.setup = setup;
                self.unreadable = None;
            }
            Err(complaint) => self.unreadable = Some(complaint),
        }

        self.peek = None;
        self.undo.clear();
    }

    pub fn setup(&self) -> &Setup {
        &self.setup
    }

    pub fn memory(&self) -> &Memory {
        &self.memory
    }

    pub fn memory_mut(&mut self) -> &mut Memory {
        self.unsaved = true;

        &mut self.memory
    }

    pub fn refresh_queued(&mut self, issues: &[IssueSummary]) {
        if self.memory.refresh_queued(issues) {
            self.unsaved = true;
        }
    }

    pub fn take_unsaved(&mut self) -> Option<Memory> {
        std::mem::take(&mut self.unsaved).then(|| self.memory.clone())
    }

    pub fn count(&self) -> usize {
        self.setup.panels().len().get()
    }

    pub fn current(&self) -> usize {
        self.memory.panel.min(self.count() - 1)
    }

    pub fn tabs(&self, panel: usize) -> Vec<&Tab> {
        let peek = self
            .peek
            .iter()
            .filter(|peek| peek.panel == panel)
            .map(|peek| &peek.tab);

        self.setup.panels().at(panel).iter().chain(peek).collect()
    }

    pub fn active_index(&self, panel: usize) -> usize {
        self.tabs(panel)
            .iter()
            .position(|tab| self.memory.open.contains(&tab.show))
            .unwrap_or(0)
    }

    pub fn active(&self, panel: usize) -> &Tab {
        let kept = self.setup.panels().at(panel);

        match (&self.peek, self.active_index(panel)) {
            (Some(peek), index) if peek.panel == panel && index >= kept.len().get() => &peek.tab,
            (_, index) => kept.at(index),
        }
    }

    pub fn here(&self) -> &Tab {
        self.active(self.current())
    }

    pub fn is_temporary(&self, source: &Source) -> bool {
        self.peek
            .as_ref()
            .is_some_and(|peek| peek.tab.show == *source)
    }

    pub fn is_peeking(&self) -> bool {
        self.is_temporary(&self.here().show)
    }

    pub fn sources(&self) -> Vec<Source> {
        let mut sources: Vec<Source> = Vec::new();

        for tab in self.setup.tabs().chain(self.peek.iter().map(|p| &p.tab)) {
            if !sources.contains(&tab.show) {
                sources.push(tab.show.clone());
            }
        }

        sources
    }

    pub fn show(&mut self, panel: usize, source: &Source) {
        let shown: Vec<Source> = self
            .tabs(panel)
            .iter()
            .map(|tab| tab.show.clone())
            .collect();
        let memory = self.memory_mut();

        memory.open.retain(|open| !shown.contains(open));
        memory.open.insert(source.clone());
        memory.panel = panel;
    }

    pub fn focus(&mut self, panel: usize) -> bool {
        let exists = panel < self.count();

        if exists {
            self.memory_mut().panel = panel;
        }

        exists
    }

    pub fn cycle_panel(&mut self, direction: Direction) {
        let next = direction.wrap(self.current(), self.setup.panels().len());

        self.memory_mut().panel = next;
    }

    pub fn cycle_tab(&mut self, direction: Direction) {
        let panel = self.current();
        let tabs = self.tabs(panel);
        let len = std::num::NonZeroUsize::new(tabs.len()).unwrap_or(std::num::NonZeroUsize::MIN);
        let next = direction.wrap(self.active_index(panel), len);

        if let Some(source) = tabs.get(next).map(|tab| tab.show.clone()) {
            self.show(panel, &source);
        }
    }

    pub fn peek(&mut self, source: Source) {
        if let Some(at) = self.setup.find(&source) {
            self.show(at.panel, &source);
            return;
        }

        let from = match self.peek.take() {
            Some(peek) => {
                self.memory.open.remove(&peek.tab.show);
                peek.from
            }
            None => self.here().show.clone(),
        };
        let panel = self.current();

        self.peek = Some(Peek {
            panel,
            tab: Tab::new(source.clone()),
            from,
        });
        self.show(panel, &source);
    }

    pub fn close_peek(&mut self) -> bool {
        let Some(peek) = self.peek.take() else {
            return false;
        };

        self.memory_mut().open.remove(&peek.tab.show);

        if let Some(at) = self.setup.find(&peek.from) {
            if at.panel == peek.panel {
                self.show(peek.panel, &peek.from);
            }
        }

        true
    }

    pub fn keep_peek(&mut self) -> Result<bool, SetupRefusal> {
        self.editable()?;

        let Some(peek) = self.peek.take() else {
            return Ok(false);
        };
        let source = peek.tab.show.clone();

        self.edit(|setup| setup.add_tab(peek.panel, peek.tab))?;
        self.show(peek.panel, &source);

        Ok(true)
    }

    pub fn add_tab(&mut self, source: Source) -> Result<(), SetupRefusal> {
        let panel = self.current();

        self.peek = None;
        self.edit(|setup| setup.add_tab(panel, Tab::new(source.clone())))?;
        self.show(panel, &source);

        Ok(())
    }

    pub fn add_panel(&mut self, source: Source) -> Result<(), SetupRefusal> {
        self.peek = None;
        self.edit(|setup| setup.add_panel(Tab::new(source.clone())))?;
        self.show(self.count() - 1, &source);

        Ok(())
    }

    fn editable(&self) -> Result<(), SetupRefusal> {
        match &self.unreadable {
            Some(complaint) => Err(SetupRefusal::Unreadable(complaint.clone())),
            None => Ok(()),
        }
    }

    fn edit(&mut self, change: impl FnOnce(&mut Setup)) -> Result<(), SetupRefusal> {
        let mut setup = self.setup.clone();
        change(&mut setup);

        self.replace(setup)
    }

    fn replace(&mut self, setup: Setup) -> Result<(), SetupRefusal> {
        self.editable()?;

        if self.undo.len() == UNDO_DEPTH {
            self.undo.remove(0);
        }

        self.undo.push(std::mem::replace(&mut self.setup, setup));

        Ok(())
    }

    fn kept_position(&self) -> Result<Position, SetupRefusal> {
        let panel = self.current();
        let tab = self.active_index(panel);

        if tab < self.setup.panels().at(panel).len().get() {
            Ok(Position { panel, tab })
        } else {
            Err(SetupRefusal::Temporary)
        }
    }

    fn follow(&mut self, source: &Source) {
        if let Some(at) = self.setup.find(source) {
            self.show(at.panel, source);
        }
    }

    pub fn remove_tab(&mut self) -> Result<(), SetupRefusal> {
        let at = self.kept_position()?;
        let without = self.setup.without(at).ok_or(SetupRefusal::OnlyTab)?;

        self.replace(without)
    }

    pub fn rename_tab(&mut self, name: String) -> Result<(), SetupRefusal> {
        let at = self.kept_position()?;

        self.edit(|setup| setup.tab_mut(at).name = Some(name))
    }

    pub fn move_tab(&mut self, direction: Direction) -> Result<bool, SetupRefusal> {
        let at = self.kept_position()?;
        let len = self.setup.panels().at(at.panel).len().get();

        match beside(at.tab, len, direction) {
            Some(to) => self
                .edit(|setup| setup.swap_tabs(at.panel, at.tab, to))
                .map(|()| true),
            None => Ok(false),
        }
    }

    pub fn move_tab_across(&mut self, direction: Direction) -> Result<bool, SetupRefusal> {
        let at = self.kept_position()?;
        let source = self.here().show.clone();
        let moved = beside(at.panel, self.count(), direction)
            .and_then(|to| self.setup.with_tab_moved(at, to));

        match moved {
            Some(setup) => {
                self.peek = None;
                self.replace(setup)?;
                self.follow(&source);

                Ok(true)
            }
            None => Ok(false),
        }
    }

    pub fn move_panel(&mut self, direction: Direction) -> Result<bool, SetupRefusal> {
        let at = self.kept_position()?;
        let source = self.here().show.clone();

        match beside(at.panel, self.count(), direction) {
            Some(to) => {
                self.peek = None;
                self.edit(|setup| setup.swap_panels(at.panel, to))?;
                self.follow(&source);

                Ok(true)
            }
            None => Ok(false),
        }
    }

    pub fn undo(&mut self) -> bool {
        match self.undo.pop() {
            Some(setup) => {
                self.peek = None;
                self.setup = setup;

                true
            }
            None => false,
        }
    }

    pub fn change_here(&mut self, change: impl FnOnce(&mut Tab)) -> Result<bool, SetupRefusal> {
        match self.kept_position() {
            Ok(at) => self.edit(|setup| change(setup.tab_mut(at))).map(|()| true),
            Err(SetupRefusal::Temporary) => {
                if let Some(peek) = &mut self.peek {
                    change(&mut peek.tab);
                }

                Ok(false)
            }
            Err(refusal) => Err(refusal),
        }
    }

    pub fn shows_closed(&self, source: &Source) -> bool {
        self.showing_closed.contains(source)
    }

    pub fn toggle_closed(&mut self) {
        let source = self.here().show.clone();

        if !self.showing_closed.remove(&source) {
            self.showing_closed.insert(source);
        }
    }

    pub fn toggle_fold(&mut self, id: &IssueId) {
        let folded = &mut self.memory_mut().folded;

        if !folded.remove(id) {
            folded.insert(id.clone());
        }
    }

    pub fn move_queued(&mut self, id: &IssueId, direction: Direction) {
        let queue = &self.memory.queue;
        let Some(at) = queue.iter().position(|issue| issue.id == *id) else {
            return;
        };

        if let Some(to) = beside(at, queue.len(), direction) {
            self.memory_mut().queue.swap(at, to);
        }
    }
}

fn beside(index: usize, len: usize, direction: Direction) -> Option<usize> {
    match direction {
        Direction::Next => index.checked_add(1).filter(|next| *next < len),
        Direction::Prev => index.checked_sub(1),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn source(text: &str) -> Result<Source, SourceError> {
        Source::parse(text)
    }

    #[test]
    fn a_peek_is_a_tab_until_it_is_closed_and_closing_returns_to_where_you_were(
    ) -> Result<(), SourceError> {
        let mut panels = Panels::default();
        panels.cycle_tab(Direction::Next);
        let before = panels.here().clone();

        panels.peek(source("ENG-12")?);

        assert!(panels.is_peeking());
        assert_eq!(panels.here().show, source("ENG-12")?);
        assert_eq!(panels.tabs(0).len(), 3);

        assert!(panels.close_peek());
        assert_eq!(*panels.here(), before);
        assert_eq!(panels.setup(), &Setup::default());

        Ok(())
    }

    #[test]
    fn peeking_at_something_already_in_a_panel_goes_to_it() -> Result<(), SourceError> {
        let mut panels = Panels::default();

        panels.peek(Source::Inbox);

        assert_eq!(panels.current(), 2);
        assert!(!panels.is_peeking());

        Ok(())
    }

    #[test]
    fn keeping_a_peek_makes_it_part_of_the_setup() -> Result<(), SourceError> {
        let mut panels = Panels::default();
        panels.peek(source("ENG-12")?);

        assert_eq!(panels.keep_peek(), Ok(true));
        assert!(!panels.is_peeking());
        assert_eq!(panels.here().show, source("ENG-12")?);
        assert!(panels.undo());
        assert_eq!(panels.setup(), &Setup::default());

        Ok(())
    }

    #[test]
    fn a_moved_tab_keeps_the_focus() {
        let mut panels = Panels::default();
        let moving = panels.here().show.clone();

        assert_eq!(panels.move_tab_across(Direction::Next), Ok(true));
        assert_eq!(panels.current(), 1);
        assert_eq!(panels.here().show, moving);

        assert_eq!(panels.move_panel(Direction::Next), Ok(true));
        assert_eq!(panels.current(), 2);
        assert_eq!(panels.here().show, moving);
    }

    #[test]
    fn an_unreadable_file_is_never_written_over() {
        let mut panels = Panels::default();
        panels.adopt(Err("line 3 is wrong".into()));

        assert_eq!(
            panels.add_tab(Source::Recent),
            Err(SetupRefusal::Unreadable("line 3 is wrong".into()))
        );
        assert_eq!(panels.setup(), &Setup::default());
    }

    #[test]
    fn the_only_tab_cannot_be_removed() {
        let setup = Setup::from_panels(vec![vec![Tab::new(Source::Inbox)]]).unwrap_or_default();
        let mut panels = Panels::new(setup, Memory::default());

        assert_eq!(panels.remove_tab(), Err(SetupRefusal::OnlyTab));
    }
}
