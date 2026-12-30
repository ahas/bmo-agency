//! What each run's send waits on, across the boundary (docs/api.md, 「run waits」).

use axum::http::{Method, StatusCode};
use axum::response::Response;
use bmo_agency_client::RunWaitList;
use serde_json::json;

use super::{Call, Refused, Route, answer};

/// The waits this server's watches read now.
pub struct ReadRunWaits;

impl Route for ReadRunWaits {
  const METHOD: Method = Method::GET;
  const PATH: &'static str = "/run-waits";

  async fn answer(&self, _call: Call) -> Result<Response, Refused> {
    let items = crate::run_waits::snapshot();

    Ok(answer(StatusCode::OK, json!(RunWaitList { items })))
  }
}

crate::moved!(ReadRunWaits {
  id: "listRunWaits",
  summary: "What each run waits on.",
  answers: [200: RunWaitList],
});
