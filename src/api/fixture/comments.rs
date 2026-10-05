use super::FixtureClient;
use crate::api::model::{CommentId, IssueId};
use crate::api::{ApiResult, CommentsApi};

#[async_trait::async_trait]
impl CommentsApi for FixtureClient {
    async fn create_comment(
        &self,
        _issue_id: &IssueId,
        _body: &str,
        _parent_id: Option<&CommentId>,
    ) -> ApiResult<()> {
        Ok(())
    }

    async fn update_comment(&self, _comment_id: &CommentId, _body: &str) -> ApiResult<()> {
        Ok(())
    }

    async fn delete_comment(&self, _comment_id: &CommentId) -> ApiResult<()> {
        Ok(())
    }
}
