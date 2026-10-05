use cynic::QueryBuilder;

use super::{build_cynic_filter, next_cursor, Client, PAGE_SIZE};
use crate::api::error::ApiResult;
use crate::api::model::{
    Cursor, IssueFilter, IssueSummary, NotificationItem, Page, SavedView, ViewId,
};
use crate::api::queries::custom_views::{
    CustomViewIssuesQuery, CustomViewIssuesVariables, CustomViewsQuery, CustomViewsVariables,
};
use crate::api::queries::my_issues::{IssuesQuery, IssuesVariables};
use crate::api::queries::notifications::{NotificationsQuery, NotificationsVariables};
use crate::api::queries::search::{SearchIssuesQuery, SearchVariables};
use crate::api::FeedsApi;

#[async_trait::async_trait]
impl FeedsApi for Client {
    async fn custom_views(&self) -> ApiResult<Vec<SavedView>> {
        let operation = CustomViewsQuery::build(CustomViewsVariables {
            first: Some(PAGE_SIZE),
        });
        let result = self.fetch_json(operation).await?;

        Ok(result
            .custom_views
            .nodes
            .into_iter()
            .map(SavedView::from)
            .collect())
    }

    async fn custom_view_issues(
        &self,
        id: &ViewId,
        after: Option<&Cursor>,
    ) -> ApiResult<Page<IssueSummary>> {
        let operation = CustomViewIssuesQuery::build(CustomViewIssuesVariables {
            id: id.to_string(),
            first: Some(PAGE_SIZE),
            after: after.map(|cursor| cursor.0.clone()),
        });
        let result = self.fetch_json(operation).await?;
        let connection = result.custom_view.issues;

        Ok(Page {
            next: next_cursor(
                connection.page_info.has_next_page,
                connection.page_info.end_cursor,
            ),
            items: connection
                .nodes
                .into_iter()
                .map(IssueSummary::from)
                .collect(),
        })
    }

    async fn issues(
        &self,
        filter: &IssueFilter,
        after: Option<&Cursor>,
    ) -> ApiResult<Page<IssueSummary>> {
        let operation = IssuesQuery::build(IssuesVariables {
            filter: Some(build_cynic_filter(filter)),
            first: Some(PAGE_SIZE),
            after: after.map(|cursor| cursor.0.clone()),
        });
        let result = self.fetch_json(operation).await?;
        let connection = result.issues;

        Ok(Page {
            next: next_cursor(
                connection.page_info.has_next_page,
                connection.page_info.end_cursor,
            ),
            items: connection
                .nodes
                .into_iter()
                .map(IssueSummary::from)
                .collect(),
        })
    }

    async fn search_issues(
        &self,
        term: &str,
        after: Option<&Cursor>,
    ) -> ApiResult<Page<IssueSummary>> {
        let operation = SearchIssuesQuery::build(SearchVariables {
            term: term.to_string(),
            first: Some(PAGE_SIZE),
            after: after.map(|cursor| cursor.0.clone()),
        });
        let result = self.fetch_json(operation).await?;
        let connection = result.search_issues;

        Ok(Page {
            next: next_cursor(
                connection.page_info.has_next_page,
                connection.page_info.end_cursor,
            ),
            items: connection
                .nodes
                .into_iter()
                .map(IssueSummary::from)
                .collect(),
        })
    }

    async fn notifications(&self, after: Option<&Cursor>) -> ApiResult<Page<NotificationItem>> {
        let operation = NotificationsQuery::build(NotificationsVariables {
            first: Some(PAGE_SIZE),
            after: after.map(|cursor| cursor.0.clone()),
        });
        let result = self.fetch_json(operation).await?;
        let connection = result.notifications;

        Ok(Page {
            next: next_cursor(
                connection.page_info.has_next_page,
                connection.page_info.end_cursor,
            ),
            items: connection
                .nodes
                .iter()
                .map(NotificationItem::from)
                .collect(),
        })
    }
}
