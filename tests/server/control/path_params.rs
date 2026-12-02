//! The front's path parameters (docs/api.md, 「The control port」): each segment is percent-decoded once
//! before a route reads it, so an escaped name and the same name written plain reach one record, a reserved
//! character reaches the route escaped, and a malformed escape or one decoding to bytes that are not UTF-8 is
//! refused 400 `bad-path-escape`.

use std::sync::Arc;

use agency_server::control::{Front, router};
use agency_server::places::Ground;
use serde_json::Value;
use tokio::net::TcpListener;

use crate::support::grounds::seeded;
use crate::support::scratch::Scratch;

const TOKEN: &str = "secret";

async fn get(port: u16, path: &str) -> (u16, Value) {
  let answer = reqwest::Client::new()
    .get(format!("http://127.0.0.1:{port}{path}"))
    .bearer_auth(TOKEN)
    .send()
    .await
    .unwrap();

  (answer.status().as_u16(), answer.json().await.unwrap_or(Value::Null))
}

#[tokio::test]
async fn a_path_segment_is_decoded_once_and_a_bad_escape_is_refused() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let ground: Arc<Ground> = Arc::new(seeded(scratch.db(), home.path()).await);
  let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
  let port = listener.local_addr().unwrap().port();
  let app = router(Arc::new(Front::new(TOKEN.to_owned(), ground.clone()).unwrap()));

  tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
  crate::support::rows::supervisor(scratch.db(), "u-60", &[]).await;
  crate::support::rows::supervisor(scratch.db(), "a/b%c", &[]).await;

  for path in ["/supervisors/u-60", "/supervisors/u%2D60", "/supervisors/%75%2d%36%30"] {
    let (status, read) = get(port, path).await;

    assert_eq!(status, 200, "{path}: {read}");
    assert_eq!(read["name"], "u-60", "{path}");
  }

  // A reserved character reaches the route escaped, and the decoded `%` is not decoded a second time.
  let (status, read) = get(port, "/supervisors/a%2Fb%25c").await;

  assert_eq!(status, 200, "{read}");
  assert_eq!(read["name"], "a/b%c");

  for path in ["/supervisors/u%2", "/supervisors/u%zz60", "/supervisors/u%FF"] {
    let (status, refused) = get(port, path).await;

    assert_eq!(status, 400, "{path}: {refused}");
    assert_eq!(refused["code"], "bad-path-escape", "{path}");
  }
}
