//! The turn a person typed into a supervisor's program that the program is on now (docs/api.md,
//! 「supervisors」; docs/agent-control.md, 「A person's typed turn, read」): read afresh on every call from the
//! place's record and one look at the pane, with the account that alone reaches the pane it was typed into.
//! Agency states these facts; whether they open anything is the caller's judgement.

use axum::http::{Method, StatusCode};
use axum::response::Response;
use sea_orm::DatabaseConnection;
use serde_json::json;

use super::{Call, Refused, Route, answer};
use crate::door::stand::typed_turn_working;
use crate::lines::place::Place;
use crate::places::AgentRow;

/// `GET /supervisors/{supervisorName}/typed-turn`: the typed turn the supervisor's program is on, or null.
pub struct SupervisorTypedTurnRead;

impl Route for SupervisorTypedTurnRead {
  const METHOD: Method = Method::GET;
  const PATH: &'static str = "/supervisors/{supervisorName}/typed-turn";

  async fn answer(&self, call: Call) -> Result<Response, Refused> {
    let name = call.param("supervisorName").unwrap_or_default().to_owned();
    let Some(row) = AgentRow::supervisor_named(call.store(), &name).await? else {
      return Err(
        Refused::new(StatusCode::NOT_FOUND, format!("No supervisor named {name} is held."))
          .with_code("not-found"),
      );
    };
    // A server standing no places reads no pane, and so knows of no typed turn.
    let Some(places) = call.places() else {
      return Ok(answer(StatusCode::OK, json!({ "turn": null })));
    };
    let ground = &places.ground;
    let Some(home) = ground.home_of_row(&row).await? else {
      return Ok(answer(StatusCode::OK, json!({ "turn": null })));
    };
    let place = Place::of(&ground.roots.data, &row.key());
    let Some(started_at) = typed_turn_working(&place, &home).await else {
      return Ok(answer(StatusCode::OK, json!({ "turn": null })));
    };

    Ok(answer(
      StatusCode::OK,
      json!({ "turn": { "startedAt": started_at, "typedBy": typed_by(call.store(), &row).await? } }),
    ))
  }
}

crate::moved!(SupervisorTypedTurnRead);

/// The account that alone reaches the pane a supervisor's program stands in: on this machine its program runs
/// as the owner's user, whose herdr session only the owner's own login reaches, so the administrator's account;
/// on a node, none, since who reaches a node's herdr session is not one account agency can name
/// (docs/account-isolation.md, 「The scope」).
async fn typed_by(db: &DatabaseConnection, row: &AgentRow) -> Result<Option<i64>, Refused> {
  if row.node.is_some() {
    return Ok(None);
  }

  let administrator = crate::account_isolation::administrator(db).await?;

  Ok(administrator.and_then(|account| account.parse().ok()))
}
