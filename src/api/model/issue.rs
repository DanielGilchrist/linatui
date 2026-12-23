use crate::github::PullAddress;
use serde::{Deserialize, Serialize};

use super::id::{CommentId, IssueId, LabelId, ReactionId, StateId, TeamId};
use super::scalar::{Priority, Rgb, StateType, Timestamp};
use super::user::User;

pub fn display_title(title: Option<&str>) -> &str {
    title.unwrap_or("Untitled")
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct WorkflowState {
    pub name: String,
    #[serde(rename = "type")]
    pub state_type: StateType,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Label {
    #[serde(default)]
    pub id: LabelId,
    pub name: String,
    pub colour: Rgb,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct StateOption {
    pub id: StateId,
    pub name: String,
    #[serde(rename = "type")]
    pub state_type: StateType,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ParentIssue {
    pub id: IssueId,
    pub identifier: String,
    #[serde(default)]
    pub title: Option<String>,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum PullRequestState {
    Draft,
    Open,
    Merged,
    Closed,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PullRequest {
    pub title: String,
    pub url: String,
    #[serde(default)]
    pub state: Option<PullRequestState>,
    #[serde(default)]
    pub subtitle: Option<String>,
    #[serde(default)]
    pub linked_at: Option<Timestamp>,
    #[serde(default)]
    pub updated_at: Option<Timestamp>,
}

impl PullRequest {
    pub fn on_github(&self) -> Option<PullAddress> {
        PullAddress::parse(&self.url)
    }

    pub fn repository(&self) -> Option<&str> {
        let (_, address) = self.url.split_once("://")?;
        let (_, path) = address.split_once('/')?;

        ["/pull/", "/-/merge_requests/", "/merge_requests/"]
            .into_iter()
            .find_map(|marker| path.split_once(marker))
            .map(|(repository, _)| repository)
    }

    pub fn name(&self) -> String {
        ["/pull/", "/merge_requests/"]
            .into_iter()
            .find_map(|marker| self.url.split_once(marker))
            .map(|(_, rest)| rest.chars().take_while(char::is_ascii_digit).collect())
            .filter(|number: &String| !number.is_empty())
            .map_or_else(|| "pull request".to_string(), |number| format!("#{number}"))
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct IssueSummary {
    pub id: IssueId,
    pub identifier: String,
    #[serde(default)]
    pub title: Option<String>,
    pub state: WorkflowState,
    #[serde(default)]
    pub priority: Priority,
    #[serde(default)]
    pub assignee: Option<User>,
    #[serde(default)]
    pub labels: Vec<Label>,
    #[serde(default)]
    pub url: String,
    #[serde(default)]
    pub branch_name: String,
    #[serde(default)]
    pub team_id: TeamId,
    #[serde(default)]
    pub updated_at: Timestamp,
    #[serde(default)]
    pub parent: Option<ParentIssue>,
}

impl IssueSummary {
    pub fn from_detail(detail: &IssueDetail) -> Self {
        Self {
            id: detail.id.clone(),
            identifier: detail.identifier.clone(),
            title: detail.title.clone(),
            state: detail.state.clone(),
            priority: detail.priority,
            assignee: detail.assignee.clone(),
            labels: detail.labels.clone(),
            url: detail.url.clone(),
            branch_name: detail.branch_name.clone(),
            team_id: detail.team_id.clone(),
            updated_at: detail.updated_at,
            parent: detail.parent.as_ref().map(ParentIssue::from),
        }
    }
}

impl From<&IssueSummary> for ParentIssue {
    fn from(issue: &IssueSummary) -> Self {
        Self {
            id: issue.id.clone(),
            identifier: issue.identifier.clone(),
            title: issue.title.clone(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Reaction {
    pub id: ReactionId,
    pub emoji: String,
    #[serde(default)]
    pub mine: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Comment {
    #[serde(default)]
    pub id: CommentId,
    #[serde(default)]
    pub parent_id: Option<CommentId>,
    #[serde(default)]
    pub author: Option<String>,
    #[serde(default)]
    pub is_mine: bool,
    pub body: String,
    #[serde(default)]
    pub created_at: Timestamp,
    #[serde(default)]
    pub reactions: Vec<Reaction>,
}

impl Comment {
    pub fn reply_parent(&self) -> CommentId {
        self.parent_id.clone().unwrap_or_else(|| self.id.clone())
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct IssueDetail {
    pub id: IssueId,
    pub identifier: String,
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub description: Option<String>,
    pub url: String,
    pub state: WorkflowState,
    #[serde(default)]
    pub priority: Priority,
    #[serde(default)]
    pub assignee: Option<User>,
    #[serde(default)]
    pub labels: Vec<Label>,
    #[serde(default)]
    pub comments: Vec<Comment>,
    #[serde(default)]
    pub reactions: Vec<Reaction>,
    #[serde(default)]
    pub branch_name: String,
    #[serde(default)]
    pub team_id: TeamId,
    #[serde(default)]
    pub updated_at: Timestamp,
    #[serde(default)]
    pub parent: Option<IssueSummary>,
    #[serde(default)]
    pub children: Vec<IssueSummary>,
    #[serde(default)]
    pub pull_requests: Vec<PullRequest>,
}

#[derive(Debug, Clone, Copy)]
pub struct ThreadedComment<'a> {
    pub comment: &'a Comment,
    pub depth: usize,
}

impl IssueSummary {
    pub fn catch_up<'a>(&mut self, seen: impl IntoIterator<Item = &'a IssueSummary>) -> bool {
        let newest = seen
            .into_iter()
            .filter(|issue| issue.id == self.id && issue.updated_at >= self.updated_at)
            .max_by_key(|issue| issue.updated_at)
            .filter(|newest| **newest != *self);

        match newest {
            Some(newest) => {
                *self = newest.clone();
                true
            }
            None => false,
        }
    }
}

impl IssueDetail {
    pub fn family(&self) -> impl Iterator<Item = &IssueSummary> {
        self.children.iter().chain(&self.parent)
    }

    pub fn family_mut(&mut self) -> impl Iterator<Item = &mut IssueSummary> {
        self.children.iter_mut().chain(&mut self.parent)
    }

    pub fn threaded_comments(&self) -> Vec<ThreadedComment<'_>> {
        use std::collections::{HashMap, HashSet};

        let known: HashSet<&str> = self
            .comments
            .iter()
            .map(|comment| comment.id.as_str())
            .filter(|id| !id.is_empty())
            .collect();

        let mut children: HashMap<&str, Vec<&Comment>> = HashMap::new();
        let mut roots: Vec<&Comment> = Vec::new();

        for comment in &self.comments {
            match &comment.parent_id {
                Some(parent) if known.contains(parent.as_str()) => {
                    children.entry(parent.as_str()).or_default().push(comment);
                }
                _ => roots.push(comment),
            }
        }

        roots.sort_by(by_created_at);
        for replies in children.values_mut() {
            replies.sort_by(by_created_at);
        }

        let mut ordered = Vec::new();
        for root in roots {
            push_thread(&mut ordered, root, 0, &children);
        }

        ordered
    }
}

fn push_thread<'a>(
    ordered: &mut Vec<ThreadedComment<'a>>,
    comment: &'a Comment,
    depth: usize,
    children: &std::collections::HashMap<&str, Vec<&'a Comment>>,
) {
    ordered.push(ThreadedComment { comment, depth });

    if let Some(replies) = children.get(comment.id.as_str()) {
        for reply in replies {
            push_thread(ordered, reply, depth + 1, children);
        }
    }
}

fn by_created_at(a: &&Comment, b: &&Comment) -> std::cmp::Ordering {
    a.created_at.cmp(&b.created_at)
}
