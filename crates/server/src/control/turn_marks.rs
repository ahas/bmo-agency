//! The room turn an agent's program carries now, across the boundary (docs/api.md, 「turn marks and asides」).

use axum::http::{Method, StatusCode};
use axum::response::Response;
use bmo_agency_client::TurnMark;
use serde_json::json;

use super::{Call, Refused, Route, answer};

/// The mark of the turn the program a call of `agentName` came from carries, read at `place` where one is named.
pub struct ReadTurnMark;

impl Route for ReadTurnMark {
  const METHOD: Method = Method::GET;
  const PATH: &'static str = "/turn-marks";

  async fn answer(&self, call: Call) -> Result<Response, Refused> {
    let agent = call
      .query("agentName")
      .filter(|agent| !agent.is_empty())
      .ok_or_else(|| Refused::new(StatusCode::BAD_REQUEST, "agentName (string) is required"))?;
    let place = call.query("place");
    let mark = crate::turn_marks::of_caller(&agent, place.as_deref()).ok_or_else(|| {
      Refused::new(StatusCode::CONFLICT, format!("{agent} is carrying no turn now")).with_code("no-turn")
    })?;
    let mark = TurnMark {
      chat_id: mark.chat_id,
      privileged: mark.privileged,
      answers: mark.answers,
    };

    Ok(answer(StatusCode::OK, json!(mark)))
  }
}

crate::moved!(ReadTurnMark);
