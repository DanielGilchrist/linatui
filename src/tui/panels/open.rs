use super::{Source, Tab};
use crate::api::display_title;
use crate::api::{Team, FILTER_KEYS};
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
    pub kind: String,
}

pub struct OpenPicker {
    pub placement: Placement,
    pub query: String,
    pub at: usize,
    pub found: Vec<Candidate>,
    pub note: Option<String>,
}

impl OpenPicker {
    pub fn new(workspace: &WorkspaceData, placement: Placement) -> Self {
        let mut picker = Self {
            placement,
            query: String::new(),
            at: 0,
            found: Vec::new(),
            note: None,
        };
        picker.search(workspace);

        picker
    }

    pub fn search(&mut self, workspace: &WorkspaceData) {
        self.at = 0;
        self.found = candidates(workspace, &self.query);
        self.note = note(&self.query);
    }

    pub fn selected(&self) -> Option<&Candidate> {
        self.found.get(self.at)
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

fn candidates(workspace: &WorkspaceData, query: &str) -> Vec<Candidate> {
    let query = query.trim();

    if let Ok(source) = Source::parse(query) {
        return vec![Candidate {
            name: workspace.title_of(&Tab::new(source.clone())),
            kind: kind_of(&source).to_string(),
            source,
        }];
    }

    let mut all: Vec<Candidate> = Vec::new();
    let mut offer = |text: &str, name: String, kind: &str| {
        if let Ok(source) = Source::parse(text) {
            if !all.iter().any(|candidate| candidate.source == source) {
                all.push(Candidate {
                    source,
                    name,
                    kind: kind.to_string(),
                });
            }
        }
    };

    offer("inbox", "Inbox".into(), "notifications");
    offer("queue", "Queue".into(), "tickets you pick with space");
    offer("recent", "Recently viewed".into(), "tickets you opened");
    offer("assignee:me", "Assigned".into(), "filter");
    offer("assignee:me cycle:current", "My cycle".into(), "filter");
    offer("assignee:me type:started", "In progress".into(), "filter");

    for view in workspace.views() {
        let source = Source::View(super::ViewHandle::of(view));
        offer(&source.to_string(), view.name.clone(), "view");
    }

    for parent in workspace.parents() {
        let title = display_title(parent.title.as_deref());
        offer(
            &parent.identifier,
            format!("{} {title}", parent.identifier),
            "sub-issues",
        );
    }

    for team in workspace.teams.value().into_iter().flatten() {
        for (filter, name) in team_filters(team) {
            offer(&filter, name, "team");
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
            source: Source::Search(query.to_string()),
            name: format!("Search every ticket for \"{query}\""),
            kind: "search".into(),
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
