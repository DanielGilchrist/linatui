use cynic::{MutationBuilder, QueryBuilder};

use super::{Client, CATALOGUE_SIZE};
use crate::api::error::{ApiError, ApiResult};
use crate::api::model::{
    IssueDetail, IssueId, IssueRef, IssueUpdate, Label, LabelChange, LabelId, StateOption, TeamId,
};
use crate::api::queries::issue::{IssueQuery, IssueVariables};
use crate::api::queries::issue_updates::{
    AssigneeInput, AssigneeMutation, AssigneeVariables, LabelsInput, LabelsMutation,
    LabelsVariables, PriorityInput, PriorityMutation, PriorityVariables, StatusInput,
    StatusMutation, StatusVariables,
};
use crate::api::queries::labels::{
    IssueLabelFilter, LabelSearchQuery, LabelSearchVariables, StringComparator,
};
use crate::api::queries::team_options::{TeamStatesQuery, TeamVariables};
use crate::api::IssuesApi;

#[async_trait::async_trait]
impl IssuesApi for Client {
    async fn issue_detail(&self, target: &IssueRef) -> ApiResult<Option<IssueDetail>> {
        let operation = IssueQuery::build(IssueVariables {
            id: target.to_string(),
        });
        let result = self.fetch_json(operation).await?;

        Ok(result.issue.map(IssueDetail::from))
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

    async fn search_labels(&self, term: &str) -> ApiResult<Vec<Label>> {
        let filter = (!term.is_empty()).then(|| IssueLabelFilter {
            name: Some(StringComparator {
                contains_ignore_case: Some(term.to_string()),
            }),
        });

        let operation = LabelSearchQuery::build(LabelSearchVariables {
            filter,
            first: CATALOGUE_SIZE,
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
            IssueUpdate::Labels(LabelChange { added, removed }) => {
                let raw = |ids: Vec<LabelId>| {
                    (!ids.is_empty()).then(|| ids.iter().map(LabelId::to_string).collect())
                };

                self.run_mutation(LabelsMutation::build(LabelsVariables {
                    id,
                    input: LabelsInput {
                        added_label_ids: raw(added),
                        removed_label_ids: raw(removed),
                    },
                }))
                .await
            }
        }
    }
}
