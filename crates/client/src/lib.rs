//! The agency service's client (`docs/openapi.json`): every body and member of its API as a Rust type, and
//! `AgencyClient`, one method for each route. The service's OpenAPI document is generated from these types.

mod client;
mod tools;
mod types;

pub use client::{
  AgencyClient, Answer, ClientFailure, GetFallbackQuery, ListAccountsQuery, ListDeclarationsQuery,
  ListKeptRunsQuery, ListSessionsQuery, OrgUnitRemovalQuery, StreamEventsQuery,
};
/// The method a route is asked with, as `AgencyClient::relayed` takes it.
pub use reqwest::Method;
pub use tools::{
  AGENT_ROAD_ADD, AGENT_ROAD_MOVE, AGENT_ROAD_REMOVE, AGENT_ROAD_SET, CLOSE_OVERRUN, FILE_ITEM, MOVE_JOB,
  REVIEW_JOB, REWRITE_ITEM, STOP_JOB, SUPERVISOR_ACCOUNT_ADD, SUPERVISOR_ACCOUNT_LIST,
  SUPERVISOR_ACCOUNT_REMOVE, SUPERVISOR_ACCOUNT_SET, TOOLS, Tool,
};
pub use types::*;
