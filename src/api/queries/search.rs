use cynic::{QueryFragment, QueryVariables};

use super::my_issues::{IssueLabelConnection, PageInfo, ParentIssue, Team, User, WorkflowState};
use super::scalars::DateTime;
use super::schema;

#[derive(Debug, QueryVariables)]
pub struct SearchVariables {
    pub term: String,
    pub first: Option<i32>,
    pub after: Option<String>,
}

#[derive(Debug, Clone, QueryFragment)]
#[cynic(schema_path = "schema.graphql")]
pub struct IssueSearchResult {
    pub id: cynic::Id,
    pub identifier: String,
    pub title: String,
    pub priority: f64,
    pub url: String,
    pub branch_name: String,
    pub updated_at: DateTime,
    pub state: WorkflowState,
    pub team: Team,
    pub assignee: Option<User>,
    #[arguments(first: 10)]
    pub labels: IssueLabelConnection,
    pub parent: Option<ParentIssue>,
}

#[derive(Debug, QueryFragment)]
#[cynic(schema_path = "schema.graphql")]
pub struct IssueSearchPayload {
    pub nodes: Vec<IssueSearchResult>,
    pub page_info: PageInfo,
}

#[derive(Debug, QueryFragment)]
#[cynic(
    schema_path = "schema.graphql",
    graphql_type = "Query",
    variables = "SearchVariables"
)]
pub struct SearchIssuesQuery {
    #[arguments(term: $term, first: $first, after: $after)]
    pub search_issues: IssueSearchPayload,
}
