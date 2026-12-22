use std::hash::{Hash, Hasher};

use serde::{Deserialize, Serialize};

use crate::api::{FilterError, IssueFilter, IssueNumber, SavedView};

const UUID_LENGTH: usize = 36;

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub enum Source {
    Inbox,
    Queue,
    Recent,
    View(ViewHandle),
    Tree(IssueNumber),
    Search(String),
    Filter(Query),
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ViewHandle(String);

#[derive(Debug, Clone)]
pub struct Query {
    text: String,
    filter: IssueFilter,
}

impl PartialEq for Query {
    fn eq(&self, other: &Self) -> bool {
        self.filter == other.filter
    }
}

impl Eq for Query {}

impl Hash for Query {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.filter.hash(state);
    }
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum SourceError {
    #[error(transparent)]
    Filter(#[from] FilterError),
    #[error("\"{0}\" is not an issue, view, filter or Linear link")]
    Unknown(String),
}

impl ViewHandle {
    pub fn of(view: &SavedView) -> Self {
        if view.slug.is_empty() {
            Self(view.id.to_string())
        } else {
            Self(view.slug.clone())
        }
    }

    fn parse(segment: &str) -> Option<Self> {
        let segment = segment.split(['?', '#']).next()?;
        let is_uuid = segment.len() == UUID_LENGTH && segment.matches('-').count() == 4;
        let handle = if is_uuid {
            segment
        } else {
            segment.rsplit('-').next()?
        };

        (!handle.is_empty()).then(|| Self(handle.to_string()))
    }

    pub fn matches(&self, view: &SavedView) -> bool {
        view.slug == self.0 || view.id.as_str() == self.0
    }
}

impl Query {
    pub fn parse(text: &str) -> Result<Self, FilterError> {
        Ok(Self {
            text: text.split_whitespace().collect::<Vec<_>>().join(" "),
            filter: IssueFilter::parse(text)?,
        })
    }

    pub fn assigned_to_me() -> Self {
        Self {
            text: "assignee:me".into(),
            filter: IssueFilter::assigned_to_me(),
        }
    }

    pub fn assigned_to_me_this_cycle() -> Self {
        Self {
            text: "assignee:me cycle:current".into(),
            filter: IssueFilter::assigned_to_me_this_cycle(),
        }
    }

    pub fn filter(&self) -> &IssueFilter {
        &self.filter
    }
}

impl Source {
    pub fn parse(text: &str) -> Result<Self, SourceError> {
        let text = text.trim();

        match text.to_lowercase().as_str() {
            "inbox" => return Ok(Source::Inbox),
            "queue" => return Ok(Source::Queue),
            "recent" => return Ok(Source::Recent),
            _ => {}
        }

        if let Some(query) = text
            .strip_prefix("search/")
            .filter(|query| !query.is_empty())
        {
            return Ok(Source::Search(query.to_string()));
        }

        let segment_after = |name: &str| {
            let mut parts = text.split('/');
            parts.find(|part| *part == name)?;
            parts.next()
        };

        if let Some(handle) = segment_after("view").and_then(ViewHandle::parse) {
            return Ok(Source::View(handle));
        }

        if let Some(number) = IssueNumber::parse(segment_after("issue").unwrap_or(text)) {
            return Ok(Source::Tree(number));
        }

        if text.contains(':') && !text.contains("//") {
            return Ok(Source::Filter(Query::parse(text)?));
        }

        Err(SourceError::Unknown(text.to_string()))
    }

    pub fn is_feed_of_issues(&self) -> bool {
        match self {
            Source::View(_) | Source::Tree(_) | Source::Filter(_) => true,
            Source::Inbox | Source::Queue | Source::Recent | Source::Search(_) => false,
        }
    }
}

impl std::fmt::Display for Source {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Source::Inbox => f.write_str("inbox"),
            Source::Queue => f.write_str("queue"),
            Source::Recent => f.write_str("recent"),
            Source::View(handle) => write!(f, "view/{}", handle.0),
            Source::Tree(number) => write!(f, "{number}"),
            Source::Search(query) => write!(f, "search/{query}"),
            Source::Filter(query) => f.write_str(&query.text),
        }
    }
}

impl TryFrom<String> for Source {
    type Error = SourceError;

    fn try_from(text: String) -> Result<Self, Self::Error> {
        Source::parse(&text)
    }
}

impl From<Source> for String {
    fn from(source: Source) -> Self {
        source.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shown(text: &str) -> Result<String, SourceError> {
        Source::parse(text).map(|source| source.to_string())
    }

    #[test]
    fn links_and_short_forms_name_the_same_thing() {
        let view = "https://linear.app/acme/view/urgent-bugs-ee3f68ee7f4d?layout=list";
        let issue = "https://linear.app/acme/issue/eng-12/some-title";

        assert_eq!(shown(view), Ok("view/ee3f68ee7f4d".into()));
        assert_eq!(shown("view/ee3f68ee7f4d"), Ok("view/ee3f68ee7f4d".into()));
        assert_eq!(shown(issue), Ok("ENG-12".into()));
        assert_eq!(shown("eng-12"), Ok("ENG-12".into()));
    }

    #[test]
    fn a_view_known_only_by_its_uuid_keeps_the_whole_id() {
        let uuid = "view/3f2b1c9a-1111-2222-3333-444455556666";

        assert_eq!(shown(uuid), Ok(uuid.into()));
    }

    #[test]
    fn every_source_survives_being_written_down() -> Result<(), SourceError> {
        for text in [
            "inbox",
            "queue",
            "recent",
            "view/abc",
            "ENG-12",
            "search/oven on fire",
            "assignee:me cycle:current",
        ] {
            assert_eq!(Source::parse(text)?.to_string(), text);
        }

        Ok(())
    }

    #[test]
    fn a_filter_is_the_same_source_however_it_is_typed() {
        assert_eq!(
            Source::parse("assignee:ME"),
            Ok(Source::Filter(Query::assigned_to_me()))
        );
        assert_ne!(Source::parse("team:eng"), Source::parse("team:ops"));
    }

    #[test]
    fn the_built_in_filters_read_back_as_themselves() {
        for query in [Query::assigned_to_me(), Query::assigned_to_me_this_cycle()] {
            assert_eq!(Query::parse(&query.text), Ok(query));
        }
    }

    #[test]
    fn mistakes_are_explained() {
        assert_eq!(
            Source::parse("oven").map_err(|error| error.to_string()),
            Err("\"oven\" is not an issue, view, filter or Linear link".into())
        );
        assert!(matches!(
            Source::parse("colour:red"),
            Err(SourceError::Filter(FilterError::UnknownKey(_)))
        ));
    }
}
