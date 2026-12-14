//! A job's slot asked, judged and given back over the slot routes (docs/api.md, 「slots, reservations and
//! places」): what a body names beside a consumer's ask, who may name an account, the judgement of a first ask
//! and the reason an owner's release is kept with.

use std::sync::Arc;

use agency_server::agent_roles;
use agency_server::places::Ground;
use reqwest::Method;
use serde_json::{Value, json};

use crate::support::access::{self, TOKEN};
use crate::support::grounds::deepseek_balance;
use crate::support::relations::Stub;
use crate::support::scratch::Scratch;

struct Line {
  port: u16,
  stub: Stub,
  agent: String,
  _ground: Arc<Ground>,
  _home: tempfile::TempDir,
  _scratch: Scratch,
}

// The front over a worker role whose one switched-on agent stands on DeepSeek, so its line holds one run.
async fn line() -> Line {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let (ground, stub) = access::ground(&scratch, home.path()).await;

  deepseek_balance(&ground, 5.0).await;

  let role = agent_roles::named(&ground.db, "worker").await.unwrap().unwrap();
  let agent = role
    .agents
    .iter()
    .find(|agent| agent.enabled && agent.entry().is_some_and(|road| road.provider == "deepseek"))
    .expect("the seeded role holds an agent on DeepSeek")
    .name
    .clone();

  scratch
    .run(
      r#"UPDATE "role_agents" SET "enabled" = 0 WHERE "role" = 'worker' AND "name" <> $1"#,
      vec![agent.clone().into()],
    )
    .await;

  Line {
    port: access::front(ground.clone()).await,
    stub,
    agent,
    _ground: ground,
    _home: home,
    _scratch: scratch,
  }
}

async fn call(port: u16, bearer: &str, method: Method, path: &str, body: Option<Value>) -> (u16, Value) {
  let mut asked = reqwest::Client::new()
    .request(method, format!("http://127.0.0.1:{port}{path}"))
    .bearer_auth(bearer);

  if let Some(body) = body {
    asked = asked.json(&body);
  }

  let answer = asked.send().await.unwrap();

  (answer.status().as_u16(), answer.json().await.unwrap_or(Value::Null))
}

fn ask(key: &str) -> Value {
  json!({
    "role": "worker", "requestKey": key, "owner": "job-7", "source": "job", "provider": "deepseek",
    "model": "deepseek-flash", "placeKey": "checkout-7",
  })
}

// A request asked and then asked for its admission: its token and what the admission answered.
async fn admitted(port: u16, key: &str) -> (String, Value) {
  let (status, asked) = call(port, TOKEN, Method::POST, "/slot-requests", Some(ask(key))).await;

  assert_eq!(status, 201, "{asked}");

  let token = asked["token"].as_str().unwrap().to_owned();
  let path = format!("/slot-requests/{token}");
  let (status, admission) = call(port, TOKEN, Method::PATCH, &path, Some(json!({}))).await;

  assert_eq!(status, 200, "{admission}");

  (token, admission)
}

async fn open(port: u16) -> Vec<Value> {
  let (status, page) = call(port, TOKEN, Method::GET, "/slot-requests", None).await;

  assert_eq!(status, 200, "{page}");

  page["items"].as_array().unwrap().clone()
}

