use cynic::{QueryFragment, QueryVariables};

use super::schema;

#[derive(Debug, Clone, QueryFragment)]
#[cynic(schema_path = "schema.graphql")]
pub struct WorkflowState {
    pub id: cynic::Id,
    pub name: String,
    #[cynic(rename = "type")]
    pub state_type: String,
    pub position: f64,
}

#[derive(Debug, Clone, QueryFragment)]
#[cynic(schema_path = "schema.graphql")]
pub struct WorkflowStateConnection {
    pub nodes: Vec<WorkflowState>,
}

#[derive(Debug, Clone, QueryFragment)]
#[cynic(schema_path = "schema.graphql")]
pub struct User {
    pub id: cynic::Id,
    pub name: String,
    pub display_name: String,
    pub url: String,
    pub is_me: bool,
}

#[derive(Debug, Clone, QueryFragment)]
#[cynic(schema_path = "schema.graphql")]
pub struct UserConnection {
    pub nodes: Vec<User>,
}

#[derive(Debug, QueryFragment)]
#[cynic(schema_path = "schema.graphql", graphql_type = "Team")]
pub struct TeamStates {
    pub states: WorkflowStateConnection,
}

#[derive(Debug, QueryFragment)]
#[cynic(schema_path = "schema.graphql", graphql_type = "Team")]
pub struct TeamMembers {
    pub members: UserConnection,
}

#[derive(Debug, QueryVariables)]
pub struct TeamVariables {
    pub id: String,
}

#[derive(Debug, QueryFragment)]
#[cynic(
    schema_path = "schema.graphql",
    graphql_type = "Query",
    variables = "TeamVariables"
)]
pub struct TeamStatesQuery {
    #[arguments(id: $id)]
    pub team: Option<TeamStates>,
}

#[derive(Debug, QueryFragment)]
#[cynic(
    schema_path = "schema.graphql",
    graphql_type = "Query",
    variables = "TeamVariables"
)]
pub struct TeamMembersQuery {
    #[arguments(id: $id)]
    pub team: Option<TeamMembers>,
}
