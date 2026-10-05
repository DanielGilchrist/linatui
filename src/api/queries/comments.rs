use cynic::{InputObject, QueryFragment, QueryVariables};

use super::payloads::DeletePayload;
use super::schema;

#[derive(Debug, Clone, InputObject)]
#[cynic(schema_path = "schema.graphql")]
pub struct CommentCreateInput {
    #[cynic(skip_serializing_if = "Option::is_none")]
    pub issue_id: Option<String>,
    #[cynic(skip_serializing_if = "Option::is_none")]
    pub body: Option<String>,
    #[cynic(skip_serializing_if = "Option::is_none")]
    pub parent_id: Option<String>,
}

#[derive(Debug, QueryVariables)]
pub struct CommentCreateVariables {
    pub input: CommentCreateInput,
}

#[derive(Debug, QueryFragment)]
#[cynic(schema_path = "schema.graphql")]
pub struct CommentPayload {
    pub success: bool,
}

#[derive(Debug, QueryFragment)]
#[cynic(
    schema_path = "schema.graphql",
    graphql_type = "Mutation",
    variables = "CommentCreateVariables"
)]
pub struct CommentCreateMutation {
    #[arguments(input: $input)]
    pub comment_create: CommentPayload,
}

#[derive(Debug, Clone, InputObject)]
#[cynic(schema_path = "schema.graphql")]
pub struct CommentUpdateInput {
    #[cynic(skip_serializing_if = "Option::is_none")]
    pub body: Option<String>,
}

#[derive(Debug, QueryVariables)]
pub struct CommentUpdateVariables {
    pub id: String,
    pub input: CommentUpdateInput,
}

#[derive(Debug, QueryFragment)]
#[cynic(
    schema_path = "schema.graphql",
    graphql_type = "Mutation",
    variables = "CommentUpdateVariables"
)]
pub struct CommentUpdateMutation {
    #[arguments(id: $id, input: $input)]
    pub comment_update: CommentPayload,
}

#[derive(Debug, QueryVariables)]
pub struct CommentDeleteVariables {
    pub id: String,
}

#[derive(Debug, QueryFragment)]
#[cynic(
    schema_path = "schema.graphql",
    graphql_type = "Mutation",
    variables = "CommentDeleteVariables"
)]
pub struct CommentDeleteMutation {
    #[arguments(id: $id)]
    pub comment_delete: DeletePayload,
}
