use super::FixtureClient;
use crate::api::model::{
    IssueDetail, IssueId, IssueRef, IssueUpdate, Label, LabelId, Rgb, StateId, StateOption,
    StateType, TeamId,
};
use crate::api::{ApiResult, IssuesApi};

#[async_trait::async_trait]
impl IssuesApi for FixtureClient {
    async fn issue_detail(&self, target: &IssueRef) -> ApiResult<Option<IssueDetail>> {
        Ok(self
            .fixture
            .details
            .iter()
            .find(|detail| target.matches_detail(detail))
            .cloned())
    }

    async fn workflow_states(&self, _team_id: &TeamId) -> ApiResult<Vec<StateOption>> {
        Ok(vec![
            StateOption {
                id: StateId::from_raw("s_backlog"),
                name: "Backlog".into(),
                state_type: StateType::Backlog,
            },
            StateOption {
                id: StateId::from_raw("s_todo"),
                name: "Todo".into(),
                state_type: StateType::Unstarted,
            },
            StateOption {
                id: StateId::from_raw("s_started"),
                name: "In Progress".into(),
                state_type: StateType::Started,
            },
            StateOption {
                id: StateId::from_raw("s_done"),
                name: "Done".into(),
                state_type: StateType::Completed,
            },
            StateOption {
                id: StateId::from_raw("s_canceled"),
                name: "Cancelled".into(),
                state_type: StateType::Cancelled,
            },
        ])
    }

    async fn search_labels(&self, term: &str) -> ApiResult<Vec<Label>> {
        let needle = term.to_lowercase();

        Ok([
            ("lbl_oven", "oven", "#eb5757"),
            ("lbl_upsell", "upsell", "#f2c94c"),
            ("lbl_bug", "bug", "#9b51e0"),
            ("lbl_chore", "chore", "#4f4f4f"),
        ]
        .into_iter()
        .filter(|(_, name, _)| name.contains(&needle))
        .map(|(id, name, colour)| Label {
            id: LabelId::from_raw(id),
            name: name.into(),
            colour: Rgb::parse_hex(colour),
        })
        .collect())
    }

    async fn update_issue(&self, _id: &IssueId, _update: IssueUpdate) -> ApiResult<()> {
        Ok(())
    }
}
