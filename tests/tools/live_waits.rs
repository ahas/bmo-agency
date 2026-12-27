//! The live talk waits tool (docs/tools.md, 「The live talk waits」): the supervisor read from the send, the two
//! waits alone sent to its own settings, and a refusal answered as a failed call.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

use axum::http::{Method, StatusCode, Uri};
use axum::{Json, Router};
use serde_json::{Value, json};
use tool_call::{Control, Session};

use live_waits_tool::{LiveWaitsInput, change_with};

type Asked = Arc<Mutex<Vec<(Method, String, Value)>>>;

async fn server(status: StatusCode, answer: Value) -> (Control, Asked) {
  let asked = Asked::default();
  let app = Router::new().fallback({
    let asked = asked.clone();

    move |method: Method, uri: Uri, Json(body): Json<Value>| async move {
      asked.lock().unwrap().push((method, uri.path().to_owned(), body));

      (status, Json(answer))
    }
  });
  let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
  let port = listener.local_addr().unwrap().port();

  tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });

  let control = Control {
    port,
    token: "test-token".to_owned(),
    old_token: None,
  };

  (control, asked)
}

fn session(agent: Option<&str>) -> Session {
  let variables: BTreeMap<String, String> =
    agent.into_iter().map(|agent| ("BMO_RUN_AGENT".to_owned(), agent.to_owned())).collect();

  Session {
    variables,
    ..Session::default()
  }
}

fn input(arguments: Value) -> LiveWaitsInput {
  serde_json::from_value(arguments).unwrap()
}

#[tokio::test]
async fn only_the_named_waits_of_the_calling_supervisor_are_sent() {
  let view = json!({
    "settings": { "liveSilenceMs": null, "livePatienceMs": 2000 },
    "liveWaits": { "liveSilenceMs": { "default": 300 }, "livePatienceMs": { "default": 1200 } }
  });
  let (control, asked) = server(StatusCode::OK, view).await;
  let caller = session(Some("supervisor-a"));

  let one = change_with(&control, &caller, input(json!({ "patienceMs": 2000 }))).await;

  change_with(&control, &caller, input(json!({ "silenceMs": 400, "patienceMs": 2000 }))).await;

  assert!(!one.is_error);
  assert!(one.plain().contains(r#""silenceMs":300"#), "{}", one.plain());

  let path = "/supervisors/supervisor-a/settings".to_owned();

  assert_eq!(
    *asked.lock().unwrap(),
    [
      (Method::PATCH, path.clone(), json!({ "livePatienceMs": 2000 })),
      (Method::PATCH, path, json!({ "liveSilenceMs": 400, "livePatienceMs": 2000 })),
    ]
  );
  assert!(
    serde_json::from_value::<LiveWaitsInput>(json!({ "agent": "supervisor-b", "silenceMs": 400 })).is_err(),
    "no argument names a supervisor"
  );
}

#[tokio::test]
async fn a_call_with_no_agent_or_no_wait_reaches_nothing() {
  let (control, asked) = server(StatusCode::OK, Value::Null).await;

  let nobody = change_with(&control, &session(None), input(json!({ "silenceMs": 400 }))).await;
  let nothing = change_with(&control, &session(Some("supervisor-a")), input(json!({}))).await;

  assert!(nobody.is_error && nothing.is_error);
  assert!(asked.lock().unwrap().is_empty());
}

#[tokio::test]
async fn a_refusal_of_the_settings_route_is_a_failed_call_with_its_sentence() {
  let why = "the wait is out of bounds";
  let (control, _asked) = server(StatusCode::BAD_REQUEST, json!({ "error": why })).await;

  let refused =
    change_with(&control, &session(Some("supervisor-a")), input(json!({ "silenceMs": 1 }))).await;

  assert!(refused.is_error);
  assert_eq!(refused.plain(), format!("ERROR: {why}"));
}
