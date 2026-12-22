use cynic::{QueryFragment, QueryVariables};

use super::my_issues::{IssueLabelConnection, ParentIssue, Team, User, WorkflowState};
use super::scalars::{DateTime, JsonObject};
use super::schema;

#[derive(Debug, Clone, QueryFragment)]
#[cynic(schema_path = "schema.graphql", graphql_type = "Comment")]
pub struct CommentParent {
    pub id: cynic::Id,
}

#[derive(Debug, Clone, QueryFragment)]
#[cynic(schema_path = "schema.graphql", graphql_type = "User")]
pub struct ReactionUser {
    pub is_me: bool,
}

#[derive(Debug, Clone, QueryFragment)]
#[cynic(schema_path = "schema.graphql")]
pub struct Reaction {
    pub id: cynic::Id,
    pub emoji: String,
    pub user: Option<ReactionUser>,
}

#[derive(Debug, Clone, QueryFragment)]
#[cynic(schema_path = "schema.graphql")]
pub struct Comment {
    pub id: cynic::Id,
    pub body: String,
    pub created_at: DateTime,
    pub user: Option<User>,
    pub parent: Option<CommentParent>,
    pub reactions: Vec<Reaction>,
}

#[derive(Debug, Clone, QueryFragment)]
#[cynic(schema_path = "schema.graphql")]
pub struct CommentConnection {
    pub nodes: Vec<Comment>,
}

#[derive(Debug, Clone, QueryFragment)]
#[cynic(schema_path = "schema.graphql", graphql_type = "Issue")]
pub struct ChildIssue {
    pub id: cynic::Id,
    pub identifier: String,
    pub title: Option<String>,
    pub priority: f64,
    pub state: WorkflowState,
    pub assignee: Option<User>,
}

#[derive(Debug, Clone, QueryFragment)]
#[cynic(schema_path = "schema.graphql", graphql_type = "IssueConnection")]
pub struct ChildIssueConnection {
    pub nodes: Vec<ChildIssue>,
}

#[derive(Debug, Clone, QueryFragment)]
#[cynic(schema_path = "schema.graphql")]
pub struct Attachment {
    pub title: String,
    pub url: String,
    pub metadata: JsonObject,
}

#[derive(Debug, Clone, QueryFragment)]
#[cynic(schema_path = "schema.graphql")]
pub struct AttachmentConnection {
    pub nodes: Vec<Attachment>,
}

#[derive(Debug, Clone, QueryFragment)]
#[cynic(schema_path = "schema.graphql")]
pub struct Issue {
    pub id: cynic::Id,
    pub identifier: String,
    pub title: Option<String>,
    pub description: Option<String>,
    pub url: String,
    pub branch_name: String,
    pub priority: f64,
    pub updated_at: DateTime,
    pub state: WorkflowState,
    pub team: Team,
    pub assignee: Option<User>,
    pub labels: IssueLabelConnection,
    pub comments: CommentConnection,
    pub reactions: Vec<Reaction>,
    pub parent: Option<ParentIssue>,
    #[arguments(first: 50)]
    pub children: ChildIssueConnection,
    #[arguments(first: 20)]
    pub attachments: AttachmentConnection,
}

#[derive(Debug, QueryFragment)]
#[cynic(
    schema_path = "schema.graphql",
    graphql_type = "Query",
    variables = "IssueVariables"
)]
pub struct IssueQuery {
    #[arguments(id: $id)]
    pub issue: Option<Issue>,
}

#[derive(Debug, QueryVariables)]
pub struct IssueVariables {
    pub id: String,
}
