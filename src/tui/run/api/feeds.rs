use super::Outcome;
use crate::api::LinearApi;
use crate::tui::feed::{FeedKey, FeedRequest};
use crate::tui::message::Message;

pub(super) async fn session(api: &dyn LinearApi) -> Outcome {
    Ok(Message::SessionLoaded(api.session().await?))
}

pub(super) async fn feed(api: &dyn LinearApi, key: FeedKey, request: FeedRequest) -> Outcome {
    let after = request.cursor().cloned();
    let page = match &key {
        FeedKey::Issues(filter) => api.issues(filter, after.as_ref()).await?,
        FeedKey::View(id) => api.custom_view_issues(id, after.as_ref()).await?,
        FeedKey::Search(term) => api.search_issues(term, after.as_ref()).await?,
    };

    Ok(Message::FeedLoaded { key, request, page })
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
