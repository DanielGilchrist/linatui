use cynic::MutationBuilder;

use super::Client;
use crate::api::error::ApiResult;
use crate::api::model::{ReactionId, ReactionTarget};
use crate::api::queries::reactions::{
    ReactionCreateInput, ReactionCreateMutation, ReactionCreateVariables, ReactionDeleteMutation,
    ReactionDeleteVariables,
};
use crate::api::ReactionsApi;

#[async_trait::async_trait]
impl ReactionsApi for Client {
    async fn create_reaction(&self, target: &ReactionTarget, emoji: &str) -> ApiResult<()> {
        let (comment_id, issue_id) = match target {
            ReactionTarget::Comment(id) => (Some(id.to_string()), None),
            ReactionTarget::Issue(id) => (None, Some(id.to_string())),
        };

        let operation = ReactionCreateMutation::build(ReactionCreateVariables {
            input: ReactionCreateInput {
                comment_id,
                issue_id,
                emoji: emoji.to_string(),
            },
        });

        self.run_mutation(operation).await
    }

    async fn delete_reaction(&self, reaction_id: &ReactionId) -> ApiResult<()> {
        let operation = ReactionDeleteMutation::build(ReactionDeleteVariables {
            id: reaction_id.to_string(),
        });

        self.run_mutation(operation).await
    }
}
