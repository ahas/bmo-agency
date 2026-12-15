//! A tool called under a worker session of a job's run, across the boundary (docs/api.md, 「tool calls」).

use std::collections::BTreeMap;

use axum::http::{Method, StatusCode};
use axum::response::Response;
use bmo_agency_client::ToolCallAsk;
use bmo_pocket_client::{Failure, Pocket, ToolCallRequest};
use serde_json::json;

use super::{Call, Refused, Route, answer, bad};
use crate::lines::token;

// The line a job's turn runs on, whose capabilities the call reaches no further than.
const LINE: &str = "worker";

// How long the session issued for one call may stand: the call revokes it as it ends.
const SESSION_WINDOW_MS: u64 = 24 * 60 * 60 * 1000;

/// One tool called under a session issued for the run, which is taken back as the call ends.
pub struct CallTool;

impl Route for CallTool {
  const METHOD: Method = Method::POST;
  const PATH: &'static str = "/tool-calls";

  async fn answer(&self, mut call: Call) -> Result<Response, Refused> {
    let asked: ToolCallAsk = serde_json::from_value(call.body().await?).map_err(|why| {
      bad(format!(
        "agent, role, checkout, run, namespace, name (strings) and input (an object) are required: {why}"
      ))
    })?;

    for (field, value) in [
      ("agent", &asked.agent),
      ("role", &asked.role),
      ("checkout", &asked.checkout),
      ("run", &asked.run),
      ("namespace", &asked.namespace),
      ("name", &asked.name),
    ] {
      if value.trim().is_empty() {
        return Err(bad(format!("{field} is required")));
      }
    }

    let ground = call.ground();
    let env = BTreeMap::from([
      (token::RUN_ROLE.to_owned(), asked.role.clone()),
      ("BMO_RUN_NAME".to_owned(), asked.run.clone()),
      ("BMO_TURN_AGENT".to_owned(), asked.agent.clone()),
    ]);
    let deadline = u64::try_from(crate::now_ms()).unwrap_or_default().saturating_add(SESSION_WINDOW_MS);
    let session = token::issue_for_run(ground, LINE, &asked.agent, &asked.checkout, &env, None, deadline)
      .await
      .map_err(|refusal| Refused::new(refusal.status, refusal.detail).with_code(refusal.code))?
      .ok_or_else(|| {
        Refused::new(
          StatusCode::CONFLICT,
          format!("The {LINE} line holds no tool for the run {}", asked.run),
        )
        .with_code("no-tools")
      })?;
    let called = Pocket::at(token::host_socket(ground), session.clone())
      .call(&ToolCallRequest {
        namespace: asked.namespace,
        name: asked.name,
        input: asked.input,
      })
      .await;

    token::revoke(ground, &session).await;

    match called {
      Ok(called) => Ok(answer(StatusCode::OK, json!(called))),
      Err(Failure::Refused { status, error }) => {
        Err(Refused::new(status, error.error).with_code(error.code.as_str()))
      }
      Err(why) => {
        Err(Refused::new(StatusCode::BAD_GATEWAY, why.to_string()).with_code("tool-host-unreached"))
      }
    }
  }
}

crate::moved!(CallTool);
