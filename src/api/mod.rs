pub mod client;
pub mod error;
pub mod fixture;
pub mod model;
pub mod queries;
mod traits;

pub mod prelude {
    pub use super::traits::{
        CommentsApi, FeedsApi, ImagesApi, IssuesApi, LinearApi, ReactionsApi, SessionApi, TeamsApi,
    };
}

pub use client::Client;
pub use error::{ApiError, ApiResult};
pub use fixture::FixtureClient;
pub use model::*;
pub use traits::{
    CommentsApi, FeedsApi, ImagesApi, IssuesApi, LinearApi, ReactionsApi, SessionApi, TeamsApi,
};
