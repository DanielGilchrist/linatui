use super::Outcome;
use crate::api::{
    ApiResult, Cursor, FeedsApi, IssueFilter, IssueSummary, LinearApi, NotificationTarget, Page,
    ViewPage,
};
use crate::tui::feed::{FeedKey, FeedRequest};
use crate::tui::message::{FeedPayload, Message};

const MOST_PAGES: usize = 8;

pub(super) async fn session(api: &dyn LinearApi) -> Outcome {
    Ok(Message::SessionLoaded(api.session().await?))
}

pub(super) async fn feed<A: FeedsApi + ?Sized>(
    api: &A,
    key: FeedKey,
    request: FeedRequest,
) -> Outcome {
    let after = request.cursor();
    let feed = match key {
        FeedKey::Issues(filter) => {
            let first = api.issues(&filter, after).await?;
            let page = if filter.is_tree() || matches!(filter, IssueFilter::Ids(_)) {
                let filter = &filter;

                rest_of(first, |next| async move {
                    api.issues(filter, Some(&next)).await
                })
                .await?
            } else {
                first
            };

            FeedPayload::Issues { filter, page }
        }
        FeedKey::View(id) => {
            let ViewPage { page, preferences } = api.custom_view_issues(&id, after).await?;
            let view = &id;
            let page = rest_of(page, |next| async move {
                Ok(api.custom_view_issues(view, Some(&next)).await?.page)
            })
            .await?;

            FeedPayload::View {
                id,
                loaded: ViewPage { page, preferences },
            }
        }
        FeedKey::Search(term) => {
            let page = api.search_issues(&term, after).await?;

            FeedPayload::Search { term, page }
        }
    };

    Ok(Message::FeedLoaded { request, feed })
}

async fn rest_of<F, Fut>(mut whole: Page<IssueSummary>, fetch: F) -> ApiResult<Page<IssueSummary>>
where
    F: Fn(Cursor) -> Fut,
    Fut: std::future::Future<Output = ApiResult<Page<IssueSummary>>>,
{
    for _ in 1..MOST_PAGES {
        let Some(after) = whole.next.take() else {
            break;
        };
        let page = fetch(after).await?;

        whole.items.extend(page.items);
        whole.next = page.next;
    }

    Ok(whole)
}

pub(super) async fn mark_notifications(
    api: &dyn LinearApi,
    target: NotificationTarget,
    read: bool,
) -> Outcome {
    api.mark_notifications(&target, read).await?;

    Ok(Message::NotificationsMarked(target))
}

pub(super) async fn inbox(api: &dyn LinearApi, request: FeedRequest) -> Outcome {
    let page = api.notifications(request.cursor()).await?;

    Ok(Message::InboxLoaded { request, page })
}

pub(super) async fn custom_views(api: &dyn LinearApi) -> Outcome {
    Ok(Message::CustomViewsLoaded(api.custom_views().await?))
}

pub(super) async fn teams(api: &dyn LinearApi) -> Outcome {
    let teams = api.teams().await?;

    Ok(Message::TeamsLoaded { teams })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::api::{IssueNumber, NotificationItem, SavedView, ViewId};

    struct Numbered;

    fn numbered(after: Option<&Cursor>) -> Page<IssueSummary> {
        let at: usize = after.and_then(|cursor| cursor.0.parse().ok()).unwrap_or(0);

        Page {
            items: Vec::new(),
            next: Some(Cursor((at + 1).to_string())),
        }
    }

    #[async_trait::async_trait]
    impl FeedsApi for Numbered {
        async fn custom_views(&self) -> ApiResult<Vec<SavedView>> {
            Ok(Vec::new())
        }

        async fn custom_view_issues(
            &self,
            _id: &ViewId,
            after: Option<&Cursor>,
        ) -> ApiResult<ViewPage> {
            Ok(ViewPage {
                page: numbered(after),
                preferences: Default::default(),
            })
        }

        async fn issues(
            &self,
            _filter: &IssueFilter,
            after: Option<&Cursor>,
        ) -> ApiResult<Page<IssueSummary>> {
            Ok(numbered(after))
        }

        async fn search_issues(
            &self,
            _term: &str,
            _after: Option<&Cursor>,
        ) -> ApiResult<Page<IssueSummary>> {
            Ok(Page::single(Vec::new()))
        }

        async fn notifications(
            &self,
            _after: Option<&Cursor>,
        ) -> ApiResult<Page<NotificationItem>> {
            Ok(Page::single(Vec::new()))
        }

        async fn mark_notifications(
            &self,
            _target: &NotificationTarget,
            _read: bool,
        ) -> ApiResult<()> {
            Ok(())
        }
    }

    async fn next_after(key: FeedKey, request: FeedRequest) -> Option<Cursor> {
        match feed(&Numbered, key, request).await {
            Ok(Message::FeedLoaded { feed, .. }) => feed.into_parts().page.next,
            _ => None,
        }
    }

    #[tokio::test]
    async fn long_trees_and_views_load_whole_and_continue_from_their_cursor() {
        let tree = FeedKey::Issues(IssueFilter::under(IssueNumber {
            team: "ENG".into(),
            number: 1,
        }));
        let view = FeedKey::View(ViewId::from_raw("v"));

        for key in [tree, view] {
            let first = next_after(key.clone(), FeedRequest::Refresh).await;
            assert_eq!(first, Some(Cursor(MOST_PAGES.to_string())));

            let after = Cursor(MOST_PAGES.to_string());
            let second = next_after(key, FeedRequest::LoadMore { after }).await;
            assert_eq!(second, Some(Cursor((2 * MOST_PAGES).to_string())));
        }
    }
}
