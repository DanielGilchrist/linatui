use super::{beside, Query, Source, Tab, ViewHandle};
use crate::api::{display_title, IssueNumber, Team, FILTER_KEYS};
use crate::tui::focus::Direction;
use crate::tui::workspace::WorkspaceData;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Placement {
    Peek,
    Tab,
    Panel,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Candidate {
    pub source: Source,
    pub name: String,
    pub kind: &'static str,
}

pub struct OpenPicker {
    pub placement: Placement,
    query: String,
    picked: Option<Source>,
}

impl OpenPicker {
    pub fn new(placement: Placement) -> Self {
        Self {
            placement,
            query: String::new(),
            picked: None,
        }
    }

    pub fn query(&self) -> &str {
        &self.query
    }

    pub fn insert(&mut self, c: char) {
        self.query.push(c);
        self.picked = None;
    }

    pub fn erase(&mut self) {
        self.query.pop();
        self.picked = None;
    }

    pub fn found(&self, workspace: &WorkspaceData) -> Vec<Candidate> {
        candidates(workspace, &self.query)
    }

    pub fn note(&self) -> Option<String> {
        note(&self.query)
    }

    pub fn position(&self, found: &[Candidate]) -> usize {
        found
            .iter()
            .position(|candidate| Some(&candidate.source) == self.picked.as_ref())
            .unwrap_or(0)
    }

    pub fn selected(&self, workspace: &WorkspaceData) -> Option<Candidate> {
        let found = self.found(workspace);
        let at = self.position(&found);

        found.into_iter().nth(at)
    }

    pub fn step(&mut self, workspace: &WorkspaceData, direction: Direction) {
        let found = self.found(workspace);
        let to = beside(self.position(&found), found.len(), direction);

        if let Some(candidate) = to.and_then(|to| found.into_iter().nth(to)) {
            self.picked = Some(candidate.source);
        }
    }
}

fn note(query: &str) -> Option<String> {
    if query.trim().is_empty() {
        let keys: Vec<String> = FILTER_KEYS.iter().map(|key| format!("{key}:")).collect();

        return Some(format!("or a filter: {}", keys.join(" ")));
    }

    Source::parse(query)
        .err()
        .filter(|_| query.contains(':'))
        .map(|error| error.to_string())
}

fn team_filters(team: &Team) -> impl Iterator<Item = (String, String)> + '_ {
    let modes = [
        ("active", Some("unstarted,started")),
        ("triage", team.triage_enabled.then_some("triage")),
        ("backlog", Some("backlog")),
        ("open", Some("triage,backlog,unstarted,started")),
    ];

    modes.into_iter().filter_map(|(mode, types)| {
        Some((
            format!("team:{} type:{}", team.key.to_lowercase(), types?),
            format!("{} {mode}", team.name),
        ))
    })
}

impl Candidate {
    fn of(workspace: &WorkspaceData, source: Source) -> Self {
        Self {
            name: workspace.title_of(&Tab::new(source.clone())),
            kind: kind_of(&source),
            source,
        }
    }
}

fn candidates(workspace: &WorkspaceData, query: &str) -> Vec<Candidate> {
    let query = query.trim();

    if let Ok(source) = Source::parse(query) {
        return vec![Candidate::of(workspace, source)];
    }

    let mut all: Vec<Candidate> = Vec::new();
    let mut offer = |candidate: Candidate| {
        if !all.iter().any(|known| known.source == candidate.source) {
            all.push(candidate);
        }
    };

    for source in [
        Source::Inbox,
        Source::Queue,
        Source::Recent,
        Source::Filter(Query::assigned_to_me()),
        Source::Filter(Query::assigned_to_me_this_cycle()),
    ] {
        offer(Candidate::of(workspace, source));
    }

    if let Ok(source) = Source::parse("assignee:me type:started") {
        offer(Candidate {
            name: "In progress".into(),
            ..Candidate::of(workspace, source)
        });
    }

    for view in workspace.views() {
        let source = Source::View(ViewHandle::of(view));
        offer(Candidate::of(workspace, source));
    }

    for parent in workspace.parents() {
        if let Some(number) = IssueNumber::parse(&parent.identifier) {
            let title = display_title(parent.title.as_deref());

            offer(Candidate {
                source: Source::Tree(number),
                name: format!("{} {title}", parent.identifier),
                kind: "sub-issues",
            });
        }
    }

    for team in workspace.teams.value().into_iter().flatten() {
        for (filter, name) in team_filters(team) {
            if let Ok(source) = Source::parse(&filter) {
                offer(Candidate {
                    source,
                    name,
                    kind: "team",
                });
            }
        }
    }

    let words: Vec<String> = query
        .to_lowercase()
        .split_whitespace()
        .map(str::to_string)
        .collect();

    all.retain(|candidate| {
        let text = format!("{} {}", candidate.name, candidate.kind).to_lowercase();

        words.iter().all(|word| text.contains(word))
    });

    if !query.is_empty() && !query.contains(':') {
        all.push(Candidate {
            name: format!("Search every ticket for \"{query}\""),
            ..Candidate::of(workspace, Source::Search(query.to_string()))
        });
    }

    all
}

fn kind_of(source: &Source) -> &'static str {
    match source {
        Source::Inbox => "notifications",
        Source::Queue => "tickets you pick with space",
        Source::Recent => "tickets you opened",
        Source::View(_) => "view",
        Source::Tree(_) => "ticket",
        Source::Search(_) => "search",
        Source::Filter(_) => "filter",
    }
}
