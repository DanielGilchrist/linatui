use crate::api::model::{
    describe_notification, Comment, CommentId, GroupBy, IssueDetail, IssueSummary, Label,
    NotificationItem, Order, OrderDirection, ParentIssue, Priority, PullRequest, PullRequestState,
    Reaction, Rgb, SavedView, StateOption, StateType, Team, User, UserId, ViewPreferences, WebUrl,
    WorkflowState,
};
use crate::api::queries::notifications::Notification;
use crate::api::queries::{
    custom_views, issue, my_issues, search, team_options, teams, users, viewer,
};

fn labels_from(labels: my_issues::IssueLabelConnection) -> Vec<Label> {
    labels
        .nodes
        .into_iter()
        .map(|label| Label {
            id: label.id.into(),
            name: label.name,
            colour: Rgb::parse_hex(&label.colour),
        })
        .collect()
}

impl From<my_issues::WorkflowState> for WorkflowState {
    fn from(state: my_issues::WorkflowState) -> Self {
        Self {
            state_type: StateType::from_api(&state.state_type),
            name: state.name,
        }
    }
}

impl From<my_issues::User> for User {
    fn from(user: my_issues::User) -> Self {
        Self {
            id: UserId::default(),
            name: String::new(),
            display_name: user.display_name,
            url: String::new(),
            is_me: user.is_me,
        }
    }
}

impl From<my_issues::ParentIssue> for ParentIssue {
    fn from(parent: my_issues::ParentIssue) -> Self {
        Self {
            id: parent.id.into(),
            identifier: parent.identifier,
            title: parent.title,
        }
    }
}

impl From<my_issues::Issue> for IssueSummary {
    fn from(issue: my_issues::Issue) -> Self {
        Self {
            id: issue.id.into(),
            identifier: issue.identifier,
            title: issue.title,
            state: issue.state.into(),
            priority: Priority::from(issue.priority as u8),
            assignee: issue.assignee.map(User::from),
            labels: labels_from(issue.labels),
            url: issue.url,
            branch_name: issue.branch_name,
            team_id: issue.team.id.into(),
            updated_at: issue.updated_at.0.into(),
            parent: issue.parent.map(ParentIssue::from),
        }
    }
}

impl From<search::IssueSearchResult> for IssueSummary {
    fn from(issue: search::IssueSearchResult) -> Self {
        Self {
            id: issue.id.into(),
            identifier: issue.identifier,
            title: Some(issue.title),
            state: issue.state.into(),
            priority: Priority::from(issue.priority as u8),
            assignee: issue.assignee.map(User::from),
            labels: labels_from(issue.labels),
            url: issue.url,
            branch_name: issue.branch_name,
            team_id: issue.team.id.into(),
            updated_at: issue.updated_at.0.into(),
            parent: issue.parent.map(ParentIssue::from),
        }
    }
}

fn pull_request(attachment: issue::Attachment) -> Option<PullRequest> {
    let url = WebUrl::parse(&attachment.url)?;
    let is_pull = url.path().contains("/pull/") || url.path().contains("/merge_requests/");

    is_pull.then(|| {
        let field = |name| attachment.metadata.0.get(name);
        let draft = field("draft").and_then(serde_json::Value::as_bool) == Some(true);
        let state = match field("status").and_then(serde_json::Value::as_str) {
            Some("merged") => Some(PullRequestState::Merged),
            Some("closed") => Some(PullRequestState::Closed),
            Some("draft") => Some(PullRequestState::Draft),
            Some(_) if draft => Some(PullRequestState::Draft),
            Some(_) => Some(PullRequestState::Open),
            None => None,
        };

        PullRequest {
            title: attachment.title,
            url,
            state,
            subtitle: attachment.subtitle.filter(|text| !text.is_empty()),
            linked_at: Some(attachment.created_at.0.into()),
            updated_at: Some(attachment.updated_at.0.into()),
        }
    })
}

impl From<issue::Issue> for IssueDetail {
    fn from(issue: issue::Issue) -> Self {
        Self {
            id: issue.id.into(),
            identifier: issue.identifier,
            title: issue.title,
            description: issue.description,
            url: issue.url,
            state: issue.state.into(),
            priority: Priority::from(issue.priority as u8),
            assignee: issue.assignee.map(User::from),
            labels: labels_from(issue.labels),
            comments: issue
                .comments
                .nodes
                .into_iter()
                .map(|c| {
                    let (author, is_mine) = match c.user {
                        Some(user) => (Some(user.display_name), user.is_me),
                        None => (None, false),
                    };

                    Comment {
                        id: c.id.into(),
                        parent_id: c.parent.map(|p| p.id.into()),
                        author,
                        is_mine,
                        body: c.body,
                        created_at: c.created_at.0.into(),
                        reactions: c.reactions.into_iter().map(Reaction::from).collect(),
                    }
                })
                .collect(),
            reactions: issue.reactions.into_iter().map(Reaction::from).collect(),
            branch_name: issue.branch_name,
            team_id: issue.team.id.into(),
            updated_at: issue.updated_at.0.into(),
            parent: issue.parent.map(IssueSummary::from),
            children: issue
                .children
                .nodes
                .into_iter()
                .map(IssueSummary::from)
                .collect(),
            pull_requests: issue
                .attachments
                .nodes
                .into_iter()
                .filter_map(pull_request)
                .collect(),
        }
    }
}

impl From<crate::api::queries::labels::IssueLabel> for Label {
    fn from(label: crate::api::queries::labels::IssueLabel) -> Self {
        Self {
            id: label.id.into(),
            name: label.name,
            colour: Rgb::parse_hex(&label.colour),
        }
    }
}

