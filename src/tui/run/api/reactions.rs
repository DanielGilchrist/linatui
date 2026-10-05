use super::Outcome;
use crate::api::{IssueId, LinearApi, ReactionId, ReactionTarget};
use crate::tui::message::Message;

pub(super) async fn create(
    api: &dyn LinearApi,
    issue_id: IssueId,
    target: ReactionTarget,
    emoji: String,
) -> Outcome {
    api.create_reaction(&target, &emoji).await?;

    Ok(Message::ReactionToggled { id: issue_id })
}

pub(super) async fn delete(
    api: &dyn LinearApi,
    issue_id: IssueId,
    reaction_id: ReactionId,
) -> Outcome {
    api.delete_reaction(&reaction_id).await?;

    Ok(Message::ReactionToggled { id: issue_id })
}
