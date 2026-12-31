//! The document's operations, one file to each subject.

pub(super) mod accounts;
pub(super) mod catalogue;
pub(super) mod executions;
pub(super) mod installed_items;
pub(super) mod jobs;
pub(super) mod nodes;
pub(super) mod pipelines;
pub(super) mod pool;
pub(super) mod providers;
pub(super) mod roles;
pub(super) mod sessions;
pub(super) mod supervisors;

use super::params::*;
use super::{Operation, Param};