impl From<issue::Reaction> for Reaction {
    fn from(reaction: issue::Reaction) -> Self {
        Self {
            id: reaction.id.into(),
            emoji: reaction.emoji,
            mine: reaction.user.is_some_and(|user| user.is_me),
        }
    }
}

impl From<Notification> for NotificationItem {
    fn from(notification: Notification) -> Self {
        match notification {
            Notification::IssueNotification(fields) => Self {
                id: fields.id.into(),
                title: fields.title,
                what: describe_notification(
                    &fields.kind,
                    fields
                        .actor
                        .as_ref()
                        .map(|actor| actor.display_name.as_str()),
                    fields.parent_comment_id.is_some(),
                ),
                issue: Some(fields.issue.into()),
                comment_id: fields
                    .comment_id
                    .map(|id| CommentId::from(cynic::Id::new(id))),
                created_at: fields.created_at.0.into(),
                is_read: fields.read_at.is_some(),
                grouping_key: fields.grouping_key,
            },
            Notification::Other(fields) => Self {
                id: fields.id.into(),
                title: fields.title,
                what: describe_notification(
                    &fields.kind,
                    fields
                        .actor
                        .as_ref()
                        .map(|actor| actor.display_name.as_str()),
                    false,
                ),
                issue: None,
                comment_id: None,
                created_at: fields.created_at.0.into(),
                is_read: fields.read_at.is_some(),
                grouping_key: fields.grouping_key,
            },
        }
    }
}

impl From<custom_views::ViewPreferencesValues> for ViewPreferences {
    fn from(values: custom_views::ViewPreferencesValues) -> Self {
        let default = Self::default();
        let direction = match values.view_ordering_direction.as_deref() {
            Some("asc") => OrderDirection::Reversed,
            _ => OrderDirection::Usual,
        };

        Self {
            grouping: match values.issue_grouping.as_deref() {
                Some("none" | "noGrouping") => GroupBy::None,
                Some("priority") => GroupBy::Priority,
                Some("assignee") => GroupBy::Assignee,
                Some("parent" | "issue" | "parentIssue") => GroupBy::Parent,
                _ => default.grouping,
            },
            ordering: match values.view_ordering.as_deref() {
                Some("priority") => Order::Priority(direction),
                Some("dateUpdated") => Order::Updated(direction),
                _ => default.ordering,
            },
        }
    }
}

impl From<custom_views::CustomView> for SavedView {
    fn from(view: custom_views::CustomView) -> Self {
        Self {
            id: view.id.into(),
            name: view.name,
            slug: view.slug_id,
        }
    }
}

impl From<teams::TeamNode> for Team {
    fn from(team: teams::TeamNode) -> Self {
        Self {
            id: team.id.into(),
            name: team.name,
            key: team.key,
            triage_enabled: team.triage_enabled,
        }
    }
}

impl From<team_options::User> for User {
    fn from(user: team_options::User) -> Self {
        Self {
            id: user.id.into(),
            name: user.name,
            display_name: user.display_name,
            url: user.url,
            is_me: user.is_me,
        }
    }
}

impl From<users::SearchedUser> for User {
    fn from(user: users::SearchedUser) -> Self {
        Self {
            id: user.id.into(),
            name: user.name,
            display_name: user.display_name,
            url: user.url,
            is_me: user.is_me,
        }
    }
}

impl From<viewer::User> for User {
    fn from(user: viewer::User) -> Self {
        Self {
            id: user.id.into(),
            name: user.name,
            display_name: user.display_name,
            url: user.url,
            is_me: user.is_me,
        }
    }
}

impl From<team_options::WorkflowState> for StateOption {
    fn from(state: team_options::WorkflowState) -> Self {
        Self {
            id: state.id.into(),
            name: state.name,
            state_type: StateType::from_api(&state.state_type),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::api::queries::scalars::{DateTime, JsonObject};

    #[test]
    fn only_a_pull_request_on_the_web_is_listed() {
        let now = || DateTime("2026-07-17T01:00:00.000Z".into());
        let listed = |url: &str| {
            pull_request(issue::Attachment {
                title: "Replace the flue damper".into(),
                subtitle: None,
                url: url.into(),
                created_at: now(),
                updated_at: now(),
                metadata: JsonObject(serde_json::Value::Null),
            })
            .is_some()
        };

        assert!(listed("https://github.com/dans-donuts/oven/pull/7"));
        assert!(!listed("file:///Applications/Calculator.app/pull/7"));
        assert!(!listed("/Applications/Calculator.app/pull/7"));
        assert!(!listed("https://example.com/?next=/pull/7"));
    }

    #[test]
    fn a_views_ordering_direction_is_read_from_its_preferences() {
        let ordering = |ordering: &str, direction: Option<&str>| {
            ViewPreferences::from(custom_views::ViewPreferencesValues {
                issue_grouping: None,
                view_ordering: Some(ordering.into()),
                view_ordering_direction: direction.map(str::to_string),
            })
            .ordering
        };
        let usual = OrderDirection::Usual;
        let reversed = OrderDirection::Reversed;

        assert_eq!(ordering("priority", Some("asc")), Order::Priority(reversed));
        assert_eq!(ordering("priority", Some("desc")), Order::Priority(usual));
        assert_eq!(ordering("priority", None), Order::Priority(usual));
        assert_eq!(
            ordering("dateUpdated", Some("asc")),
            Order::Updated(reversed)
        );
        assert_eq!(ordering("dateUpdated", Some("desc")), Order::Updated(usual));
        assert_eq!(ordering("dateUpdated", None), Order::Updated(usual));
    }
}
