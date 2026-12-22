mod comments;
mod feeds;
mod filter;
mod images;
mod issues;
mod map;
mod reactions;
mod session;
mod teams;

use cynic::{GraphQlError, GraphQlResponse};
use filter::build_cynic_filter;
use reqwest::{Client as HttpClient, StatusCode};
use serde::Deserialize;

use crate::api::error::{ApiError, ApiResult};
use crate::api::model::{Credential, Cursor, UnsetVariable};

const API_ENDPOINT: &str = "https://api.linear.app/graphql";

const PAGE_SIZE: i32 = 50;

const CATALOGUE_SIZE: i32 = 100;

const USER_SEARCH_LIMIT: i32 = 25;

const IMAGE_BYTE_LIMIT: usize = 20 * 1024 * 1024;

const IMAGE_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(30);

pub struct Client {
    http_client: HttpClient,
    credential: Credential,
}

impl Client {
    pub fn new(credential: Credential) -> Self {
        Self {
            http_client: HttpClient::new(),
            credential,
        }
    }

    async fn fetch_json<T, V>(&self, operation: cynic::Operation<T, V>) -> ApiResult<T>
    where
        T: for<'de> serde::Deserialize<'de>,
        V: serde::Serialize,
    {
        let authorisation = self
            .credential
            .header_value()
            .map_err(|UnsetVariable(name)| ApiError::UnsetVariable(name))?;

        let response = self
            .http_client
            .post(API_ENDPOINT)
            .header("Content-Type", "application/json")
            .header("Authorization", authorisation)
            .json(&operation)
            .send()
            .await?;

        let status = response.status();

        if status == StatusCode::UNAUTHORIZED || status == StatusCode::FORBIDDEN {
            let body = response.text().await.unwrap_or_default();
            return Err(ApiError::Rejected {
                credential: self.credential.noun(),
                status: status.as_u16(),
                body,
            });
        }

        if !status.is_success() {
            let body = response.text().await.unwrap_or_default();
            return Err(ApiError::Status {
                status: status.as_u16(),
                body,
            });
        }

        let result: GraphQlResponse<T, ErrorExtensions> = response.json().await?;

        if let Some(errors) = result.errors {
            return Err(ApiError::GraphQl(error_messages(errors)));
        }

        result.data.ok_or(ApiError::Empty)
    }

    async fn run_mutation<T, V>(&self, operation: cynic::Operation<T, V>) -> ApiResult<()>
    where
        T: for<'de> serde::Deserialize<'de>,
        V: serde::Serialize,
    {
        self.fetch_json(operation).await.map(|_| ())
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ErrorExtensions {
    user_presentable_message: Option<String>,
}

fn next_cursor(has_next_page: bool, end_cursor: Option<String>) -> Option<Cursor> {
    has_next_page.then_some(end_cursor).flatten().map(Cursor)
}

fn error_messages(errors: Vec<GraphQlError<ErrorExtensions>>) -> Vec<String> {
    errors
        .into_iter()
        .map(|error| {
            error
                .extensions
                .and_then(|extensions| extensions.user_presentable_message)
                .unwrap_or(error.message)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn error_messages_prefer_the_user_presentable_message() {
        let errors = vec![
            GraphQlError::new(
                "Argument Validation Error".into(),
                None,
                None,
                Some(ErrorExtensions {
                    user_presentable_message: Some("The assignee must be on the team.".into()),
                }),
            ),
            GraphQlError::new("Something broke".into(), None, None, None),
        ];

        assert_eq!(
            error_messages(errors),
            vec![
                "The assignee must be on the team.".to_string(),
                "Something broke".to_string(),
            ]
        );
    }
}
