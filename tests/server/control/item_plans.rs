//! An item's steps that its work has not begun, written by its orderer (docs/api.md, 「assignments and jobs」,
//! docs/job-review.md, 「Stages」): the steps the work reached stand before those named, with their fields, the
//! plan's marks go in the same save, an item holding no order is given one made of its own words, the job service's
//! refusal is answered as it answered with the plan standing as it did, and no plan is written for an agent
//! carrying no turn.

use std::sync::Arc;

use agency_server::Service;
use agency_server::config::Config;
use agency_server::control::{Front, router};
use agency_server::places::Ground;
use agency_server::turn_marks::{self, Mark};
use harness_providers::Machine;
use serde_json::{Value, json};
use tokio::net::TcpListener;

use crate::support::peers::{Heard, Peers, stand};
use crate::support::scratch::Scratch;

const TOKEN: &str = "secret";

// A front over a ground naming the stand-in as its job service and its receiver, with the callers the deployment
// names: the supervisors' own by default, and any other a test asks for.
async fn front(scratch: &Scratch, home: &std::path::Path, extra: &[(&str, &str)]) -> (u16, Peers) {
  let (peers, mut vars) = stand().await;

  for (name, value) in extra {
    vars.insert((*name).to_owned(), (*value).to_owned());
  }

  let service = Service::new(scratch.db().clone(), Config::read(|_| None).unwrap());
  let env = [
    ("HOME".to_owned(), home.to_string_lossy().into_owned()),
    ("PATH".to_owned(), "/usr/bin:/bin".to_owned()),
  ]
  .into_iter()
  .chain(vars);
  let ground = Arc::new(Ground::new(&service, &Machine::with_env(env, home.join("data")), None));
  let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
  let port = listener.local_addr().unwrap().port();
  let app = router(Arc::new(Front::new(TOKEN.to_owned(), ground).unwrap()));

  tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });

  (port, peers)
}

async fn call(port: u16, body: Value) -> (u16, Value) {
  let answered = reqwest::Client::new()
    .post(format!("http://127.0.0.1:{port}/item-plans"))
    .bearer_auth(TOKEN)
    .json(&body)
    .send()
    .await
    .unwrap();
  let status = answered.status().as_u16();

  (status, answered.json().await.unwrap_or(Value::Null))
}

// Every save of one item's work order the stand-in heard, with the caller each carried; its reads are none of
// a write's business.
fn writes(peers: &Peers, item: i64) -> Vec<Heard> {
  let path = format!("/items/{item}/work-order");

  peers
    .lock()
    .unwrap()
    .calls
    .iter()
    .filter(|heard| heard.path == path && heard.method.as_str() != "GET")
    .cloned()
    .collect()
}

// An item under way on a plan of three steps: its first passed, its second the one the work stands on with a
// repository of its own, its third not begun.
fn under_way(peers: &Peers, item: i64) -> Value {
  let stood = json!({
    "itemId": item,
    "purpose": "Mend the guard",
    "directive": "The guard refuses a good command.",
    "steps": ["Investigate", "Implement", "Verify it whole"],
    "liveStage": null,
    "open": true,
    "state": "saved",
  });
  let held = &mut peers.lock().unwrap();

  held.items.insert(item, item_row(item));
  held.work_orders.insert(item, stood.clone());
  held.tasks.insert(
    item,
    vec![
      task(item, 1, "Investigate", None, true, "done"),
      task(item, 2, "Implement", Some("bmo-agency"), true, "current"),
      task(item, 3, "Verify it whole", None, true, "waiting"),
    ],
  );

  stood
}

fn item_row(item: i64) -> Value {
  json!({
    "id": item,
    "title": "Mend the guard",
    "brief": "The guard refuses a good command, and only once.",
    "state": "leased",
    "queueName": "todo",
  })
}

fn task(
  item: i64,
  stage: i64,
  title: &str,
  repository: Option<&str>,
  examined: bool,
  state: &str,
) -> Value {
  json!({
    "id": stage,
    "itemId": item,
    "stage": stage,
    "title": title,
    "repository": repository,
    "examined": examined,
    "state": state,
    "assigneeName": "worker-a",
    "after": null,
  })
}

fn carrying(agent: &str, run: &str) {
  turn_marks::carrying(
    agent,
    run,
    Mark {
      chat_id: -5,
      privileged: false,
      answers: Vec::new(),
    },
  );
}

