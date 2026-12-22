use std::collections::{HashMap, HashSet};

use super::{beside, Panels, Place, RowKey, Source, Tab};
use crate::api::{GroupBy, IssueId, IssueSummary, NotificationItem, Order, ViewPreferences};
use crate::tui::display::arrange;
use crate::tui::focus::Direction;
use crate::tui::workspace::WorkspaceData;

const DEEPEST: usize = 10;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Progress {
    pub done: usize,
    pub total: usize,
}

impl Progress {
    fn finished(self) -> bool {
        self.done == self.total
    }
}

#[derive(Debug, Clone, Copy)]
pub struct IssueRow<'a> {
    pub issue: &'a IssueSummary,
    pub depth: usize,
    pub branch: Option<Branch>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Branch {
    pub progress: Progress,
    pub open: bool,
}

#[derive(Debug, Clone)]
pub enum Row<'a> {
    Heading {
        label: String,
        count: usize,
    },
    Issue(IssueRow<'a>),
    Notification {
        item: &'a NotificationItem,
        unread: bool,
    },
}

impl<'a> Row<'a> {
    pub fn issue(&self) -> Option<&'a IssueSummary> {
        match self {
            Row::Heading { .. } => None,
            Row::Issue(row) => Some(row.issue),
            Row::Notification { item, .. } => item.issue.as_ref(),
        }
    }

    pub fn is_selectable(&self) -> bool {
        match self {
            Row::Heading { .. } => false,
            Row::Issue(_) | Row::Notification { .. } => true,
        }
    }

    fn is(&self, key: &RowKey) -> bool {
        match (key, self) {
            (RowKey::Issue(id), _) => self.issue().is_some_and(|issue| issue.id == *id),
            (RowKey::Notification(grouping), Row::Notification { item, .. }) => {
                item.issue.is_none() && item.grouping_key == *grouping
            }
            (RowKey::Notification(_), Row::Heading { .. } | Row::Issue(_)) => false,
        }
    }

    pub fn key(&self) -> Option<RowKey> {
        match self {
            Row::Heading { .. } => None,
            Row::Issue(row) => Some(RowKey::Issue(row.issue.id.clone())),
            Row::Notification { item, .. } => Some(notification_key(item)),
        }
    }
}

