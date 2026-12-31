//! What the modules of the test harness share: the modules of `agency-testing`, which the job pipeline's harness
//! takes too, handed on under their names here, and beside them what agency's harness alone stands on.

#![allow(dead_code)]

pub mod agents;
pub mod common;
pub mod minted;
pub mod plugged;
pub mod requests;
pub mod resident;
pub mod screen;
pub mod shell;
pub mod speech;
pub mod tool_server;
pub mod waits;
pub use agency_testing::{access, attached, bearers, gates, git, grounds, peers, relations, rows, scratch};
pub use agency_testing::{supply, wait, wording};

agency_testing::harness_binaries!(crate::BINARIES);
