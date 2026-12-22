use super::id::{CommentId, IssueId, LabelId, StateId, UserId};
use super::scalar::Priority;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum IssueUpdate {
    Status(StateId),
    Assignee(Option<UserId>),
    Priority(Priority),
    Labels(Vec<LabelId>),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReactionTarget {
    Issue(IssueId),
    Comment(CommentId),
}
