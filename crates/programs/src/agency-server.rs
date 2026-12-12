//! Agency's server: the service with the job pipeline over it, in one process (`agency_server::program`).

use std::process::ExitCode;
use std::sync::Arc;

#[tokio::main]
async fn main() -> ExitCode {
  agency_server::program::run(Arc::new(agency_jobs::Pipeline)).await
}
