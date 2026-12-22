mod comments;
mod feeds;
mod issues;
mod reactions;

use crate::api::LinearApi;
use crate::tui::message::{ApiCommand, Message, RequestError};

type Outcome = Result<Message, RequestError>;

pub(super) async fn execute(api: &dyn LinearApi, command: ApiCommand) -> Message {
    let target = command.failure_target();

    let outcome = match command {
        ApiCommand::LoadSession => feeds::session(api).await,
        ApiCommand::LoadFeed { key, request } => feeds::feed(api, key, request).await,
        ApiCommand::LoadInboxFeed { request } => feeds::inbox(api, request).await,
        ApiCommand::MarkNotifications { target, read } => {
            feeds::mark_notifications(api, target, read).await
        }
        ApiCommand::LoadCustomViews => feeds::custom_views(api).await,
        ApiCommand::LoadTeams => feeds::teams(api).await,
        ApiCommand::LoadDetail { target, reveal } => issues::detail(api, target, reveal).await,
        ApiCommand::LoadStates { team_id } => issues::states(api, team_id).await,
        ApiCommand::LoadMembers { team_id } => issues::members(api, team_id).await,
        ApiCommand::SearchUsers { query } => issues::search_users(api, query).await,
        ApiCommand::SearchLabels { query } => issues::search_labels(api, query).await,
        ApiCommand::UpdateIssue { id, update } => issues::update(api, id, update).await,
        ApiCommand::CreateComment {
            issue_id,
            body,
            parent_id,
            ..
        } => comments::create(api, issue_id, body, parent_id).await,
        ApiCommand::UpdateComment {
            issue_id,
            comment_id,
            body,
            ..
        } => comments::update(api, issue_id, comment_id, body).await,
        ApiCommand::DeleteComment {
            issue_id,
            comment_id,
        } => comments::delete(api, issue_id, comment_id).await,
        ApiCommand::CreateReaction {
            issue_id,
            target,
            emoji,
        } => reactions::create(api, issue_id, target, emoji).await,
        ApiCommand::DeleteReaction {
            issue_id,
            reaction_id,
        } => reactions::delete(api, issue_id, reaction_id).await,
    };

    outcome.unwrap_or_else(|error| Message::Failed { target, error })
}
