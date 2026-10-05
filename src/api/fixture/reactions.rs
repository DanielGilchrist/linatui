use super::FixtureClient;
use crate::api::model::{ReactionId, ReactionTarget};
use crate::api::{ApiResult, ReactionsApi};

#[async_trait::async_trait]
impl ReactionsApi for FixtureClient {
    async fn create_reaction(&self, _target: &ReactionTarget, _emoji: &str) -> ApiResult<()> {
        Ok(())
    }

    async fn delete_reaction(&self, _reaction_id: &ReactionId) -> ApiResult<()> {
        Ok(())
    }
}