fn notification_key(item: &NotificationItem) -> RowKey {
    match &item.issue {
        Some(issue) => RowKey::Issue(issue.id.clone()),
        None => RowKey::Notification(item.grouping_key.clone()),
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Finished {
    Always,
    Shown,
    Hidden(usize),
}

impl Finished {
    fn is_listed(self) -> bool {
        match self {
            Finished::Always | Finished::Shown => true,
            Finished::Hidden(_) => false,
        }
    }

    fn having_hidden(self, count: usize) -> Self {
        match self {
            Finished::Always | Finished::Shown => self,
            Finished::Hidden(_) => Finished::Hidden(count),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Limit {
    Group,
    Queue,
}

#[derive(Debug)]
pub struct Listing<'a> {
    pub rows: Vec<Row<'a>>,
    pub finished: Finished,
}

impl<'a> Listing<'a> {
    pub fn hidden(&self) -> usize {
        match self.finished {
            Finished::Always | Finished::Shown => 0,
            Finished::Hidden(count) => count,
        }
    }

    pub fn selectable(&self) -> usize {
        self.rows.iter().filter(|row| row.is_selectable()).count()
    }

    pub fn ordinal(&self, index: usize) -> usize {
        self.rows
            .iter()
            .take(index + 1)
            .filter(|row| row.is_selectable())
            .count()
    }

    pub fn locate(&self, panels: &Panels, source: &Source) -> Option<usize> {
        let place = panels.memory().places.get(source);

        if let Some(at) = place.and_then(|place| self.position(&place.row)) {
            return Some(at);
        }

        let near = place
            .map_or(0, |place| place.index)
            .min(self.rows.len().checked_sub(1)?);

        (near..self.rows.len())
            .chain((0..near).rev())
            .find(|&index| self.rows.get(index).is_some_and(Row::is_selectable))
    }

    pub fn position(&self, key: &RowKey) -> Option<usize> {
        self.rows.iter().position(|row| row.is(key))
    }

    pub(crate) fn place_at(&self, index: usize) -> Option<Place> {
        let row = self.key_at(index)?;

        Some(Place { row, index })
    }

    pub(crate) fn issues_to_swap(
        &self,
        at: usize,
        direction: Direction,
    ) -> Result<(&'a IssueId, &'a IssueId), Limit> {
        let issue_at = |index: usize| match self.rows.get(index)? {
            Row::Issue(row) => Some(&row.issue.id),
            Row::Heading { .. } | Row::Notification { .. } => None,
        };

        let moving = issue_at(at).ok_or(Limit::Queue)?;

        if let Some(past) = beside(at, self.rows.len(), direction).and_then(issue_at) {
            return Ok((moving, past));
        }

        let more_follow = match direction {
            Direction::Prev => (0..at).any(|index| issue_at(index).is_some()),
            Direction::Next => (at + 1..self.rows.len()).any(|index| issue_at(index).is_some()),
        };

        Err(if more_follow {
            Limit::Group
        } else {
            Limit::Queue
        })
    }

    pub(super) fn place_of(&self, key: &RowKey) -> Option<Place> {
        self.place_at(self.position(key)?)
    }

    pub fn key_at(&self, index: usize) -> Option<RowKey> {
        self.rows.get(index).and_then(Row::key)
    }
}

pub fn listing<'a>(workspace: &'a WorkspaceData, tab: &Tab) -> Listing<'a> {
    let source = &tab.show;
    let chosen = if workspace.panels.shows_closed(source) {
        Finished::Shown
    } else {
        Finished::Hidden(0)
    };

    match source {
        Source::Inbox => Listing {
            rows: inbox_rows(workspace),
            finished: Finished::Always,
        },
        Source::Tree(_) => tree_listing(workspace, source, chosen),
        Source::Queue | Source::View(_) => flat_listing(workspace, tab, chosen),
        Source::Recent | Source::Search(_) => flat_listing(workspace, tab, Finished::Always),
        Source::Filter(query) if query.filter().chooses_states() => {
            flat_listing(workspace, tab, Finished::Always)
        }
        Source::Filter(_) => flat_listing(workspace, tab, chosen),
    }
}

pub fn default_grouping(workspace: &WorkspaceData, source: &Source) -> GroupBy {
    match source {
        Source::View(_) => view_preferences(workspace, source).grouping,
        Source::Filter(_) => GroupBy::Status,
        Source::Inbox | Source::Queue | Source::Recent | Source::Tree(_) | Source::Search(_) => {
            GroupBy::None
        }
    }
}

pub fn default_order(workspace: &WorkspaceData, source: &Source) -> Order {
    match source {
        Source::View(_) => view_preferences(workspace, source).ordering,
        Source::Filter(_)
        | Source::Inbox
        | Source::Queue
        | Source::Recent
        | Source::Tree(_)
        | Source::Search(_) => Order::Listed,
    }
}

pub(crate) fn order_of(workspace: &WorkspaceData, tab: &Tab) -> Order {
    tab.sort
        .map_or_else(|| default_order(workspace, &tab.show), Order::from)
}

fn view_preferences(workspace: &WorkspaceData, source: &Source) -> ViewPreferences {
    workspace
        .view_for(source)
        .and_then(|view| workspace.view_preferences.get(&view.id))
        .copied()
        .unwrap_or_default()
}

fn flat_listing<'a>(workspace: &'a WorkspaceData, tab: &Tab, finished: Finished) -> Listing<'a> {
    let issues = workspace.issues_in(&tab.show);
    let group = tab
        .group
        .unwrap_or_else(|| default_grouping(workspace, &tab.show));
    let order = order_of(workspace, tab);
    let wanted =
        |issue: &&IssueSummary| finished.is_listed() || !issue.state.state_type.is_closed();
    let mut rows = Vec::new();

    for group in arrange(issues, group, order) {
        let members: Vec<&IssueSummary> = group
            .indices
            .iter()
            .filter_map(|&index| issues.get(index))
            .filter(wanted)
            .collect();

        if members.is_empty() {
            continue;
        }

        if let Some(label) = group.label {
            rows.push(Row::Heading {
                label,
                count: members.len(),
            });
        }

        rows.extend(members.into_iter().map(|issue| {
            Row::Issue(IssueRow {
                issue,
                depth: 0,
                branch: None,
            })
        }));
    }

    Listing {
        finished: finished.having_hidden(issues.iter().filter(|issue| !wanted(issue)).count()),
        rows,
    }
}

fn inbox_rows(workspace: &WorkspaceData) -> Vec<Row<'_>> {
    let items = workspace.inbox.items();
    let mut newest_first: Vec<&NotificationItem> = items.iter().collect();
    newest_first.sort_by_key(|item| std::cmp::Reverse(item.created_at));

    let unread = workspace.unread();
    let mut shown: HashSet<RowKey> = HashSet::new();

    newest_first.retain(|item| shown.insert(notification_key(item)));
    newest_first.sort_by_key(|item| !unread.contains(&item.target_ref()));

    newest_first
        .into_iter()
        .map(|item| Row::Notification {
            unread: unread.contains(&item.target_ref()),
            item,
        })
        .collect()
}

