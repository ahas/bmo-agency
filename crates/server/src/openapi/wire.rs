//! The types a route's description names, each by the name the document gives it.

pub use bmo_agency_client::*;
pub use serde_json::Value;

pub type Error = bmo_agency_client::ApiError;
pub type Answer = bmo_agency_client::QuestionAnswer;
pub type GithubEvent = Value;
