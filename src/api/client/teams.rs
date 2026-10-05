use cynic::QueryBuilder;

use super::{Client, PAGE_SIZE, USER_SEARCH_LIMIT};
use crate::api::error::{ApiError, ApiResult};
use crate::api::model::{Team, TeamId, User};
use crate::api::queries::team_options::{TeamMembersQuery, TeamVariables};
use crate::api::queries::teams::{TeamsQuery, TeamsVariables};
use crate::api::queries::users::{UserFilter, UserSearchQuery, UserSearchVariables};
use crate::api::TeamsApi;

#[async_trait::async_trait]
impl TeamsApi for Client {
    async fn teams(&self) -> ApiResult<Vec<Team>> {
        let operation = TeamsQuery::build(TeamsVariables {
            first: Some(PAGE_SIZE),
        });

        let result = self.fetch_json(operation).await?;

        Ok(result.teams.nodes.into_iter().map(Team::from).collect())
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
}
