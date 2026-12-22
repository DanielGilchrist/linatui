use cynic::{MutationBuilder, QueryBuilder};

use super::{build_cynic_filter, next_cursor, Client, CATALOGUE_SIZE, PAGE_SIZE};
use crate::api::error::ApiResult;
use crate::api::model::{
    Cursor, IssueFilter, IssueSummary, NotificationItem, NotificationTarget, Page, SavedView,
    Timestamp, ViewId, ViewPage, ViewPreferences,
};
use crate::api::queries::custom_views::{
    CustomViewIssuesQuery, CustomViewIssuesVariables, CustomViewsQuery, CustomViewsVariables,
};
use crate::api::queries::my_issues::{IssuesQuery, IssuesVariables};
use crate::api::queries::notifications::{
    MarkReadMutation, MarkReadVariables, MarkUnreadMutation, MarkUnreadVariables,
    NotificationEntityInput, NotificationsQuery, NotificationsVariables,
};
use crate::api::queries::scalars::DateTime;
use crate::api::queries::search::{SearchIssuesQuery, SearchVariables};
use crate::api::FeedsApi;

const ISSUE_MODEL: &str = "Issue";
const CATALOGUE_PAGES: usize = 10;

#[async_trait::async_trait]
impl FeedsApi for Client {
    async fn custom_views(&self) -> ApiResult<Vec<SavedView>> {
        let mut views = Vec::new();
        let mut after = None;

        for _ in 0..CATALOGUE_PAGES {
            let operation = CustomViewsQuery::build(CustomViewsVariables {
                first: Some(CATALOGUE_SIZE),
                after: after.take(),
            });
            let connection = self.fetch_json(operation).await?.custom_views;

            views.extend(
                connection
                    .nodes
                    .into_iter()
                    .filter(|view| view.model_name == ISSUE_MODEL)
                    .map(SavedView::from),
            );

            after = next_cursor(
                connection.page_info.has_next_page,
                connection.page_info.end_cursor,
            )
            .map(|cursor| cursor.0);

            if after.is_none() {
                break;
            }
        }

        Ok(views)
    }

    async fn custom_view_issues(&self, id: &ViewId, after: Option<&Cursor>) -> ApiResult<ViewPage> {
        let operation = CustomViewIssuesQuery::build(CustomViewIssuesVariables {
            id: id.to_string(),
            first: Some(PAGE_SIZE),
            after: after.map(|cursor| cursor.0.clone()),
        });
        let result = self.fetch_json(operation).await?;
        let preferences = result
            .custom_view
            .view_preferences_values
            .map(ViewPreferences::from)
            .unwrap_or_default();
        let connection = result.custom_view.issues;

        Ok(ViewPage {
            preferences,
            page: Page {
                next: next_cursor(
                    connection.page_info.has_next_page,
                    connection.page_info.end_cursor,
                ),
                items: connection
                    .nodes
                    .into_iter()
                    .map(IssueSummary::from)
                    .collect(),
            },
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
                .into_iter()
                .map(NotificationItem::from)
                .collect(),
        })
    }

    async fn mark_notifications(&self, target: &NotificationTarget, read: bool) -> ApiResult<()> {
        let input = match target {
            NotificationTarget::Issue(id) => NotificationEntityInput {
                id: None,
                issue_id: Some(id.to_string()),
            },
            NotificationTarget::Notification(id) => NotificationEntityInput {
                id: Some(id.to_string()),
                issue_id: None,
            },
        };

        if read {
            let read_at = DateTime(Timestamp::now().into());
            self.run_mutation(MarkReadMutation::build(MarkReadVariables {
                input,
                read_at,
            }))
            .await
        } else {
            self.run_mutation(MarkUnreadMutation::build(MarkUnreadVariables { input }))
                .await
        }
    }
}
