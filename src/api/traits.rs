use crate::api::error::ApiResult;
use crate::api::model::*;

#[async_trait::async_trait]
pub trait SessionApi: Send + Sync {
    async fn session(&self) -> ApiResult<Session>;
}

#[async_trait::async_trait]
pub trait FeedsApi: Send + Sync {
    async fn custom_views(&self) -> ApiResult<Vec<SavedView>>;
    async fn custom_view_issues(&self, id: &ViewId, after: Option<&Cursor>) -> ApiResult<ViewPage>;
    async fn issues(
        &self,
        filter: &IssueFilter,
        after: Option<&Cursor>,
    ) -> ApiResult<Page<IssueSummary>>;
    async fn search_issues(
        &self,
        term: &str,
        after: Option<&Cursor>,
    ) -> ApiResult<Page<IssueSummary>>;
    async fn notifications(&self, after: Option<&Cursor>) -> ApiResult<Page<NotificationItem>>;
    async fn mark_notifications(&self, target: &NotificationTarget, read: bool) -> ApiResult<()>;
}

#[async_trait::async_trait]
pub trait IssuesApi: Send + Sync {
    async fn issue_detail(&self, target: &IssueRef) -> ApiResult<Option<IssueDetail>>;
    async fn workflow_states(&self, team_id: &TeamId) -> ApiResult<Vec<StateOption>>;
    async fn search_labels(&self, term: &str) -> ApiResult<Vec<Label>>;
    async fn update_issue(&self, id: &IssueId, update: IssueUpdate) -> ApiResult<()>;
}

#[async_trait::async_trait]
pub trait TeamsApi: Send + Sync {
    async fn teams(&self) -> ApiResult<Vec<Team>>;
    async fn team_members(&self, team_id: &TeamId) -> ApiResult<Vec<User>>;
    async fn search_users(&self, term: &str) -> ApiResult<Vec<User>>;
}

#[async_trait::async_trait]
pub trait CommentsApi: Send + Sync {
    async fn create_comment(
        &self,
        issue_id: &IssueId,
        body: &str,
        parent_id: Option<&CommentId>,
    ) -> ApiResult<()>;
    async fn update_comment(&self, comment_id: &CommentId, body: &str) -> ApiResult<()>;
    async fn delete_comment(&self, comment_id: &CommentId) -> ApiResult<()>;
}

#[async_trait::async_trait]
pub trait ReactionsApi: Send + Sync {
    async fn create_reaction(&self, target: &ReactionTarget, emoji: &str) -> ApiResult<()>;
    async fn delete_reaction(&self, reaction_id: &ReactionId) -> ApiResult<()>;
}

#[async_trait::async_trait]
pub trait ImagesApi: Send + Sync {
    async fn image(&self, url: &ImageUrl) -> Result<Vec<u8>, ImageFetchError>;
}

pub trait LinearApi:
    SessionApi + FeedsApi + IssuesApi + TeamsApi + CommentsApi + ReactionsApi + ImagesApi
{
}

impl<T: SessionApi + FeedsApi + IssuesApi + TeamsApi + CommentsApi + ReactionsApi + ImagesApi>
    LinearApi for T
{
}
