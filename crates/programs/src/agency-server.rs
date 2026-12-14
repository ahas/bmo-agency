//! Agency's server: the service alone, the job pipeline run in a process of its own (`agency_server::program`).

use std::process::ExitCode;
use std::sync::Arc;

#[tokio::main]
async fn main() -> ExitCode {
  agency_server::program::run(Arc::new(agency_server::program::Alone)).await
}
