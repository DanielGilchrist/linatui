use super::id::IssueId;
use super::issue::IssueDetail;

/// How an issue was designated before it is fetched.
/// A pasted URL or typed `DAN-14` yields an identifier, which is not an id.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum IssueRef {
    Id(IssueId),
    Identifier(String),
}

impl IssueRef {
    pub fn matches_detail(&self, detail: &IssueDetail) -> bool {
        match self {
            IssueRef::Id(id) => detail.id == *id,
            IssueRef::Identifier(identifier) => detail.identifier == *identifier,
        }
    }

    pub fn matches_id(&self, other: &IssueId) -> bool {
        match self {
            IssueRef::Id(id) => id == other,
            IssueRef::Identifier(_) => false,
        }
    }

    pub fn as_str(&self) -> &str {
        match self {
            IssueRef::Id(id) => id.as_str(),
            IssueRef::Identifier(identifier) => identifier,
        }
    }
}

impl From<IssueId> for IssueRef {
    fn from(id: IssueId) -> Self {
        IssueRef::Id(id)
    }
}

impl std::fmt::Display for IssueRef {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}