struct Tree<'a> {
    children: HashMap<&'a IssueId, Vec<&'a IssueSummary>>,
    folded: &'a HashSet<IssueId>,
    all: bool,
    hidden: usize,
}

fn tree_listing<'a>(
    workspace: &'a WorkspaceData,
    source: &Source,
    finished: Finished,
) -> Listing<'a> {
    let issues = workspace.issues_in(source);
    let root = workspace.root_of(source);
    let show_root = issues.is_empty() || workspace.panels.is_temporary(source);
    let ids: HashSet<&IssueId> = issues.iter().map(|issue| &issue.id).collect();
    let mut children: HashMap<&IssueId, Vec<&IssueSummary>> = HashMap::new();
    let mut top: Vec<&IssueSummary> = Vec::new();

    for issue in issues {
        match &issue.parent {
            Some(parent) if ids.contains(&parent.id) => {
                children.entry(&parent.id).or_default().push(issue);
            }
            _ => top.push(issue),
        }
    }

    let mut tree = Tree {
        children,
        folded: &workspace.panels.memory().folded,
        all: finished.is_listed(),
        hidden: 0,
    };
    let mut rows = Vec::new();

    match root.filter(|_| show_root) {
        Some(root) if top.is_empty() => rows.push(Row::Issue(IssueRow {
            issue: root,
            depth: 0,
            branch: None,
        })),
        Some(root) => {
            let progress = top
                .iter()
                .map(|issue| tree.leaves(issue, 0))
                .fold(Progress { done: 0, total: 0 }, add);
            let open = !tree.folded.contains(&root.id);

            rows.push(Row::Issue(IssueRow {
                issue: root,
                depth: 0,
                branch: Some(Branch { progress, open }),
            }));

            if open {
                tree.push(top, 1, &mut rows);
            }
        }
        None => tree.push(top, 0, &mut rows),
    }

    Listing {
        rows,
        finished: finished.having_hidden(tree.hidden),
    }
}

pub(super) fn ancestors(
    workspace: &WorkspaceData,
    source: &Source,
    issue: &IssueId,
) -> Vec<IssueId> {
    let parent_of = |id: &IssueId| {
        workspace
            .issues_in(source)
            .iter()
            .find(|issue| issue.id == *id)?
            .parent
            .as_ref()
            .map(|parent| parent.id.clone())
    };
    let mut above: Vec<IssueId> = Vec::new();
    let mut next = parent_of(issue);

    while let Some(id) = next.filter(|id| !above.contains(id)) {
        next = parent_of(&id);
        above.push(id);
    }

    if let Some(root) = workspace.root_of(source) {
        if !above.contains(&root.id) {
            above.push(root.id.clone());
        }
    }

    above.reverse();

    above
}

fn add(a: Progress, b: Progress) -> Progress {
    Progress {
        done: a.done + b.done,
        total: a.total + b.total,
    }
}

impl<'a> Tree<'a> {
    fn children_of(&self, issue: &IssueSummary) -> Vec<&'a IssueSummary> {
        self.children.get(&issue.id).cloned().unwrap_or_default()
    }

    fn leaves(&self, issue: &IssueSummary, depth: usize) -> Progress {
        let children = self.children_of(issue);

        if children.is_empty() || depth >= DEEPEST {
            return Progress {
                done: usize::from(issue.state.state_type.is_closed()),
                total: 1,
            };
        }

        children
            .into_iter()
            .map(|child| self.leaves(child, depth + 1))
            .fold(Progress { done: 0, total: 0 }, add)
    }

    fn push(&mut self, mut issues: Vec<&'a IssueSummary>, depth: usize, rows: &mut Vec<Row<'a>>) {
        if depth > DEEPEST {
            return;
        }

        issues.sort_by_key(|issue| (self.leaves(issue, 0).finished(), issue.priority.rank()));

        for issue in issues {
            let children = self.children_of(issue);
            let progress = self.leaves(issue, 0);
            let closed = issue.state.state_type.is_closed();

            if closed && progress.finished() && !self.all {
                self.hidden += 1;
                continue;
            }

            let branch = (!children.is_empty()).then(|| Branch {
                progress,
                open: self.folded.contains(&issue.id) == progress.finished(),
            });

            rows.push(Row::Issue(IssueRow {
                issue,
                depth,
                branch,
            }));

            if branch.is_some_and(|branch| branch.open) {
                self.push(children, depth + 1, rows);
            }
        }
    }
}
