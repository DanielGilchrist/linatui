use serde::{Deserialize, Serialize};

use super::id::{CommentId, IssueId, NotificationId};
use super::issue::IssueSummary;
use super::scalar::Timestamp;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct NotificationItem {
    pub id: NotificationId,
    pub title: String,
    #[serde(default)]
    pub what: String,
    #[serde(default)]
    pub issue: Option<IssueSummary>,
    #[serde(default)]
    pub comment_id: Option<CommentId>,
    #[serde(default)]
    pub created_at: Timestamp,
    #[serde(default)]
    pub is_read: bool,
    #[serde(default)]
    pub grouping_key: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum NotificationTarget {
    Issue(IssueId),
    Notification(NotificationId),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TargetRef<'a> {
    Issue(&'a IssueId),
    Notification(&'a NotificationId),
}

impl<'a> From<&'a NotificationTarget> for TargetRef<'a> {
    fn from(target: &'a NotificationTarget) -> Self {
        match target {
            NotificationTarget::Issue(id) => TargetRef::Issue(id),
            NotificationTarget::Notification(id) => TargetRef::Notification(id),
        }
    }
}

impl From<TargetRef<'_>> for NotificationTarget {
    fn from(target: TargetRef<'_>) -> Self {
        match target {
            TargetRef::Issue(id) => NotificationTarget::Issue(id.clone()),
            TargetRef::Notification(id) => NotificationTarget::Notification(id.clone()),
        }
    }
}

impl NotificationItem {
    pub fn target_ref(&self) -> TargetRef<'_> {
        match &self.issue {
            Some(issue) => TargetRef::Issue(&issue.id),
            None => TargetRef::Notification(&self.id),
        }
    }

    pub fn target(&self) -> NotificationTarget {
        self.target_ref().into()
    }
}

pub fn describe_notification(kind: &str, actor: Option<&str>, is_reply: bool) -> String {
    let did = match kind {
        "issueNewComment" if is_reply => "replied".to_string(),
        "issueNewComment" => "commented".to_string(),
        "issueMention" | "issueCommentMention" => "@you".to_string(),
        "issueAssignedToYou" => "assigned you".to_string(),
        "issueUnassignedFromYou" => "unassigned you".to_string(),
        "issueEmojiReaction" | "issueCommentReaction" => "reacted".to_string(),
        "issueSubscribed" => "subscribed you".to_string(),
        other => spaced(other.strip_prefix("issue").unwrap_or(other)),
    };

    match actor {
        Some(actor) => format!("{actor} {did}"),
        None => did,
    }
}

fn spaced(camel: &str) -> String {
    let mut out = String::new();

    for c in camel.chars() {
        if c.is_uppercase() && !out.is_empty() {
            out.push(' ');
        }

        out.extend(c.to_lowercase());
    }

    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_notification_says_who_did_what() {
        assert_eq!(
            describe_notification("issueNewComment", Some("lucia"), true),
            "lucia replied"
        );
        assert_eq!(
            describe_notification("issueStatusChanged", Some("lucia"), false),
            "lucia status changed"
        );
        assert_eq!(describe_notification("issueDue", None, false), "due");
    }
}
