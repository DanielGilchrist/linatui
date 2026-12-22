use std::collections::HashSet;

use super::{listing, Row, RowKey, Source, Tab};
use crate::api::display_title;
use crate::api::{IssueSummary, Priority};
use crate::tui::workspace::WorkspaceData;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Arrival {
    pub source: Source,
    pub row: RowKey,
    pub text: String,
    urgency: u8,
}

pub fn is_new(workspace: &WorkspaceData, issue: &IssueSummary) -> bool {
    !issue.state.state_type.is_closed() && !workspace.panels.memory().has_seen(&issue.id)
}

fn new_issues<'a>(
    workspace: &'a WorkspaceData,
    source: &Source,
) -> impl Iterator<Item = &'a IssueSummary> {
    let tracked = source.is_feed_of_issues() && workspace.panels.memory().knows(source);

    workspace
        .issues_in(source)
        .iter()
        .filter(move |issue| tracked && is_new(workspace, issue))
}

pub fn unseen(workspace: &WorkspaceData, source: &Source) -> usize {
    match source {
        Source::Inbox => listing(workspace, &Tab::new(Source::Inbox))
            .rows
            .iter()
            .filter(|row| matches!(row, Row::Notification { unread: true, .. }))
            .count(),
        _ => new_issues(workspace, source).count(),
    }
}

pub fn arrivals(workspace: &WorkspaceData) -> Vec<Arrival> {
    let mut found: Vec<Arrival> = Vec::new();
    let mut noted: HashSet<RowKey> = HashSet::new();

    for tab in workspace.panels.setup().tabs() {
        let name = workspace.title_of(tab);
        let mut note = |row: RowKey, what: String, urgency: u8| {
            if noted.insert(row.clone()) {
                found.push(Arrival {
                    source: tab.show.clone(),
                    row,
                    text: format!("{name}: {what}"),
                    urgency,
                });
            }
        };

        if tab.show == Source::Inbox {
            for row in listing(workspace, tab).rows {
                if let (Some(key), Row::Notification { item, unread: true }) = (row.key(), &row) {
                    note(
                        key,
                        format!("{} {}", item.what, item.title),
                        Priority::None.rank(),
                    );
                }
            }
        } else {
            for issue in new_issues(workspace, &tab.show) {
                let title = display_title(issue.title.as_deref());

                note(
                    RowKey::Issue(issue.id.clone()),
                    format!("{} {title}", issue.identifier),
                    issue.priority.rank(),
                );
            }
        }
    }

    found.sort_by_key(|arrival| arrival.urgency);

    found
}
