mod map;

use cynic::{GraphQlError, GraphQlResponse, MutationBuilder, QueryBuilder};
use reqwest::{Client as HttpClient, StatusCode};
use serde::Deserialize;

use crate::api::error::{ApiError, ApiResult};
use crate::api::model::{
    CommentId, Credential, Cursor, ImageFetchError, ImageOrigin, ImageUrl, IssueDetail,
    IssueFilter, IssueId, IssueRef, IssueSummary, IssueUpdate, Label, NotificationItem, Page,
    ReactionId, ReactionTarget, SavedView, Session, StateOption, Team, TeamId, UnsetVariable, User,
    ViewId,
};
use crate::api::queries::actions::{
    AssigneeInput, AssigneeMutation, AssigneeVariables, CommentCreateInput, CommentCreateMutation,
    CommentCreateVariables, CommentDeleteMutation, CommentDeleteVariables, CommentUpdateInput,
    CommentUpdateMutation, CommentUpdateVariables, LabelsInput, LabelsMutation, LabelsVariables,
    PriorityInput, PriorityMutation, PriorityVariables, ReactionCreateInput,
    ReactionCreateMutation, ReactionCreateVariables, ReactionDeleteMutation,
    ReactionDeleteVariables, StatusInput, StatusMutation, StatusVariables, TeamMembersQuery,
    TeamStatesQuery, TeamVariables,
};
use crate::api::queries::custom_views::{
    CustomViewIssuesQuery, CustomViewIssuesVariables, CustomViewsQuery, CustomViewsVariables,
};
use crate::api::queries::issue::{IssueQuery, IssueVariables};
use crate::api::queries::labels::{
    IssueLabelFilter, LabelSearchQuery, LabelSearchVariables, StringComparator,
};
use crate::api::queries::my_issues::{IssuesQuery, IssuesVariables};
use crate::api::queries::notifications::{NotificationsQuery, NotificationsVariables};
use crate::api::queries::search::{SearchIssuesQuery, SearchVariables};
use crate::api::queries::teams::{TeamsQuery, TeamsVariables};
use crate::api::queries::users::{UserFilter, UserSearchQuery, UserSearchVariables};
use crate::api::queries::viewer::ViewerQuery;
use crate::api::LinearApi;

use map::build_cynic_filter;

const API_ENDPOINT: &str = "https://api.linear.app/graphql";

const PAGE_SIZE: i32 = 100;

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

#[async_trait::async_trait]
impl LinearApi for Client {
    async fn session(&self) -> ApiResult<Session> {
        let result = self.fetch_json(ViewerQuery::build(())).await?;

        Ok(Session {
            user: result.viewer.into(),
            org_name: result.organization.name,
            org_url_key: result.organization.url_key,
        })
    }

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

