use std::collections::{HashMap, HashSet};

use serde::{Deserialize, Serialize};

use super::setup::Setup;
use super::source::Source;
use crate::api::{IssueId, IssueSummary, Timestamp};

const SEEN_FOR: i64 = 30 * 24 * 60 * 60;
const FINISHED_FOR: i64 = 7 * 24 * 60 * 60;

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum RowKey {
    Issue(IssueId),
    Notification(String),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Place {
    pub row: RowKey,
    pub index: usize,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Memory {
    pub panel: usize,
    pub open: HashSet<Source>,
    pub places: HashMap<Source, Place>,
    pub queue: Vec<IssueSummary>,
    pub folded: HashSet<IssueId>,
    known: HashSet<Source>,
    seen: HashMap<IssueId, Timestamp>,
}

impl Memory {
    pub fn is_queued(&self, id: &IssueId) -> bool {
        self.queue.iter().any(|issue| issue.id == *id)
    }

    pub fn has_seen(&self, id: &IssueId) -> bool {
        self.seen.contains_key(id)
    }

    pub fn knows(&self, source: &Source) -> bool {
        self.known.contains(source)
    }

    pub fn see(&mut self, id: IssueId, now: Timestamp) -> bool {
        self.seen.insert(id, now).is_none()
    }

    pub fn note_present(
        &mut self,
        source: &Source,
        present: &[IssueId],
        complete: bool,
        now: Timestamp,
    ) {
        let baseline = self.known.insert(source.clone()) || !complete;

        for id in present {
            if baseline || self.seen.contains_key(id) {
                self.seen.insert(id.clone(), now);
            }
        }
    }

    pub fn forget_old(&mut self, now: Timestamp) {
        self.seen
            .retain(|_, last_present| now.seconds_since(*last_present) < SEEN_FOR);
        self.queue.retain(|issue| {
            !issue.state.state_type.is_closed()
                || now.seconds_since(issue.updated_at) < FINISHED_FOR
        });
    }

    pub fn forget_others(&mut self, setup: &Setup) {
        let kept = |source: &Source| setup.find(source).is_some();

        self.open.retain(kept);
        self.places.retain(|source, _| kept(source));
        self.known.retain(kept);
    }

    pub fn refresh_queued(&mut self, issues: &[IssueSummary]) -> bool {
        let mut changed = false;

        for queued in &mut self.queue {
            let newer = issues.iter().find(|issue| {
                issue.id == queued.id && issue.updated_at >= queued.updated_at && *issue != queued
            });

            if let Some(newer) = newer {
                *queued = newer.clone();
                changed = true;
            }
        }

        changed
    }
}
