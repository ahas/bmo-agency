//! What the modules of the test harness share: a workspace binary built for a test to start, a gate standing in
//! for the published one, a scratch store of a test's own and a ground seeded on one, git run under a neutral
//! author, the account service's relations standing in step with a store, the supervisor and repository rows a test
//! lays down, agency's own server standing on one on a seat of the test server's connections, and a callee that
//! writes down the bearer of each request and accepts only the credentials it was given.

#![allow(dead_code)]

pub mod access;
pub mod agents;
pub mod attached;
pub mod bearers;
pub mod binary;
pub mod common;
pub mod connections;
pub mod gates;
pub mod git;
pub mod grounds;
pub mod minted;
pub mod peers;
pub mod plugged;
pub mod relations;
pub mod requests;
pub mod resident;
pub mod rows;
pub mod scratch;
pub mod shell;
pub mod standing;
pub mod supply;
pub mod tool_server;
pub mod wording;
