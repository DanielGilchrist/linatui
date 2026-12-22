use std::collections::HashSet;

use serde::{Deserialize, Serialize};

use super::setup_text;
use super::source::{Query, Source};
use crate::api::{GroupBy, SortBy};
use crate::non_empty::NonEmpty;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Tab {
    pub show: Source,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub group: Option<GroupBy>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sort: Option<SortBy>,
}

pub struct Look<'a> {
    pub name: &'a mut Option<String>,
    pub group: &'a mut Option<GroupBy>,
    pub sort: &'a mut Option<SortBy>,
}

impl Tab {
    pub fn new(show: Source) -> Self {
        Self {
            show,
            name: None,
            group: None,
            sort: None,
        }
    }

    pub(super) fn look_mut(&mut self) -> Look<'_> {
        Look {
            name: &mut self.name,
            group: &mut self.group,
            sort: &mut self.sort,
        }
    }
}

pub type Panel = NonEmpty<Tab>;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Setup {
    panels: NonEmpty<Panel>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct SetupFile {
    #[serde(default, rename = "panel")]
    panels: Vec<PanelFile>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct PanelFile {
    #[serde(default, rename = "tab")]
    tabs: Vec<Tab>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Position {
    pub panel: usize,
    pub tab: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SetupRefusal {
    Unreadable(String),
    Temporary,
    OnlyTab,
    AlreadyThere,
    NoSuchTab,
}

impl Default for Setup {
    fn default() -> Self {
        let filter = |query| Tab::new(Source::Filter(query));
        let mut mine = NonEmpty::one(filter(Query::assigned_to_me()));
        mine.push(filter(Query::assigned_to_me_this_cycle()));

        let mut panels = NonEmpty::one(mine);
        panels.push(NonEmpty::one(Tab::new(Source::Queue)));
        panels.push(NonEmpty::one(Tab::new(Source::Inbox)));

        Self { panels }
    }
}

impl Setup {
    fn from_distinct(panels: Vec<Vec<Tab>>) -> Option<Self> {
        let panels = panels.into_iter().filter_map(NonEmpty::from_vec).collect();

        Some(Self {
            panels: NonEmpty::from_vec(panels)?,
        })
    }

    pub fn parse(text: &str) -> Result<Self, String> {
        let file: SetupFile = toml::from_str(text).map_err(|error| error.to_string())?;
        let panels: Vec<Vec<Tab>> = file.panels.into_iter().map(|panel| panel.tabs).collect();
        let mut known: HashSet<&Source> = HashSet::new();

        if let Some(repeated) = panels.iter().flatten().find(|tab| !known.insert(&tab.show)) {
            return Err(format!(
                "\"{}\" is listed more than once, each tab can only appear in one place",
                repeated.show
            ));
        }

        Ok(Self::from_distinct(panels).unwrap_or_default())
    }

    pub fn written_over(&self, text: &str) -> Result<String, String> {
        setup_text::write_over(self, text)
    }

    pub fn panels(&self) -> &NonEmpty<Panel> {
        &self.panels
    }

    pub fn tabs(&self) -> impl Iterator<Item = &Tab> {
        self.panels.iter().flat_map(NonEmpty::iter)
    }

    pub fn find(&self, source: &Source) -> Option<Position> {
        self.panels.iter().enumerate().find_map(|(panel, tabs)| {
            let tab = tabs.iter().position(|tab| tab.show == *source)?;

            Some(Position { panel, tab })
        })
    }

    pub(super) fn nearest_to<'a>(&'a self, wanted: &Source, before: &'a Setup) -> &'a Source {
        let was = before.find(wanted).unwrap_or(Position { panel: 0, tab: 0 });

        before
            .panels
            .iter()
            .enumerate()
            .flat_map(|(panel, tabs)| {
                tabs.iter()
                    .enumerate()
                    .map(move |(tab, kept)| (Position { panel, tab }, &kept.show))
            })
            .filter(|(_, source)| self.find(source).is_some())
            .min_by_key(|(at, _)| {
                (
                    at.panel.abs_diff(was.panel),
                    at.tab.abs_diff(was.tab),
                    at.panel < was.panel || at.tab < was.tab,
                )
            })
            .map_or_else(
                || &self.panels.get_or_last(was.panel).1.first().show,
                |(_, source)| source,
            )
    }

    fn panel_mut(&mut self, panel: usize) -> Result<&mut Panel, SetupRefusal> {
        self.panels.get_mut(panel).ok_or(SetupRefusal::NoSuchTab)
    }

    fn accept(&self, tab: &Tab) -> Result<(), SetupRefusal> {
        match self.find(&tab.show) {
            Some(_) => Err(SetupRefusal::AlreadyThere),
            None => Ok(()),
        }
    }

    pub(super) fn look_mut(&mut self, at: Position) -> Result<Look<'_>, SetupRefusal> {
        self.panel_mut(at.panel)?
            .get_mut(at.tab)
            .map(Tab::look_mut)
            .ok_or(SetupRefusal::NoSuchTab)
    }

    pub(super) fn add_tab(&mut self, panel: usize, tab: Tab) -> Result<(), SetupRefusal> {
        self.accept(&tab)?;
        self.panel_mut(panel)?.push(tab);

        Ok(())
    }

    pub(super) fn add_panel(&mut self, tab: Tab) -> Result<(), SetupRefusal> {
        self.accept(&tab)?;
        self.panels.push(NonEmpty::one(tab));

        Ok(())
    }

    pub(super) fn swap_tabs(
        &mut self,
        panel: usize,
        from: usize,
        to: usize,
    ) -> Result<(), SetupRefusal> {
        self.panel_mut(panel)?.swap(from, to);

        Ok(())
    }

    pub(super) fn swap_panels(&mut self, from: usize, to: usize) {
        self.panels.swap(from, to);
    }

    pub(super) fn without(&self, at: Position) -> Result<Self, SetupRefusal> {
        let mut panels = self.as_vecs();
        take(&mut panels, at)?;

        Self::from_distinct(panels).ok_or(SetupRefusal::OnlyTab)
    }

    pub(super) fn with_tab_moved(&self, at: Position, to: usize) -> Result<Self, SetupRefusal> {
        let mut panels = self.as_vecs();
        let tab = take(&mut panels, at)?;

        panels.get_mut(to).ok_or(SetupRefusal::NoSuchTab)?.push(tab);

        Self::from_distinct(panels).ok_or(SetupRefusal::OnlyTab)
    }

    fn as_vecs(&self) -> Vec<Vec<Tab>> {
        self.panels
            .iter()
            .map(|panel| panel.clone().into_vec())
            .collect()
    }
}

fn take(panels: &mut [Vec<Tab>], at: Position) -> Result<Tab, SetupRefusal> {
    panels
        .get_mut(at.panel)
        .filter(|tabs| at.tab < tabs.len())
        .map(|tabs| tabs.remove(at.tab))
        .ok_or(SetupRefusal::NoSuchTab)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shows(setup: &Setup) -> Vec<Vec<String>> {
        setup
            .panels()
            .iter()
            .map(|panel| panel.iter().map(|tab| tab.show.to_string()).collect())
            .collect()
    }

    #[test]
    fn a_setup_survives_a_round_trip_through_its_file() -> Result<(), String> {
        let mut setup = Setup::default();
        let look = setup
            .look_mut(Position { panel: 0, tab: 1 })
            .map_err(|refusal| format!("{refusal:?}"))?;
        *look.name = Some("This fortnight".into());
        *look.group = Some(GroupBy::Priority);

        assert_eq!(Setup::parse(&setup.written_over("")?)?, setup);

        Ok(())
    }

    #[test]
    fn an_empty_file_or_empty_panels_fall_back_to_the_default() {
        assert_eq!(Setup::parse(""), Ok(Setup::default()));
        assert_eq!(Setup::parse("[[panel]]\n"), Ok(Setup::default()));
    }

    #[test]
    fn a_bad_line_says_what_is_wrong_with_it() {
        let complaint = Setup::parse("[[panel]]\n[[panel.tab]]\nshow = \"colour:red\"\n");

        assert!(
            complaint
                .as_ref()
                .is_err_and(|error| error.contains("Unknown filter \"colour\"")),
            "got {complaint:?}"
        );
    }

    #[test]
    fn removing_a_panels_last_tab_removes_the_panel_but_never_the_last_panel() {
        let setup = Setup::default();
        let without_queue = setup.without(Position { panel: 1, tab: 0 });

        assert_eq!(
            without_queue.map(|setup| shows(&setup)),
            Ok(vec![
                vec!["assignee:me".into(), "assignee:me cycle:current".into()],
                vec!["inbox".into()],
            ])
        );

        let only = Setup {
            panels: NonEmpty::one(NonEmpty::one(Tab::new(Source::Inbox))),
        };

        assert_eq!(
            only.without(Position { panel: 0, tab: 0 }),
            Err(SetupRefusal::OnlyTab)
        );
    }

    #[test]
    fn a_position_that_is_not_there_is_refused_rather_than_taken_as_the_first() {
        let mut setup = Setup::default();

        assert_eq!(
            setup.without(Position { panel: 9, tab: 0 }),
            Err(SetupRefusal::NoSuchTab)
        );
        assert_eq!(
            setup.add_tab(9, Tab::new(Source::Recent)),
            Err(SetupRefusal::NoSuchTab)
        );
    }

    #[test]
    fn a_tab_listed_twice_is_named_in_the_complaint() {
        let twice = Setup::parse(
            "[[panel]]\ntab = [{ show = \"assignee:me\" }]\n[[panel]]\ntab = [{ show = \"assignee:ME\" }]\n",
        );

        assert!(
            twice
                .as_ref()
                .is_err_and(|error| error.contains("\"assignee:ME\" is listed more than once")),
            "got {twice:?}"
        );
    }

    #[test]
    fn the_same_filter_in_another_order_or_case_is_the_same_tab() {
        for other in ["team:ENG assignee:me", "assignee:me team:eng,Eng"] {
            let setup = Setup::parse(&format!(
                "[[panel]]\ntab = [{{ show = \"assignee:me team:eng\" }}, {{ show = \"{other}\" }}]\n"
            ));

            assert!(
                setup.is_err_and(|error| error.contains(&format!("\"{other}\" is listed"))),
                "{other}"
            );
        }
    }

    #[test]
    fn a_tab_already_in_the_setup_cannot_be_added_again() {
        let mut setup = Setup::default();

        assert_eq!(
            setup.add_panel(Tab::new(Source::Inbox)),
            Err(SetupRefusal::AlreadyThere)
        );
    }

    #[test]
    fn swapping_reaches_across_the_first_tab() {
        let mut setup = Setup::default();
        assert_eq!(setup.swap_tabs(0, 1, 0), Ok(()));
        setup.swap_panels(0, 2);

        assert_eq!(
            shows(&setup),
            vec![
                vec!["inbox".to_string()],
                vec!["queue".into()],
                vec!["assignee:me cycle:current".into(), "assignee:me".into()],
            ]
        );
    }
}
