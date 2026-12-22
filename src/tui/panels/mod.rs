mod arrivals;
mod memory;
mod open;
mod rows;
mod setup;
mod setup_menu;
mod setup_text;
mod source;
pub(crate) mod update;

pub use arrivals::{arrivals, is_new, unseen, Arrival};
pub use memory::{Listed, Memory, MemoryError, Place, ReadMemory, RowKey};
pub use open::{Candidate, OpenPicker, Placement};
pub(crate) use rows::order_of;
pub use rows::{
    default_grouping, default_order, listing, Branch, Finished, IssueRow, Limit, Listing, Progress,
    Row,
};
pub use setup::{Look, Panel, Position, Setup, SetupRefusal, Tab};
pub use setup_menu::{SetupInput, SetupMenu, SETUP};
pub use source::{Query, Source, SourceError, ViewHandle};

use std::collections::HashSet;

use super::app::LeftMain;
use super::focus::Direction;
use crate::api::{IssueId, IssueSummary, Timestamp};

const UNDO_DEPTH: usize = 50;
const RETRY_AFTER: i64 = 60;

#[derive(Debug, Clone)]
struct Peek {
    tab: Tab,
    beside: Source,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
enum Unsaved {
    #[default]
    Nothing,
    Changes,
    Failed {
        at: Timestamp,
        warning: Warning,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Warning {
    Due,
    Given,
}

#[derive(Default)]
pub struct Panels {
    setup: Setup,
    undo: Vec<Setup>,
    unreadable: Option<String>,
    memory: Memory,
    unsaved: Unsaved,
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

    pub fn restore(
        &mut self,
        setup: Result<Setup, String>,
        memory: Memory,
        now: Timestamp,
        left: LeftMain,
    ) {
        let readable = setup.is_ok();

        match setup {
            Ok(setup) => self.adopt(setup, left),
            Err(complaint) => self.cannot_read(complaint),
        }

        self.memory = memory;
        self.unsaved = Unsaved::Nothing;
        self.memory.forget_old(now);

        if readable {
            self.memory.forget_others(&self.setup);
        }
    }

    pub fn adopt(&mut self, setup: Setup, _: LeftMain) {
        self.unreadable = None;

        if setup != self.setup {
            self.clear_peek();
            self.undo.clear();
            self.install(setup);
        }
    }

    pub fn read_again(&mut self) {
        self.unreadable = None;
    }

    pub fn cannot_read(&mut self, complaint: String) {
        self.unreadable = Some(complaint);
    }

    fn install(&mut self, setup: Setup) -> Setup {
        let here = self.here().show.clone();
        let replaced = std::mem::replace(&mut self.setup, setup);
        let setup = &self.setup;

        self.peek = self
            .peek
            .take()
            .filter(|peek| setup.find(&peek.tab.show).is_none())
            .map(|peek| Peek {
                beside: setup.nearest_to(&peek.beside, &replaced).clone(),
                ..peek
            });

        if self.panel_of(&here).is_some() {
            self.go_to(&here);
        } else if let Some(panel) = self.panel_of(self.setup.nearest_to(&here, &replaced)) {
            self.go_to_panel(panel);
        }

        replaced
    }

    fn clear_peek(&mut self) -> bool {
        let was_peeking = self.is_peeking();
        let Some(peek) = self.peek.take() else {
            return false;
        };

        self.memory_mut().forget_visit(&peek.tab.show);

        if was_peeking {
            self.go_to(&peek.beside);
        }

        true
    }

    pub fn setup(&self) -> &Setup {
        &self.setup
    }

    pub fn memory(&self) -> &Memory {
        &self.memory
    }

    pub fn memory_mut(&mut self) -> &mut Memory {
        self.note_unsaved();

        &mut self.memory
    }

    pub fn note_unsaved(&mut self) {
        self.unsaved = match self.unsaved {
            Unsaved::Nothing | Unsaved::Changes => Unsaved::Changes,
            failed @ Unsaved::Failed { .. } => failed,
        };
    }

    pub fn refresh_queued(&mut self, issues: &[IssueSummary]) {
        if self.memory.refresh_queued(issues) {
            self.note_unsaved();
        }
    }

    pub fn unsaved_memory(&self) -> Option<&Memory> {
        match self.unsaved {
            Unsaved::Nothing => None,
            Unsaved::Changes | Unsaved::Failed { .. } => Some(&self.memory),
        }
    }

    pub fn memory_is_due(&self, now: Timestamp) -> bool {
        match self.unsaved {
            Unsaved::Nothing => false,
            Unsaved::Changes => true,
            Unsaved::Failed { at, .. } => now.seconds_since(at) >= RETRY_AFTER,
        }
    }

    pub fn memory_saved(&mut self, merged: Option<Memory>) {
        if let Some(merged) = merged {
            self.memory = merged;
        }

        self.unsaved = Unsaved::Nothing;
    }

    pub fn memory_not_saved(&mut self, now: Timestamp) {
        let warning = match self.unsaved {
            Unsaved::Nothing | Unsaved::Changes => Warning::Due,
            Unsaved::Failed { warning, .. } => warning,
        };

        self.unsaved = Unsaved::Failed { at: now, warning };
    }

    pub fn take_unsaved_warning(&mut self) -> bool {
        match &mut self.unsaved {
            Unsaved::Nothing | Unsaved::Changes => false,
            Unsaved::Failed { warning, .. } => {
                std::mem::replace(warning, Warning::Given) == Warning::Due
            }
        }
    }

    pub fn count(&self) -> usize {
        self.setup.panels().len().get()
    }

    pub fn current(&self) -> usize {
        self.memory
            .visited()
            .find_map(|source| self.panel_of(source))
            .unwrap_or(0)
    }

    fn panel_of(&self, source: &Source) -> Option<usize> {
        let beside = self
            .peek
            .as_ref()
            .filter(|peek| peek.tab.show == *source)
            .map_or(source, |peek| &peek.beside);

        self.setup.find(beside).map(|at| at.panel)
    }

    fn peeked_in(&self, panel: usize) -> Option<&Tab> {
        self.peek
            .as_ref()
            .filter(|peek| self.panel_of(&peek.beside) == Some(panel))
            .map(|peek| &peek.tab)
    }

    pub fn tabs(&self, panel: usize) -> Vec<&Tab> {
        self.setup
            .panels()
            .get(panel)
            .into_iter()
            .flat_map(|kept| self.with_peek(panel, kept))
            .collect()
    }

    fn with_peek<'a>(&'a self, panel: usize, kept: &'a Panel) -> impl Iterator<Item = &'a Tab> {
        kept.iter().chain(self.peeked_in(panel))
    }

    pub fn active_index(&self, panel: usize) -> usize {
        self.setup
            .panels()
            .get(panel)
            .map_or(0, |kept| self.shown_in(panel, kept).0)
    }

    fn shown_in<'a>(&'a self, panel: usize, kept: &'a Panel) -> (usize, &'a Tab) {
        self.memory
            .visited()
            .find_map(|source| {
                self.with_peek(panel, kept)
                    .enumerate()
                    .find(|(_, tab)| tab.show == *source)
            })
            .unwrap_or((0, kept.first()))
    }

    pub fn shown(&self) -> impl Iterator<Item = &Tab> {
        self.setup
            .panels()
            .iter()
            .enumerate()
            .map(|(panel, kept)| self.shown_in(panel, kept).1)
    }

    pub fn here(&self) -> &Tab {
        let (panel, kept) = self.setup.panels().get_or_last(self.current());

        self.shown_in(panel, kept).1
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

    pub fn show(&mut self, source: &Source, _: LeftMain) {
        self.go_to(source);
    }

    fn go_to(&mut self, source: &Source) {
        self.memory_mut().visit(source.clone());
    }

    pub fn focus(&mut self, panel: usize, _: LeftMain) {
        self.go_to_panel(panel);
    }

    fn go_to_panel(&mut self, panel: usize) {
        if let Some(kept) = self.setup.panels().get(panel) {
            let source = self.shown_in(panel, kept).1.show.clone();

            self.go_to(&source);
        }
    }

    pub fn cycle_panel(&mut self, direction: Direction, _: LeftMain) {
        let next = direction.wrap(self.current(), self.setup.panels().len());

        self.go_to_panel(next);
    }

    pub fn cycle_tab(&mut self, direction: Direction, _: LeftMain) {
        let panel = self.current();
        let tabs = self.tabs(panel);
        let len = std::num::NonZeroUsize::new(tabs.len()).unwrap_or(std::num::NonZeroUsize::MIN);
        let next = direction.wrap(self.active_index(panel), len);

        if let Some(source) = tabs.get(next).map(|tab| tab.show.clone()) {
            self.go_to(&source);
        }
    }

    pub fn peek(&mut self, source: Source, _: LeftMain) {
        if self.setup.find(&source).is_some() {
            self.go_to(&source);
            return;
        }

        self.clear_peek();
        let beside = self.here().show.clone();

        self.peek = Some(Peek {
            tab: Tab::new(source.clone()),
            beside,
        });
        self.go_to(&source);
    }

    pub fn close_peek(&mut self, _: LeftMain) -> bool {
        self.is_peeking() && self.clear_peek()
    }

    pub fn keep_peek(&mut self, _: LeftMain) -> Result<bool, SetupRefusal> {
        let Some(Peek { tab, beside }) = self.peek.clone() else {
            return Ok(false);
        };
        let panel = self
            .setup
            .find(&beside)
            .ok_or(SetupRefusal::NoSuchTab)?
            .panel;
        let source = tab.show.clone();

        self.edit(|setup| setup.add_tab(panel, tab))?;
        self.go_to(&source);

        Ok(true)
    }

    pub fn add_tab(&mut self, source: Source, _: LeftMain) -> Result<(), SetupRefusal> {
        let panel = self.current();

        self.edit(|setup| setup.add_tab(panel, Tab::new(source.clone())))?;
        self.clear_peek();
        self.go_to(&source);

        Ok(())
    }

    pub fn add_panel(&mut self, source: Source, _: LeftMain) -> Result<(), SetupRefusal> {
        self.edit(|setup| setup.add_panel(Tab::new(source.clone())))?;
        self.clear_peek();
        self.go_to(&source);

        Ok(())
    }

    fn editable(&self) -> Result<(), SetupRefusal> {
        match &self.unreadable {
            Some(complaint) => Err(SetupRefusal::Unreadable(complaint.clone())),
            None => Ok(()),
        }
    }

    fn edit(
        &mut self,
        change: impl FnOnce(&mut Setup) -> Result<(), SetupRefusal>,
    ) -> Result<(), SetupRefusal> {
        let mut setup = self.setup.clone();
        change(&mut setup)?;

        self.replace(setup)
    }

    fn replace(&mut self, setup: Setup) -> Result<(), SetupRefusal> {
        self.editable()?;

        if self.undo.len() == UNDO_DEPTH {
            self.undo.remove(0);
        }

        let replaced = self.install(setup);
        self.undo.push(replaced);

        Ok(())
    }

    fn kept_position(&self) -> Result<Position, SetupRefusal> {
        self.setup
            .find(&self.here().show)
            .ok_or(SetupRefusal::Temporary)
    }

    pub fn remove_tab(&mut self, _: LeftMain) -> Result<(), SetupRefusal> {
        let at = self.kept_position()?;

        self.replace(self.setup.without(at)?)
    }

    pub fn rename_tab(&mut self, name: String) -> Result<(), SetupRefusal> {
        let at = self.kept_position()?;

        self.edit(|setup| {
            *setup.look_mut(at)?.name = Some(name);

            Ok(())
        })
    }

    pub fn move_tab(&mut self, direction: Direction, _: LeftMain) -> Result<bool, SetupRefusal> {
        let at = self.kept_position()?;
        let len = self
            .setup
            .panels()
            .get(at.panel)
            .map_or(0, |tabs| tabs.len().get());

        match beside(at.tab, len, direction) {
            Some(to) => self
                .edit(|setup| setup.swap_tabs(at.panel, at.tab, to))
                .map(|()| true),
            None => Ok(false),
        }
    }

    pub fn move_tab_across(
        &mut self,
        direction: Direction,
        _: LeftMain,
    ) -> Result<bool, SetupRefusal> {
        let at = self.kept_position()?;

        match beside(at.panel, self.count(), direction) {
            Some(to) => {
                self.replace(self.setup.with_tab_moved(at, to)?)?;
                self.clear_peek();

                Ok(true)
            }
            None => Ok(false),
        }
    }

    pub fn move_panel(&mut self, direction: Direction, _: LeftMain) -> Result<bool, SetupRefusal> {
        let at = self.kept_position()?;

        match beside(at.panel, self.count(), direction) {
            Some(to) => {
                self.edit(|setup| {
                    setup.swap_panels(at.panel, to);

                    Ok(())
                })?;
                self.clear_peek();

                Ok(true)
            }
            None => Ok(false),
        }
    }

    pub fn undo(&mut self, _: LeftMain) -> Result<bool, SetupRefusal> {
        self.editable()?;

        match self.undo.pop() {
            Some(setup) => {
                self.clear_peek();
                self.install(setup);

                Ok(true)
            }
            None => Ok(false),
        }
    }

    pub fn change_here(&mut self, change: impl FnOnce(Look<'_>)) -> Result<bool, SetupRefusal> {
        match self.kept_position() {
            Ok(at) => self
                .edit(|setup| {
                    change(setup.look_mut(at)?);

                    Ok(())
                })
                .map(|()| true),
            Err(SetupRefusal::Temporary) => {
                if let Some(peek) = &mut self.peek {
                    change(peek.tab.look_mut());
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

    pub fn show_closed(&mut self, source: &Source) {
        self.showing_closed.insert(source.clone());
    }

    pub fn hide_closed(&mut self, source: &Source) {
        self.showing_closed.remove(source);
    }

    pub fn toggle_fold(&mut self, id: &IssueId) {
        let folded = &mut self.memory_mut().folded;

        if !folded.remove(id) {
            folded.insert(id.clone());
        }
    }

    pub fn move_queued(&mut self, id: &IssueId, past: &IssueId) {
        let position = |id: &IssueId| self.memory.queue.iter().position(|issue| issue.id == *id);

        if let (Some(from), Some(to)) = (position(id), position(past)) {
            let queue = &mut self.memory_mut().queue;
            let moving = queue.remove(from);
            queue.insert(to, moving);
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
    use crate::tui::app::App;

    fn left() -> LeftMain {
        App::new().leave_main()
    }

    fn source(text: &str) -> Result<Source, SourceError> {
        Source::parse(text)
    }

    fn panels(setup: &str) -> Result<Panels, String> {
        Ok(Panels::new(Setup::parse(setup)?, Memory::default()))
    }

    #[test]
    fn a_peek_is_a_tab_until_it_is_closed_and_closing_returns_to_where_you_were(
    ) -> Result<(), SourceError> {
        let mut panels = Panels::default();
        panels.cycle_tab(Direction::Next, left());
        let before = panels.here().clone();

        panels.peek(source("ENG-12")?, left());

        assert!(panels.is_peeking());
        assert_eq!(panels.here().show, source("ENG-12")?);
        assert_eq!(panels.tabs(0).len(), 3);

        assert!(panels.close_peek(left()));
        assert_eq!(*panels.here(), before);
        assert_eq!(panels.setup(), &Setup::default());

        Ok(())
    }

    #[test]
    fn peeking_at_something_already_in_a_panel_goes_to_it() -> Result<(), SourceError> {
        let mut panels = Panels::default();

        panels.peek(Source::Inbox, left());

        assert_eq!(panels.current(), 2);
        assert!(!panels.is_peeking());

        Ok(())
    }

    #[test]
    fn keeping_a_peek_makes_it_part_of_the_setup() -> Result<(), SourceError> {
        let mut panels = Panels::default();
        panels.peek(source("ENG-12")?, left());

        assert_eq!(panels.keep_peek(left()), Ok(true));
        assert!(!panels.is_peeking());
        assert_eq!(panels.here().show, source("ENG-12")?);
        assert_eq!(panels.undo(left()), Ok(true));
        assert_eq!(panels.setup(), &Setup::default());

        Ok(())
    }

    #[test]
    fn a_moved_tab_keeps_the_focus() {
        let mut panels = Panels::default();
        let moving = panels.here().show.clone();

        assert_eq!(panels.move_tab_across(Direction::Next, left()), Ok(true));
        assert_eq!(panels.current(), 1);
        assert_eq!(panels.here().show, moving);

        assert_eq!(panels.move_panel(Direction::Next, left()), Ok(true));
        assert_eq!(panels.current(), 2);
        assert_eq!(panels.here().show, moving);
    }

    #[test]
    fn an_unreadable_file_is_never_written_over() {
        let mut panels = Panels::default();
        panels.cannot_read("line 3 is wrong".into());

        assert_eq!(
            panels.add_tab(Source::Recent, left()),
            Err(SetupRefusal::Unreadable("line 3 is wrong".into()))
        );
        assert_eq!(panels.setup(), &Setup::default());
    }

    #[test]
    fn the_only_tab_cannot_be_removed() -> Result<(), String> {
        let mut panels = panels("[[panel]]\ntab = [{ show = \"inbox\" }]\n")?;

        assert_eq!(panels.remove_tab(left()), Err(SetupRefusal::OnlyTab));

        Ok(())
    }

    #[test]
    fn a_refused_edit_keeps_the_temporary_tab() -> Result<(), SourceError> {
        let mut panels = Panels::default();
        panels.cannot_read("bad".into());
        panels.peek(source("ENG-1")?, left());

        assert!(panels.add_tab(Source::Recent, left()).is_err());
        assert!(panels.add_panel(Source::Recent, left()).is_err());
        assert!(panels.is_peeking());

        panels.focus(1, left());

        assert!(panels.move_tab_across(Direction::Next, left()).is_err());
        assert!(panels.move_panel(Direction::Next, left()).is_err());
        assert!(panels.is_temporary(&source("ENG-1")?));

        Ok(())
    }

    #[test]
    fn undo_is_refused_while_the_file_cannot_be_read() {
        let mut panels = Panels::default();
        assert_eq!(panels.add_tab(Source::Recent, left()), Ok(()));
        panels.cannot_read("bad".into());

        assert_eq!(
            panels.undo(left()),
            Err(SetupRefusal::Unreadable("bad".into()))
        );
    }

    #[test]
    fn reloading_an_unchanged_file_keeps_undo_and_the_temporary_tab() -> Result<(), SourceError> {
        let mut panels = Panels::default();
        assert_eq!(panels.add_tab(Source::Recent, left()), Ok(()));
        panels.peek(source("ENG-1")?, left());

        panels.adopt(panels.setup().clone(), left());

        assert!(panels.is_peeking());
        assert_eq!(panels.undo(left()), Ok(true));
        assert_eq!(panels.setup(), &Setup::default());

        Ok(())
    }

    #[test]
    fn closing_a_second_temporary_tab_returns_to_where_it_was_opened() -> Result<(), SourceError> {
        let mut panels = Panels::default();
        panels.peek(source("ENG-1")?, left());
        panels.focus(0, left());
        panels.cycle_tab(Direction::Prev, left());
        let before = panels.here().clone();
        panels.peek(source("ENG-2")?, left());

        assert!(panels.close_peek(left()));
        assert_eq!(*panels.here(), before);

        panels.peek(source("ENG-1")?, left());
        panels.focus(2, left());
        panels.peek(source("ENG-2")?, left());

        assert!(panels.close_peek(left()));
        assert_eq!(panels.here().show, Source::Inbox);

        Ok(())
    }

    #[test]
    fn removing_an_earlier_panel_leaves_the_temporary_tab_in_its_own() -> Result<(), String> {
        let mut panels = panels(
            "[[panel]]\ntab = [{ show = \"inbox\" }]\n[[panel]]\ntab = [{ show = \"queue\" }]\n[[panel]]\ntab = [{ show = \"recent\" }]\n",
        )?;
        let temporary = source("ENG-1").map_err(|error| error.to_string())?;
        panels.focus(1, left());
        panels.peek(temporary.clone(), left());
        panels.focus(0, left());

        assert_eq!(panels.remove_tab(left()), Ok(()));

        let shows: Vec<&Source> = panels.tabs(0).iter().map(|tab| &tab.show).collect();
        assert_eq!(shows, [&Source::Queue, &temporary]);

        Ok(())
    }

    #[test]
    fn removing_the_tab_a_temporary_one_was_opened_from_keeps_it_in_the_panel(
    ) -> Result<(), SourceError> {
        let mut panels = Panels::default();
        let opened_from = panels.here().show.clone();
        panels.peek(source("ENG-1")?, left());
        panels.show(&opened_from, left());

        assert_eq!(panels.remove_tab(left()), Ok(()));
        assert_eq!(panels.tabs(0).len(), 2);
        assert!(panels.is_temporary(&source("ENG-1")?));

        Ok(())
    }

    #[test]
    fn a_temporary_tab_outlives_the_panel_it_was_opened_from() -> Result<(), String> {
        let mut panels = panels(
            "[[panel]]\ntab = [{ show = \"inbox\" }]\n[[panel]]\ntab = [{ show = \"queue\" }]\n",
        )?;
        let temporary = source("ENG-1").map_err(|error| error.to_string())?;
        panels.peek(temporary.clone(), left());
        panels.show(&Source::Inbox, left());

        assert_eq!(panels.remove_tab(left()), Ok(()));
        assert_eq!(panels.here().show, temporary);
        assert!(panels.close_peek(left()));
        assert_eq!(panels.here().show, Source::Queue);

        Ok(())
    }

    #[test]
    fn undoing_a_panel_move_stays_on_the_same_tab() {
        let mut panels = Panels::default();
        let here = panels.here().show.clone();

        assert_eq!(panels.move_panel(Direction::Next, left()), Ok(true));
        assert_eq!(panels.undo(left()), Ok(true));
        assert_eq!(panels.here().show, here);
    }

    #[test]
    fn undoing_a_tab_moved_to_another_panel_stays_on_it() -> Result<(), String> {
        let mut panels = panels(
            "[[panel]]\ntab = [{ show = \"inbox\" }, { show = \"recent\" }]\n[[panel]]\ntab = [{ show = \"queue\" }]\n",
        )?;
        panels.show(&Source::Recent, left());

        assert_eq!(panels.move_tab_across(Direction::Next, left()), Ok(true));
        assert_eq!(panels.undo(left()), Ok(true));
        assert_eq!(panels.here().show, Source::Recent);

        Ok(())
    }

    #[test]
    fn a_reload_that_joins_two_panels_stays_on_the_same_tab() -> Result<(), String> {
        let mut panels = panels(
            "[[panel]]\ntab = [{ show = \"inbox\" }]\n[[panel]]\ntab = [{ show = \"queue\" }]\n",
        )?;
        panels.show(&Source::Inbox, left());
        panels.show(&Source::Queue, left());

        panels.adopt(
            Setup::parse("[[panel]]\ntab = [{ show = \"inbox\" }, { show = \"queue\" }]\n")?,
            left(),
        );

        assert_eq!(panels.here().show, Source::Queue);
        assert_eq!(panels.active_index(0), 1);

        Ok(())
    }

    #[test]
    fn a_restored_memory_opens_on_the_tab_it_was_left_on() -> Result<(), String> {
        let setup = "[[panel]]\ntab = [{ show = \"inbox\" }]\n[[panel]]\ntab = [{ show = \"team:eng\" }, { show = \"recent\" }]\n";
        let mut before = panels(setup)?;
        before.show(&Source::Recent, left());
        before.show(&Source::Inbox, left());
        let text = before.memory().to_text()?;
        let read = Memory::parse(&text).map_err(|error| error.to_string())?;

        let mut panels = Panels::default();
        panels.restore(
            Setup::parse(setup),
            read.memory,
            Timestamp::from_epoch(0),
            left(),
        );

        assert_eq!(panels.here().show, Source::Inbox);
        assert_eq!(panels.active_index(1), 1);
        assert!(panels.unsaved_memory().is_none());

        Ok(())
    }

    #[test]
    fn an_unreadable_setup_does_not_cost_the_memory() -> Result<(), SourceError> {
        let mine = source("team:eng")?;
        let place = Place {
            row: RowKey::Issue(IssueId::from_raw("x")),
            index: 3,
        };
        let mut memory = Memory::default();
        memory.places.insert(mine.clone(), place.clone());

        let mut panels = Panels::default();
        panels.restore(Err("bad".into()), memory, Timestamp::from_epoch(0), left());

        assert_eq!(panels.memory().places.get(&mine), Some(&place));

        Ok(())
    }

    #[test]
    fn a_failed_save_is_kept_and_retried_after_a_while() {
        let mut panels = Panels::default();
        let now = Timestamp::from_epoch(1_000);
        let later = Timestamp::from_epoch(1_000 + RETRY_AFTER);
        panels.focus(1, left());
        assert!(panels.memory_is_due(now));

        panels.memory_not_saved(now);
        panels.focus(2, left());

        assert!(!panels.memory_is_due(now));
        assert!(panels.unsaved_memory().is_some());
        assert!(panels.memory_is_due(later));

        panels.memory_saved(None);
        assert!(panels.unsaved_memory().is_none());
    }

    #[test]
    fn removing_a_tab_goes_to_the_last_one_visited_beside_it_or_else_the_next_panel(
    ) -> Result<(), String> {
        let setup = "[[panel]]\ntab = [{ show = \"inbox\" }, { show = \"recent\" }, { show = \"queue\" }]\n[[panel]]\ntab = [{ show = \"team:eng\" }]\n[[panel]]\ntab = [{ show = \"team:ops\" }]\n";

        for (visited, focused) in [
            (["team:eng", "queue", "inbox"].as_slice(), "queue"),
            (&["queue"], "inbox"),
            (&["queue", "team:ops", "inbox", "team:eng"], "team:ops"),
            (&["team:ops"], "team:eng"),
        ] {
            let mut panels = panels(setup)?;

            for text in visited {
                panels.show(&source(text).map_err(|error| error.to_string())?, left());
            }

            assert_eq!(panels.remove_tab(left()), Ok(()));
            assert_eq!(panels.here().show.to_string(), focused, "after {visited:?}");
        }

        Ok(())
    }
}
