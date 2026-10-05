use super::{person, FixtureClient};
use crate::api::model::{Team, TeamId, User};
use crate::api::{ApiResult, TeamsApi};

#[async_trait::async_trait]
impl TeamsApi for FixtureClient {
    async fn teams(&self) -> ApiResult<Vec<Team>> {
        Ok(vec![
            Team {
                id: TeamId::from_raw("t_donut"),
                name: "Donuts".into(),
                key: "DAN".into(),
                triage_enabled: false,
            },
            Team {
                id: TeamId::from_raw("t_pizza"),
                name: "Pizza".into(),
                key: "DAN2".into(),
                triage_enabled: true,
            },
        ])
    }

    async fn team_members(&self, _team_id: &TeamId) -> ApiResult<Vec<User>> {
        Ok(vec![
            person("dan", true),
            person("sam", false),
            person("alex", false),
        ])
    }

    async fn search_users(&self, term: &str) -> ApiResult<Vec<User>> {
        let needle = term.to_lowercase();

        Ok(["dan", "sam", "alex", "danniiee", "charlieh"]
            .into_iter()
            .filter(|name| name.contains(&needle))
            .map(|name| person(name, name == "dan"))
            .collect())
    }
}
