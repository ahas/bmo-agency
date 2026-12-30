//! The agent picked for each feature (docs/api.md, 「agent-functions」), read and changed by a platform
//! administrator or the platform itself.

use axum::http::{Method, StatusCode};
use axum::response::Response;
use policy::roles::{Function, ROLES};
use serde_json::{Value, json};

use super::{Call, Refused, Route, answer, forbidden, unprocessable};
use crate::access::Acting;
use crate::agent_functions::{self, Choice};
use crate::places::Ground;

fn administers(call: &Call) -> impl Future<Output = Result<(), Refused>> + Send + 'static {
  let (acting, ground) = (Acting::of(call), call.shared_ground());

  async move {
    if acting.await?.with_platform(&ground).await? {
      return Ok(());
    }

    Err(forbidden("The agents of the features are picked by a platform administrator"))
  }
}

// One feature as it stands: what is picked for it, what would take it now or why it rests, and the roads passed
// over on the way.
async fn view(ground: &Ground, function: &Function) -> Result<Value, Refused> {
  let chosen = agent_functions::chosen(&ground.db, function).await.map_err(Refused::failed)?;
  let told = crate::agent_answers::told(ground, function).await;
  let (taken, code, why) = match told.taken {
    Ok(taken) => (taken, None, None),
    Err(refused) => (None, Some(refused.code), Some(refused.detail)),
  };
  let (provider, model) = taken.unzip();

  Ok(json!({
    "name": function.name,
    "role": function.role,
    "agent": chosen.word(),
    "provider": provider,
    "model": model,
    "code": code,
    "why": why,
    "passed": told.passed,
  }))
}

/// `GET /agent-functions`: every feature and how it stands.
pub struct FunctionList;

impl Route for FunctionList {
  const METHOD: Method = Method::GET;
  const PATH: &'static str = "/agent-functions";

  async fn answer(&self, call: Call) -> Result<Response, Refused> {
    administers(&call).await?;

    let mut functions = Vec::new();

    for function in &ROLES.functions {
      functions.push(view(call.ground(), function).await?);
    }

    let wanting: Vec<Value> = crate::role_roads::wanting(&call.ground().db)
      .await
      .map_err(Refused::failed)?
      .into_iter()
      .map(|(role, models)| json!({ "role": role.name, "label": role.label, "models": models }))
      .collect();

    Ok(answer(StatusCode::OK, json!({ "functions": functions, "wanting": wanting })))
  }
}

crate::moved!(FunctionList {
  id: "getAgentFunctions",
  summary: "Every feature an agent is picked for, and how each stands.",
  answers: [200: AgentFunctionList],
  codes: ["forbidden"],
});

/// `PUT /agent-functions/{name}`: the feature's agent picked, switched off or left to the default.
pub struct FunctionPick;

impl Route for FunctionPick {
  const METHOD: Method = Method::PUT;
  const PATH: &'static str = "/agent-functions/{name}";

  async fn answer(&self, mut call: Call) -> Result<Response, Refused> {
    administers(&call).await?;

    let name = call.param("name").unwrap_or_default().to_owned();
    let function = ROLES.function(&name).ok_or_else(|| {
      Refused::new(StatusCode::NOT_FOUND, format!("No feature is named {name}")).with_code("not-found")
    })?;
    let body = call.body().await?;
    let choice = match body.get("agent") {
      Some(Value::Null) => Choice::Default,
      Some(Value::String(word)) if !word.is_empty() => Choice::of(Some(word)),
      _ => {
        return Err(
          Refused::new(StatusCode::BAD_REQUEST, "agent is an agent's name, off or null")
            .with_field("agent"),
        );
      }
    };

    if let Choice::Agent(picked) = &choice
      && crate::role_agents::named(&call.ground().db, picked)
        .await
        .map_err(Refused::failed)?
        .is_none_or(|agent| agent.declared)
    {
      return Err(unprocessable(format!("No agent is named {picked}")).with_code("unknown-agent"));
    }

    agent_functions::choose(&call.ground().db, function, &choice)
      .await
      .map_err(Refused::failed)?;

    Ok(answer(StatusCode::OK, view(call.ground(), function).await?))
  }
}

crate::moved!(FunctionPick {
  id: "putAgentFunctions",
  summary: "The agent of one feature picked, switched off or left to the default.",
  params: [FUNCTION_IN_PATH],
  body: AgentFunctionChange,
  answers: [200: AgentFunction],
  codes: ["forbidden", "not-found", "bad-request", "unknown-agent"],
});
