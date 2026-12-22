use crate::api::{IssueRef, NotificationTarget, TeamId};
use crate::tui::accounts::AccountOrigin;
use crate::tui::comments::ComposeRecovery;
use crate::tui::feed::FeedKey;
use crate::tui::problems::Report;

#[derive(Debug, Clone)]
pub enum RequestError {
    Unauthorised(Report),
    Other(Report),
}

impl From<crate::api::ApiError> for RequestError {
    fn from(error: crate::api::ApiError) -> Self {
        RequestError::from(&error)
    }
}

impl From<&crate::api::ApiError> for RequestError {
    fn from(error: &crate::api::ApiError) -> Self {
        let report = Report::from(error);

        if error.is_auth() {
            RequestError::Unauthorised(report)
        } else {
            RequestError::Other(report)
        }
    }
}

#[derive(Debug, Clone)]
pub enum FailureTarget {
    Session,
    Feed(FeedKey),
    Inbox,
    CustomViews,
    Teams,
    Detail(IssueRef),
    MarkNotifications(NotificationTarget),
    States { team_id: TeamId },
    Members { team_id: TeamId },
    UserSearch,
    LabelSearch,
    Compose(Box<ComposeRecovery>),
    AddAccount(AccountOrigin),
    Ephemeral,
}
