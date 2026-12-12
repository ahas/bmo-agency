//! Agency's server with nothing above the service, as the service's own tests start it.

use std::process::ExitCode;
use std::sync::Arc;

#[tokio::main]
async fn main() -> ExitCode {
  agency_server::program::run(Arc::new(agency_server::program::Alone)).await
}
