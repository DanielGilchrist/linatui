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

use super::accounts::{AddedBy, CheckOutcome};
use super::focus::Reveal;
use crate::api::{
    Credential, IssueDetail, IssueFilter, IssueId, IssueSummary, Label, NotificationItem,
    NotificationTarget, Page, SavedView, Session, StateOption, Team, TeamId, User, ViewId,
    ViewPage, ViewPreferences,
};
use crate::github::{PullAddress, PullDetails, PullFailure};
use crate::store::Account;
use crate::tui::feed::{FeedKey, FeedRequest};

#[derive(Debug)]
pub enum FeedPayload {
    Issues {
        filter: IssueFilter,
        page: Page<IssueSummary>,
    },
    Search {
        term: String,
        page: Page<IssueSummary>,
    },
    View {
        id: ViewId,
        loaded: ViewPage,
    },
}

pub(crate) struct FeedParts {
    pub key: FeedKey,
    pub page: Page<IssueSummary>,
    pub preferences: Option<(ViewId, ViewPreferences)>,
}

impl FeedPayload {
    pub fn for_key(key: FeedKey, page: Page<IssueSummary>) -> Self {
        match key {
            FeedKey::Issues(filter) => FeedPayload::Issues { filter, page },
            FeedKey::Search(term) => FeedPayload::Search { term, page },
            FeedKey::View(id) => FeedPayload::View {
                id,
                loaded: ViewPage {
                    page,
                    preferences: ViewPreferences::default(),
                },
            },
        }
    }

    pub(crate) fn into_parts(self) -> FeedParts {
        match self {
            FeedPayload::Issues { filter, page } => FeedParts {
                key: FeedKey::Issues(filter),
                page,
                preferences: None,
            },
            FeedPayload::Search { term, page } => FeedParts {
                key: FeedKey::Search(term),
                page,
                preferences: None,
            },
            FeedPayload::View { id, loaded } => FeedParts {
                key: FeedKey::View(id.clone()),
                page: loaded.page,
                preferences: Some((id, loaded.preferences)),
            },
        }
    }
}

#[derive(Debug)]
pub enum Message {
    SessionLoaded(Session),
    FeedLoaded {
        request: FeedRequest,
        feed: FeedPayload,
    },
    InboxLoaded {
        request: FeedRequest,
        page: Page<NotificationItem>,
    },
    NotificationsMarked(NotificationTarget),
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
    PullRequestLoaded {
        address: PullAddress,
        outcome: Result<Box<PullDetails>, PullFailure>,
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
        by: AddedBy,
    },
    LoginSucceeded {
        credential: Credential,
    },
    TokenRefreshed {
        workspace_key: String,
        refreshed: Credential,
        credential: Credential,
    },
    RefreshFailed {
        workspace_key: String,
        failed: Credential,
    },
    SignInExpired {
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
