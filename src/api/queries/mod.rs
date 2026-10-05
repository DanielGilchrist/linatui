pub(crate) mod schema {
    cynic::use_schema!("schema.graphql");
}

pub mod comments;
pub mod custom_views;
pub mod issue;
pub mod issue_updates;
pub mod labels;
pub mod my_issues;
pub mod notifications;
mod payloads;
pub mod reactions;
pub mod scalars;
pub mod search;
pub mod team_options;
pub mod teams;
pub mod users;
pub mod viewer;
