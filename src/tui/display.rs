use crate::api::{GroupBy, IssueSummary, Order, OrderDirection, Priority, SortBy, StateType};

impl GroupBy {
    pub fn next(self) -> Self {
        match self {
            GroupBy::None => GroupBy::Status,
            GroupBy::Status => GroupBy::Priority,
            GroupBy::Priority => GroupBy::Assignee,
            GroupBy::Assignee => GroupBy::Parent,
            GroupBy::Parent => GroupBy::None,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            GroupBy::None => "none",
            GroupBy::Status => "status",
            GroupBy::Priority => "priority",
            GroupBy::Assignee => "assignee",
            GroupBy::Parent => "parent",
        }
    }
}

impl SortBy {
    pub fn next(self) -> Self {
        match self {
            SortBy::Manual => SortBy::Priority,
            SortBy::Priority => SortBy::Title,
            SortBy::Title => SortBy::Updated,
            SortBy::Updated => SortBy::Manual,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            SortBy::Manual => "as listed",
            SortBy::Priority => "priority",
            SortBy::Title => "title",
            SortBy::Updated => "updated",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Group {
    pub label: Option<String>,
    pub indices: Vec<usize>,
}

/// Bucket issue indices into display groups (ordered) and sort within each group.
/// The concatenation of every group's indices is the flat display order.
pub fn arrange(issues: &[IssueSummary], group: GroupBy, order: Order) -> Vec<Group> {
    let mut groups = bucket(issues, group);
    for group in &mut groups {
        sort_indices(&mut group.indices, issues, order);
    }
    groups
}

fn bucket(issues: &[IssueSummary], group: GroupBy) -> Vec<Group> {
    match group {
        GroupBy::None => vec![Group {
            label: None,
            indices: (0..issues.len()).collect(),
        }],
        GroupBy::Status => {
            let mut buckets: Vec<(u8, String, Vec<usize>)> = Vec::new();
            for (index, issue) in issues.iter().enumerate() {
                match buckets
                    .iter_mut()
                    .find(|(_, name, _)| *name == issue.state.name)
                {
                    Some((_, _, indices)) => indices.push(index),
                    None => buckets.push((
                        status_rank(issue.state.state_type),
                        issue.state.name.clone(),
                        vec![index],
                    )),
                }
            }
            buckets.sort_by_key(|(rank, _, _)| *rank);
            buckets
                .into_iter()
                .map(|(_, name, indices)| Group {
                    label: Some(name),
                    indices,
                })
                .collect()
        }
        GroupBy::Priority => [
            Priority::Urgent,
            Priority::High,
            Priority::Medium,
            Priority::Low,
            Priority::None,
        ]
        .into_iter()
        .filter_map(|priority| {
            let indices: Vec<usize> = issues
                .iter()
                .enumerate()
                .filter(|(_, issue)| issue.priority == priority)
                .map(|(index, _)| index)
                .collect();

            (!indices.is_empty()).then(|| Group {
                label: Some(priority.label().to_string()),
                indices,
            })
        })
        .collect(),
        GroupBy::Assignee => {
            let mut buckets: Vec<(String, Vec<usize>)> = Vec::new();
            for (index, issue) in issues.iter().enumerate() {
                let name = issue
                    .assignee
                    .as_ref()
                    .map(|user| user.display_name.clone())
                    .unwrap_or_else(|| "Unassigned".to_string());

                match buckets.iter_mut().find(|(existing, _)| *existing == name) {
                    Some((_, indices)) => indices.push(index),
                    None => buckets.push((name, vec![index])),
                }
            }
            buckets.sort_by(|(a, _), (b, _)| {
                let key = |name: &str| (name == "Unassigned", name.to_lowercase());
                key(a).cmp(&key(b))
            });
            buckets
                .into_iter()
                .map(|(name, indices)| Group {
                    label: Some(name),
                    indices,
                })
                .collect()
        }
        GroupBy::Parent => {
            let mut buckets: Vec<(Option<String>, Vec<usize>)> = Vec::new();
            for (index, issue) in issues.iter().enumerate() {
                let name = issue
                    .parent
                    .as_ref()
                    .map(|parent| parent.title.clone().unwrap_or(parent.identifier.clone()));

                match buckets.iter_mut().find(|(existing, _)| *existing == name) {
                    Some((_, indices)) => indices.push(index),
                    None => buckets.push((name, vec![index])),
                }
            }
            buckets.sort_by_key(|(name, _)| (name.is_none(), name.clone()));
            buckets
                .into_iter()
                .map(|(name, indices)| Group {
                    label: Some(name.unwrap_or_else(|| "No parent".into())),
                    indices,
                })
                .collect()
        }
    }
}

fn sort_indices(indices: &mut [usize], issues: &[IssueSummary], order: Order) {
    let direction = match order {
        Order::Listed => return,
        Order::Priority(direction) => {
            indices.sort_by_key(|&index| issues.get(index).map(|issue| issue.priority.rank()));
            direction
        }
        Order::Title => {
            indices.sort_by_key(|&index| {
                issues
                    .get(index)
                    .and_then(|issue| issue.title.as_deref())
                    .unwrap_or_default()
                    .to_lowercase()
            });
            OrderDirection::Usual
        }
        Order::Updated(direction) => {
            indices.sort_by_key(|&index| {
                std::cmp::Reverse(issues.get(index).map(|issue| issue.updated_at))
            });
            direction
        }
    };

    match direction {
        OrderDirection::Usual => {}
        OrderDirection::Reversed => indices.reverse(),
    }
}

fn status_rank(state_type: StateType) -> u8 {
    match state_type {
        StateType::Triage => 0,
        StateType::Started => 1,
        StateType::Unstarted => 2,
        StateType::Backlog => 3,
        StateType::Completed => 4,
        StateType::Cancelled => 5,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::api::{IssueId, TeamId, User, UserId, WorkflowState};

    fn issue(identifier: &str, state: &str, ty: StateType, priority: Priority) -> IssueSummary {
        IssueSummary {
            id: IssueId::from_raw(identifier),
            identifier: identifier.into(),
            title: Some(identifier.into()),
            state: WorkflowState {
                name: state.into(),
                state_type: ty,
            },
            priority,
            assignee: None,
            labels: Vec::new(),
            url: String::new(),
            branch_name: String::new(),
            team_id: TeamId::default(),
            updated_at: crate::api::Timestamp::default(),
            parent: None,
        }
    }

    fn labels(groups: &[Group]) -> Vec<(Option<&str>, usize)> {
        groups
            .iter()
            .map(|group| (group.label.as_deref(), group.indices.len()))
            .collect()
    }

    #[test]
    fn none_is_a_single_unlabelled_group_in_api_order() -> Result<(), Box<dyn std::error::Error>> {
        let issues = vec![
            issue("A", "Todo", StateType::Unstarted, Priority::Low),
            issue("B", "Done", StateType::Completed, Priority::Urgent),
        ];
        let groups = arrange(&issues, GroupBy::None, Order::Listed);
        assert_eq!(groups.len(), 1);
        let first = groups.first().ok_or("no groups")?;
        assert_eq!(first.label, None);
        assert_eq!(first.indices, vec![0, 1]);

        Ok(())
    }

    #[test]
    fn status_groups_follow_the_workflow_order() -> Result<(), Box<dyn std::error::Error>> {
        let issues = vec![
            issue("A", "Backlog", StateType::Backlog, Priority::None),
            issue("B", "In Progress", StateType::Started, Priority::None),
            issue("C", "Todo", StateType::Unstarted, Priority::None),
            issue("D", "In Progress", StateType::Started, Priority::None),
        ];
        let groups = arrange(&issues, GroupBy::Status, Order::Listed);
        assert_eq!(
            labels(&groups),
            vec![
                (Some("In Progress"), 2),
                (Some("Todo"), 1),
                (Some("Backlog"), 1),
            ]
        );
        let first = groups.first().ok_or("no groups")?;
        assert_eq!(first.indices, vec![1, 3]);

        Ok(())
    }

    #[test]
    fn priority_sort_orders_urgent_first_and_none_last() -> Result<(), Box<dyn std::error::Error>> {
        let issues = vec![
            issue("A", "Todo", StateType::Unstarted, Priority::None),
            issue("B", "Todo", StateType::Unstarted, Priority::Urgent),
            issue("C", "Todo", StateType::Unstarted, Priority::Medium),
        ];
        let groups = arrange(
            &issues,
            GroupBy::None,
            Order::Priority(OrderDirection::Usual),
        );
        // B (urgent), C (medium), A (none)
        let first = groups.first().ok_or("no groups")?;
        assert_eq!(first.indices, vec![1, 2, 0]);

        Ok(())
    }

    #[test]
    fn priority_groups_skip_empty_buckets() {
        let issues = vec![
            issue("A", "Todo", StateType::Unstarted, Priority::Urgent),
            issue("B", "Todo", StateType::Unstarted, Priority::Low),
        ];
        let groups = arrange(&issues, GroupBy::Priority, Order::Listed);
        assert_eq!(labels(&groups), vec![(Some("Urgent"), 1), (Some("Low"), 1)]);
    }

    #[test]
    fn updated_sort_is_newest_first_unless_reversed() -> Result<(), Box<dyn std::error::Error>> {
        let at = |identifier: &str, seconds| {
            let mut issue = issue(identifier, "Todo", StateType::Unstarted, Priority::None);
            issue.updated_at = crate::api::Timestamp::from_epoch(seconds);
            issue
        };
        let issues = [at("A-1", 200), at("A-2", 300), at("A-3", 100)];
        let order_of = |direction| {
            arrange(&issues, GroupBy::None, Order::Updated(direction))
                .first()
                .map(|group| group.indices.clone())
                .ok_or("a group")
        };

        assert_eq!(order_of(OrderDirection::Usual)?, [1, 0, 2]);
        assert_eq!(order_of(OrderDirection::Reversed)?, [2, 0, 1]);

        Ok(())
    }

    #[test]
    fn title_sort_is_case_insensitive() -> Result<(), Box<dyn std::error::Error>> {
        let issues = vec![
            issue("banana", "Todo", StateType::Unstarted, Priority::None),
            issue("Apple", "Todo", StateType::Unstarted, Priority::None),
        ];
        let groups = arrange(&issues, GroupBy::None, Order::Title);
        let first = groups.first().ok_or("no groups")?;
        assert_eq!(first.indices, vec![1, 0]);

        Ok(())
    }

    #[test]
    fn assignee_groups_put_unassigned_last() {
        let mut with_assignee = issue("A", "Todo", StateType::Unstarted, Priority::None);
        with_assignee.assignee = Some(User {
            id: UserId::from_raw("u"),
            name: "sam".into(),
            display_name: "sam".into(),
            url: String::new(),
            is_me: false,
        });
        let issues = vec![
            issue("B", "Todo", StateType::Unstarted, Priority::None),
            with_assignee,
        ];
        let groups = arrange(&issues, GroupBy::Assignee, Order::Listed);
        assert_eq!(
            labels(&groups),
            vec![(Some("sam"), 1), (Some("Unassigned"), 1)]
        );
    }
}
