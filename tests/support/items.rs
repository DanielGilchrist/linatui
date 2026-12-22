use linear_tui::api::{
    IssueId, IssueSummary, NotificationId, NotificationItem, StateType, Timestamp, WorkflowState,
};

pub fn base_issue(id: &str, identifier: &str) -> IssueSummary {
    IssueSummary {
        id: IssueId::from_raw(id),
        identifier: identifier.into(),
        title: None,
        state: WorkflowState {
            name: "Todo".into(),
            state_type: StateType::Unstarted,
        },
        priority: Default::default(),
        assignee: None,
        labels: Vec::new(),
        url: String::new(),
        branch_name: String::new(),
        team_id: Default::default(),
        updated_at: Default::default(),
        parent: None,
    }
}

pub fn base_notification(id: &str, created_at: i64) -> NotificationItem {
    NotificationItem {
        id: NotificationId::from_raw(id),
        title: "Something happened".into(),
        what: "commented".into(),
        issue: None,
        comment_id: None,
        created_at: Timestamp::from_epoch(created_at),
        is_read: false,
        grouping_key: id.into(),
    }
}
