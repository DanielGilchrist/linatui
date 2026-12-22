use serde::{Deserialize, Serialize};

use super::id::IssueId;
use super::scalar::{Priority, StateType};
use crate::non_empty::NonEmpty;

pub const FILTER_KEYS: [&str; 8] = [
    "team", "state", "type", "assignee", "priority", "cycle", "label", "under",
];

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Hash)]
pub enum IssueFilter {
    Ids(NonEmpty<IssueId>),
    Terms(NonEmpty<FilterTerm>),
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum FilterTerm {
    Match { field: FilterField, negated: bool },
    Under(NonEmpty<IssueNumber>),
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum FilterField {
    Team(NonEmpty<String>),
    State(NonEmpty<String>),
    Type(NonEmpty<StateType>),
    Assignee(NonEmpty<AssigneeRef>),
    Priority(NonEmpty<Priority>),
    Cycle(NonEmpty<CycleRef>),
    Label(NonEmpty<String>),
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum AssigneeRef {
    Me,
    Nobody,
    Named(String),
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum CycleRef {
    Current,
    Next,
    Previous,
    Unplanned,
    Number(u32),
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Hash, PartialOrd, Ord)]
#[serde(try_from = "String", into = "String")]
pub struct IssueNumber {
    pub team: String,
    pub number: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum FilterError {
    #[error("Type a filter, like assignee:me")]
    Empty,
    #[error("\"{0}\" needs a key, like assignee:me")]
    MissingKey(String),
    #[error("Unknown filter \"{0}\", use {keys}", keys = FILTER_KEYS.join(", "))]
    UnknownKey(String),
    #[error("{0}: needs a value")]
    MissingValue(String),
    #[error("{key}: doesn't understand \"{value}\", use {expected}")]
    UnknownValue {
        key: &'static str,
        value: String,
        expected: &'static str,
    },
    #[error("-under: isn't supported")]
    NegatedUnder,
}

impl IssueNumber {
    pub fn parse(raw: &str) -> Option<Self> {
        let (team, number) = raw.trim().split_once('-')?;
        let named = !team.is_empty() && team.chars().all(|c| c.is_ascii_alphanumeric());

        Some(Self {
            team: named.then(|| team.to_uppercase())?,
            number: number.parse().ok()?,
        })
    }
}

impl std::fmt::Display for IssueNumber {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}-{}", self.team, self.number)
    }
}

impl TryFrom<String> for IssueNumber {
    type Error = String;

    fn try_from(raw: String) -> Result<Self, Self::Error> {
        IssueNumber::parse(&raw).ok_or_else(|| format!("{raw} is not an issue number"))
    }
}

impl From<IssueNumber> for String {
    fn from(number: IssueNumber) -> Self {
        number.to_string()
    }
}

impl IssueFilter {
    pub fn assigned_to_me() -> Self {
        IssueFilter::Terms(NonEmpty::one(FilterTerm::Match {
            negated: false,
            field: FilterField::Assignee(NonEmpty::one(AssigneeRef::Me)),
        }))
    }

    pub fn assigned_to_me_this_cycle() -> Self {
        let mine = FilterField::Assignee(NonEmpty::one(AssigneeRef::Me));
        let this_cycle = FilterField::Cycle(NonEmpty::one(CycleRef::Current));
        let matching = |field| FilterTerm::Match {
            negated: false,
            field,
        };

        let mut terms = NonEmpty::one(matching(mine));
        terms.push(matching(this_cycle));

        IssueFilter::Terms(terms)
    }

    pub fn under(root: IssueNumber) -> Self {
        IssueFilter::Terms(NonEmpty::one(FilterTerm::Under(NonEmpty::one(root))))
    }

    pub(crate) fn leaves_out_finished(&self) -> bool {
        match self {
            IssueFilter::Ids(_) => false,
            IssueFilter::Terms(terms) => {
                !self.chooses_states()
                    && !self.is_tree()
                    && !terms.iter().any(FilterTerm::names_a_cycle)
            }
        }
    }

    pub(crate) fn unplanned_stays_unfinished(&self) -> bool {
        !self.chooses_states() && !self.is_tree()
    }

    pub fn chooses_states(&self) -> bool {
        match self {
            IssueFilter::Ids(_) => false,
            IssueFilter::Terms(terms) => terms.iter().any(|term| {
                matches!(
                    term,
                    FilterTerm::Match {
                        negated: false,
                        field: FilterField::Type(_) | FilterField::State(_),
                    }
                )
            }),
        }
    }

    pub fn is_tree(&self) -> bool {
        match self {
            IssueFilter::Ids(_) => false,
            IssueFilter::Terms(terms) => terms
                .iter()
                .any(|term| matches!(term, FilterTerm::Under(_))),
        }
    }

    pub fn parse(text: &str) -> Result<Self, FilterError> {
        let terms = text
            .split_whitespace()
            .map(FilterTerm::parse)
            .collect::<Result<Vec<_>, _>>()?;

        NonEmpty::from_vec(terms)
            .map(|terms| IssueFilter::Terms(terms.distinct()))
            .ok_or(FilterError::Empty)
    }
}

impl FilterTerm {
    fn names_a_cycle(&self) -> bool {
        match self {
            FilterTerm::Match {
                negated: false,
                field: FilterField::Cycle(cycles),
            } => cycles.iter().any(|cycle| *cycle != CycleRef::Unplanned),
            FilterTerm::Match { .. } | FilterTerm::Under(_) => false,
        }
    }

    fn parse(text: &str) -> Result<Self, FilterError> {
        let (key, values) = text
            .split_once(':')
            .ok_or_else(|| FilterError::MissingKey(text.to_string()))?;
        let (negated, key) = match key.strip_prefix('-') {
            Some(key) => (true, key.to_lowercase()),
            None => (false, key.to_lowercase()),
        };

        if !FILTER_KEYS.contains(&key.as_str()) {
            return Err(FilterError::UnknownKey(key));
        }

        let values = values
            .split(',')
            .filter(|value| !value.is_empty())
            .collect();
        let Some(values) = NonEmpty::<&str>::from_vec(values) else {
            return Err(FilterError::MissingValue(key));
        };

        let word = |value: &str| value.replace('_', " ").to_lowercase();
        let words = || values.map(|value| word(value)).distinct();

        let field = match key.as_str() {
            "team" => FilterField::Team(words()),
            "state" => FilterField::State(words()),
            "label" => FilterField::Label(words()),
            "assignee" => FilterField::Assignee(
                values
                    .map(|value| match word(value).as_str() {
                        "me" => AssigneeRef::Me,
                        "none" => AssigneeRef::Nobody,
                        name => AssigneeRef::Named(name.to_string()),
                    })
                    .distinct(),
            ),
            "type" => FilterField::Type(each(
                &values,
                "type",
                "triage, backlog, unstarted, started, completed or canceled",
                state_type,
            )?),
            "priority" => FilterField::Priority(each(
                &values,
                "priority",
                "urgent, high, medium, low or none",
                priority,
            )?),
            "cycle" => FilterField::Cycle(each(
                &values,
                "cycle",
                "current, next, previous, none or a number",
                cycle,
            )?),
            _ if negated => return Err(FilterError::NegatedUnder),
            _ => {
                return each(&values, "under", "an issue like ENG-12", IssueNumber::parse)
                    .map(FilterTerm::Under)
            }
        };

        Ok(FilterTerm::Match { negated, field })
    }
}

fn each<T: Ord>(
    values: &NonEmpty<&str>,
    key: &'static str,
    expected: &'static str,
    read: impl Fn(&str) -> Option<T>,
) -> Result<NonEmpty<T>, FilterError> {
    values
        .try_map(|value| {
            read(&value.to_lowercase()).ok_or_else(|| FilterError::UnknownValue {
                key,
                value: value.to_string(),
                expected,
            })
        })
        .map(NonEmpty::distinct)
}

fn state_type(value: &str) -> Option<StateType> {
    match value {
        "triage" => Some(StateType::Triage),
        "backlog" => Some(StateType::Backlog),
        "unstarted" => Some(StateType::Unstarted),
        "started" => Some(StateType::Started),
        "completed" => Some(StateType::Completed),
        "canceled" | "cancelled" => Some(StateType::Cancelled),
        _ => None,
    }
}

fn priority(value: &str) -> Option<Priority> {
    match value {
        "none" => Some(Priority::None),
        "urgent" => Some(Priority::Urgent),
        "high" => Some(Priority::High),
        "medium" => Some(Priority::Medium),
        "low" => Some(Priority::Low),
        _ => None,
    }
}

fn cycle(value: &str) -> Option<CycleRef> {
    match value {
        "current" => Some(CycleRef::Current),
        "next" => Some(CycleRef::Next),
        "previous" => Some(CycleRef::Previous),
        "none" => Some(CycleRef::Unplanned),
        _ => value.parse().ok().map(CycleRef::Number),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn terms_parse_into_typed_fields() -> Result<(), FilterError> {
        let filter = IssueFilter::parse("assignee:me,none -priority:low cycle:current");

        let matching = |negated, field| FilterTerm::Match { negated, field };
        let mut people = NonEmpty::one(AssigneeRef::Me);
        people.push(AssigneeRef::Nobody);

        assert_eq!(
            filter,
            Ok(IssueFilter::Terms(
                NonEmpty::from_vec(vec![
                    matching(false, FilterField::Assignee(people)),
                    matching(true, FilterField::Priority(NonEmpty::one(Priority::Low))),
                    matching(false, FilterField::Cycle(NonEmpty::one(CycleRef::Current))),
                ])
                .ok_or(FilterError::Empty)?
            ))
        );

        Ok(())
    }

    #[test]
    fn order_case_and_repeats_do_not_change_a_filter() {
        for (one, other) in [
            ("assignee:me team:eng", "team:ENG assignee:ME"),
            ("label:big_bug,ui", "label:UI,Big_Bug,ui"),
            ("type:started,backlog", "type:backlog,started"),
            (
                "assignee:sam -team:eng",
                "-team:ENG assignee:Sam assignee:sam",
            ),
        ] {
            assert_eq!(IssueFilter::parse(one), IssueFilter::parse(other), "{one}");
        }

        assert_ne!(
            IssueFilter::parse("team:eng,ops"),
            IssueFilter::parse("team:eng team:ops")
        );
        assert_eq!(
            IssueFilter::parse("cycle:current assignee:me"),
            Ok(IssueFilter::assigned_to_me_this_cycle())
        );
    }

    #[test]
    fn finished_issues_are_left_out_unless_a_term_asks_for_them() {
        let leaves_out = |text| IssueFilter::parse(text).map(|filter| filter.leaves_out_finished());

        assert_eq!(leaves_out("assignee:me"), Ok(true));
        assert_eq!(leaves_out("assignee:me -cycle:current"), Ok(true));
        assert_eq!(leaves_out("assignee:me -type:backlog"), Ok(true));
        assert_eq!(leaves_out("assignee:me -state:todo"), Ok(true));
        assert_eq!(leaves_out("assignee:me cycle:none"), Ok(true));
        assert_eq!(leaves_out("assignee:me cycle:none,current"), Ok(false));
        assert_eq!(leaves_out("assignee:me cycle:current"), Ok(false));
        assert_eq!(leaves_out("assignee:me cycle:12"), Ok(false));
        assert_eq!(leaves_out("under:eng-12"), Ok(false));
        assert_eq!(leaves_out("assignee:me type:completed"), Ok(false));
        assert_eq!(leaves_out(""), Err(FilterError::Empty));
    }

    #[test]
    fn mistakes_say_what_would_work() {
        let complaint = |text| {
            IssueFilter::parse(text)
                .err()
                .map(|error| error.to_string())
        };

        assert_eq!(
            complaint("me").as_deref(),
            Some("\"me\" needs a key, like assignee:me")
        );
        assert_eq!(
            complaint("priority:huge").as_deref(),
            Some("priority: doesn't understand \"huge\", use urgent, high, medium, low or none")
        );
        assert_eq!(complaint("team:").as_deref(), Some("team: needs a value"));
        assert_eq!(
            complaint("-under:ENG-1").as_deref(),
            Some("-under: isn't supported")
        );
    }

    #[test]
    fn an_issue_number_is_read_whatever_its_case() {
        assert_eq!(
            IssueNumber::parse("eng-12").map(|number| number.to_string()),
            Some("ENG-12".to_string())
        );
        assert_eq!(IssueNumber::parse("eng-"), None);
        assert_eq!(IssueNumber::parse("12"), None);
    }
}
