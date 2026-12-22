use serde::{Deserialize, Serialize};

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

impl Tab {
    pub fn new(show: Source) -> Self {
        Self {
            show,
            name: None,
            group: None,
            sort: None,
        }
    }
}

pub type Panel = NonEmpty<Tab>;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Setup {
    panels: NonEmpty<Panel>,
}

#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct SetupFile {
    #[serde(default, rename = "panel")]
    panels: Vec<PanelFile>,
}

#[derive(Debug, Serialize, Deserialize)]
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

impl Default for Setup {
    fn default() -> Self {
        let filter = |text: &str| Query::parse(text).ok().map(Source::Filter).map(Tab::new);
        let mine = ["assignee:me", "assignee:me cycle:current"]
            .into_iter()
            .filter_map(filter)
            .collect();
        let queue = NonEmpty::one(Tab::new(Source::Queue));
        let inbox = NonEmpty::one(Tab::new(Source::Inbox));

        let mut panels = NonEmpty::one(NonEmpty::from_vec(mine).unwrap_or(queue.clone()));
        panels.push(queue);
        panels.push(inbox);

        Self { panels }
    }
}

impl Setup {
    pub fn from_panels(panels: Vec<Vec<Tab>>) -> Option<Self> {
        let panels = panels.into_iter().filter_map(NonEmpty::from_vec).collect();

        Some(Self {
            panels: NonEmpty::from_vec(panels)?,
        })
    }

    pub fn parse(text: &str) -> Result<Self, String> {
        let file: SetupFile = toml::from_str(text).map_err(|error| error.to_string())?;
        let panels = file.panels.into_iter().map(|panel| panel.tabs).collect();

        Ok(Self::from_panels(panels).unwrap_or_default())
    }

    pub fn to_text(&self) -> Result<String, String> {
        let file = SetupFile {
            panels: self
                .panels
                .iter()
                .map(|panel| PanelFile {
                    tabs: panel.iter().cloned().collect(),
                })
                .collect(),
        };

        toml::to_string_pretty(&file).map_err(|error| error.to_string())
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

    pub fn tab_mut(&mut self, at: Position) -> &mut Tab {
        self.panels.at_mut(at.panel).at_mut(at.tab)
    }

    pub fn add_tab(&mut self, panel: usize, tab: Tab) {
        self.panels.at_mut(panel).push(tab);
    }

    pub fn add_panel(&mut self, tab: Tab) {
        self.panels.push(NonEmpty::one(tab));
    }

    pub fn swap_tabs(&mut self, panel: usize, from: usize, to: usize) {
        self.panels.at_mut(panel).swap(from, to);
    }

    pub fn swap_panels(&mut self, from: usize, to: usize) {
        self.panels.swap(from, to);
    }

    pub fn without(&self, at: Position) -> Option<Self> {
        let mut panels = self.as_vecs();

        take(&mut panels, at)?;

        Self::from_panels(panels)
    }

    pub fn with_tab_moved(&self, at: Position, to: usize) -> Option<Self> {
        let mut panels = self.as_vecs();
        let tab = take(&mut panels, at)?;

        panels.get_mut(to)?.push(tab);

        Self::from_panels(panels)
    }

    fn as_vecs(&self) -> Vec<Vec<Tab>> {
        self.panels
            .iter()
            .map(|panel| panel.clone().into_vec())
            .collect()
    }
}

fn take(panels: &mut [Vec<Tab>], at: Position) -> Option<Tab> {
    let tabs = panels.get_mut(at.panel)?;

    (at.tab < tabs.len()).then(|| tabs.remove(at.tab))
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
        let tab = setup.tab_mut(Position { panel: 0, tab: 1 });
        tab.name = Some("This fortnight".into());
        tab.group = Some(GroupBy::Priority);

        assert_eq!(Setup::parse(&setup.to_text()?)?, setup);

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
            without_queue.as_ref().map(shows),
            Some(vec![
                vec!["assignee:me".into(), "assignee:me cycle:current".into()],
                vec!["inbox".into()],
            ])
        );

        let only = Setup::from_panels(vec![vec![Tab::new(Source::Inbox)]]);

        assert_eq!(
            only.and_then(|only| only.without(Position { panel: 0, tab: 0 })),
            None
        );
    }

    #[test]
    fn swapping_reaches_across_the_first_tab() {
        let mut setup = Setup::default();
        setup.swap_tabs(0, 1, 0);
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
