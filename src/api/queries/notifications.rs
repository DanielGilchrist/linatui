use cynic::{InlineFragments, InputObject, QueryFragment, QueryVariables};

use super::my_issues::{Issue, PageInfo};
use super::scalars::DateTime;
use super::schema;

#[derive(Debug, QueryFragment)]
#[cynic(
    schema_path = "schema.graphql",
    graphql_type = "Query",
    variables = "NotificationsVariables"
)]
pub struct NotificationsQuery {
    #[arguments(first: $first, after: $after)]
    pub notifications: NotificationConnection,
}

#[derive(Debug, QueryVariables)]
pub struct NotificationsVariables {
    pub first: Option<i32>,
    pub after: Option<String>,
}

#[derive(Debug, QueryFragment)]
#[cynic(schema_path = "schema.graphql")]
pub struct NotificationConnection {
    pub nodes: Vec<Notification>,
    pub page_info: PageInfo,
}

#[derive(Debug, InlineFragments)]
#[cynic(schema_path = "schema.graphql", graphql_type = "Notification")]
pub enum Notification {
    IssueNotification(Box<IssueNotificationFields>),
    #[cynic(fallback)]
    Other(OtherNotificationFields),
}

#[derive(Debug, QueryFragment)]
#[cynic(schema_path = "schema.graphql", graphql_type = "User")]
pub struct Actor {
    pub display_name: String,
}

#[derive(Debug, QueryFragment)]
#[cynic(schema_path = "schema.graphql", graphql_type = "IssueNotification")]
pub struct IssueNotificationFields {
    pub id: cynic::Id,
    pub title: String,
    #[cynic(rename = "type")]
    pub kind: String,
    pub actor: Option<Actor>,
    pub issue: Issue,
    pub comment_id: Option<String>,
    pub parent_comment_id: Option<String>,
    pub created_at: DateTime,
    pub read_at: Option<DateTime>,
    pub grouping_key: String,
}

#[derive(Debug, QueryFragment)]
#[cynic(schema_path = "schema.graphql", graphql_type = "Notification")]
pub struct OtherNotificationFields {
    pub id: cynic::Id,
    pub title: String,
    #[cynic(rename = "type")]
    pub kind: String,
    pub actor: Option<Actor>,
    pub created_at: DateTime,
    pub read_at: Option<DateTime>,
    pub grouping_key: String,
}

#[derive(Debug, Clone, InputObject)]
#[cynic(schema_path = "schema.graphql")]
pub struct NotificationEntityInput {
    #[cynic(skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    #[cynic(skip_serializing_if = "Option::is_none")]
    pub issue_id: Option<String>,
}

#[derive(Debug, QueryFragment)]
#[cynic(schema_path = "schema.graphql")]
pub struct NotificationBatchActionPayload {
    pub success: bool,
}

#[derive(Debug, QueryVariables)]
pub struct MarkReadVariables {
    pub input: NotificationEntityInput,
    pub read_at: DateTime,
}

#[derive(Debug, QueryFragment)]
#[cynic(
    schema_path = "schema.graphql",
    graphql_type = "Mutation",
    variables = "MarkReadVariables"
)]
pub struct MarkReadMutation {
    #[arguments(input: $input, readAt: $read_at)]
    pub notification_mark_read_all: NotificationBatchActionPayload,
}

#[derive(Debug, QueryVariables)]
pub struct MarkUnreadVariables {
    pub input: NotificationEntityInput,
}

#[derive(Debug, QueryFragment)]
#[cynic(
    schema_path = "schema.graphql",
    graphql_type = "Mutation",
    variables = "MarkUnreadVariables"
)]
pub struct MarkUnreadMutation {
    #[arguments(input: $input)]
    pub notification_mark_unread_all: NotificationBatchActionPayload,
}