#[tokio::test]
async fn writing_the_steps_behind_the_work_keeps_the_ones_it_reached_with_their_fields() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let (port, peers) = front(&scratch, home.path(), &[]).await;
  let agent = "planning-chat-agent";

  carrying(agent, "run-p1");
  under_way(&peers, 93);

  let (status, planned) = call(
    port,
    json!({
      "agentName": agent,
      "itemId": 93,
      "steps": [
        { "title": "Mend the guard", "repository": "bmo-agency" },
        { "title": "Check it live", "repository": null, "examined": false },
        { "title": "Confirm what the live check showed", "repository": "bmo-agency" },
      ],
      "open": false,
      "liveStage": 4,
    }),
  )
  .await;

  assert_eq!(status, 200, "{planned}");
  assert_eq!(
    planned,
    json!({
      "item": 93,
      "steps": [
        "Investigate",
        "Implement",
        "Mend the guard",
        "Check it live",
        "Confirm what the live check showed",
      ],
      "open": false,
      "liveStage": 4,
    }),
    "the steps the work reached stand before those named, and the marks went with them"
  );

  let asked = writes(&peers, 93);

  assert_eq!(asked.len(), 1, "{asked:?}");
  assert_eq!(asked[0].method.as_str(), "PATCH", "a standing order is changed as a merge patch");
  assert_eq!(
    asked[0].bearer.as_deref(),
    Some("supervisors-token"),
    "the supervising caller alone moves them"
  );
  assert_eq!(
    asked[0].body["steps"],
    json!([
      "Investigate",
      { "title": "Implement", "repository": "bmo-agency", "examined": true },
      { "title": "Mend the guard", "repository": "bmo-agency", "examined": true },
      { "title": "Check it live", "examined": false },
      { "title": "Confirm what the live check showed", "repository": "bmo-agency", "examined": true },
    ]),
    "every step is written with the fields the plan holds it under: {}",
    asked[0].body
  );
  assert_eq!(asked[0].body.get("purpose"), None, "a patch names no purpose, and none is read again");
  assert_eq!(
    peers.lock().unwrap().tasks[&93]
      .iter()
      .map(|one| one["stage"].clone())
      .collect::<Vec<_>>(),
    vec![json!(1), json!(2), json!(3), json!(4), json!(5)],
    "the step the work stands on kept its place"
  );

  turn_marks::ended(agent, "run-p1");
}

#[tokio::test]
async fn a_plan_written_over_an_item_holding_no_order_is_made_of_the_item_s_own_words() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let (port, peers) = front(&scratch, home.path(), &[]).await;
  let agent = "first-plan-chat-agent";

  carrying(agent, "run-p2");
  peers.lock().unwrap().items.insert(94, item_row(94));

  let (status, planned) = call(
    port,
    json!({
      "agentName": agent,
      "itemId": 94,
      "steps": ["Investigate the guard", { "title": "Mend it", "repository": "bmo-agency" }],
    }),
  )
  .await;

  assert_eq!(status, 200, "{planned}");
  assert_eq!(planned["steps"], json!(["Investigate the guard", "Mend it"]), "{planned}");
  assert_eq!(planned["open"], false, "a plan naming no `open` holds all of its steps");

  let asked = writes(&peers, 94);

  assert_eq!(asked.len(), 1, "{asked:?}");
  assert_eq!(asked[0].method.as_str(), "PUT", "where no order stands the plan is made whole");
  assert_eq!(
    asked[0].body["purpose"], "Mend the guard",
    "the item's own title is the order's purpose"
  );
  assert_eq!(asked[0].body["directive"], item_row(94)["brief"]);
  assert_eq!(asked[0].body["state"], "saved");
  assert_eq!(asked[0].body.get("open"), None, "no mark was named, so none is written");

  turn_marks::ended(agent, "run-p2");
}

