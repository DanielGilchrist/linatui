mod api;
mod effect;
mod failure;
mod host;
mod image;

pub use api::*;
pub use effect::*;
pub use failure::*;
pub use host::*;
pub use image::*;

use super::accounts::{AccountOrigin, CheckOutcome};
use super::focus::Reveal;
use crate::api::{
    Credential, IssueDetail, IssueId, IssueSummary, Label, NotificationItem, Page, SavedView,
    Session, StateOption, Team, TeamId, User,
};
use crate::store::Account;
use crate::tui::feed::{FeedKey, FeedRequest};

#[derive(Debug)]
pub enum Message {
    SessionLoaded(Session),
    FeedLoaded {
        key: FeedKey,
        request: FeedRequest,
        page: Page<IssueSummary>,
    },
    InboxLoaded {
        request: FeedRequest,
        page: Page<NotificationItem>,
    },
    CustomViewsLoaded(Vec<SavedView>),
    TeamsLoaded {
        teams: Vec<Team>,
    },
    ImageLoaded {
        url: crate::api::ImageUrl,
        image: Box<::image::DynamicImage>,
    },
    ImageFailed {
        url: crate::api::ImageUrl,
        reason: ImageFailure,
    },
    ImageEncoded {
        url: crate::api::ImageUrl,
        size: ratatui::layout::Size,
        encoded: Result<
            Box<crate::tui::render::image::Encoded>,
            crate::tui::render::image::EncodeFailure,
        >,
    },
    DetailLoaded {
        detail: Box<IssueDetail>,
        reveal: Reveal,
    },
    RecentLoaded(Vec<IssueSummary>),
    RecentCleared,
    StatesLoaded {
        team_id: TeamId,
        states: Vec<StateOption>,
    },
    MembersLoaded {
        team_id: TeamId,
        members: Vec<User>,
    },
    UsersFound {
        query: String,
        users: Vec<User>,
    },
    LabelsFound {
        query: String,
        labels: Vec<Label>,
    },
    IssueUpdated {
        id: IssueId,
    },
    CommentPosted {
        id: IssueId,
    },
    CommentEdited {
        id: IssueId,
    },
    CommentDeleted {
        id: IssueId,
    },
    ReactionToggled {
        id: IssueId,
    },
    AccountAdded {
        account: Box<Account>,
        origin: AccountOrigin,
    },
    LoginSucceeded {
        credential: Credential,
    },
    TokenRefreshed {
        workspace_key: String,
        credential: Credential,
    },
    RefreshFailed {
        workspace_key: String,
    },
    AccountChecked {
        workspace_key: String,
        credential: Credential,
        outcome: CheckOutcome,
    },
    Failed {
        target: FailureTarget,
        error: RequestError,
    },
}
