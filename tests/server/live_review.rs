//! Whose ended live talks are reviewed (docs/api.md, 「settings」): nobody's while the switch is off, the
//! platform's and an administrator's supervisors' while it is on, and no answer where the account service gives
//! none.

use std::collections::BTreeMap;
use std::sync::Arc;

use agency_server::control::{Front, router};
use agency_server::live_review;
use agency_server::queue::settings;
use serde_json::{Value, json};
use tokio::net::TcpListener;

use crate::support::access::call;
use crate::support::grounds::ground_with;
use crate::support::relations::Stub as Relations;
use crate::support::rows;
use crate::support::scratch::Scratch;

async fn asked(port: u16, supervisor: &str) -> (u16, Value) {
  let path = format!("/supervisors/{supervisor}/live-review");

  call(port, reqwest::Method::GET, &path, None, None).await
}

async fn answers(port: u16, supervisor: &str, review: bool) {
  let expected = json!({ "supervisor": supervisor, "liveReview": review });

  assert_eq!(asked(port, supervisor).await, (200, expected));
}

#[tokio::test(flavor = "multi_thread")]
async fn the_switch_holds_for_the_platforms_and_the_administrators_supervisors() {
  let scratch = Scratch::new().await;
  let db = scratch.db();
  let home = tempfile::tempdir().unwrap();
  let relations = Relations::serving(db, "chain-token", axum::Router::new()).await;
  let variables: BTreeMap<String, String> = relations.variables().into_iter().collect();
  let ground = ground_with(db.clone(), home.path(), &variables);

  rows::supervisor(db, "admins", &[("owner_account", 40i64.into())]).await;
  rows::supervisor(db, "members", &[("owner_account", 41i64.into())]).await;
  rows::supervisor(db, "platforms", &[("owner_account", None::<i64>.into())]).await;
  relations.admin(40);

  let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
  let port = listener.local_addr().unwrap().port();
  let app = router(Arc::new(Front::new("secret".to_owned(), Arc::new(ground)).unwrap()));

  tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });

  // Off, nothing is asked of the account service.
  relations.answering(false);
  for supervisor in ["admins", "members", "platforms"] {
    answers(port, supervisor, false).await;
  }

  settings::set(db, live_review::ROW, "true").await.unwrap();

  let (status, refused) = asked(port, "admins").await;

  assert_eq!((status, refused["code"].as_str()), (503, Some("access-unchecked")), "{refused}");
  answers(port, "platforms", true).await;

  relations.answering(true);
  answers(port, "admins", true).await;
  answers(port, "members", false).await;
  assert_eq!(asked(port, "nobody").await.0, 404);
}