#[tokio::test]
async fn a_refusal_of_the_plan_is_answered_as_the_service_answered_it_with_the_plan_standing() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let (port, peers) = front(&scratch, home.path(), &[]).await;
  let agent = "refused-plan-chat-agent";

  carrying(agent, "run-p3");
  let stood = under_way(&peers, 95);

  // The plan would end on a step nobody examines, which the job service refuses outright.
  let (status, refused) = call(
    port,
    json!({
      "agentName": agent,
      "itemId": 95,
      "steps": [{ "title": "Mend the guard", "repository": "bmo-agency", "examined": false }],
    }),
  )
  .await;

  assert_eq!((status, refused["code"].as_str()), (400, Some("bad-request")), "{refused}");
  assert!(refused["error"].as_str().is_some_and(|why| why.contains("not examined")), "{refused}");
  assert_eq!(peers.lock().unwrap().work_orders[&95], stood, "the plan stands as it did");

  // A mark naming no step of the plan as it will stand is refused the same way, with its own sentence.
  let (status, refused) = call(
    port,
    json!({ "agentName": agent, "itemId": 95, "steps": ["Mend the guard"], "liveStage": 9 }),
  )
  .await;

  assert_eq!((status, refused["code"].as_str()), (400, Some("bad-request")), "{refused}");
  assert!(refused["error"].as_str().is_some_and(|why| why.contains("stage 9")), "{refused}");
  assert_eq!(peers.lock().unwrap().work_orders[&95], stood, "still nothing was saved");

  turn_marks::ended(agent, "run-p3");
}

#[tokio::test]
async fn the_plan_of_a_leased_item_moves_only_from_the_caller_that_supervises_the_work() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let (port, peers) = front(&scratch, home.path(), &[("BMO_JOB_CHAT_TOKEN", "plain-token")]).await;
  let agent = "unsupervised-chat-agent";

  carrying(agent, "run-p4");
  let stood = under_way(&peers, 96);

  let (status, refused) =
    call(port, json!({ "agentName": agent, "itemId": 96, "steps": ["Mend the guard"] })).await;

  assert_eq!((status, refused["code"].as_str()), (403, Some("steps-supervisor")), "{refused}");
  assert_eq!(peers.lock().unwrap().work_orders[&96], stood, "the service refused, so nothing moved");

  turn_marks::ended(agent, "run-p4");
}

#[tokio::test]
async fn a_write_that_names_nothing_and_a_plan_written_alike_are_refused_before_the_service_is_asked() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let (port, peers) = front(&scratch, home.path(), &[]).await;
  let agent = "empty-plan-chat-agent";

  carrying(agent, "run-p5");
  under_way(&peers, 97);

  let (status, refused) = call(port, json!({ "agentName": agent, "itemId": 97 })).await;

  assert_eq!((status, refused["code"].as_str()), (400, Some("bad-request")), "{refused}");
  assert!(refused["error"].as_str().is_some_and(|why| why.contains("naming nothing")), "{refused}");

  // Two steps written alike would stand as one task, so the second of them is refused where it is named.
  let (status, refused) = call(
    port,
    json!({ "agentName": agent, "itemId": 97, "steps": ["Mend the guard", "Mend the guard"] }),
  )
  .await;

  assert_eq!((status, refused["code"].as_str()), (400, Some("bad-request")), "{refused}");
  assert!(refused["error"].as_str().is_some_and(|why| why.contains("alike")), "{refused}");

  assert!(writes(&peers, 97).is_empty(), "no refusal above saved a plan");

  turn_marks::ended(agent, "run-p5");
}

#[tokio::test]
async fn a_mark_named_over_an_item_holding_no_order_is_refused_before_one_is_made() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let (port, peers) = front(&scratch, home.path(), &[]).await;
  let agent = "marks-only-chat-agent";

  carrying(agent, "run-p6");
  peers.lock().unwrap().items.insert(99, item_row(99));

  let (status, refused) = call(port, json!({ "agentName": agent, "itemId": 99, "open": true })).await;

  assert_eq!((status, refused["code"].as_str()), (400, Some("bad-request")), "{refused}");
  assert!(
    refused["error"].as_str().is_some_and(|why| why.contains("made whole")),
    "an order is made with its steps, never with a mark alone: {refused}"
  );
  assert!(writes(&peers, 99).is_empty(), "no order was made over the refusal");

  turn_marks::ended(agent, "run-p6");
}

#[tokio::test]
async fn no_plan_is_written_for_an_agent_carrying_no_turn() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let (port, peers) = front(&scratch, home.path(), &[]).await;

  under_way(&peers, 98);

  let (status, refused) = call(
    port,
    json!({ "agentName": "idle-chat-agent", "itemId": 98, "steps": ["Mend the guard"] }),
  )
  .await;

  assert_eq!((status, refused["code"].as_str()), (409, Some("no-turn")), "{refused}");
  assert!(writes(&peers, 98).is_empty(), "nothing was asked of the job service");
}
