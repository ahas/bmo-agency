//! Where items stand, answered for a screen (docs/api.md, 「item states」): the items a call names, each once and in
//! the order it named them, refused where it names nothing it can answer, and one read joining the job service's
//! items, agency's own job of each and the plan's mark into the rows a screen shows.

use agency_server::control::item_states::named;
use agency_server::item_states;
use agency_server::now_ms;
use serde_json::{Value, json};

use crate::support::rows::repository;
use crate::support::{grounds, peers, scratch::Scratch};

/// The stand-in's item, with a record of closes standing at the phases named.
fn held_item(id: i64, state: &str, closes: &[(&str, &str)]) -> Value {
  let record: Vec<Value> = closes
    .iter()
    .map(|(name, phase)| json!({ "repository": name, "phase": phase, "commit": format!("{id}-{name}") }))
    .collect();

  peers::item(
    id,
    state,
    json!({ "closeRecord": record, "assigneeName": "bmo-agency", "changedAt": now_ms() }),
  )
}

/// The job of an item under way, running a plan of `stages` and standing at `stage`.
async fn going(scratch: &Scratch, job: i64, item: i64, stages: &[&str], stage: i64) {
  let now = now_ms();

  repository(scratch.db(), "bmo-agency", "/checkouts/bmo-agency", &[]).await;
  scratch
    .run(
      r#"INSERT INTO "assignments" ("id", "item_id", "holder_name", "worker_name", "state", "created_at",
           "changed_at")
         VALUES ($1, $2, 'harness', 'bmo-agency', 'running', $3, $3)"#,
      vec![job.into(), item.into(), now.into()],
    )
    .await;
  scratch
    .run(
      r#"INSERT INTO "jobs" ("id", "item_id", "lease_id", "holder_name", "assignment_id", "worker_name",
           "state", "started_at", "prompt", "review_stages", "review_stage")
         VALUES ($1, $2, 0, 'harness', $1, 'bmo-agency', 'running', $3, 'work', $4, $5)"#,
      vec![
        job.into(),
        item.into(),
        now.into(),
        serde_json::to_string(stages).unwrap().into(),
        stage.into(),
      ],
    )
    .await;
}

#[test]
fn every_item_named_is_answered_once_in_the_order_named() {
  assert_eq!(named(Some("3,1,3")).unwrap(), vec![3, 1]);
  assert_eq!(named(Some(" 8 , 9 ")).unwrap(), vec![8, 9]);
}

#[test]
fn a_call_naming_nothing_to_answer_is_refused_with_what_it_lacks() {
  for unsaid in [None, Some(""), Some(" , ")] {
    let refused = named(unsaid).unwrap_err();

    assert_eq!(
      (refused.status.as_u16(), refused.code()),
      (400, "item-ids-unsaid".to_owned()),
      "a call naming no item is refused: {unsaid:?}"
    );
  }

  for not_a_number in ["nine", "7,none", "0", "-3"] {
    let refused = named(Some(not_a_number)).unwrap_err();

    assert_eq!(
      (refused.status.as_u16(), refused.code()),
      (400, "item-ids-not-numbers".to_owned()),
      "a name that is no item's number is refused: {not_a_number}"
    );
  }

  let most: Vec<String> = (1..=501).map(|id| id.to_string()).collect();
  let refused = named(Some(&most.join(","))).unwrap_err();

  assert_eq!((refused.status.as_u16(), refused.code()), (400, "too-many-items".to_owned()));
}

