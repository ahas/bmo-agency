//! The supply a job's send was chosen, told by a keeper outside this server's process (docs/api.md, 「supply
//! choices」): the launch reads it from this server's memory.

use axum::http::{Method, StatusCode};
use axum::response::{IntoResponse, Response};
use bmo_agency_client::{SupplyChoice, SupplySource};

use super::{Call, Refused, Route};
use crate::supply::{Chosen, Source};

/// The choice kept for the name a launch reads it under.
pub struct PutSupplyChoice;

impl Route for PutSupplyChoice {
  const METHOD: Method = Method::PUT;
  const PATH: &'static str = "/supply-choices/{agentName}";

  async fn answer(&self, mut call: Call) -> Result<Response, Refused> {
    let choice: SupplyChoice = serde_json::from_value(call.body().await?).map_err(|why| {
      Refused::new(StatusCode::BAD_REQUEST, format!("a supply choice does not read: {why}"))
    })?;
    let agent = call.param("agentName").unwrap_or_default();

    crate::supply::remember(&call.ground().roots.data, agent, &choice.into());

    Ok(StatusCode::NO_CONTENT.into_response())
  }
}

crate::moved!(PutSupplyChoice {
  id: "putSupplyChoice",
  summary: "Keep the supply a run was chosen.",
  params: [AGENT_NAME_IN_PATH],
  body: SupplyChoice,
  answers: [204],
  codes: ["bad-request"],
});

impl From<SupplyChoice> for Chosen {
  fn from(choice: SupplyChoice) -> Self {
    let source = match choice.source {
      SupplySource::Deployment => Source::Deployment,
      SupplySource::Personal => Source::Personal,
      SupplySource::Owned => Source::Owned,
      SupplySource::Organisation { unit, reservation } => Source::Organisation { unit, reservation },
    };

    Self {
      run: choice.run,
      account: choice.account,
      provider: choice.provider,
      model: choice.model,
      source,
      order: choice.order,
      units: choice.units,
      step: choice.step,
      key: choice.key,
    }
  }
}

impl From<&Chosen> for SupplyChoice {
  fn from(chosen: &Chosen) -> Self {
    let source = match chosen.source {
      Source::Deployment => SupplySource::Deployment,
      Source::Personal => SupplySource::Personal,
      Source::Owned => SupplySource::Owned,
      Source::Organisation { unit, reservation } => SupplySource::Organisation { unit, reservation },
    };

    Self {
      run: chosen.run.clone(),
      account: chosen.account,
      provider: chosen.provider.clone(),
      model: chosen.model.clone(),
      source,
      order: chosen.order.clone(),
      units: chosen.units.clone(),
      step: chosen.step,
      key: chosen.key,
    }
  }
}
