use super::FixtureClient;
use crate::api::model::Session;
use crate::api::{ApiResult, SessionApi};

#[async_trait::async_trait]
impl SessionApi for FixtureClient {
    async fn session(&self) -> ApiResult<Session> {
        Ok(Session {
            user: self.fixture.viewer.clone(),
            org_name: self.fixture.org_name.clone(),
            org_url_key: self.fixture.org_url_key.clone(),
        })
    }
}
