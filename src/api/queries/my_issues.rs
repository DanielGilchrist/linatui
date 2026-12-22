use cynic::{InputObject, QueryFragment, QueryVariables};

use super::scalars::DateTime;
use super::schema;

#[derive(Debug, Clone, Default, InputObject)]
#[cynic(schema_path = "schema.graphql")]
pub struct BooleanComparator {
    #[cynic(skip_serializing_if = "Option::is_none")]
    pub eq: Option<bool>,
}

#[derive(Debug, Clone, Default, InputObject)]
#[cynic(schema_path = "schema.graphql")]
pub struct StringComparator {
    #[cynic(skip_serializing_if = "Option::is_none")]
    pub eq_ignore_case: Option<String>,
    #[cynic(skip_serializing_if = "Option::is_none")]
    pub neq_ignore_case: Option<String>,
    #[cynic(skip_serializing_if = "Option::is_none")]
    pub contains_ignore_case: Option<String>,
    #[cynic(skip_serializing_if = "Option::is_none")]
    pub not_contains_ignore_case: Option<String>,
    #[cynic(skip_serializing_if = "Option::is_none", rename = "in")]
    pub in_: Option<Vec<String>>,
    #[cynic(skip_serializing_if = "Option::is_none")]
    pub nin: Option<Vec<String>>,
}

#[derive(Debug, Clone, Default, InputObject)]
#[cynic(schema_path = "schema.graphql")]
pub struct NumberComparator {
    #[cynic(skip_serializing_if = "Option::is_none")]
    pub eq: Option<f64>,
    #[cynic(skip_serializing_if = "Option::is_none")]
    pub neq: Option<f64>,
}

#[derive(Debug, Clone, Default, InputObject)]
#[cynic(schema_path = "schema.graphql")]
pub struct NullableNumberComparator {
    #[cynic(skip_serializing_if = "Option::is_none")]
    pub eq: Option<f64>,
    #[cynic(skip_serializing_if = "Option::is_none")]
    pub neq: Option<f64>,
}

#[derive(Debug, Clone, Default, InputObject)]
#[cynic(schema_path = "schema.graphql", graphql_type = "IDComparator")]
pub struct IdComparator {
    #[cynic(skip_serializing_if = "Option::is_none")]
    pub eq: Option<cynic::Id>,
    #[cynic(skip_serializing_if = "Option::is_none", rename = "in")]
    pub in_: Option<Vec<cynic::Id>>,
}

#[derive(Debug, Clone, Default, InputObject)]
#[cynic(schema_path = "schema.graphql")]
pub struct NullableUserFilter {
    #[cynic(skip_serializing_if = "Option::is_none")]
    pub is_me: Option<BooleanComparator>,
    #[cynic(skip_serializing_if = "Option::is_none")]
    pub display_name: Option<StringComparator>,
    #[cynic(skip_serializing_if = "Option::is_none")]
    pub null: Option<bool>,
}

#[derive(Debug, Clone, Default, InputObject)]
#[cynic(schema_path = "schema.graphql")]
pub struct NullableCycleFilter {
    #[cynic(skip_serializing_if = "Option::is_none")]
    pub is_active: Option<BooleanComparator>,
    #[cynic(skip_serializing_if = "Option::is_none")]
    pub is_next: Option<BooleanComparator>,
    #[cynic(skip_serializing_if = "Option::is_none")]
    pub is_previous: Option<BooleanComparator>,
    #[cynic(skip_serializing_if = "Option::is_none")]
    pub number: Option<NumberComparator>,
    #[cynic(skip_serializing_if = "Option::is_none")]
    pub null: Option<bool>,
}

#[derive(Debug, Clone, Default, InputObject)]
#[cynic(schema_path = "schema.graphql")]
pub struct IssueLabelFilter {
    #[cynic(skip_serializing_if = "Option::is_none")]
    pub name: Option<StringComparator>,
}

#[derive(Debug, Clone, Default, InputObject)]
#[cynic(schema_path = "schema.graphql")]
pub struct IssueLabelCollectionFilter {
    #[cynic(skip_serializing_if = "Option::is_none")]
    pub some: Option<IssueLabelFilter>,
    #[cynic(skip_serializing_if = "Option::is_none")]
    pub every: Option<IssueLabelFilter>,
}

#[derive(Debug, Clone, Default, InputObject)]
#[cynic(schema_path = "schema.graphql")]
pub struct TeamFilter {
    #[cynic(skip_serializing_if = "Option::is_none")]
    pub id: Option<IdComparator>,
    #[cynic(skip_serializing_if = "Option::is_none")]
    pub key: Option<StringComparator>,
}

