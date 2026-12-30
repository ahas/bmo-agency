//! Words offered to a run's working send from another process (docs/api.md, 「asides」): the offers
//! stand in this server's memory, where the door carrying the send takes them.

use axum::http::{Method, StatusCode};
use axum::response::Response;
use bmo_agency_client::{AsideAsk, AsideSaid, AsideTaken};
use serde_json::json;

use super::{Call, Refused, Route, answer};
use crate::door::aside;
use crate::door::resident::AsideOutcome;

/// The words offered to the run, answered once a look of its send says what became of them.
pub struct OfferAside;

impl Route for OfferAside {
  const METHOD: Method = Method::POST;
  const PATH: &'static str = "/asides";

  async fn answer(&self, mut call: Call) -> Result<Response, Refused> {
    let asked: AsideAsk = serde_json::from_value(call.body().await?).map_err(|why| {
      Refused::new(StatusCode::BAD_REQUEST, format!("run and words (strings) are required: {why}"))
    })?;
    let offered = aside::offer(&asked.run, &asked.words, vec![], false).ok_or_else(|| {
      Refused::new(StatusCode::CONFLICT, format!("no door of the run {} listens for words", asked.run))
        .with_code("not-listening")
    })?;
    let said = match offered.answer.await {
      Ok(AsideOutcome::Delivered) => AsideSaid::Delivered,
      Ok(AsideOutcome::Waiting) => AsideSaid::Waiting,
      Ok(AsideOutcome::Refused) | Err(_) => AsideSaid::Refused,
    };

    Ok(answer(StatusCode::OK, json!(AsideTaken { said })))
  }
}

crate::moved!(OfferAside {
  id: "createAsides",
  summary: "Offer words to a run's working session.",
  body: AsideAsk,
  answers: [200: AsideTaken],
  codes: ["bad-request", "not-listening"],
});
