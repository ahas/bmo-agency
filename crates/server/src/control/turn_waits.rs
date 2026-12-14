//! What each run's turn waits on, across the boundary (docs/api.md, 「turn waits」).

use axum::http::{Method, StatusCode};
use axum::response::Response;
use bmo_agency_client::TurnWaitList;
use serde_json::json;

use super::{Call, Refused, Route, answer};

/// The waits this server's watches read now.
pub struct ReadTurnWaits;

impl Route for ReadTurnWaits {
  const METHOD: Method = Method::GET;
  const PATH: &'static str = "/turn-waits";

  async fn answer(&self, _call: Call) -> Result<Response, Refused> {
    let items = crate::turn_waits::snapshot();

    Ok(answer(StatusCode::OK, json!(TurnWaitList { items })))
  }
}

crate::moved!(ReadTurnWaits);
