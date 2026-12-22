use serde::{Deserialize, Serialize};

use super::id::ViewId;
use super::issue::IssueSummary;
use super::page::Page;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SavedView {
    pub id: ViewId,
    pub name: String,
    #[serde(default)]
    pub slug: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum GroupBy {
    None,
    Status,
    Priority,
    Assignee,
    Parent,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SortBy {
    Manual,
    Priority,
    Title,
    Updated,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum OrderDirection {
    Usual,
    Reversed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Order {
    Listed,
    Priority(OrderDirection),
    Title,
    Updated(OrderDirection),
}

impl From<SortBy> for Order {
    fn from(sort: SortBy) -> Self {
        match sort {
            SortBy::Manual => Order::Listed,
            SortBy::Priority => Order::Priority(OrderDirection::Usual),
            SortBy::Title => Order::Title,
            SortBy::Updated => Order::Updated(OrderDirection::Usual),
        }
    }
}

impl Order {
    pub fn sort_by(self) -> SortBy {
        match self {
            Order::Listed => SortBy::Manual,
            Order::Priority(_) => SortBy::Priority,
            Order::Title => SortBy::Title,
            Order::Updated(_) => SortBy::Updated,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ViewPreferences {
    pub grouping: GroupBy,
    pub ordering: Order,
}

impl Default for ViewPreferences {
    fn default() -> Self {
        Self {
            grouping: GroupBy::Status,
            ordering: Order::Listed,
        }
    }
}

#[derive(Debug, Clone)]
pub struct ViewPage {
    pub page: Page<IssueSummary>,
    pub preferences: ViewPreferences,
}
