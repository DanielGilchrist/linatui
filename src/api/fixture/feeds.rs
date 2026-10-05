use super::{matches, FixtureClient};
use crate::api::model::{
    Cursor, IssueFilter, IssueSummary, NotificationItem, Page, SavedView, ViewId,
};
use crate::api::{ApiResult, FeedsApi};

#[async_trait::async_trait]
impl FeedsApi for FixtureClient {
    async fn custom_views(&self) -> ApiResult<Vec<SavedView>> {
        Ok(self.fixture.saved_views.clone())
    }

    async fn custom_view_issues(
        &self,
        id: &ViewId,
        _after: Option<&Cursor>,
    ) -> ApiResult<Page<IssueSummary>> {
        let issues = self
            .fixture
            .saved_view_issues
            .get(id)
            .cloned()
            .unwrap_or_else(|| self.fixture.issues.clone());

        Ok(Page::single(issues))
    }

    async fn issues(
        &self,
        filter: &IssueFilter,
        _after: Option<&Cursor>,
    ) -> ApiResult<Page<IssueSummary>> {
        Ok(Page::single(
            self.fixture
                .issues
                .iter()
                .filter(|issue| matches(issue, filter))
                .cloned()
                .collect(),
        ))
    }

    async fn search_issues(
        &self,
        term: &str,
        _after: Option<&Cursor>,
    ) -> ApiResult<Page<IssueSummary>> {
        let needle = term.to_lowercase();
        Ok(Page::single(
            self.fixture
                .issues
                .iter()
                .filter(|issue| {
                    issue.identifier.to_lowercase().contains(&needle)
                        || issue
                            .title
                            .as_deref()
                            .is_some_and(|title| title.to_lowercase().contains(&needle))
                })
                .cloned()
                .collect(),
        ))
    }

    async fn notifications(&self, _after: Option<&Cursor>) -> ApiResult<Page<NotificationItem>> {
        Ok(Page::single(self.fixture.notifications.clone()))
    }
}
