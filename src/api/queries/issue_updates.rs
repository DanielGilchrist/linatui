use cynic::{InputObject, QueryFragment, QueryVariables};

use super::schema;

#[derive(Debug, Clone, InputObject)]
#[cynic(schema_path = "schema.graphql", graphql_type = "IssueUpdateInput")]
pub struct StatusInput {
    #[cynic(skip_serializing_if = "Option::is_none")]
    pub state_id: Option<String>,
}

#[derive(Debug, Clone, InputObject)]
#[cynic(schema_path = "schema.graphql", graphql_type = "IssueUpdateInput")]
pub struct PriorityInput {
    pub priority: i32,
}

#[derive(Debug, Clone, InputObject)]
#[cynic(schema_path = "schema.graphql", graphql_type = "IssueUpdateInput")]
pub struct LabelsInput {
    #[cynic(skip_serializing_if = "Option::is_none")]
    pub added_label_ids: Option<Vec<String>>,
    #[cynic(skip_serializing_if = "Option::is_none")]
    pub removed_label_ids: Option<Vec<String>>,
}

// No `skip_serializing_if`: `None` serialises as explicit `null`, which unassigns.
// TODO: fold back into one input via MaybeUndefined once https://codeberg.org/obmarg/cynic/issues/125 lands.
#[derive(Debug, Clone, InputObject)]
#[cynic(schema_path = "schema.graphql", graphql_type = "IssueUpdateInput")]
pub struct AssigneeInput {
    pub assignee_id: Option<String>,
}

#[derive(Debug, QueryVariables)]
pub struct StatusVariables {
    pub id: String,
    pub input: StatusInput,
}

#[derive(Debug, QueryVariables)]
pub struct AssigneeVariables {
    pub id: String,
    pub input: AssigneeInput,
}

#[derive(Debug, QueryVariables)]
pub struct PriorityVariables {
    pub id: String,
    pub input: PriorityInput,
}

#[derive(Debug, QueryVariables)]
pub struct LabelsVariables {
    pub id: String,
    pub input: LabelsInput,
}

#[derive(Debug, QueryFragment)]
#[cynic(schema_path = "schema.graphql")]
pub struct IssuePayload {
    pub success: bool,
}

#[derive(Debug, QueryFragment)]
#[cynic(
    schema_path = "schema.graphql",
    graphql_type = "Mutation",
    variables = "StatusVariables"
)]
pub struct StatusMutation {
    #[arguments(id: $id, input: $input)]
    pub issue_update: IssuePayload,
}

#[derive(Debug, QueryFragment)]
#[cynic(
    schema_path = "schema.graphql",
    graphql_type = "Mutation",
    variables = "PriorityVariables"
)]
pub struct PriorityMutation {
    #[arguments(id: $id, input: $input)]
    pub issue_update: IssuePayload,
}

#[derive(Debug, QueryFragment)]
#[cynic(
    schema_path = "schema.graphql",
    graphql_type = "Mutation",
    variables = "LabelsVariables"
)]
pub struct LabelsMutation {
    #[arguments(id: $id, input: $input)]
    pub issue_update: IssuePayload,
}

#[derive(Debug, QueryFragment)]
#[cynic(
    schema_path = "schema.graphql",
    graphql_type = "Mutation",
    variables = "AssigneeVariables"
)]
pub struct AssigneeMutation {
    #[arguments(id: $id, input: $input)]
    pub issue_update: IssuePayload,
}
