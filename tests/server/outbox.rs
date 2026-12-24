//! The outbox's notices: one that rides, one first sent after a wait, one written as told by another line, a
//! kept one followed until a send carried it, and one that finds no room told of to the default supervisor.

use std::collections::BTreeMap;

use agency_server::outbox::{Keep, Notice, let_go, owe, owe_told, send_due};
use policy::job_notices::JOB_NOTICES;
use serde_json::{Value, json};

use crate::support::peers::stand;
use crate::support::scratch::Scratch;

fn notice(kind: &str) -> Notice {
  Notice::instruction(json!({ "kind": kind, "room": 5, "summary": "s" }), Keep::Kept)
}

async fn due_at(scratch: &Scratch, key: &str) -> Option<i64> {
  use sea_orm::{ConnectionTrait, Statement};

  let row = scratch
    .db()
    .query_one(Statement::from_sql_and_values(
      scratch.db().get_database_backend(),
      r#"SELECT "due_at", "told_at" FROM "notices" WHERE "key" = $1"#,
      [key.into()],
    ))
    .await
    .unwrap()
    .unwrap();

  row.try_get("", "due_at").unwrap()
}

#[tokio::test(flavor = "multi_thread")]
async fn a_riding_notice_carries_the_mark_that_opens_no_send() {
  let scratch = Scratch::new().await;
  let (peers, vars) = stand().await;

  owe(scratch.db(), &vars, notice("a:1").riding()).await.unwrap();
  owe(scratch.db(), &vars, notice("b:1")).await.unwrap();

  let said: Vec<Value> = peers.lock().unwrap().instructed();

  assert_eq!(said.len(), 2, "{said:?}");
  assert_eq!(said[0]["ridesForGood"], true);
  assert!(said[1].get("ridesForGood").is_none(), "{said:?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_notice_owed_after_a_wait_is_not_sent_before_its_time() {
  let scratch = Scratch::new().await;
  let (peers, vars) = stand().await;

  owe(scratch.db(), &vars, notice("later:1").after(600_000)).await.unwrap();

  assert!(peers.lock().unwrap().instructed().is_empty());
  assert_eq!(send_due(scratch.db(), &vars).await.unwrap(), 0, "not due yet");
  assert!(peers.lock().unwrap().instructed().is_empty());
  assert!(due_at(&scratch, "later:1").await.is_some_and(|due| due > agency_server::now_ms()));

  scratch.run(r#"UPDATE "notices" SET "due_at" = 0"#, vec![]).await;

  assert_eq!(send_due(scratch.db(), &vars).await.unwrap(), 1);
  assert_eq!(peers.lock().unwrap().instructed().len(), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_notice_written_as_told_is_neither_sent_nor_withdrawn() {
  let scratch = Scratch::new().await;
  let (peers, vars) = stand().await;

  owe(scratch.db(), &vars, notice("told:1")).await.unwrap();
  assert_eq!(peers.lock().unwrap().instructed().len(), 1);

  owe_told(scratch.db(), &vars, notice("told:1")).await.unwrap();

  assert_eq!(due_at(&scratch, "told:1").await, None);
  assert_eq!(send_due(scratch.db(), &vars).await.unwrap(), 0);
  assert_eq!(peers.lock().unwrap().instructed().len(), 1, "nothing more went out");

  let_go(scratch.db(), &vars, "told:1").await.unwrap();

  assert!(
    peers.lock().unwrap().withdrawn().is_empty(),
    "a row never carried by a send has nothing to withdraw"
  );
}

// One pass of the sender with every row that waits due now; a row followed no longer stays so.
async fn pass(scratch: &Scratch, vars: &BTreeMap<String, String>) {
  scratch
    .run(r#"UPDATE "notices" SET "due_at" = 0 WHERE "due_at" IS NOT NULL"#, vec![])
    .await;
  send_due(scratch.db(), vars).await.unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn a_kept_notice_the_receiver_lets_go_is_told_until_a_send_carried_it() {
  let scratch = Scratch::new().await;
  let (peers, vars) = stand().await;
  let tellings = JOB_NOTICES.resend_most + 3;

  peers.lock().unwrap().dropped = (1..=tellings).collect();
  owe(scratch.db(), &vars, notice("stall:1")).await.unwrap();

  for _ in 0..tellings {
    pass(&scratch, &vars).await;
    assert!(
      due_at(&scratch, "stall:1")
        .await
        .is_some_and(|due| due > agency_server::now_ms() + 60_000)
    );
    pass(&scratch, &vars).await;
  }

  let told = tellings + 1;

  assert_eq!(peers.lock().unwrap().instructed().len() as i64, told);

  pass(&scratch, &vars).await;

  assert_eq!(due_at(&scratch, "stall:1").await, None, "delivered, so followed no longer");
  assert_eq!(peers.lock().unwrap().instructed().len() as i64, told);

  let_go(scratch.db(), &vars, "stall:1").await.unwrap();

  assert_eq!(peers.lock().unwrap().withdrawn(), [told.to_string()]);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_kept_notice_replaced_by_a_newer_one_is_not_told_again() {
  let scratch = Scratch::new().await;
  let (peers, vars) = stand().await;

  peers.lock().unwrap().dropped = [1].into();
  owe(scratch.db(), &vars, notice("stall:1")).await.unwrap();
  pass(&scratch, &vars).await;
  owe(scratch.db(), &vars, notice("stall:1").keyed("newer")).await.unwrap();

  assert_eq!(due_at(&scratch, "stall:1").await, None, "its row stays, told no more");

  pass(&scratch, &vars).await;

  assert_eq!(peers.lock().unwrap().instructed().len(), 2);
}

// Each row of the outbox as its key, how it is kept and its body, by key.
async fn rows(scratch: &Scratch) -> Vec<(String, String, Value)> {
  use sea_orm::{ConnectionTrait, Statement};

  scratch
    .db()
    .query_all(Statement::from_string(
      scratch.db().get_database_backend(),
      r#"SELECT "key", "keep", "body" FROM "notices" ORDER BY "key""#.to_owned(),
    ))
    .await
    .unwrap()
    .iter()
    .map(|row| {
      let body: String = row.try_get("", "body").unwrap();

      (
        row.try_get("", "key").unwrap(),
        row.try_get("", "keep").unwrap(),
        serde_json::from_str(&body).unwrap(),
      )
    })
    .collect()
}

fn keys(rows: &[(String, String, Value)]) -> Vec<&str> {
  rows.iter().map(|(key, ..)| key.as_str()).collect()
}

fn asked(kind: &str) -> Notice {
  Notice::instruction(
    json!({ "kind": kind, "room": null, "agentName": "agent-a", "summary": "private words" }),
    Keep::Once,
  )
}

#[tokio::test(flavor = "multi_thread")]
async fn a_notice_with_no_room_is_kept_and_the_default_supervisor_told_once() {
  let scratch = Scratch::new().await;
  let (peers, vars) = stand().await;

  peers.lock().unwrap().unqueued = Some("private-room-missing");
  owe(scratch.db(), &vars, asked("done:1")).await.unwrap();

  for _ in 2..JOB_NOTICES.unplaced_tries {
    pass(&scratch, &vars).await;
  }

  assert_eq!(keys(&rows(&scratch).await), ["done:1"], "not told of before the last of those tries");

  for _ in 0..3 {
    pass(&scratch, &vars).await;
  }

  owe(scratch.db(), &vars, asked("done:1")).await.unwrap();

  for _ in 0..JOB_NOTICES.unplaced_tries {
    pass(&scratch, &vars).await;
  }

  let held = rows(&scratch).await;

  assert_eq!(keys(&held), ["done:1", "notice-undelivered:done:1"]);

  let (_, keep, told) = &held[1];

  assert_eq!(keep, "kept");
  assert_eq!((&told["room"], &told["agentName"]), (&Value::Null, &Value::Null), "the default one's");
  assert!(told["said"]["order"].as_str().unwrap().contains("agent-a"), "{told}");
  assert!(!told.to_string().contains("private words"), "{told}");

  peers.lock().unwrap().unqueued = None;
  pass(&scratch, &vars).await;

  assert!(!keys(&rows(&scratch).await).contains(&"notice-undelivered:done:1"));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_notice_let_go_takes_what_told_of_it_along() {
  let scratch = Scratch::new().await;
  let (peers, vars) = stand().await;

  peers.lock().unwrap().unqueued = Some("private-room-missing");
  owe(scratch.db(), &vars, asked("done:1")).await.unwrap();

  for _ in 1..JOB_NOTICES.unplaced_tries {
    pass(&scratch, &vars).await;
  }

  assert_eq!(rows(&scratch).await.len(), 2);

  let_go(scratch.db(), &vars, "done:1").await.unwrap();

  assert!(rows(&scratch).await.is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_refused_notice_is_told_of_at_once() {
  let scratch = Scratch::new().await;
  let (peers, vars) = stand().await;

  peers.lock().unwrap().unqueued = Some("unknown-room");
  owe(scratch.db(), &vars, asked("done:1")).await.unwrap();

  let held = rows(&scratch).await;

  assert_eq!(keys(&held), ["notice-undelivered:done:1"], "its own row is done");
  assert_eq!(held[0].1, "once");
}
