use cynic::MutationBuilder;

use super::Client;
use crate::api::error::ApiResult;
use crate::api::model::{CommentId, IssueId};
use crate::api::queries::comments::{
    CommentCreateInput, CommentCreateMutation, CommentCreateVariables, CommentDeleteMutation,
    CommentDeleteVariables, CommentUpdateInput, CommentUpdateMutation, CommentUpdateVariables,
};
use crate::api::CommentsApi;

#[async_trait::async_trait]
impl CommentsApi for Client {
    async fn create_comment(
        &self,
        issue_id: &IssueId,
        body: &str,
        parent_id: Option<&CommentId>,
    ) -> ApiResult<()> {
        let operation = CommentCreateMutation::build(CommentCreateVariables {
            input: CommentCreateInput {
                issue_id: Some(issue_id.to_string()),
                body: Some(body.to_string()),
                parent_id: parent_id.map(CommentId::to_string),
            },
        });

        self.run_mutation(operation).await
    }

    async fn update_comment(&self, comment_id: &CommentId, body: &str) -> ApiResult<()> {
        let operation = CommentUpdateMutation::build(CommentUpdateVariables {
            id: comment_id.to_string(),
            input: CommentUpdateInput {
                body: Some(body.to_string()),
            },
        });

        self.run_mutation(operation).await
    }

    async fn delete_comment(&self, comment_id: &CommentId) -> ApiResult<()> {
        let operation = CommentDeleteMutation::build(CommentDeleteVariables {
            id: comment_id.to_string(),
        });

        self.run_mutation(operation).await
    }
}