    async fn issue_detail(&self, target: &IssueRef) -> ApiResult<Option<IssueDetail>> {
        let operation = IssueQuery::build(IssueVariables {
            id: target.to_string(),
        });
        let result = self.fetch_json(operation).await?;

        Ok(result.issue.map(IssueDetail::from))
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

    async fn workflow_states(&self, team_id: &TeamId) -> ApiResult<Vec<StateOption>> {
        let operation = TeamStatesQuery::build(TeamVariables {
            id: team_id.to_string(),
        });
        let result = self.fetch_json(operation).await?;

        let team = result.team.ok_or_else(|| ApiError::NotFound {
            resource: "team",
            id: team_id.to_string(),
        })?;

        let mut states: Vec<StateOption> = team.states.nodes.into_iter().map(Into::into).collect();
        states.reverse();

        Ok(states)
    }

    async fn teams(&self) -> ApiResult<Vec<Team>> {
        let operation = TeamsQuery::build(TeamsVariables {
            first: Some(PAGE_SIZE),
        });

        let result = self.fetch_json(operation).await?;

        Ok(result.teams.nodes.into_iter().map(Team::from).collect())
    }

    async fn image(&self, url: &ImageUrl) -> Result<Vec<u8>, ImageFetchError> {
        let transport = |error: reqwest::Error| ImageFetchError::Transport(error.to_string());
        let request = self
            .http_client
            .get(url.url().clone())
            .timeout(IMAGE_TIMEOUT);
        let request = match url.origin() {
            ImageOrigin::LinearUpload => {
                let authorisation =
                    self.credential
                        .header_value()
                        .map_err(|UnsetVariable(name)| {
                            ImageFetchError::Transport(format!("${name} is not set"))
                        })?;

                request.header("Authorization", authorisation)
            }
            ImageOrigin::External => request,
        };
        let mut response = request.send().await.map_err(transport)?;

        let status = response.status();

        if !status.is_success() {
            return Err(ImageFetchError::Status(status.as_u16()));
        }

        let too_large = ImageFetchError::TooLarge(IMAGE_BYTE_LIMIT);

        if response.content_length().is_some_and(|length| {
            usize::try_from(length).map_or(true, |length| length > IMAGE_BYTE_LIMIT)
        }) {
            return Err(too_large);
        }

        let mut bytes = Vec::new();

        while let Some(chunk) = response.chunk().await.map_err(transport)? {
            if bytes.len().saturating_add(chunk.len()) > IMAGE_BYTE_LIMIT {
                return Err(too_large);
            }

            bytes.extend_from_slice(&chunk);
        }

        Ok(bytes)
    }

    async fn team_members(&self, team_id: &TeamId) -> ApiResult<Vec<User>> {
        let operation = TeamMembersQuery::build(TeamVariables {
            id: team_id.to_string(),
        });
        let result = self.fetch_json(operation).await?;

        let team = result.team.ok_or_else(|| ApiError::NotFound {
            resource: "team",
            id: team_id.to_string(),
        })?;

        Ok(team.members.nodes.into_iter().map(User::from).collect())
    }

    async fn search_users(&self, term: &str) -> ApiResult<Vec<User>> {
        let operation = UserSearchQuery::build(UserSearchVariables {
            filter: Some(UserFilter::matching(term)),
            first: Some(USER_SEARCH_LIMIT),
        });
        let result = self.fetch_json(operation).await?;

        Ok(result.users.nodes.into_iter().map(User::from).collect())
    }

    async fn search_labels(&self, term: &str) -> ApiResult<Vec<Label>> {
        let filter = (!term.is_empty()).then(|| IssueLabelFilter {
            name: Some(StringComparator {
                contains_ignore_case: Some(term.to_string()),
            }),
        });

        let operation = LabelSearchQuery::build(LabelSearchVariables {
            filter,
            first: PAGE_SIZE,
        });

        let result = self.fetch_json(operation).await?;
        Ok(result
            .issue_labels
            .nodes
            .into_iter()
            .map(Label::from)
            .collect())
    }

    async fn update_issue(&self, id: &IssueId, update: IssueUpdate) -> ApiResult<()> {
        let id = id.to_string();
        match update {
            IssueUpdate::Status(state_id) => {
                self.run_mutation(StatusMutation::build(StatusVariables {
                    id,
                    input: StatusInput {
                        state_id: Some(state_id.to_string()),
                    },
                }))
                .await
            }
            IssueUpdate::Assignee(assignee_id) => {
                self.run_mutation(AssigneeMutation::build(AssigneeVariables {
                    id,
                    input: AssigneeInput {
                        assignee_id: assignee_id.map(|id| id.to_string()),
                    },
                }))
                .await
            }
            IssueUpdate::Priority(priority) => {
                self.run_mutation(PriorityMutation::build(PriorityVariables {
                    id,
                    input: PriorityInput {
                        priority: i32::from(u8::from(priority)),
                    },
                }))
                .await
            }
            IssueUpdate::Labels(label_ids) => {
                self.run_mutation(LabelsMutation::build(LabelsVariables {
                    id,
                    input: LabelsInput {
                        label_ids: label_ids.iter().map(|id| id.to_string()).collect(),
                    },
                }))
                .await
            }
        }
    }

    async fn create_comment(
        &self,
        issue_id: &IssueId,
        body: &str,
        parent_id: Option<&CommentId>,
    ) -> ApiResult<()> {
        let operation = CommentCreateMutation::build(CommentCreateVariables {
            input: CommentCreateInput {
                issue_id: Some(issue_id.to_string()),
                body: Some(body.to_string()),
                parent_id: parent_id.map(CommentId::to_string),
            },
        });

        self.run_mutation(operation).await
    }

    async fn update_comment(&self, comment_id: &CommentId, body: &str) -> ApiResult<()> {
        let operation = CommentUpdateMutation::build(CommentUpdateVariables {
            id: comment_id.to_string(),
            input: CommentUpdateInput {
                body: Some(body.to_string()),
            },
        });

        self.run_mutation(operation).await
    }

    async fn delete_comment(&self, comment_id: &CommentId) -> ApiResult<()> {
        let operation = CommentDeleteMutation::build(CommentDeleteVariables {
            id: comment_id.to_string(),
        });

        self.run_mutation(operation).await
    }

    async fn create_reaction(&self, target: &ReactionTarget, emoji: &str) -> ApiResult<()> {
        let (comment_id, issue_id) = match target {
            ReactionTarget::Comment(id) => (Some(id.to_string()), None),
            ReactionTarget::Issue(id) => (None, Some(id.to_string())),
        };

        let operation = ReactionCreateMutation::build(ReactionCreateVariables {
            input: ReactionCreateInput {
                comment_id,
                issue_id,
                emoji: emoji.to_string(),
            },
        });

        self.run_mutation(operation).await
    }

    async fn delete_reaction(&self, reaction_id: &ReactionId) -> ApiResult<()> {
        let operation = ReactionDeleteMutation::build(ReactionDeleteVariables {
            id: reaction_id.to_string(),
        });

        self.run_mutation(operation).await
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
