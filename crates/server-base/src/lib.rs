//! What agency's server and the job pipeline both stand on, below either: the refusal a handler answers with, the
//! clock helpers, the drain, agency's settings rows, the repositories' rows and deployments, what a job waits for
//! and what is read of the jobs, the mark of words said aloud, and the declarations of what stays as a room is forgotten or moved.

pub mod clock;
pub mod deployed;
pub mod drain;
pub mod job_facts;
pub mod job_hold;
pub mod repositories;
pub mod rooms;
pub mod settings;
pub mod spoken_words;

use std::time::{SystemTime, UNIX_EPOCH};

use axum::Json;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use serde_json::json;
use tool_call::relations::Unanswered;

/// The variable a run is told its own name in (docs/live-claude-guard.md).
pub const RUN_NAME: &str = "BMO_RUN_NAME";

/// A refusal: the status it is answered with, its kebab-case code, and an English sentence naming why.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Refusal {
  pub status: StatusCode,
  pub code: String,
  pub detail: String,
}

impl Refusal {
  pub fn new(status: StatusCode, code: impl Into<String>, detail: impl Into<String>) -> Self {
    Self {
      status,
      code: code.into(),
      detail: detail.into(),
    }
  }

  pub fn bad(code: impl Into<String>, detail: impl Into<String>) -> Self {
    Self::new(StatusCode::BAD_REQUEST, code, detail)
  }

  pub fn forbidden(code: impl Into<String>, detail: impl Into<String>) -> Self {
    Self::new(StatusCode::FORBIDDEN, code, detail)
  }

  pub fn absent(code: impl Into<String>, detail: impl Into<String>) -> Self {
    Self::new(StatusCode::NOT_FOUND, code, detail)
  }

  /// A failure the service did not expect, said in its own words.
  pub fn failed(detail: impl Into<String>) -> Self {
    Self::new(StatusCode::INTERNAL_SERVER_ERROR, "failed", detail)
  }
}

impl std::fmt::Display for Refusal {
  fn fmt(&self, out: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
    out.write_str(&self.detail)
  }
}

impl std::error::Error for Refusal {}

impl From<store::Fault> for Refusal {
  fn from(fault: store::Fault) -> Self {
    Self::new(StatusCode::INTERNAL_SERVER_ERROR, "store-failed", format!("the store: {fault}"))
  }
}

impl From<sea_orm::DbErr> for Refusal {
  fn from(error: sea_orm::DbErr) -> Self {
    store::Fault::from(error).into()
  }
}

/// A check the account service did not answer: nothing is allowed on it, and the call is no fault of the caller's.
impl From<Unanswered> for Refusal {
  fn from(why: Unanswered) -> Self {
    eprintln!("agency: {why}");

    Refusal::new(
      StatusCode::SERVICE_UNAVAILABLE,
      "access-unchecked",
      "Whether the signed-in person may do this could not be checked: the account service did not answer",
    )
  }
}

impl IntoResponse for Refusal {
  fn into_response(self) -> Response {
    (self.status, Json(json!({ "code": self.code, "error": self.detail }))).into_response()
  }
}

/// Now, in the epoch milliseconds agency's own columns keep.
pub fn now_ms() -> i64 {
  SystemTime::now()
    .duration_since(UNIX_EPOCH)
    .map_or(0, |since| i64::try_from(since.as_millis()).unwrap_or(i64::MAX))
}
