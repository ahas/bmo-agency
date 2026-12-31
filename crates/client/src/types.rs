//! The agency API's bodies and members as Rust types.
//!
//! Every route of `docs/openapi.json` names one of these in its request or answer; the document is
//! generated from them.

use std::collections::BTreeMap;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::Value;

mod catalogue;
mod documents;
mod executions;
mod installed_items;
mod jobs;
mod nodes;
mod own_agents;
mod pipelines;
mod pool;
mod providers;
mod roles;
mod service;
mod sessions;
mod supervisors;
mod supply;

pub use catalogue::*;
pub use documents::*;
pub use executions::*;
pub use installed_items::*;
pub use jobs::*;
pub use nodes::*;
pub use own_agents::*;
pub use pipelines::*;
pub use pool::*;
pub use providers::*;
pub use roles::*;
pub use service::*;
pub use sessions::*;
pub use supervisors::*;
pub use supply::*;

// A field given, even as null, read as given; a field left out stays none.
fn present<'de, D: serde::Deserializer<'de>, T: Deserialize<'de>>(
  given: D,
) -> Result<Option<Option<T>>, D::Error> {
  Option::<T>::deserialize(given).map(Some)
}
