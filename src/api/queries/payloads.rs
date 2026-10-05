use cynic::QueryFragment;

use super::schema;

#[derive(Debug, QueryFragment)]
#[cynic(schema_path = "schema.graphql")]
pub struct DeletePayload {
    pub success: bool,
}
