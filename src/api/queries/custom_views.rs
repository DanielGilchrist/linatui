use cynic::{QueryFragment, QueryVariables};

use super::my_issues::{IssueConnection, PageInfo};
use super::schema;

#[derive(Debug, QueryVariables)]
pub struct CustomViewsVariables {
    pub first: Option<i32>,
    pub after: Option<String>,
}

#[derive(Debug, Clone, QueryFragment)]
#[cynic(schema_path = "schema.graphql")]
pub struct CustomView {
    pub id: cynic::Id,
    pub name: String,
    pub slug_id: String,
    pub model_name: String,
}

#[derive(Debug, Clone, QueryFragment)]
#[cynic(schema_path = "schema.graphql")]
pub struct ViewPreferencesValues {
    pub issue_grouping: Option<String>,
    pub view_ordering: Option<String>,
    pub view_ordering_direction: Option<String>,
}

#[derive(Debug, QueryFragment)]
#[cynic(schema_path = "schema.graphql")]
pub struct CustomViewConnection {
    pub nodes: Vec<CustomView>,
    pub page_info: PageInfo,
}

#[derive(Debug, QueryFragment)]
#[cynic(
    schema_path = "schema.graphql",
    graphql_type = "Query",
    variables = "CustomViewsVariables"
)]
pub struct CustomViewsQuery {
    #[arguments(first: $first, after: $after)]
    pub custom_views: CustomViewConnection,
}

#[derive(Debug, QueryVariables)]
pub struct CustomViewIssuesVariables {
    pub id: String,
    pub first: Option<i32>,
    pub after: Option<String>,
}

#[derive(Debug, QueryFragment)]
#[cynic(
    schema_path = "schema.graphql",
    graphql_type = "CustomView",
    variables = "CustomViewIssuesVariables"
)]
pub struct CustomViewIssues {
    pub view_preferences_values: Option<ViewPreferencesValues>,
    #[arguments(first: $first, after: $after)]
    pub issues: IssueConnection,
}

#[derive(Debug, QueryFragment)]
#[cynic(
    schema_path = "schema.graphql",
    graphql_type = "Query",
    variables = "CustomViewIssuesVariables"
)]
pub struct CustomViewIssuesQuery {
    #[arguments(id: $id)]
    pub custom_view: CustomViewIssues,
}