#[tokio::test(flavor = "multi_thread")]
async fn one_read_joins_the_item_the_job_and_the_plan_s_mark() {
  let scratch = Scratch::new().await;
  let (peers, vars) = peers::stand().await;
  let home = tempfile::tempdir().unwrap();
  let ground = grounds::ground_with(scratch.db().clone(), home.path(), &vars);
  // One item in the queue with nothing of it going, one whose close merged a commit that waits for its
  // deployment, one whose job has come to the stage of its plan that works on the live system, and one ended.
  {
    let mut held = peers.lock().unwrap();

    held.items.insert(1, held_item(1, "open", &[]));
    held.items.insert(2, held_item(2, "leased", &[("bmo-agency", "waiting-batch")]));
    held.items.insert(3, held_item(3, "leased", &[]));
    held.items.insert(4, held_item(4, "done", &[]));
    held
      .work_orders
      .insert(3, json!({ "purpose": "work", "state": "saved", "liveStage": 2 }));
  }

  going(&scratch, 90, 3, &["Investigate", "Implement", "Verify"], 2).await;

  let answer = item_states::read(&ground, &[3, 2, 1, 4, 77]).await;
  let rows = answer["items"].as_array().expect("every item named is answered");

  assert_eq!(rows.len(), 5, "an item the job service does not answer is answered too");
  assert!(answer["readAt"].as_i64().is_some(), "the read says the moment it was made");

  let codes: Vec<&str> = rows.iter().map(|row| row["state"].as_str().unwrap()).collect();

  assert_eq!(codes, ["checking-live", "awaiting-deploy", "waiting", "done", "unread"]);
  assert_eq!(rows[0]["item"], Value::from(3));
  assert_eq!(
    (rows[0]["job"].as_i64(), rows[0]["stage"].as_i64(), rows[0]["stages"].as_i64()),
    (Some(90), Some(2), Some(3)),
    "the row names the job under way and where its plan stands"
  );
  assert_eq!(rows[0]["liveStage"], Value::from(2));
  assert_eq!(
    (rows[1]["repository"].as_str(), rows[1]["commit"].as_str()),
    (Some("bmo-agency"), Some("2-bmo-agency")),
    "the waiting commit is named, so the row can say what it waits for"
  );
  assert_eq!(rows[2]["waitingCommits"].as_array().unwrap().len(), 0);
  assert_eq!(rows[4]["state"], "unread");

  // A plan marking no live stage leaves the job's work on the checkout.
  peers.lock().unwrap().work_orders.remove(&3);

  let plain = item_states::read(&ground, &[3]).await;
  let row = &plain["items"][0];

  assert_eq!((row["state"].as_str(), row["liveStage"].as_i64()), (Some("working"), None));
}

#[tokio::test(flavor = "multi_thread")]
async fn an_item_carried_by_another_is_answered_once_its_carrier_has_ended() {
  let scratch = Scratch::new().await;
  let (peers, vars) = peers::stand().await;
  let home = tempfile::tempdir().unwrap();
  let ground = grounds::ground_with(scratch.db().clone(), home.path(), &vars);
  {
    let mut held = peers.lock().unwrap();
    let mut carried = held_item(10, "merged", &[]);

    carried["mergedInto"] = 11.into();
    held.items.insert(10, carried);
    held.items.insert(11, held_item(11, "leased", &[]));
  }

  let going = item_states::read(&ground, &[10]).await;

  assert_eq!(going["items"][0]["state"], "merged", "its work goes on in the item that carries it");

  // The carrier ending is what ends the carried item's work, and the carrier was not asked for: the read reaches
  // it itself.
  peers.lock().unwrap().items.get_mut(&11).unwrap()["state"] = "done".into();

  let ended = item_states::read(&ground, &[10]).await;

  assert_eq!(ended["items"][0]["state"], "done");
}

#[tokio::test(flavor = "multi_thread")]
async fn nothing_is_read_of_a_deployment_that_names_no_job_service() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let ground = grounds::ground_on(scratch.db().clone(), home.path());
  let answer = item_states::read(&ground, &[5, 6]).await;
  let codes: Vec<&str> = answer["items"]
    .as_array()
    .unwrap()
    .iter()
    .map(|row| row["state"].as_str().unwrap())
    .collect();

  assert_eq!(codes, ["unread", "unread"], "an answer reads nothing it cannot reach, and says so");
}
