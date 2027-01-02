//! The models the delegation chain withholds, as the console reads and writes them (docs/api.md, 「accounts, rest
//! and usage」, withheld models; docs/supply.md, 「The sources a run walks」): every provider's models with
//! whether a link of a unit's or a person's chain withholds each, and a link's list judged before the console
//! writes it on its own chain. Agency writes nothing on the chain here.

use axum::http::{Method, StatusCode};
use axum::response::Response;
use harness_providers::{ARCHIVE_PROVIDERS, Machine};
use serde_json::{Value, json};

use super::claude_accounts::Judging;
use super::{Call, Refused, Route, answer};
use crate::chain::Subject;
use crate::places::Ground;
use crate::supply::withheld::{self, Withheld};

// The models a provider lists now, by id; none where its list cannot be read.
async fn listed(ground: &Ground, machine: &Machine, provider: &str) -> Result<Vec<String>, Refused> {
  let named = super::harness::named(provider)?;

  Ok(match super::harness::choosable(Judging::of(ground), machine, named).await {
    Ok(offered) => offered.models.into_iter().map(|model| model.id).collect(),
    Err(why) => {
      eprintln!("agency: the models of {provider} were not listed for the withheld models: {why}");
      Vec::new()
    }
  })
}

/// `GET /withheld-models?unit=|person=`: every provider the build carries, each with the models it lists now and
/// whether the subject's chain withholds each, with the outermost link naming it.
pub struct WithheldModelsRead;

impl Route for WithheldModelsRead {
  const METHOD: Method = Method::GET;
  const PATH: &'static str = "/withheld-models";

  async fn answer(&self, call: Call) -> Result<Response, Refused> {
    let whole = |value: Option<String>| value.and_then(|value| value.trim().parse::<i64>().ok());
    let (subject, link) = match (whole(call.query("unit")), whole(call.query("person"))) {
      (Some(unit), None) => (Subject::Unit(unit), format!("unit:{unit}")),
      (None, Some(person)) => (Subject::Person(person), format!("person:{person}")),
      _ => return Err(Refused::new(StatusCode::BAD_REQUEST, "Name a unit or a person, one of them")),
    };
    let mut providers = Vec::new();

    for provider in ARCHIVE_PROVIDERS {
      // A chain that does not answer leaves the list unjudged, so none of it is shown as open
      // (docs/account-isolation.md, 「The platform mode」).
      let held = withheld::resolved(call.ground(), provider, subject).await.map_err(|why| {
        crate::relations::Unanswered(format!("the models of {provider} withheld for {link}: {why}"))
      })?;
      let models: Vec<Value> = listed(call.ground(), call.machine(), provider)
        .await?
        .into_iter()
        .map(|id| {
          let from = held.get(&id).cloned();

          json!({ "id": id, "withheld": from.is_some(), "from": from })
        })
        .collect();

      providers.push(json!({
        "provider": provider,
        "label": super::harness::named(provider)?.declared().label,
        "models": models,
      }));
    }

    Ok(answer(StatusCode::OK, json!({ "subject": link, "providers": providers })))
  }
}

crate::moved!(WithheldModelsRead {
  id: "withheldModels",
  tag: "accounts",
  summary: "The models of every provider the chain withholds for a unit or a person.",
  params: [
    Param {
      name: "unit",
      place: "query",
      required: false,
      kind: "integer",
      description: "",
    },
    Param {
      name: "person",
      place: "query",
      required: false,
      kind: "integer",
      description: "",
    },
  ],
  answers: [200: WithheldModels],
  codes: ["bad-request"],
});

/// `POST /withheld-models/judge`: one provider's list judged — each a model the provider lists now, named once, in
/// its own order — and answered as it would stand, null to follow the links above. The console writes it on its
/// own chain.
pub struct WithheldModelsJudge;

impl Route for WithheldModelsJudge {
  const METHOD: Method = Method::POST;
  const PATH: &'static str = "/withheld-models/judge";

  async fn answer(&self, mut call: Call) -> Result<Response, Refused> {
    let body = call.body().await?;
    let provider = body["provider"].as_str().unwrap_or_default().to_owned();

    if !ARCHIVE_PROVIDERS.contains(&provider.as_str()) {
      return Err(
        Refused::new(
          StatusCode::UNPROCESSABLE_ENTITY,
          format!("No provider named {provider:?} in this build"),
        )
        .with_code("unknown-provider"),
      );
    }

    let value = match body.get("value") {
      None | Some(Value::Null) => Value::Null,
      Some(value) => {
        let asked: Withheld = serde_json::from_value(value.clone()).map_err(|_| {
          Refused::new(
            StatusCode::UNPROCESSABLE_ENTITY,
            "A list of withheld models is { \"withheld\": [<model id>, …] }",
          )
          .with_code("bad-value")
        })?;
        let judged = withheld::judged(asked, &listed(call.ground(), call.machine(), &provider).await?)
          .map_err(|unknown| {
            Refused::new(StatusCode::NOT_FOUND, format!("{provider} lists no model {unknown:?}"))
              .with_code("unknown-model")
          })?;

        serde_json::to_value(judged).map_err(Refused::failed)?
      }
    };

    Ok(answer(StatusCode::OK, json!({ "value": value })))
  }
}

crate::moved!(WithheldModelsJudge {
  id: "judgeWithheldModels",
  tag: "accounts",
  summary: "Judge one provider's list of withheld models and answer it as the front writes it on its chain.",
  body: WithheldModelsAsk,
  answers: [200: WithheldModelsJudged],
  codes: ["unknown-provider", "unknown-model", "bad-value"],
});
