//! An agent asked one question (docs/api.md, 「agent-answers」), which the model gateway's front sends on for the
//! model `agent:<name>`: answered and refused in the OpenAI shape its callers read.

use axum::http::{HeaderName, Method, StatusCode};
use axum::response::sse::Sse;
use axum::response::{IntoResponse, Response};
use policy::gateway::{BACKGROUND_HEADER, OWN_ENGINE_HEADER, WATCH_HEADER};
use serde_json::json;

use super::{Call, Refused, Route, answer};
use crate::Refusal;
use crate::agent_answers::{Marks, PREFIX, Reply};

/// One chat completion answered by the agent its model names.
pub struct CreateAgentAnswer;

impl Route for CreateAgentAnswer {
  const METHOD: Method = Method::POST;
  const PATH: &'static str = "/agent-answers";

  async fn answer(&self, mut call: Call) -> Result<Response, Refused> {
    let marks = marks_of(&call);
    let request = call.body().await?;
    let answered = match crate::agent_answers::answer(call.ground_arc(), &request, marks).await {
      Ok(answered) => answered,
      Err(refused) => return Ok(refused_as_openai(refused)),
    };
    let mut response = match answered.reply {
      Reply::Whole(completion) => answer(StatusCode::OK, completion),
      Reply::Streamed(events) => Sse::new(events).into_response(),
    };

    for (name, value) in answered.line {
      response.headers_mut().insert(HeaderName::from_static(name), value);
    }

    Ok(response)
  }
}

crate::moved!(CreateAgentAnswer {
  id: "createAgentAnswers",
  summary: "One OpenAI chat completion answered by the agent its model `agent:<name>` names, on its roads.",
  body: Value,
  answers: [200: Value],
  codes: [
    "bad-request",
    "text-only",
    "function-off",
    "unknown-agent",
    "agent-off",
    "no-road",
    "road-closed",
    "no-answer",
  ],
});

// What a call's headers say of its question.
fn marks_of(call: &Call) -> Marks {
  Marks {
    background: call.header(BACKGROUND_HEADER).as_deref() == Some("1"),
    watch: call.header(WATCH_HEADER).is_some(),
    own_engine: call.header(OWN_ENGINE_HEADER).is_some(),
  }
}

/// `GET /agent-answers/{name}`: the provider and model the agent of a name would answer on now, or why none
/// would, which the gateway's front answers `GET /v1/models/agent:<name>` with.
pub struct ReadAgentAnswerer;

impl Route for ReadAgentAnswerer {
  const METHOD: Method = Method::GET;
  const PATH: &'static str = "/agent-answers/{name}";

  async fn answer(&self, call: Call) -> Result<Response, Refused> {
    let name = call.param("name").unwrap_or_default();

    Ok(match crate::agent_answers::standing(call.ground(), name, marks_of(&call)).await {
      Ok((provider, model)) => answer(
        StatusCode::OK,
        json!({ "id": format!("{PREFIX}{name}"), "object": "model", "provider": provider, "model": model }),
      ),
      Err(refused) => refused_as_openai(refused),
    })
  }
}

crate::moved!(ReadAgentAnswerer {
  id: "getAgentAnswers",
  summary: "The provider and model the agent of a name would answer on now, or why none would.",
  params: [AGENT_ASKED_IN_PATH],
  answers: [200: Value],
  codes: ["function-off", "unknown-agent", "agent-off", "no-road", "road-closed"],
});

fn refused_as_openai(refused: Refusal) -> Response {
  answer(
    refused.status,
    json!({ "error": { "message": refused.detail, "type": "api_error", "code": refused.code } }),
  )
}
