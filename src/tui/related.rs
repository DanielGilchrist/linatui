use crate::api::{IssueDetail, IssueId, IssueSummary, PullRequest, PullRequestState, WebUrl};
use crate::tui::app::Spot;
use crate::tui::workspace::WorkspaceData;

#[derive(Debug, Clone, Copy)]
pub enum Relative<'a> {
    Ticket(&'a IssueSummary),
    Pull(&'a PullRequest),
    Description(&'a PullRequest),
}

impl<'a> Relative<'a> {
    pub fn ticket(self) -> Option<&'a IssueSummary> {
        match self {
            Relative::Ticket(issue) => Some(issue),
            Relative::Pull(_) | Relative::Description(_) => None,
        }
    }

    pub fn spot(self) -> Spot {
        match self {
            Relative::Ticket(issue) => Spot::Ticket(issue.id.clone()),
            Relative::Pull(pull) => Spot::Pull(pull.url.clone()),
            Relative::Description(pull) => Spot::Description(pull.url.clone()),
        }
    }

    pub fn name(self) -> String {
        match self {
            Relative::Ticket(issue) => issue.identifier.clone(),
            Relative::Pull(pull) => pull.name(),
            Relative::Description(pull) => format!("{} description", pull.name()),
        }
    }

    pub fn link_name(self) -> String {
        match self {
            Relative::Ticket(issue) => issue.identifier.clone(),
            Relative::Pull(pull) | Relative::Description(pull) => pull.name(),
        }
    }

    pub fn url(self) -> Option<WebUrl> {
        match self {
            Relative::Ticket(issue) => WebUrl::parse(&issue.url),
            Relative::Pull(pull) | Relative::Description(pull) => Some(pull.url.clone()),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Relation {
    SubIssue,
    Parent,
    Mention,
}

impl Relation {
    pub fn joint(self) -> &'static str {
        match self {
            Relation::SubIssue => " › ",
            Relation::Parent => " · part of ",
            Relation::Mention => " · mentions ",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Opening {
    Beside,
    Through(Relation),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Position {
    pub at: usize,
    pub of: usize,
}

pub struct Alongside<'a> {
    pub before: Vec<&'a IssueSummary>,
    pub open: &'a IssueSummary,
    pub after: Vec<&'a IssueSummary>,
}

impl<'a> Alongside<'a> {
    fn of(parent: &'a IssueDetail, open: &IssueId) -> Option<Self> {
        let mut before = in_order(parent);
        let at = before.iter().position(|child| child.id == *open)?;
        let mut rest = before.split_off(at).into_iter();
        let open = rest.next()?;
        let after: Vec<_> = rest.collect();

        (!before.is_empty() || !after.is_empty()).then_some(Self {
            before,
            open,
            after,
        })
    }

    pub fn position(&self) -> Position {
        Position {
            at: self.before.len() + 1,
            of: self.before.len() + 1 + self.after.len(),
        }
    }

    pub fn others(&self) -> impl Iterator<Item = &'a IssueSummary> + '_ {
        self.before.iter().chain(&self.after).copied()
    }
}

pub struct Related<'a> {
    pub sub_issues: Vec<&'a IssueSummary>,
    pub pulls: Vec<&'a PullRequest>,
    pub parent: Option<&'a IssueSummary>,
    pub alongside: Option<Alongside<'a>>,
    pub mentions: Vec<&'a IssueSummary>,
}

impl<'a> Related<'a> {
    pub fn of(
        workspace: &'a WorkspaceData,
        detail: &'a IssueDetail,
        opened_from: Option<&IssueId>,
    ) -> Self {
        let alongside = detail
            .parent
            .as_ref()
            .filter(|parent| opened_from == Some(&parent.id))
            .and_then(|parent| workspace.known_detail(&parent.id))
            .and_then(|parent| Alongside::of(parent, &detail.id));
        let mut mentions = mentions(workspace, detail);
        mentions.retain(|issue| {
            alongside
                .iter()
                .flat_map(Alongside::others)
                .all(|other| other.id != issue.id)
        });

        Self {
            sub_issues: in_order(detail),
            pulls: pulls(detail),
            parent: detail.parent.as_ref(),
            alongside,
            mentions,
        }
    }

    pub fn iter(&self) -> impl Iterator<Item = Relative<'a>> + '_ {
        let sub_issues = self.sub_issues.iter().copied().map(Relative::Ticket);
        let pulls = self.pulls.iter().copied().map(Relative::Pull);
        let around = self
            .parent
            .into_iter()
            .chain(self.alongside.iter().flat_map(Alongside::others))
            .chain(self.mentions.iter().copied())
            .map(Relative::Ticket);

        sub_issues.chain(pulls).chain(around)
    }

    pub fn opening(&self, issue: &IssueSummary) -> Opening {
        let is_it = |other: &IssueSummary| other.id == issue.id;

        if self.sub_issues.iter().any(|child| is_it(child)) {
            Opening::Through(Relation::SubIssue)
        } else if self.parent.is_some_and(is_it) {
            Opening::Through(Relation::Parent)
        } else if self.alongside.iter().flat_map(Alongside::others).any(is_it) {
            Opening::Beside
        } else {
            Opening::Through(Relation::Mention)
        }
    }

    pub fn is_empty(&self) -> bool {
        self.iter().next().is_none()
    }
}

fn in_order(detail: &IssueDetail) -> Vec<&IssueSummary> {
    let mut children: Vec<&IssueSummary> = detail.children.iter().collect();
    children.sort_by_key(|child| {
        let mine = child.assignee.as_ref().is_some_and(|user| user.is_me);

        (
            child.state.state_type.is_closed(),
            !mine,
            child.priority.rank(),
        )
    });

    children
}

fn pulls(detail: &IssueDetail) -> Vec<&PullRequest> {
    let mut found: Vec<&PullRequest> = Vec::new();

    for pull in &detail.pull_requests {
        if !found.iter().any(|known| known.url == pull.url) {
            found.push(pull);
        }
    }

    found.sort_by_key(|pull| match pull.state {
        Some(PullRequestState::Open | PullRequestState::Draft) | None => 0,
        Some(PullRequestState::Merged) => 1,
        Some(PullRequestState::Closed) => 2,
    });

    found
}

fn mentions<'a>(workspace: &'a WorkspaceData, detail: &'a IssueDetail) -> Vec<&'a IssueSummary> {
    let mut found: Vec<&IssueSummary> = Vec::new();
    let words = detail
        .description
        .as_deref()
        .unwrap_or_default()
        .split(|c: char| !(c.is_ascii_alphanumeric() || c == '-'))
        .filter(|word| word.contains('-') && *word != detail.identifier);

    for word in words {
        let is_listed = detail
            .family()
            .chain(found.iter().copied())
            .any(|issue| issue.identifier == word);

        if !is_listed {
            found.extend(
                workspace
                    .known_issues()
                    .find(|issue| issue.identifier == word),
            );
        }
    }

    found
}
