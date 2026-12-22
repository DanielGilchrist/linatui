use crate::api::model::{
    AssigneeRef, CycleRef, FilterField, FilterTerm, IssueFilter, IssueNumber, StateType,
};
use crate::api::queries::my_issues::{
    self, BooleanComparator, IdComparator, IssueLabelCollectionFilter, IssueLabelFilter,
    NullableCycleFilter, NullableIssueFilter, NullableNumberComparator, NullableUserFilter,
    NumberComparator, StringComparator, TeamFilter, WorkflowStateFilter,
};
use crate::non_empty::NonEmpty;

const TREE_DEPTH: usize = 4;

type Clause = my_issues::IssueFilter;

pub(super) fn build_cynic_filter(filter: &IssueFilter) -> Clause {
    match filter {
        IssueFilter::Ids(ids) => Clause {
            id: Some(IdComparator {
                in_: Some(ids.iter().map(|id| id.to_string().into()).collect()),
                ..Default::default()
            }),
            ..Default::default()
        },
        IssueFilter::Terms(terms) => Clause {
            state: filter.leaves_out_finished().then(unfinished),
            and: Some(
                terms
                    .iter()
                    .map(|term| clause(term, filter.unplanned_stays_unfinished()))
                    .collect(),
            ),
            ..Default::default()
        },
    }
}

fn unfinished() -> WorkflowStateFilter {
    WorkflowStateFilter {
        type_: Some(StringComparator {
            nin: Some(type_names(&[StateType::Completed, StateType::Cancelled])),
            ..Default::default()
        }),
        ..Default::default()
    }
}

fn clause(term: &FilterTerm, open_unplanned: bool) -> Clause {
    match term {
        FilterTerm::Under(roots) => any(roots.iter().flat_map(descendants).collect()),
        FilterTerm::Match { negated, field } => field_clause(*negated, field, open_unplanned),
    }
}

fn field_clause(negated: bool, field: &FilterField, open_unplanned: bool) -> Clause {
    match field {
        FilterField::Team(keys) => combine(negated, keys, |key| Clause {
            team: Some(team_keyed(named(negated, key))),
            ..Default::default()
        }),
        FilterField::State(names) => combine(negated, names, |name| Clause {
            state: Some(WorkflowStateFilter {
                name: Some(named(negated, name)),
                ..Default::default()
            }),
            ..Default::default()
        }),
        FilterField::Type(types) => Clause {
            state: Some(WorkflowStateFilter {
                type_: Some(StringComparator {
                    in_: (!negated).then(|| type_names(types.iter())),
                    nin: negated.then(|| type_names(types.iter())),
                    ..Default::default()
                }),
                ..Default::default()
            }),
            ..Default::default()
        },
        FilterField::Priority(priorities) => combine(negated, priorities, |priority| {
            let value = Some(f64::from(u8::from(*priority)));

            Clause {
                priority: Some(NullableNumberComparator {
                    eq: value.filter(|_| !negated),
                    neq: value.filter(|_| negated),
                }),
                ..Default::default()
            }
        }),
        FilterField::Label(names) => combine(negated, names, |name| {
            let filter = Some(IssueLabelFilter {
                name: Some(named(negated, name)),
            });

            Clause {
                labels: Some(if negated {
                    IssueLabelCollectionFilter {
                        every: filter,
                        ..Default::default()
                    }
                } else {
                    IssueLabelCollectionFilter {
                        some: filter,
                        ..Default::default()
                    }
                }),
                ..Default::default()
            }
        }),
        FilterField::Assignee(people) => combine(negated, people, |who| assignee(negated, who)),
        FilterField::Cycle(cycles) => combine(negated, cycles, |which| {
            let clause = cycle(negated, *which);

            if open_unplanned && !negated && *which == CycleRef::Unplanned {
                Clause {
                    state: Some(unfinished()),
                    ..clause
                }
            } else {
                clause
            }
        }),
    }
}

fn combine<T>(negated: bool, values: &NonEmpty<T>, each: impl Fn(&T) -> Clause) -> Clause {
    let clauses = values.iter().map(each).collect();

    if negated {
        Clause {
            and: Some(clauses),
            ..Default::default()
        }
    } else {
        any(clauses)
    }
}

fn any(clauses: Vec<Clause>) -> Clause {
    Clause {
        or: Some(clauses),
        ..Default::default()
    }
}

fn is(value: bool) -> Option<BooleanComparator> {
    Some(BooleanComparator { eq: Some(value) })
}

fn named(negated: bool, name: &str) -> StringComparator {
    StringComparator {
        eq_ignore_case: (!negated).then(|| name.to_string()),
        neq_ignore_case: negated.then(|| name.to_string()),
        ..Default::default()
    }
}

fn team_keyed(key: StringComparator) -> TeamFilter {
    TeamFilter {
        key: Some(key),
        ..Default::default()
    }
}

fn type_names<'a>(types: impl IntoIterator<Item = &'a StateType>) -> Vec<String> {
    types
        .into_iter()
        .flat_map(|state_type| match state_type {
            StateType::Cancelled => vec!["canceled", "duplicate"],
            other => vec![other.as_api()],
        })
        .map(String::from)
        .collect()
}

