use super::FailureTarget;
use crate::api::{
    CommentId, IssueId, IssueRef, IssueUpdate, NotificationTarget, ReactionId, ReactionTarget,
    TeamId,
};
use crate::tui::comments::{Compose, ComposeRecovery};
use crate::tui::feed::{FeedKey, FeedRequest};
use crate::tui::focus::Reveal;

#[derive(Debug, Clone)]
pub enum ApiCommand {
    LoadSession,
    LoadFeed {
        key: FeedKey,
        request: FeedRequest,
    },
    LoadInboxFeed {
        request: FeedRequest,
    },
    MarkNotifications {
        target: NotificationTarget,
        read: bool,
    },
    LoadCustomViews,
    LoadTeams,
    LoadDetail {
        target: IssueRef,
        reveal: Reveal,
    },
    LoadStates {
        team_id: TeamId,
    },
    LoadMembers {
        team_id: TeamId,
    },
    SearchUsers {
        query: String,
    },
    SearchLabels {
        query: String,
    },
    UpdateIssue {
        id: IssueId,
        update: IssueUpdate,
    },
    CreateComment {
        issue_id: IssueId,
        team_id: TeamId,
        body: String,
        parent_id: Option<CommentId>,
    },
    UpdateComment {
        issue_id: IssueId,
        team_id: TeamId,
        comment_id: CommentId,
        body: String,
    },
    DeleteComment {
        issue_id: IssueId,
        comment_id: CommentId,
    },
    CreateReaction {
        issue_id: IssueId,
        target: ReactionTarget,
        emoji: String,
    },
    DeleteReaction {
        issue_id: IssueId,
        reaction_id: ReactionId,
    },
}

impl ApiCommand {
    pub fn failure_target(&self) -> FailureTarget {
        match self {
            ApiCommand::LoadSession => FailureTarget::Session,
            ApiCommand::LoadFeed { key, .. } => FailureTarget::Feed(key.clone()),
            ApiCommand::LoadInboxFeed { .. } => FailureTarget::Inbox,
            ApiCommand::LoadCustomViews => FailureTarget::CustomViews,
            ApiCommand::LoadTeams => FailureTarget::Teams,
            ApiCommand::MarkNotifications { target, .. } => {
                FailureTarget::MarkNotifications(target.clone())
            }
            ApiCommand::LoadDetail { target, .. } => FailureTarget::Detail(target.clone()),
            ApiCommand::LoadStates { team_id } => FailureTarget::States {
                team_id: team_id.clone(),
            },
            ApiCommand::LoadMembers { team_id } => FailureTarget::Members {
                team_id: team_id.clone(),
            },
            ApiCommand::SearchUsers { .. } => FailureTarget::UserSearch,
            ApiCommand::SearchLabels { .. } => FailureTarget::LabelSearch,
            ApiCommand::CreateComment {
                issue_id,
                team_id,
                body,
                parent_id,
            } => FailureTarget::Compose(Box::new(ComposeRecovery {
                issue_id: issue_id.clone(),
                team_id: team_id.clone(),
                compose: match parent_id {
                    Some(parent_id) => Compose::Reply {
                        parent_id: parent_id.clone(),
                    },
                    None => Compose::Comment,
                },
                body: body.clone(),
            })),
            ApiCommand::UpdateComment {
                issue_id,
                team_id,
                comment_id,
                body,
            } => FailureTarget::Compose(Box::new(ComposeRecovery {
                issue_id: issue_id.clone(),
                team_id: team_id.clone(),
                compose: Compose::Edit {
                    comment_id: comment_id.clone(),
                },
                body: body.clone(),
            })),
            ApiCommand::UpdateIssue { .. }
            | ApiCommand::DeleteComment { .. }
            | ApiCommand::CreateReaction { .. }
            | ApiCommand::DeleteReaction { .. } => FailureTarget::Ephemeral,
        }
    }
}
