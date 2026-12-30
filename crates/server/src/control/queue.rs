//! The queue's standing across the boundary (docs/api.md, 「queue」): the reasons the last look at the queue kept,
//! each with the code a screen has fixed words for.

use axum::http::{Method, StatusCode};
use axum::response::Response;

use super::{Call, Refused, Route, answer};

/// The queue as the last look at it read it, each subject with why it does not start.
pub struct QueueStanding;

impl Route for QueueStanding {
  const METHOD: Method = Method::GET;
  const PATH: &'static str = "/queue/standing";

  async fn answer(&self, call: Call) -> Result<Response, Refused> {
    let standing = crate::queue::reasons::standing(call.store()).await?;

    Ok(answer(StatusCode::OK, standing))
  }
}

crate::moved!(QueueStanding {
  id: "getQueueStanding",
  summary: "The queue as the last minute pass read it, each subject with why it does not start.",
  answers: [200: QueueStanding],
});