fn assignee(negated: bool, who: &AssigneeRef) -> Clause {
    let clause = |filter| Clause {
        assignee: Some(filter),
        ..Default::default()
    };
    let nobody = |null| {
        clause(NullableUserFilter {
            null: Some(null),
            ..Default::default()
        })
    };
    let somebody = match who {
        AssigneeRef::Nobody => return nobody(!negated),
        AssigneeRef::Me => clause(NullableUserFilter {
            is_me: is(!negated),
            ..Default::default()
        }),
        AssigneeRef::Named(name) => clause(NullableUserFilter {
            display_name: Some(StringComparator {
                contains_ignore_case: (!negated).then(|| name.clone()),
                not_contains_ignore_case: negated.then(|| name.clone()),
                ..Default::default()
            }),
            ..Default::default()
        }),
    };

    if negated {
        any(vec![somebody, nobody(true)])
    } else {
        somebody
    }
}

fn cycle(negated: bool, which: CycleRef) -> Clause {
    let clause = |filter| Clause {
        cycle: Some(filter),
        ..Default::default()
    };
    let unplanned = |null| {
        clause(NullableCycleFilter {
            null: Some(null),
            ..Default::default()
        })
    };
    let planned = match which {
        CycleRef::Unplanned => return unplanned(!negated),
        CycleRef::Current => NullableCycleFilter {
            is_active: is(!negated),
            ..Default::default()
        },
        CycleRef::Next => NullableCycleFilter {
            is_next: is(!negated),
            ..Default::default()
        },
        CycleRef::Previous => NullableCycleFilter {
            is_previous: is(!negated),
            ..Default::default()
        },
        CycleRef::Number(number) => {
            let value = Some(f64::from(number));

            NullableCycleFilter {
                number: Some(NumberComparator {
                    eq: value.filter(|_| !negated),
                    neq: value.filter(|_| negated),
                }),
                ..Default::default()
            }
        }
    };

    if negated {
        any(vec![clause(planned), unplanned(true)])
    } else {
        clause(planned)
    }
}

fn descendants(root: &IssueNumber) -> impl Iterator<Item = Clause> {
    let parent = NullableIssueFilter {
        number: Some(NumberComparator {
            eq: Some(f64::from(root.number)),
            ..Default::default()
        }),
        team: Some(team_keyed(named(false, &root.team))),
        ..Default::default()
    };

    std::iter::successors(Some(parent), |parent| {
        Some(NullableIssueFilter {
            parent: Some(Box::new(parent.clone())),
            ..Default::default()
        })
    })
    .take(TREE_DEPTH)
    .map(|parent| Clause {
        parent: Some(parent),
        ..Default::default()
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use cynic::QueryBuilder;
    use serde_json::{json, Value};

    type TestResult = Result<(), Box<dyn std::error::Error>>;

    fn sent(filter: &IssueFilter) -> Result<Value, serde_json::Error> {
        let operation = my_issues::IssuesQuery::build(my_issues::IssuesVariables {
            filter: Some(build_cynic_filter(filter)),
            first: None,
            after: None,
        });

        serde_json::to_value(operation).map(|body| body["variables"]["filter"].clone())
    }

    #[test]
    fn assigned_to_me_leaves_out_everything_closed() -> TestResult {
        assert_eq!(
            sent(&IssueFilter::assigned_to_me())?,
            json!({
                "state": {"type": {"nin": ["completed", "canceled", "duplicate"]}},
                "and": [{"or": [{"assignee": {"isMe": {"eq": true}}}]}],
            })
        );

        Ok(())
    }

    #[test]
    fn terms_are_all_required_and_values_are_alternatives() -> TestResult {
        assert_eq!(
            sent(&IssueFilter::parse("assignee:me,none cycle:current")?)?,
            json!({"and": [
                {"or": [{"assignee": {"isMe": {"eq": true}}}, {"assignee": {"null": true}}]},
                {"or": [{"cycle": {"isActive": {"eq": true}}}]},
            ]})
        );

        Ok(())
    }

    #[test]
    fn a_negated_person_still_matches_unassigned_issues() -> TestResult {
        assert_eq!(
            sent(&IssueFilter::parse("-assignee:me cycle:current")?)?["and"][0],
            json!({"and": [
                {"or": [{"assignee": {"isMe": {"eq": false}}}, {"assignee": {"null": true}}]},
            ]})
        );

        Ok(())
    }

    #[test]
    fn only_the_unplanned_half_of_a_mixed_cycle_term_leaves_out_finished() -> TestResult {
        let unfinished = json!({"type": {"nin": ["completed", "canceled", "duplicate"]}});
        let mixed = sent(&IssueFilter::parse("cycle:none,current")?)?;

        assert_eq!(
            mixed,
            json!({"and": [{"or": [
                {"cycle": {"isActive": {"eq": true}}},
                {"cycle": {"null": true}, "state": unfinished},
            ]}]})
        );

        let asked = sent(&IssueFilter::parse("type:completed cycle:none,current")?)?;

        assert_eq!(asked["and"][1]["or"][1], json!({"cycle": {"null": true}}));

        Ok(())
    }

    #[test]
    fn under_reaches_nested_sub_issues() -> TestResult {
        let root = json!({"number": {"eq": 12.0}, "team": {"key": {"eqIgnoreCase": "ENG"}}});
        let sent = sent(&IssueFilter::parse("under:ENG-12")?)?;
        let levels = &sent["and"][0]["or"];

        assert_eq!(levels.as_array().map(Vec::len), Some(TREE_DEPTH));
        assert_eq!(levels[0], json!({"parent": root}));
        assert_eq!(levels[1], json!({"parent": {"parent": root}}));

        Ok(())
    }
}
