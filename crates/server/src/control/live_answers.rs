//! A turn of a supervisor's live talk asked over the boundary (docs/api.md, 「supervisors」), answered as
//! server-sent events while the model writes.

use std::convert::Infallible;

use axum::http::{Method, StatusCode};
use axum::response::sse::{Event, KeepAlive, Sse};
use axum::response::{IntoResponse, Response};
use bmo_agency_client::LiveAnswerAsk;

use super::{Call, Refused, Route};
use crate::live_answer::{self, Patience};

/// `POST /supervisors/{supervisorName}/live-answers`: one turn answered as its supervisor.
pub struct CreateLiveAnswer;

impl Route for CreateLiveAnswer {
  const METHOD: Method = Method::POST;
  const PATH: &'static str = "/supervisors/{supervisorName}/live-answers";

  async fn answer(&self, mut call: Call) -> Result<Response, Refused> {
    let asked: LiveAnswerAsk = serde_json::from_value(call.body().await?).map_err(|why| {
      Refused::new(StatusCode::BAD_REQUEST, format!("a live answer ask: {why}")).with_code("bad-request")
    })?;
    let supervisor = call.param("supervisorName").unwrap_or_default().to_owned();
    let told = live_answer::answer(call.shared_ground(), &supervisor, asked, Patience::standing()).await?;
    let frames = futures_util::stream::unfold(told, |mut told| async move {
      let (name, data) = told.recv().await?.frame();

      Some((
        Ok::<_, Infallible>(Event::default().event(name).json_data(data).unwrap_or_default()),
        told,
      ))
    });

    Ok(Sse::new(frames).keep_alive(KeepAlive::default()).into_response())
  }
}

crate::moved!(CreateLiveAnswer);
