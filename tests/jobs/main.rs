//! The job pipeline's test harness, beside the repository's own (`tests/main.rs`): every test that stands the pipeline
//! above the service, or starts the server program with it, in a package of its own, so a change of the pipeline alone
//! runs these and not the service's. What the two share is `support`.

#[path = "../support/mod.rs"]
mod support;

mod piped;

mod integration;
mod server;

/// The repository's root, where the programs a test stands find the prompts and the documents.
const ROOT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");

/// Every binary a test of this harness starts: its own name and the package's copy of it.
const BINARIES: &[(&str, &str)] = &[
  ("agency-server", env!("CARGO_BIN_EXE_test-jobs-agency-server")),
  ("agency-pipeline", env!("CARGO_BIN_EXE_test-jobs-agency-pipeline")),
  ("bmo-agency", env!("CARGO_BIN_EXE_test-jobs-bmo-agency")),
  ("agent-host", env!("CARGO_BIN_EXE_test-jobs-agent-host")),
  ("pane-head", env!("CARGO_BIN_EXE_test-jobs-pane-head")),
  ("node-link", env!("CARGO_BIN_EXE_test-jobs-node-link")),
];
