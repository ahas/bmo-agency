//! The repository's one test harness (bmo-chat's docs/conventions.md, 「Rust builds」): each crate's tests a
//! module of it, the checks that span the repository a module each, and what they share in `support`. Every
//! module shares the process; a test that sets what stands for the whole of it runs alone in a process of its
//! own (`bmo_app_testing::alone`).

mod support;

mod agent_host;
mod app_guidance;
mod brain_holder;
mod command_reading;
mod credential;
mod deploy_quiet;
mod first_lessons;
mod harness_machine;
mod harness_providers;
mod herdr;
mod integration;
mod layout;
mod literals;
mod llm_gateway;
mod measures;
mod node_link;
mod pane_head;
mod plan_words;
mod policy;
mod processor_delegation;
mod run_groups;
mod run_log;
mod server;
mod server_base;
mod session_temps;
mod store;
mod tools;
mod usage;
mod waits;

/// The repository's root, where the programs a test stands find the prompts and the documents.
const ROOT: &str = env!("CARGO_MANIFEST_DIR");

/// Every binary a test of this harness starts: its own name and the package's copy of it.
const BINARIES: &[(&str, &str)] = &[
  ("agency-server", env!("CARGO_BIN_EXE_test-agency-server")),
  ("bmo-agency", env!("CARGO_BIN_EXE_test-bmo-agency")),
  ("agent-host", env!("CARGO_BIN_EXE_test-agent-host")),
  ("pane-head", env!("CARGO_BIN_EXE_test-pane-head")),
  ("node-link", env!("CARGO_BIN_EXE_test-node-link")),
  ("llm-gateway", env!("CARGO_BIN_EXE_test-llm-gateway")),
];
