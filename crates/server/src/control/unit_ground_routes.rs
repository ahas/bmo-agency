//! The folders of an organisation unit's own ground that agency keeps (docs/account-isolation.md, 「A hosted
//! entry's path」): the work folder kept for every agent filed under the unit.

use axum::http::{Method, StatusCode};
use axum::response::Response;
use bmo_agency_client::UnitGround;

use super::person_ground_routes::workspace;
use super::{Call, Refused, Route, answer};
use crate::access::Acting;

/// A unit's own ground as agency keeps it: each of its agents' work folder.
pub struct GetUnitGround;

impl Route for GetUnitGround {
  const METHOD: Method = Method::GET;
  const PATH: &'static str = "/unit-ground/{unit}";

  async fn answer(&self, call: Call) -> Result<Response, Refused> {
    let unit = call
      .param("unit")
      .map(str::trim)
      .and_then(|unit| unit.parse::<i64>().ok())
      .ok_or_else(|| Refused::new(StatusCode::BAD_REQUEST, "a unit is a number"))?;

    // A unit's ground is no person's own account, so a signed-in person is answered none of it; the deployment's
    // own hand asks any unit.
    if Acting::of(&call).await?.person().is_some() {
      return Err(
        Refused::new(StatusCode::FORBIDDEN, "A unit's ground is read by the deployment's own hand alone")
          .with_code("forbidden"),
      );
    }

    let data_root = call.data_root();
    let mut folders: Vec<String> = crate::role_agents::every(call.store())
      .await?
      .into_iter()
      .filter(|agent| agent.owner_unit == Some(unit))
      .map(|agent| workspace(&data_root, &agent.name))
      .collect();

    folders.sort();
    folders.dedup();

    Ok(answer(
      StatusCode::OK,
      serde_json::to_value(UnitGround { unit, folders }).expect("the answer is a plain record"),
    ))
  }
}

crate::moved!(GetUnitGround {
  id: "getUnitGround",
  tag: "person-ground",
  summary: "An organisation unit's own ground as agency keeps it: each of its agents' work folder.",
  params: [Param { name: "unit", place: "path", required: true, kind: "integer", description: "the unit" }],
  answers: [200: UnitGround],
  codes: ["bad-request", "forbidden"],
});
