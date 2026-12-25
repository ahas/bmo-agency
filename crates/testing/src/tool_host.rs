//! A stand-in for the tool host a worker session's tool calls reach: it issues a session for each record, answers
//! each call as the test says and keeps what it was asked.

use std::sync::{Arc, Mutex};

use axum::extract::Path;
use axum::http::{HeaderMap, StatusCode};
use serde_json::{Value, json};

/// What the host was asked, oldest first; `bearers` holds the authorization header of each call.
#[derive(Default)]
pub struct Kept {
  pub issued: Vec<Value>,
  pub called: Vec<Value>,
  pub bearers: Vec<String>,
  pub revoked: Vec<String>,
}

/// The host standing on `socket`, which a test reads what it was asked from. It issues the token `run-token` for
/// each record and answers a call with the result `answer` gives for it, or refuses it with the body it gives.
pub fn stand(
  socket: &std::path::Path,
  answer: impl Fn(&Value) -> Result<Value, Value> + Clone + Send + Sync + 'static,
) -> Arc<Mutex<Kept>> {
  let kept = Arc::new(Mutex::new(Kept::default()));
  let listener = tokio::net::UnixListener::bind(socket).unwrap();
  let (issuing, calling, revoking) = (kept.clone(), kept.clone(), kept.clone());
  let app = axum::Router::new()
    .route(
      "/tool-sessions",
      axum::routing::post(move |axum::Json(mut record): axum::Json<Value>| {
        let issuing = issuing.clone();

        async move {
          issuing.lock().unwrap().issued.push(record.clone());
          record["token"] = json!("run-token");
          record["createdAt"] = json!(1);
          record["expiresAt"] = Value::Null;

          (StatusCode::CREATED, axum::Json(record))
        }
      }),
    )
    .route(
      "/tool-calls",
      axum::routing::post(move |headers: HeaderMap, axum::Json(ask): axum::Json<Value>| {
        let (calling, answer) = (calling.clone(), answer.clone());

        async move {
          let bearer = headers
            .get("authorization")
            .and_then(|value| value.to_str().ok())
            .unwrap_or_default()
            .to_owned();

          {
            let mut kept = calling.lock().unwrap();

            kept.bearers.push(bearer);
            kept.called.push(ask.clone());
          }

          match answer(&ask) {
            Ok(result) => (
              StatusCode::OK,
              axum::Json(json!({
                "namespace": ask["namespace"],
                "name": ask["name"],
                "result": result,
                "spentMs": 3,
              })),
            ),
            Err(refused) => (StatusCode::FORBIDDEN, axum::Json(refused)),
          }
        }
      }),
    )
    .route(
      "/tool-sessions/{token}",
      axum::routing::delete(move |Path(token): Path<String>| {
        let revoking = revoking.clone();

        async move {
          revoking.lock().unwrap().revoked.push(token);

          StatusCode::NO_CONTENT
        }
      }),
    );

  tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
  kept
}
