//! An agent asked one question (docs/api.md, 「agent-answers」), which the model gateway's front sends on for the
//! model `agent:<name>`: answered and refused in the OpenAI shape its callers read.

use axum::http::{Method, StatusCode};
use axum::response::Response;
use serde_json::json;

use super::{Call, Refused, Route, answer};

/// One chat completion answered by the agent its model names.
pub struct CreateAgentAnswer;

impl Route for CreateAgentAnswer {
  const METHOD: Method = Method::POST;
  const PATH: &'static str = "/agent-answers";

  async fn answer(&self, mut call: Call) -> Result<Response, Refused> {
    let background = call.header(policy::gateway::BACKGROUND_HEADER).as_deref() == Some("1");
    let request = call.body().await?;

    Ok(match crate::agent_answers::answer(call.ground(), &request, background).await {
      Ok(completion) => answer(StatusCode::OK, completion),
      Err(refused) => answer(
        refused.status,
        json!({ "error": { "message": refused.detail, "type": "api_error", "code": refused.code } }),
      ),
    })
  }
}

crate::moved!(CreateAgentAnswer);
