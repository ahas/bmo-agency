//! The room turn a supervisor's program is carrying now (docs/api.md, 「turn-marks」), read by the shell hook of
//! that program, whose own process holds none of the server's memory. A program's session token reads the
//! marks of its own supervisor's places alone.

use axum::http::{Method, StatusCode};
use axum::response::Response;
use serde_json::json;

use super::{Bearer, Call, Refused, Route, answer};
use crate::supervisor_turn::own_rooms::supervisor_of;

/// The mark of the turn the program standing in `{place}` carries.
pub struct TurnMarkRoute;

impl Route for TurnMarkRoute {
  const METHOD: Method = Method::GET;
  const PATH: &'static str = "/turn-marks/{place}";
  const TAKES_RUN_TOKEN: bool = true;

  async fn answer(&self, call: Call) -> Result<Response, Refused> {
    let place = call.param("place").unwrap_or_default();

    if let Bearer::Run { holder, .. } = call.bearer()
      && supervisor_of(place) != holder
    {
      return Err(
        Refused::new(StatusCode::FORBIDDEN, format!("{place} is not a place of {holder}"))
          .with_code("forbidden"),
      );
    }

    match crate::turn_marks::of(place) {
      Some(mark) => Ok(answer(
        StatusCode::OK,
        json!({ "chatId": mark.chat_id, "privileged": mark.privileged, "answers": mark.answers }),
      )),
      None => Err(
        Refused::new(StatusCode::CONFLICT, format!("no turn is carried in {place}")).with_code("no-turn"),
      ),
    }
  }
}

crate::moved!(TurnMarkRoute);
