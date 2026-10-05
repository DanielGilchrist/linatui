use super::Outcome;
use crate::api::{IssueId, IssueRef, IssueUpdate, LinearApi, TeamId};
use crate::tui::focus::Reveal;
use crate::tui::message::{Message, RequestError};

pub(super) async fn detail(api: &dyn LinearApi, target: IssueRef, reveal: Reveal) -> Outcome {
    match api.issue_detail(&target).await? {
        Some(detail) => Ok(Message::DetailLoaded {
            detail: Box::new(detail),
            reveal,
        }),
        None => Err(RequestError::Other(
            format!("Issue {target} not found").into(),
        )),
    }
}

pub(super) async fn states(api: &dyn LinearApi, team_id: TeamId) -> Outcome {
    let states = api.workflow_states(&team_id).await?;

    Ok(Message::StatesLoaded { team_id, states })
}

pub(super) async fn members(api: &dyn LinearApi, team_id: TeamId) -> Outcome {
    let members = api.team_members(&team_id).await?;

    Ok(Message::MembersLoaded { team_id, members })
}

pub(super) async fn search_users(api: &dyn LinearApi, query: String) -> Outcome {
    let users = api.search_users(&query).await?;

    Ok(Message::UsersFound { query, users })
}

pub(super) async fn search_labels(api: &dyn LinearApi, query: String) -> Outcome {
    let labels = api.search_labels(&query).await?;

    Ok(Message::LabelsFound { query, labels })
}

pub(super) async fn update(api: &dyn LinearApi, id: IssueId, update: IssueUpdate) -> Outcome {
    api.update_issue(&id, update).await?;

    Ok(Message::IssueUpdated { id })
}
