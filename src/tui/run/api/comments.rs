use super::Outcome;
use crate::api::{CommentId, IssueId, LinearApi};
use crate::tui::message::Message;

pub(super) async fn create(
    api: &dyn LinearApi,
    issue_id: IssueId,
    body: String,
    parent_id: Option<CommentId>,
) -> Outcome {
    api.create_comment(&issue_id, &body, parent_id.as_ref())
        .await?;

    Ok(Message::CommentPosted { id: issue_id })
}

pub(super) async fn update(
    api: &dyn LinearApi,
    issue_id: IssueId,
    comment_id: CommentId,
    body: String,
) -> Outcome {
    api.update_comment(&comment_id, &body).await?;

    Ok(Message::CommentEdited { id: issue_id })
}

pub(super) async fn delete(
    api: &dyn LinearApi,
    issue_id: IssueId,
    comment_id: CommentId,
) -> Outcome {
    api.delete_comment(&comment_id).await?;

    Ok(Message::CommentDeleted { id: issue_id })
}
