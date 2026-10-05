mod update;
mod view;

pub(crate) use update::apply;
pub use update::{open, record, report};
pub use view::ProblemsView;

use std::collections::VecDeque;
use std::fmt;
use std::num::NonZeroUsize;

use crate::api::{ApiError, Timestamp};

const CAPACITY: usize = 50;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Report {
    pub summary: String,
    pub detail: Option<String>,
}

impl Report {
    pub fn new(summary: impl Into<String>) -> Self {
        Self {
            summary: summary.into(),
            detail: None,
        }
    }

    pub fn with_detail(mut self, detail: impl Into<String>) -> Self {
        self.detail = Some(detail.into());
        self
    }
}

impl From<&str> for Report {
    fn from(summary: &str) -> Self {
        Report::new(summary)
    }
}

impl From<String> for Report {
    fn from(summary: String) -> Self {
        Report::new(summary)
    }
}

impl From<&ApiError> for Report {
    fn from(error: &ApiError) -> Self {
        Self {
            summary: error.summary(),
            detail: error.detail(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Remedy {
    None,
    Workspaces,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Occurrences(NonZeroUsize);

impl Occurrences {
    fn once() -> Self {
        Occurrences(NonZeroUsize::MIN)
    }

    fn again(self) -> Self {
        Occurrences(self.0.saturating_add(1))
    }

    pub fn count(self) -> usize {
        self.0.get()
    }
}

impl fmt::Display for Occurrences {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.count() {
            1 => Ok(()),
            count => write!(f, "×{count}"),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Problem {
    report: Report,
    context: Option<String>,
    remedy: Remedy,
    at: Timestamp,
    occurrences: Occurrences,
}

impl Problem {
    pub fn new(report: Report, context: Option<String>, remedy: Remedy, at: Timestamp) -> Self {
        Self {
            report,
            context,
            remedy,
            at,
            occurrences: Occurrences::once(),
        }
    }

    pub fn report(&self) -> &Report {
        &self.report
    }

    pub fn remedy(&self) -> Remedy {
        self.remedy
    }

    pub fn at(&self) -> Timestamp {
        self.at
    }

    pub fn occurrences(&self) -> Occurrences {
        self.occurrences
    }

    pub fn headline(&self) -> String {
        match &self.context {
            Some(context) => format!("{context}: {}", self.report.summary),
            None => self.report.summary.clone(),
        }
    }

    fn same_as(&self, other: &Problem) -> bool {
        self.report == other.report && self.context == other.context && self.remedy == other.remedy
    }
}

#[derive(Debug, Default)]
pub struct Problems {
    entries: VecDeque<Problem>,
    unread: usize,
}

impl Problems {
    pub fn record(&mut self, problem: Problem) {
        match self.entries.front_mut() {
            Some(latest) if latest.same_as(&problem) => {
                latest.occurrences = latest.occurrences.again();
                latest.at = problem.at;
                self.unread = self.unread.max(1);
            }
            Some(_) | None => {
                self.entries.push_front(problem);
                self.entries.truncate(CAPACITY);
                self.unread = (self.unread + 1).min(self.entries.len());
            }
        }
    }

    pub fn entries(&self) -> &VecDeque<Problem> {
        &self.entries
    }

    pub fn get(&self, index: usize) -> Option<&Problem> {
        self.entries.get(index)
    }

    pub fn latest(&self) -> Option<&Problem> {
        self.entries.front()
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn unread(&self) -> usize {
        self.unread
    }

    pub fn mark_read(&mut self) {
        self.unread = 0;
    }

    pub fn remove(&mut self, index: usize) -> Option<Problem> {
        let removed = self.entries.remove(index)?;

        if index < self.unread {
            self.unread -= 1;
        }

        Some(removed)
    }

    pub fn clear(&mut self) {
        self.entries.clear();
        self.unread = 0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn problem(summary: &str) -> Problem {
        Problem::new(
            Report::new(summary),
            None,
            Remedy::None,
            Timestamp::from_epoch(0),
        )
    }

    #[test]
    fn newest_problems_come_first_and_count_as_unread() {
        let mut problems = Problems::default();

        problems.record(problem("first"));
        problems.record(problem("second"));

        assert_eq!(problems.unread(), 2);
        assert_eq!(
            problems.latest().map(|p| p.report.summary.as_str()),
            Some("second")
        );
    }

    #[test]
    fn a_repeat_of_the_latest_problem_collapses_into_it() {
        let mut problems = Problems::default();

        problems.record(problem("401"));
        problems.mark_read();
        problems.record(problem("401"));
        problems.record(problem("401"));

        assert_eq!(problems.len(), 1);
        assert_eq!(problems.latest().map(|p| p.occurrences().count()), Some(3));
        assert_eq!(problems.unread(), 1);
    }

    #[test]
    fn removing_an_unread_problem_lowers_the_unread_count() {
        let mut problems = Problems::default();

        problems.record(problem("old"));
        problems.mark_read();
        problems.record(problem("new"));

        assert_eq!(
            problems.remove(1).map(|p| p.report.summary),
            Some("old".into())
        );
        assert_eq!(problems.unread(), 1);
        assert_eq!(
            problems.remove(0).map(|p| p.report.summary),
            Some("new".into())
        );
        assert_eq!(problems.unread(), 0);
        assert!(problems.remove(0).is_none());
    }

    #[test]
    fn a_single_occurrence_is_not_labelled() {
        let once = Occurrences::once();

        assert_eq!(once.to_string(), "");
        assert_eq!(once.again().again().to_string(), "×3");
    }

    #[test]
    fn the_log_is_bounded_and_unread_never_exceeds_it() {
        let mut problems = Problems::default();

        for index in 0..(CAPACITY + 10) {
            problems.record(problem(&index.to_string()));
        }

        assert_eq!(problems.len(), CAPACITY);
        assert_eq!(problems.unread(), CAPACITY);
    }
}
