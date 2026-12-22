//! Agency's server as a placed tool's test stands it in: every request it is asked kept, and answered as the test
//! says.

use std::sync::{Arc, Mutex};

use axum::extract::RawQuery;
use axum::http::{HeaderMap, Method, StatusCode, Uri, header};
use axum::{Json, Router};
use serde_json::Value;
use tool_call::{Control, Session};

/// One request the stand-in was asked: its method, its path, its query, its body and its `Authorization`.
pub type Asked = Arc<Mutex<Vec<(Method, String, String, Value, String)>>>;

/// The stand-in serving on the loopback, each request kept in `asked` and answered by `answer` of its method,
/// path, query and body; the control a tool reaches it with.
pub async fn stand_in<F>(asked: Asked, answer: F) -> Control
where
  F: Fn(&Method, &str, &str, &Value) -> (StatusCode, Json<Value>) + Clone + Send + Sync + 'static,
{
  let app = Router::new().fallback(
    move |method: Method, uri: Uri, RawQuery(query): RawQuery, headers: HeaderMap, body: String| {
      let asked = asked.clone();
      let answer = answer.clone();

      async move {
        let body: Value = serde_json::from_str(&body).unwrap_or(Value::Null);
        let authorization = headers.get(header::AUTHORIZATION).and_then(|value| value.to_str().ok());
        let query = query.unwrap_or_default();

        asked.lock().unwrap().push((
          method.clone(),
          uri.path().to_owned(),
          query.clone(),
          body.clone(),
          authorization.unwrap_or_default().to_owned(),
        ));

        answer(&method, uri.path(), &query, &body)
      }
    },
  );
  let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
  let port = listener.local_addr().unwrap().port();

  tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
  Control {
    port,
    token: "control".to_owned(),
    old_token: None,
  }
}

/// A tool's answer as the host reads it.
pub fn text(answer: &tool_call::Answer) -> String {
  serde_json::to_string(answer).unwrap()
}

/// A supervisor's session holding `capabilities`.
pub fn owners(capabilities: &[&str]) -> Session {
  Session {
    holder_name: "keeper".to_owned(),
    capabilities: capabilities.iter().map(|capability| (*capability).to_owned()).collect(),
    ..Session::default()
  }
}