#[derive(Debug, Clone, Default, InputObject)]
#[cynic(schema_path = "schema.graphql")]
pub struct WorkflowStateFilter {
    #[cynic(skip_serializing_if = "Option::is_none")]
    pub name: Option<StringComparator>,
    #[cynic(skip_serializing_if = "Option::is_none", rename = "type")]
    pub type_: Option<StringComparator>,
}

#[derive(Debug, Clone, Default, InputObject)]
#[cynic(schema_path = "schema.graphql")]
pub struct NullableIssueFilter {
    #[cynic(skip_serializing_if = "Option::is_none")]
    pub number: Option<NumberComparator>,
    #[cynic(skip_serializing_if = "Option::is_none")]
    pub team: Option<TeamFilter>,
    #[cynic(skip_serializing_if = "Option::is_none")]
    pub parent: Option<Box<NullableIssueFilter>>,
}

#[derive(Debug, Clone, Default, InputObject)]
#[cynic(schema_path = "schema.graphql")]
pub struct IssueFilter {
    #[cynic(skip_serializing_if = "Option::is_none")]
    pub id: Option<IdComparator>,
    #[cynic(skip_serializing_if = "Option::is_none")]
    pub assignee: Option<NullableUserFilter>,
    #[cynic(skip_serializing_if = "Option::is_none")]
    pub creator: Option<NullableUserFilter>,
    #[cynic(skip_serializing_if = "Option::is_none")]
    pub state: Option<WorkflowStateFilter>,
    #[cynic(skip_serializing_if = "Option::is_none")]
    pub team: Option<TeamFilter>,
    #[cynic(skip_serializing_if = "Option::is_none")]
    pub priority: Option<NullableNumberComparator>,
    #[cynic(skip_serializing_if = "Option::is_none")]
    pub cycle: Option<NullableCycleFilter>,
    #[cynic(skip_serializing_if = "Option::is_none")]
    pub labels: Option<IssueLabelCollectionFilter>,
    #[cynic(skip_serializing_if = "Option::is_none")]
    pub parent: Option<NullableIssueFilter>,
    #[cynic(skip_serializing_if = "Option::is_none")]
    pub and: Option<Vec<IssueFilter>>,
    #[cynic(skip_serializing_if = "Option::is_none")]
    pub or: Option<Vec<IssueFilter>>,
}

#[derive(Debug, QueryVariables)]
pub struct IssuesVariables {
    pub filter: Option<IssueFilter>,
    pub first: Option<i32>,
    pub after: Option<String>,
}

#[derive(Debug, Clone, QueryFragment)]
#[cynic(schema_path = "schema.graphql")]
pub struct PageInfo {
    pub has_next_page: bool,
    pub end_cursor: Option<String>,
}

#[derive(Debug, Clone, QueryFragment)]
#[cynic(schema_path = "schema.graphql")]
pub struct WorkflowState {
    pub name: String,
    #[cynic(rename = "type")]
    pub state_type: String,
}

#[derive(Debug, Clone, QueryFragment)]
#[cynic(schema_path = "schema.graphql")]
pub struct User {
    pub display_name: String,
    pub is_me: bool,
}

#[derive(Debug, Clone, QueryFragment)]
#[cynic(schema_path = "schema.graphql")]
pub struct IssueLabel {
    pub id: cynic::Id,
    pub name: String,
    #[cynic(rename = "color")]
    pub colour: String,
}

#[derive(Debug, Clone, QueryFragment)]
#[cynic(schema_path = "schema.graphql")]
pub struct IssueLabelConnection {
    pub nodes: Vec<IssueLabel>,
}

#[derive(Debug, Clone, QueryFragment)]
#[cynic(schema_path = "schema.graphql")]
pub struct Team {
    pub id: cynic::Id,
}

#[derive(Debug, Clone, QueryFragment)]
#[cynic(schema_path = "schema.graphql", graphql_type = "Issue")]
pub struct ParentIssue {
    pub id: cynic::Id,
    pub identifier: String,
    pub title: Option<String>,
}

#[derive(Debug, Clone, QueryFragment)]
#[cynic(schema_path = "schema.graphql")]
pub struct Issue {
    pub id: cynic::Id,
    pub identifier: String,
    pub title: Option<String>,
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
pub struct IssueConnection {
    pub nodes: Vec<Issue>,
    pub page_info: PageInfo,
}

#[derive(Debug, QueryFragment)]
#[cynic(
    schema_path = "schema.graphql",
    graphql_type = "Query",
    variables = "IssuesVariables"
)]
pub struct IssuesQuery {
    #[arguments(filter: $filter, first: $first, after: $after)]
    pub issues: IssueConnection,
}
