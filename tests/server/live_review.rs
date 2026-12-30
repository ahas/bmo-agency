//! Whose ended live talks are reviewed (docs/api.md, 「settings」): nobody's while the switch is off, the
//! platform's and an administrator's supervisors' while it is on, and no answer where the account service gives
//! none; and the owners kept from each supervisor's own switch carried to the one.

use std::collections::BTreeMap;
use std::sync::Arc;

use agency_server::control::{Front, router};
use agency_server::live_review;
use agency_server::places::Ground;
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

// A running server on a store of its own, account 40 its administrator.
struct Stood {
  scratch: Scratch,
  _home: tempfile::TempDir,
  relations: Relations,
  ground: Arc<Ground>,
  port: u16,
}

async fn stood() -> Stood {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let relations = Relations::serving(scratch.db(), "chain-token", axum::Router::new()).await;
  let variables: BTreeMap<String, String> = relations.variables().into_iter().collect();
  let ground = Arc::new(ground_with(scratch.db().clone(), home.path(), &variables));

  relations.admin(40);

  let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
  let port = listener.local_addr().unwrap().port();
  let app = router(Arc::new(Front::new("secret".to_owned(), ground.clone()).unwrap()));

  tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });

  Stood {
    scratch,
    _home: home,
    relations,
    ground,
    port,
  }
}

// What the switch holds once the owners the migration kept are carried to it.
async fn carried(stored: Option<&str>, owners: &str) -> Option<String> {
  let stood = stood().await;
  let db = stood.scratch.db();

  if let Some(stored) = stored {
    settings::set(db, live_review::ROW, stored).await.unwrap();
  }
  settings::set(db, live_review::OWNERS_ROW, owners).await.unwrap();
  live_review::carry(&stood.ground).await.unwrap();

  assert_eq!(settings::get(db, live_review::OWNERS_ROW).await.unwrap(), None);

  settings::get(db, live_review::ROW).await.unwrap()
}

#[tokio::test(flavor = "multi_thread")]
async fn an_administrators_or_the_platforms_own_review_is_carried_on_and_no_stored_switch_is_overwritten() {
  assert_eq!(carried(None, "[41, 40]").await.as_deref(), Some("true"));
  assert_eq!(carried(None, "[41, null]").await.as_deref(), Some("true"));
  assert_eq!(carried(None, "[41]").await, None);
  assert_eq!(carried(Some("false"), "[40]").await.as_deref(), Some("false"));
}

#[tokio::test(flavor = "multi_thread")]
async fn nothing_is_carried_or_read_while_the_account_service_is_silent() {
  let stood = stood().await;
  let db = stood.scratch.db();

  rows::supervisor(db, "platforms", &[("owner_account", None::<i64>.into())]).await;
  settings::set(db, live_review::OWNERS_ROW, "[40]").await.unwrap();
  stood.relations.answering(false);

  live_review::carry(&stood.ground).await.unwrap_err();

  assert!(settings::get(db, live_review::OWNERS_ROW).await.unwrap().is_some());

  let (status, refused) = asked(stood.port, "platforms").await;

  assert_eq!((status, refused["code"].as_str()), (503, Some("access-unchecked")), "{refused}");
  assert_eq!(asked(stood.port, "nobody").await.0, 404);

  stood.relations.answering(true);
  live_review::carry(&stood.ground).await.unwrap();
  answers(stood.port, "platforms", true).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn the_switch_holds_for_the_platforms_and_the_administrators_supervisors() {
  let stood = stood().await;
  let (db, relations, port) = (stood.scratch.db(), &stood.relations, stood.port);

  rows::supervisor(db, "admins", &[("owner_account", 40i64.into())]).await;
  rows::supervisor(db, "members", &[("owner_account", 41i64.into())]).await;
  rows::supervisor(db, "platforms", &[("owner_account", None::<i64>.into())]).await;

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
