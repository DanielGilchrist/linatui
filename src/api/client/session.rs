use cynic::QueryBuilder;

use super::Client;
use crate::api::error::ApiResult;
use crate::api::model::Session;
use crate::api::queries::viewer::ViewerQuery;
use crate::api::SessionApi;

#[async_trait::async_trait]
impl SessionApi for Client {
    async fn session(&self) -> ApiResult<Session> {
        let result = self.fetch_json(ViewerQuery::build(())).await?;

        Ok(Session {
            user: result.viewer.into(),
            org_name: result.organization.name,
            org_url_key: result.organization.url_key,
        })
    }
}
