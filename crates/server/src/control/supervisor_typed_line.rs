//! The send a person typed into a supervisor's program that the program is on now (docs/api.md,
//! 「supervisors」; docs/agent-control.md, 「A person's typed send, read」): read afresh on every call from the
//! place's record and one look at the pane, with the account that alone reaches the pane it was typed into.
//! Agency states these facts; whether they open anything is the caller's judgement.

use axum::http::{Method, StatusCode};
use axum::response::Response;
use sea_orm::DatabaseConnection;
use serde_json::json;

use super::{Call, Refused, Route, answer};
use crate::door::stand::typed_run_working;
use crate::lines::place::Place;
use crate::places::AgentRow;

/// `GET /supervisors/{supervisorName}/typed-line`: the typed send the supervisor's program is on, or null.
pub struct SupervisorTypedLineRead;

impl Route for SupervisorTypedLineRead {
  const METHOD: Method = Method::GET;
  const PATH: &'static str = "/supervisors/{supervisorName}/typed-line";

  async fn answer(&self, call: Call) -> Result<Response, Refused> {
    let name = call.param("supervisorName").unwrap_or_default().to_owned();
    let Some(row) = AgentRow::supervisor_named(call.store(), &name).await? else {
      return Err(
        Refused::new(StatusCode::NOT_FOUND, format!("No supervisor named {name} is held."))
          .with_code("not-found"),
      );
    };
    // A server standing no places reads no pane, and so knows of no typed send.
    let Some(places) = call.places() else {
      return Ok(answer(StatusCode::OK, json!({ "line": null })));
    };
    let ground = &places.ground;
    let Some(home) = ground.home_of_row(&row).await? else {
      return Ok(answer(StatusCode::OK, json!({ "line": null })));
    };
    let place = Place::of(&ground.roots.data, &row.key());
    let Some(started_at) = typed_run_working(&place, &home).await else {
      return Ok(answer(StatusCode::OK, json!({ "line": null })));
    };

    Ok(answer(
      StatusCode::OK,
      json!({ "line": { "startedAt": started_at, "typedBy": typed_by(call.store(), &row).await? } }),
    ))
  }
}

crate::moved!(SupervisorTypedLineRead {
  id: "getSupervisorTypedLine",
  summary: "The line a person typed into a supervisor's program that it is on now.",
  params: [SUPERVISOR_NAME_IN_PATH],
  answers: [200: SupervisorTypedLine],
  codes: ["not-found"],
});

/// The account that alone reaches the pane a supervisor's program stands in: on this machine, the account the
/// supervisor is filed under, none for one of no account; on a node, none, since who reaches a node's herdr session
/// is not one account agency can name (docs/account-isolation.md, 「The scope」).
async fn typed_by(db: &DatabaseConnection, row: &AgentRow) -> Result<Option<i64>, Refused> {
  if row.node.is_some() {
    return Ok(None);
  }

  Ok(crate::supervisors::named(db, &row.name).await?.and_then(|held| held.owner_account))
}
