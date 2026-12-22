use std::collections::{HashMap, HashSet};
use std::hash::Hash;

use serde::{Deserialize, Serialize};
use thiserror::Error;

use super::setup::Setup;
use super::source::Source;
use crate::api::{IssueId, IssueSummary, Timestamp};

const MEMORY_VERSION: u32 = 2;
const SEEN_FOR: i64 = 30 * 24 * 60 * 60;
const FINISHED_FOR: i64 = 7 * 24 * 60 * 60;

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum RowKey {
    Issue(IssueId),
    Notification(String),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Place {
    pub(super) row: RowKey,
    pub(super) index: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Listed {
    Whole,
    FirstPage,
    MoreFrom(usize),
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Visits {
    latest_first: Vec<Source>,
}

impl Visits {
    fn read(latest_first: impl Iterator<Item = Source>) -> Self {
        let mut visits = Self::default();

        for source in latest_first {
            if !visits.latest_first.contains(&source) {
                visits.latest_first.push(source);
            }
        }

        visits
    }

    pub fn visit(&mut self, source: Source) {
        self.forget(&source);
        self.latest_first.insert(0, source);
    }

    pub(super) fn forget(&mut self, source: &Source) {
        self.latest_first.retain(|visited| visited != source);
    }

    pub fn latest_first(&self) -> impl Iterator<Item = &Source> {
        self.latest_first.iter()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Standing {
    New,
    Seen,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Sighting {
    standing: Standing,
    at: Timestamp,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Memory {
    pub visits: Visits,
    pub places: HashMap<Source, Place>,
    pub queue: Vec<IssueSummary>,
    pub folded: HashSet<IssueId>,
    known: HashMap<Source, Timestamp>,
    sightings: HashMap<IssueId, Sighting>,
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct MemoryText {
    version: u32,
    visited: Vec<String>,
    places: HashMap<String, Place>,
    queue: Vec<IssueSummary>,
    folded: HashSet<IssueId>,
    known_at: HashMap<String, Timestamp>,
    seen: HashMap<IssueId, Timestamp>,
    new: HashMap<IssueId, Timestamp>,
}

#[derive(Debug, PartialEq, Eq)]
pub struct ReadMemory {
    pub memory: Memory,
    pub not_understood: Vec<String>,
}

#[derive(Debug, Error)]
pub enum MemoryError {
    #[error("written by a newer version of the app ({0} rather than {MEMORY_VERSION})")]
    Newer(u32),
    #[error("{0}")]
    Broken(String),
    #[error("{0}")]
    Unreadable(std::io::Error),
}

impl From<std::io::Error> for MemoryError {
    fn from(error: std::io::Error) -> Self {
        match error.kind() {
            std::io::ErrorKind::InvalidData => MemoryError::Broken(error.to_string()),
            _ => MemoryError::Unreadable(error),
        }
    }
}

#[derive(Deserialize)]
struct Versioned {
    #[serde(default)]
    version: u32,
}

impl Memory {
    pub fn parse(text: &str) -> Result<ReadMemory, MemoryError> {
        let broken = |error: serde_json::Error| MemoryError::Broken(error.to_string());
        let Versioned { version } = serde_json::from_str(text).map_err(broken)?;

        if version > MEMORY_VERSION {
            return Err(MemoryError::Newer(version));
        }

        let file: MemoryText = serde_json::from_str(text).map_err(broken)?;

        let mut not_understood = Vec::new();
        let mut read = |text: String| match Source::parse(&text) {
            Ok(source) => Some(source),
            Err(_) => {
                not_understood.push(text);
                None
            }
        };

        let memory = Memory {
            visits: Visits::read(file.visited.into_iter().filter_map(&mut read)),
            places: file
                .places
                .into_iter()
                .filter_map(|(source, place)| Some((read(source)?, place)))
                .collect(),
            known: file
                .known_at
                .into_iter()
                .filter_map(|(source, at)| Some((read(source)?, at)))
                .collect(),
            queue: file.queue,
            folded: file.folded,
            sightings: latest(
                standing_as(Standing::New, file.new),
                &standing_as(Standing::Seen, file.seen),
                Sighting::merged,
            ),
        };

        not_understood.sort();
        not_understood.dedup();

        Ok(ReadMemory {
            memory,
            not_understood,
        })
    }

    pub fn to_text(&self) -> Result<String, String> {
        let file = MemoryText {
            version: MEMORY_VERSION,
            visited: self.visits.latest_first().map(Source::to_string).collect(),
            places: self
                .places
                .iter()
                .map(|(source, place)| (source.to_string(), place.clone()))
                .collect(),
            queue: self.queue.clone(),
            folded: self.folded.clone(),
            known_at: self
                .known
                .iter()
                .map(|(source, at)| (source.to_string(), *at))
                .collect(),
            seen: self.sighted_as(Standing::Seen),
            new: self.sighted_as(Standing::New),
        };

        serde_json::to_string(&file).map_err(|error| error.to_string())
    }

    pub fn merged_onto(&self, before: &Memory, on_disk: Memory) -> Memory {
        let mut merged = Memory {
            queue: merge_queue(&before.queue, &self.queue, on_disk.queue),
            folded: on_disk
                .folded
                .into_iter()
                .filter(|id| self.folded.contains(id) || !before.folded.contains(id))
                .chain(self.folded.difference(&before.folded).cloned())
                .collect(),
            known: latest(on_disk.known, &self.known, Timestamp::max),
            sightings: latest(on_disk.sightings, &self.sightings, Sighting::merged),
            ..self.clone()
        };
        merged.refresh_queued(&self.queue);

        merged
    }

    pub fn is_queued(&self, id: &IssueId) -> bool {
        self.queue.iter().any(|issue| issue.id == *id)
    }

    pub fn has_seen(&self, id: &IssueId) -> bool {
        self.sightings
            .get(id)
            .is_some_and(|sighting| sighting.standing == Standing::Seen)
    }

    fn sighted_as(&self, standing: Standing) -> HashMap<IssueId, Timestamp> {
        self.sightings
            .iter()
            .filter(|(_, sighting)| sighting.standing == standing)
            .map(|(id, sighting)| (id.clone(), sighting.at))
            .collect()
    }

    pub fn knows(&self, source: &Source) -> bool {
        self.known.contains_key(source)
    }

    pub fn see(&mut self, id: IssueId, now: Timestamp) {
        self.sightings.insert(
            id,
            Sighting {
                standing: Standing::Seen,
                at: now,
            },
        );
    }

    pub fn note_present(
        &mut self,
        source: &Source,
        present: &[IssueId],
        listed: Listed,
        now: Timestamp,
    ) {
        let is_known = self.known.insert(source.clone(), now).is_some();
        let after_last_seen = || {
            present
                .iter()
                .rposition(|id| self.has_seen(id))
                .map(|last_seen| last_seen + 1)
        };
        let old_from = match listed {
            _ if !is_known => 0,
            Listed::Whole => present.len(),
            Listed::FirstPage => after_last_seen().unwrap_or(present.len()),
            Listed::MoreFrom(start) => after_last_seen().unwrap_or(start),
        };

        for (index, id) in present.iter().enumerate() {
            let unmet = if index >= old_from {
                Standing::Seen
            } else {
                Standing::New
            };

            self.sightings
                .entry(id.clone())
                .and_modify(|sighting| sighting.at = now)
                .or_insert(Sighting {
                    standing: unmet,
                    at: now,
                });
        }
    }

    pub fn forget_old(&mut self, now: Timestamp) {
        self.sightings
            .retain(|_, sighting| now.seconds_since(sighting.at) < SEEN_FOR);
        self.known
            .retain(|_, last_listed| now.seconds_since(*last_listed) < SEEN_FOR);
        self.queue.retain(|issue| {
            !issue.state.state_type.is_closed()
                || now.seconds_since(issue.updated_at) < FINISHED_FOR
        });
    }

    pub fn forget_others(&mut self, setup: &Setup) {
        let kept = |source: &Source| setup.find(source).is_some();

        self.visits.latest_first.retain(kept);
        self.places.retain(|source, _| kept(source));
        self.known.retain(|source, _| kept(source));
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

impl Sighting {
    fn merged(self, other: Self) -> Self {
        Self {
            standing: self.standing.max(other.standing),
            at: self.at.max(other.at),
        }
    }
}

fn standing_as(
    standing: Standing,
    sighted: HashMap<IssueId, Timestamp>,
) -> HashMap<IssueId, Sighting> {
    sighted
        .into_iter()
        .map(|(id, at)| (id, Sighting { standing, at }))
        .collect()
}

fn latest<K: Clone + Eq + Hash, V: Copy>(
    mut on_disk: HashMap<K, V>,
    ours: &HashMap<K, V>,
    later: impl Fn(V, V) -> V,
) -> HashMap<K, V> {
    for (key, at) in ours {
        on_disk
            .entry(key.clone())
            .and_modify(|known| *known = later(*known, *at))
            .or_insert(*at);
    }

    on_disk
}

fn merge_queue(
    before: &[IssueSummary],
    ours: &[IssueSummary],
    on_disk: Vec<IssueSummary>,
) -> Vec<IssueSummary> {
    let position =
        |queue: &[IssueSummary], id: &IssueId| queue.iter().position(|issue| issue.id == *id);
    let holds = |queue: &[IssueSummary], id: &IssueId| position(queue, id).is_some();

    let mut merged = on_disk;
    merged.retain(|issue| holds(ours, &issue.id) || !holds(before, &issue.id));

    for (index, issue) in ours.iter().enumerate().rev() {
        if holds(before, &issue.id) || holds(&merged, &issue.id) {
            continue;
        }

        let next = ours
            .iter()
            .skip(index + 1)
            .find_map(|later| position(&merged, &later.id))
            .unwrap_or(merged.len());
        merged.insert(next, issue.clone());
    }

    let kept_by_both = |queue: &[IssueSummary], other: &[IssueSummary]| -> Vec<IssueId> {
        queue
            .iter()
            .filter(|issue| holds(other, &issue.id))
            .map(|issue| issue.id.clone())
            .collect()
    };

    if kept_by_both(before, ours) != kept_by_both(ours, before) {
        let slots: Vec<usize> = (0..merged.len())
            .filter(|index| {
                merged
                    .get(*index)
                    .is_some_and(|issue| holds(ours, &issue.id))
            })
            .collect();
        let ordered: Vec<IssueSummary> = ours
            .iter()
            .filter_map(|issue| merged.get(position(&merged, &issue.id)?).cloned())
            .collect();

        for (slot, issue) in slots.into_iter().zip(ordered) {
            if let Some(place) = merged.get_mut(slot) {
                *place = issue;
            }
        }
    }

    merged
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ids(raw: &[&str]) -> Vec<IssueId> {
        raw.iter().copied().map(IssueId::from_raw).collect()
    }

    fn unseen(memory: &Memory, present: &[IssueId]) -> Vec<IssueId> {
        present
            .iter()
            .filter(|id| !memory.has_seen(id))
            .cloned()
            .collect()
    }

    #[test]
    fn one_unknown_source_costs_only_itself() -> Result<(), MemoryError> {
        let text = r#"{"version":2,"visited":["colour:red","inbox"],"folded":["i1"]}"#;
        let read = Memory::parse(text)?;

        assert_eq!(read.not_understood, ["colour:red"]);
        assert!(read.memory.visits.latest_first().eq([&Source::Inbox]));
        assert_eq!(read.memory.folded, HashSet::from([IssueId::from_raw("i1")]));

        Ok(())
    }

    #[test]
    fn a_file_from_before_versions_is_read_and_a_newer_one_is_not() -> Result<(), MemoryError> {
        let before = Memory::parse(
            r#"{"panel":1,"open":["inbox"],"known":["assignee:me"],"seen":{"i1":"2026-07-16T21:00:00Z"}}"#,
        )?;

        assert!(before.memory.has_seen(&IssueId::from_raw("i1")));
        assert!(Memory::parse(r#"{"version":99}"#).is_err());

        Ok(())
    }

    #[test]
    fn a_file_that_kept_a_panel_number_still_has_its_queue_and_places() -> Result<(), String> {
        let mut memory = Memory {
            queue: queue("q1 q2"),
            ..Default::default()
        };
        let place = Place {
            row: RowKey::Issue(IssueId::from_raw("q1")),
            index: 4,
        };
        memory.places.insert(Source::Queue, place);
        memory.see(IssueId::from_raw("i"), Timestamp::from_epoch(0));

        let older = memory
            .to_text()?
            .replace("\"version\":2", "\"version\":1,\"panel\":2")
            .replace("\"visited\":[]", "\"open\":[\"queue\",\"inbox\"]")
            .replace(",\"new\":{}", "");
        assert!(older.contains("\"open\"") && !older.contains("\"new\""));
        let read = Memory::parse(&older).map_err(|error| error.to_string())?;

        assert_eq!(read.memory, memory);
        assert_eq!(read.not_understood, Vec::<String>::new());

        Ok(())
    }

    #[test]
    fn tickets_that_slide_into_the_first_page_are_not_new() {
        let mut memory = Memory::default();
        let now = Timestamp::from_epoch(10);
        memory.note_present(
            &Source::Inbox,
            &ids(&["a", "b", "c"]),
            Listed::FirstPage,
            now,
        );

        let slid = ids(&["new", "b", "c", "slid"]);
        memory.note_present(&Source::Inbox, &slid, Listed::FirstPage, now);

        assert_eq!(unseen(&memory, &slid), ids(&["new"]));
    }

    #[test]
    fn a_first_page_with_nothing_seen_on_it_is_all_new() {
        let mut memory = Memory::default();
        let now = Timestamp::from_epoch(10);
        memory.note_present(&Source::Inbox, &ids(&["a", "b"]), Listed::FirstPage, now);

        let replaced = ids(&["x", "y", "z"]);
        memory.note_present(&Source::Inbox, &replaced, Listed::FirstPage, now);

        assert_eq!(unseen(&memory, &replaced), replaced);
    }

    #[test]
    fn a_new_ticket_stays_new_wherever_it_moves_until_it_is_viewed() -> Result<(), String> {
        let mut memory = Memory::default();
        let now = Timestamp::from_epoch(10);
        memory.note_present(&Source::Inbox, &ids(&["a", "b"]), Listed::FirstPage, now);
        memory.note_present(
            &Source::Inbox,
            &ids(&["new", "a", "b"]),
            Listed::FirstPage,
            now,
        );

        let text = memory.to_text()?;
        let mut memory = Memory::parse(&text)
            .map_err(|error| error.to_string())?
            .memory;
        let sunk = ids(&["a", "b", "new"]);
        memory.note_present(&Source::Inbox, &sunk, Listed::FirstPage, now);
        memory.note_present(&Source::Recent, &sunk, Listed::Whole, now);
        assert_eq!(unseen(&memory, &sunk), ids(&["new"]));

        memory.see(IssueId::from_raw("new"), now);
        assert_eq!(unseen(&memory, &sunk), []);

        Ok(())
    }

    #[test]
    fn a_later_page_of_a_tab_not_yet_known_makes_nothing_new() {
        let mut memory = Memory::default();
        let present = ids(&["a", "b", "c"]);
        memory.note_present(
            &Source::Inbox,
            &present,
            Listed::MoreFrom(2),
            Timestamp::from_epoch(10),
        );

        assert_eq!(unseen(&memory, &present), []);
    }

    #[test]
    fn a_later_page_is_new_down_to_the_last_ticket_already_seen() {
        for (page, new) in [
            (
                ["n3", "s1", "slid"].as_slice(),
                ["n1", "n2", "n3"].as_slice(),
            ),
            (&["old", "older"], &["n1", "n2"]),
        ] {
            let mut memory = Memory::default();
            let now = Timestamp::from_epoch(10);
            let mut present = ids(&["n1", "n2"]);
            memory.note_present(&Source::Inbox, &ids(&["s1", "s2"]), Listed::FirstPage, now);
            memory.note_present(&Source::Inbox, &present, Listed::FirstPage, now);

            present.extend(ids(page));
            memory.note_present(&Source::Inbox, &present, Listed::MoreFrom(2), now);

            assert_eq!(unseen(&memory, &present), ids(new));
        }
    }

    fn issue(id: &str, updated: i64) -> IssueSummary {
        IssueSummary {
            id: IssueId::from_raw(id),
            identifier: id.into(),
            title: None,
            state: crate::api::WorkflowState {
                name: "Todo".into(),
                state_type: crate::api::StateType::Unstarted,
            },
            priority: Default::default(),
            assignee: None,
            labels: Vec::new(),
            url: String::new(),
            branch_name: String::new(),
            team_id: Default::default(),
            updated_at: Timestamp::from_epoch(updated),
            parent: None,
        }
    }

    fn queue(raw: &str) -> Vec<IssueSummary> {
        raw.split_whitespace().map(|id| issue(id, 0)).collect()
    }

    #[test]
    fn queue_changes_since_the_last_save_are_applied_to_what_is_on_disk() {
        for (before, ours, on_disk, expected) in [
            ("a b", "a b", "a b x", "a b x"),
            ("a b", "b", "a b x", "b x"),
            ("a b", "a b", "b", "b"),
            ("a b", "a b c", "a b x", "a b x c"),
            ("a b", "c a b", "a b x", "c a b x"),
            ("a b c", "c a b", "a b c x", "c a b x"),
            ("a b c", "a b c", "c b a", "c b a"),
            ("a b c", "b a", "x a b c", "x b a"),
            ("", "x", "x", "x"),
            ("a", "", "a", ""),
        ] {
            assert_eq!(
                merge_queue(&queue(before), &queue(ours), queue(on_disk)),
                queue(expected),
                "{before} became {ours} here and {on_disk} on disk"
            );
        }
    }

    #[test]
    fn a_merge_keeps_both_sides_folds_and_known_tabs_and_the_latest_sighting_and_ticket() {
        let folded = |raw: &[&str]| ids(raw).into_iter().collect::<HashSet<_>>();
        let sighted = |standing, at| {
            let at = Timestamp::from_epoch(at);

            HashMap::from([(IssueId::from_raw("i"), Sighting { standing, at })])
        };
        let known = |sources: &[Source]| -> HashMap<Source, Timestamp> {
            let at = Timestamp::from_epoch(1);

            sources.iter().map(|source| (source.clone(), at)).collect()
        };
        let before = Memory {
            folded: folded(&["kept", "unfolded"]),
            ..Default::default()
        };
        let ours = Memory {
            folded: folded(&["kept", "ours"]),
            queue: vec![issue("q", 5)],
            sightings: sighted(Standing::Seen, 1),
            known: known(&[Source::Inbox]),
            ..Default::default()
        };
        let on_disk = Memory {
            folded: folded(&["kept", "unfolded", "theirs"]),
            queue: vec![issue("q", 3)],
            sightings: sighted(Standing::New, 2),
            known: known(&[Source::Recent]),
            ..Default::default()
        };

        let merged = ours.merged_onto(&before, on_disk);

        assert_eq!(merged.folded, folded(&["kept", "ours", "theirs"]));
        assert_eq!(merged.queue, [issue("q", 5)]);
        assert_eq!(merged.sightings, sighted(Standing::Seen, 2));
        assert_eq!(merged.known, known(&[Source::Inbox, Source::Recent]));
    }
}