#[tokio::test(flavor = "multi_thread")]
async fn the_control_token_s_ask_keeps_the_agent_account_effort_and_place_it_names() {
  let line = line().await;
  let mut body = ask("job-7-1-0");

  body["agent"] = json!(line.agent);
  body["account"] = json!("7");
  body["effort"] = json!("low");
  body["seatPlace"] = json!("a-queue");

  let (status, asked) = call(line.port, TOKEN, Method::POST, "/slot-requests", Some(body.clone())).await;

  assert_eq!(status, 201, "{asked}");
  assert_eq!(
    (
      &asked["agentWanted"],
      &asked["account"],
      &asked["effort"],
      &asked["seatPlace"],
      &asked["source"]
    ),
    (&json!(line.agent), &json!("7"), &json!("low"), &json!("a-queue"), &json!("job"))
  );

  // An empty effort leaves the road naming none.
  body["requestKey"] = json!("job-7-2-0");
  body["effort"] = json!("");

  let (status, bare) = call(line.port, TOKEN, Method::POST, "/slot-requests", Some(body)).await;

  assert_eq!((status, &bare["effort"]), (201, &Value::Null), "{bare}");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_key_names_no_account_and_an_effort_is_named_with_its_road_alone() {
  let line = line().await;

  line
    .stub
    .key("key-a", "agent-a")
    .allow("agent-a", "editor", "agency/route:slot-requests");

  let mut named = ask("job-7-1-0");

  named["account"] = json!("7");

  let (status, refused) = call(line.port, "key-a", Method::POST, "/slot-requests", Some(named)).await;

  assert_eq!(
    (status, &refused["error"]),
    (403, &json!("a slot's account is named by the control token's holder alone"))
  );

  let roadless = json!({
    "role": "worker", "requestKey": "job-7-1-0", "owner": "job-7", "source": "job", "effort": "low",
  });
  let (status, refused) = call(line.port, TOKEN, Method::POST, "/slot-requests", Some(roadless)).await;

  assert_eq!(status, 400, "{refused}");
  assert_eq!(open(line.port).await, Vec::<Value>::new());
}

#[tokio::test(flavor = "multi_thread")]
async fn the_slots_read_names_the_place_of_the_seat_each_run_was_let_in_on() {
  let line = line().await;

  line
    ._scratch
    .run(
      r#"UPDATE "role_agents" SET "place" = 'project-3' WHERE "name" = $1"#,
      vec![line.agent.clone().into()],
    )
    .await;

  let mut body = ask("job-7-1-0");

  body["seatPlace"] = json!("project-3");

  let (status, asked) = call(line.port, TOKEN, Method::POST, "/slot-requests", Some(body)).await;

  assert_eq!(status, 201, "{asked}");

  let path = format!("/slot-requests/{}", asked["token"].as_str().unwrap());
  let (status, admission) = call(line.port, TOKEN, Method::PATCH, &path, Some(json!({}))).await;

  assert_eq!(status, 200, "{admission}");

  let (status, slots) = call(line.port, TOKEN, Method::GET, "/slots", None).await;

  assert_eq!(status, 200, "{slots}");

  let runs: Vec<(&Value, &Value)> = slots["items"]
    .as_array()
    .unwrap()
    .iter()
    .flat_map(|role| role["runs"].as_array().unwrap())
    .map(|run| (&run["agent"], &run["place"]))
    .collect();

  assert_eq!(runs, [(&json!(line.agent), &json!("project-3"))]);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_judgement_says_whether_a_first_ask_would_wait_and_writes_nothing() {
  let line = line().await;
  let judge = || call(line.port, TOKEN, Method::POST, "/slot-judgements", Some(ask("job-7-first")));

  assert_eq!(judge().await, (200, json!({ "waits": false })));
  assert_eq!(open(line.port).await, Vec::<Value>::new());

  let (token, admission) = admitted(line.port, "job-7-1-0").await;

  assert_eq!(admission["request"]["token"], json!(token), "{admission}");
  assert_eq!(judge().await, (200, json!({ "waits": true })));
  assert_eq!(open(line.port).await.len(), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn an_owner_release_keeps_the_outcome_its_owner_gives() {
  let line = line().await;
  let (held, _) = admitted(line.port, "job-7-1-0").await;
  let (waiting, admission) = admitted(line.port, "job-7-2-0").await;

  assert_eq!(admission["request"], Value::Null, "{admission}");

  let path = "/slot-requests?owner=job-7&outcome=its%20job%20ended%3A%20done";
  let (status, done) = call(line.port, TOKEN, Method::DELETE, path, None).await;

  assert_eq!(status, 200, "{done}");
  assert_eq!((&done["released"], &done["cancelled"]), (&json!(1), &json!(1)), "{done}");

  for (token, state) in [(held, "released"), (waiting, "cancelled")] {
    let path = format!("/slot-requests/{token}");
    let (_, request) = call(line.port, TOKEN, Method::GET, &path, None).await;

    assert_eq!(
      (&request["state"], &request["outcome"], &request["endedBy"]),
      (&json!(state), &json!("its job ended: done"), &json!("owner")),
      "{request}"
    );
  }
}
