//! A supervisor of one room (docs/supervisors.md, 「A supervisor of one room」): listed only where it is asked
//! for, led to from nowhere else, its brain left out of the brain's lists, its attachments gone with it, and
//! allowed only the items of its room.

use std::sync::{Arc, Mutex};

use agency_server::config::Config;
use agency_server::peers::Peers;
use agency_server::peers::brain::Made;
use agency_server::supervisors::{may_work, named};
use axum::extract::State;
use axum::http::Method as HttpMethod;
use axum::response::{IntoResponse, Response};
use reqwest::Method;
use serde_json::{Value, json};
use tokio::net::TcpListener;

use crate::support::relations::Stub;
use crate::support::requests::{call, delete, get, patch, post};
use crate::support::rows::supervisor;
use crate::support::scratch::Scratch;
use crate::support::standing;

const TOKEN: &str = "secret";
const ROOM: i64 = -7;

async fn bound_and_free(scratch: &Scratch) {
  supervisor(scratch.db(), "aaa", &[("owner_account", 8i64.into()), ("bound_room_id", ROOM.into())]).await;
  supervisor(scratch.db(), "mine", &[("owner_account", 8i64.into())]).await;
  supervisor(scratch.db(), "theirs", &[("owner_account", 9i64.into())]).await;
}

fn names(list: &Value) -> Vec<&str> {
  list["items"]
    .as_array()
    .unwrap()
    .iter()
    .filter_map(|item| item["name"].as_str())
    .collect()
}

#[tokio::test(flavor = "multi_thread")]
async fn it_is_listed_only_where_asked_and_nothing_leads_from_it_elsewhere() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let data = home.path().join("data");

  std::fs::create_dir_all(&data).unwrap();
  bound_and_free(&scratch).await;

  let _stub = Stub::on(scratch.db(), &data).await;
  let server = standing::stand_server(home.path(), &data, &scratch.address(), TOKEN);
  let port = server.port;

  assert_eq!(names(&get(port, TOKEN, "/supervisors").await.1), ["mine", "theirs"]);
  assert_eq!(names(&get(port, TOKEN, "/supervisors?bound=all").await.1), ["aaa", "mine", "theirs"]);
  assert_eq!(get(port, TOKEN, "/supervisors/aaa").await.1["boundRoom"], ROOM);
  assert_eq!(get(port, TOKEN, "/supervisors/mine").await.1["boundRoom"], Value::Null);

  let line = |from: &str, to: &str| json!({ "from": from, "to": to, "text": "a line", "room": ROOM });
  let pair = |with: &str| Some(json!({ "with": [with] }));
  let account = Some(json!({ "number": "1", "secret": "a-secret" }));
  let refusals = [
    ("relay from it", post(port, TOKEN, "/relays", line("aaa", "theirs")).await),
    ("relay to it", post(port, TOKEN, "/relays", line("theirs", "aaa")).await),
    ("chat from its owner's other", post(port, TOKEN, "/chats", line("mine", "aaa")).await),
    (
      "its memory share",
      call(Method::PUT, port, TOKEN, "/supervisors/aaa/memory-shares", pair("mine")).await,
    ),
    (
      "a share with it",
      call(Method::PUT, port, TOKEN, "/supervisors/mine/memory-shares", pair("aaa")).await,
    ),
    (
      "its account",
      call(Method::PUT, port, TOKEN, "/supervisors/aaa/accounts/chat", account).await,
    ),
    (
      "its account changed",
      patch(port, TOKEN, "/supervisors/aaa/accounts/chat", json!({ "number": "2" })).await,
    ),
    (
      "research supervisor",
      patch(port, TOKEN, "/settings", json!({ "researchSupervisor": "aaa" })).await,
    ),
    (
      "serving the platform",
      patch(port, TOKEN, "/supervisors/aaa", json!({ "servesPlatform": true })).await,
    ),
  ];

  for (what, (status, answer)) in refusals {
    assert_eq!((status, &answer["code"]), (409, &json!("room-bound")), "{what}: {answer}");
  }

  assert_eq!(scratch.count(r#"SELECT count(*) FROM "supervisor_memory_shares""#, vec![]).await, 0);

  for (kind, holder) in [("supervisor", "aaa"), ("agent", "aaa"), ("supervisor", "mine")] {
    scratch
      .run(
        r#"INSERT INTO "agent_attachments" ("account", "holder_kind", "holder", "item_kind", "item", "attached_at")
           VALUES ('8', $1, $2, 'skill', 'a-skill', 1)"#,
        vec![kind.into(), holder.into()],
      )
      .await;
  }

  let (status, answer) = delete(port, TOKEN, "/supervisors/aaa").await;

  assert_eq!(status, 204, "{answer}");
  assert_eq!(
    scratch
      .count(
        r#"SELECT count(*) FROM "agent_attachments" WHERE "holder_kind" = 'supervisor' AND "holder" = 'aaa'"#,
        vec![],
      )
      .await,
    0
  );
  assert_eq!(scratch.count(r#"SELECT count(*) FROM "agent_attachments""#, vec![]).await, 2);
}

#[tokio::test]
async fn it_works_only_an_item_asked_in_its_room() {
  let scratch = Scratch::new().await;

  bound_and_free(&scratch).await;

  let bound = named(scratch.db(), "aaa").await.unwrap().unwrap();
  let free = named(scratch.db(), "mine").await.unwrap().unwrap();

  assert!(may_work(&bound, &json!({ "roomId": ROOM })));
  assert!(may_work(&bound, &json!({ "scope": "-7" })));
  assert!(may_work(&bound, &json!({ "roomId": ROOM, "labels": { "asked-in": "5" } })));
  assert!(!may_work(&bound, &json!({ "roomId": 5, "labels": { "asked-in": ROOM.to_string() } })));

  for elsewhere in [json!({ "roomId": 5 }), json!({ "scope": "" }), json!({})] {
    assert!(!may_work(&bound, &elsewhere), "{elsewhere}");
    assert!(may_work(&free, &elsewhere), "{elsewhere}");
  }
}

type Asked = Arc<Mutex<Vec<Value>>>;

async fn brain(State(made): State<Asked>, method: HttpMethod, body: String) -> Response {
  if method == HttpMethod::GET {
    return axum::Json(json!({ "items": [], "more": false })).into_response();
  }

  let asked: Value = serde_json::from_str(&body).unwrap();
  let answer = json!({
    "id": 1, "accountKey": asked["accountKey"], "agentKey": asked["agentKey"], "name": asked["name"], "createdAt": 1,
  });

  made.lock().unwrap().push(asked);

  axum::Json(answer).into_response()
}

#[tokio::test]
async fn its_brain_is_made_unlisted() {
  let made = Asked::default();
  let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
  let address = format!("http://{}/", listener.local_addr().unwrap());
  let routes = axum::Router::new().fallback(brain).with_state(made.clone());

  tokio::spawn(async move { axum::serve(listener, routes).await.unwrap() });

  let config = Config::read(|name| (name == "AGENCY_BRAIN_URL").then(|| address.clone())).unwrap();
  let peers = Peers::of(&config.peers);

  assert_eq!(peers.brain.make_unlisted("aaa", "A", Some(8)).await.unwrap(), Made::Made);
  assert_eq!(peers.brain.make("mine", "Mine", Some(8)).await.unwrap(), Made::Made);

  let listed: Vec<Value> = made.lock().unwrap().iter().map(|asked| asked["listed"].clone()).collect();

  assert_eq!(listed, [json!(false), Value::Null]);
}
