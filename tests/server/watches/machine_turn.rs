//! Which jobs wait and which work (docs/role-agents.md, 「When an agent is busy」): a job in a work turn — its
//! foreground tests and closes among it, and a rework in a review's second round while its earlier commit still
//! waits — keeps its agent busy; a job under review, resting on its own background work or waiting in the
//! foreground on a deployment frees it, so one agent carries several jobs and is offered nothing new while one of
//! them works. The queue's standing, the idle notice, the launch and the agents' route read it alike.

use agency_server::order_run::dispatch::{self, Asked, Wanted};
use agency_server::watches::closes::{self, Close};
use agency_server::watches::machine_turn::{
  Reading, checkouts_by_name, mark, on_deployment, read_calls, reads_deploy_record, released,
};
use agency_server::watches::queue_idle::{Open, held, idle_agents};
use sea_orm::DatabaseConnection;
use serde_json::{Value, json};

use crate::support::grounds::{deepseek_balance, seeded};
use crate::support::rows::repository;
use crate::support::scratch::Scratch;

fn ask<'a>(job: i64, path: &'a str, agent: &'a str) -> Asked<'a> {
  Asked {
    request_key: format!("job-{job}-1-1"),
    owner: format!("{}{job}", dispatch::JOB_OWNER),
    wanted: Wanted {
      role: "worker",
      path: Some(path),
      fixed: None,
      agent: Some(agent),
    },
    place_key: Some(path),
    ..Asked::default()
  }
}

fn item_for(id: i64, assignee: &str, agent: &str) -> Open {
  Open {
    id,
    title: format!("item {id}"),
    assignee: Some(assignee.to_owned()),
    agent: Some(agent.to_owned()),
    queue: "todo".to_owned(),
    ..Open::default()
  }
}

// A job of `item` on `agent` in the checkout `worker`, standing `state`, its run named `job-<id>`.
async fn job(scratch: &Scratch, id: i64, item: i64, worker: &str, state: &str, agent: &str) {
  scratch
    .run(
      r#"INSERT INTO "jobs" ("id", "item_id", "lease_id", "holder_name", "assignment_id", "worker_name",
           "state", "started_at", "prompt", "item_agent", "run_name")
         VALUES ($1, $2, 0, 'harness', 0, $3, $4, 0, 'work', $5, 'job-' || $1)"#,
      vec![id.into(), item.into(), worker.into(), state.into(), agent.into()],
    )
    .await;
}

// An item's closes as its labels name them, one repository's pair standing at `phase`.
fn closes_at(item: i64, phase: &str) -> std::collections::BTreeMap<i64, Vec<Close>> {
  [(
    item,
    closes::of(&json!({ "close-phase:first": phase, "close-commit:first": "0123abcd" })),
  )]
  .into()
}

// The agent as every place that asks reads it, with `open` the item it could take: whether the standing reads it
// carrying nothing, the idle notice offers it the item, the launch takes it and the agents' route shows it free.
async fn free_everywhere(db: &DatabaseConnection, agent: &str, open: Open) -> (bool, bool, bool, bool) {
  let standing = held(db, vec![open]).await.unwrap();
  let idle = idle_agents(&standing).iter().any(|idle| idle.agent.name == agent);
  let launch = agency_server::agent_capacity::carried(db, Some(agent)).await.unwrap().takes_more(agent);
  let route = !agency_server::role_agents::busy(db, "worker")
    .await
    .unwrap()
    .contains(&agent.to_owned());

  (!standing.carrying.contains(&agent.to_owned()), idle, launch, route)
}

const FREE: (bool, bool, bool, bool) = (true, true, true, true);
const BUSY: (bool, bool, bool, bool) = (false, false, false, false);

// A turn's record whose shell call `command` is made and, where `answered`, answered.
fn turn_record(command: &str, answered: bool) -> Vec<Value> {
  let mut records = vec![json!({
    "type": "assistant",
    "message": { "content": [{ "type": "tool_use", "id": "call-1", "name": "Bash", "input": { "command": command } }] },
  })];

  if answered {
    records.push(json!({
      "type": "user",
      "message": { "content": [{ "type": "tool_result", "tool_use_id": "call-1", "content": "done" }] },
    }));
  }

  records
}

#[test]
fn a_foreground_call_reading_a_deploy_tree_s_record_is_a_wait_on_a_deployment() {
  let poll =
    "for i in $(seq 1 60); do grep -o commit ~/.local/share/bmo-first/deployed.json; sleep 60; done";

  assert!(reads_deploy_record(poll));
  assert!(!reads_deploy_record("bmo-testbed run -- cargo test -p first"));

  read_calls("job-reads-poll", &turn_record(poll, false), 0);
  assert!(
    on_deployment().contains("job-reads-poll"),
    "an open poll on the record waits on a deployment"
  );

  read_calls("job-reads-poll", &turn_record(poll, true), 0);
  assert!(!on_deployment().contains("job-reads-poll"), "an answered poll waits on nothing");

  read_calls("job-reads-test", &turn_record("bmo-testbed run -- cargo test -p first", false), 0);
  assert!(!on_deployment().contains("job-reads-test"), "a foreground test is the job's own work");

  read_calls("job-reads-ended", &turn_record(poll, false), 0);
  released("job-reads-ended");
  assert!(!on_deployment().contains("job-reads-ended"), "a turn that ended waits on nothing");
}

#[test]
fn an_item_awaits_its_deployment_only_while_no_close_of_it_tests() {
  let mut closes = closes_at(1, "waiting-batch");

  closes.extend(closes_at(2, "testing"));
  closes.insert(
    3,
    closes::of(&json!({
      "close-phase:first": "waiting-batch", "close-commit:first": "0123abcd",
      "close-phase:second": "testing", "close-commit:second": "4567cdef",
    })),
  );

  assert_eq!(Reading::awaiting(&closes), [1].into());
}

#[test]
fn the_line_telling_a_mark_s_turn_names_the_part_of_the_reading_that_holds_the_job() {
  let resting = Reading {
    parked: ["job-71".to_owned()].into(),
    ..Reading::default()
  };
  assert_eq!(resting.source(81, "job-71"), Some("resting on its own background work"));

  let waiting = Reading {
    on_deployment: ["job-71".to_owned()].into(),
    awaiting_deployment: [81].into(),
    ..Reading::default()
  };
  assert_eq!(waiting.source(81, "job-71"), Some("waiting in the foreground on a deployment"));

  let no_commit = Reading {
    on_deployment: ["job-71".to_owned()].into(),
    ..Reading::default()
  };
  assert_eq!(
    no_commit.source(81, "job-71"),
    None,
    "a turn reading a deploy tree's record while its item awaits no commit is at work"
  );

  assert_eq!(Reading::default().source(81, "job-71"), None, "a job no part names is at work");
}

/// two jobs on one agent: the agent is busy while either works, free while both wait, and the waiting job's
/// seat is kept while the second job is let in on the same agent
#[tokio::test]
async fn one_agent_carries_two_jobs_and_is_offered_its_next_item_only_while_every_one_waits() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let ground = seeded(scratch.db(), home.path()).await;
  let db = &ground.db;

  deepseek_balance(&ground, 5.0).await;
  repository(db, "first", "/checkouts/first", &[]).await;
  repository(db, "second", "/checkouts/second", &[]).await;
  repository(db, "third", "/checkouts/third", &[]).await;

  let agents = agency_server::role_agents::of_role(db, "worker").await.unwrap();
  let agent = agents[0].name.as_str();
  let state = async |token: &str| dispatch::request(db, token).await.unwrap().unwrap().state;

  job(&scratch, 41, 51, "first", "running", agent).await;

  let first = agency_server::control::work::job_seat(&ground, 41, &ask(41, "/checkouts/first", agent))
    .await
    .unwrap()
    .unwrap();

  assert_eq!(first.seat.as_deref(), Some(agent));

  // The job works its turn: the agent is busy, and a job asking for it waits.
  assert_eq!(free_everywhere(db, agent, item_for(52, "second", agent)).await, BUSY);

  let second =
    dispatch::enqueue(&ground, &ask(42, "/checkouts/second", agent), dispatch::JOB, async |_, _| Ok(()))
      .await
      .unwrap();

  assert!(dispatch::acquire(&ground, &second).await.unwrap().is_none());

  // Its close merged its commit and its turn polls the deploy tree's record: it waits, and the agent is free.
  let waiting = Reading {
    on_deployment: ["job-41".to_owned()].into(),
    awaiting_deployment: Reading::awaiting(&closes_at(51, "waiting-batch")),
    ..Reading::default()
  };

  assert_eq!(mark(db, &waiting).await.unwrap(), vec![41]);
  assert_eq!(free_everywhere(db, agent, item_for(52, "second", agent)).await, FREE);

  let asked_again = dispatch::request(db, &second.token).await.unwrap().unwrap();
  let let_in = dispatch::acquire(&ground, &asked_again).await.unwrap().unwrap();

  assert_eq!(let_in.seat.as_deref(), Some(agent), "the second job is let in on the same agent");
  assert_eq!(state(&first.token).await, "active", "the waiting job keeps its seat");

  // The second job works its turn: the agent carries two jobs and is busy, though the first still waits.
  job(&scratch, 42, 52, "second", "running", agent).await;
  mark(db, &waiting).await.unwrap();
  assert_eq!(free_everywhere(db, agent, item_for(53, "third", agent)).await, BUSY);

  // The second rests on its own background work too: every job waits, and the agent is free.
  let both_wait = Reading {
    parked: ["job-42".to_owned()].into(),
    ..waiting.clone()
  };

  assert_eq!(mark(db, &both_wait).await.unwrap(), vec![42]);
  assert_eq!(free_everywhere(db, agent, item_for(53, "third", agent)).await, FREE);

  // The first's commit went live and its poll ended: it goes on on its seat, and the agent is busy again.
  let first_works = Reading {
    parked: ["job-42".to_owned()].into(),
    ..Reading::default()
  };

  assert_eq!(mark(db, &first_works).await.unwrap(), vec![41]);
  assert_eq!(state(&first.token).await, "active", "the first job goes on on its seat");
  assert_eq!(free_everywhere(db, agent, item_for(53, "third", agent)).await, BUSY);
}

/// a job testing or closing in the foreground in its work turn keeps its agent busy, and one resting on
/// its own background work frees it until it wakes
#[tokio::test]
async fn a_job_in_its_work_turn_keeps_its_agent_busy_and_one_resting_on_background_work_frees_it() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let ground = seeded(scratch.db(), home.path()).await;
  let db = &ground.db;

  deepseek_balance(&ground, 5.0).await;
  repository(db, "first", "/checkouts/first", &[]).await;
  repository(db, "second", "/checkouts/second", &[]).await;

  let agents = agency_server::role_agents::of_role(db, "worker").await.unwrap();
  let agent = agents[0].name.as_str();

  job(&scratch, 71, 81, "first", "running", agent).await;
  agency_server::control::work::job_seat(&ground, 71, &ask(71, "/checkouts/first", agent))
    .await
    .unwrap()
    .unwrap();

  // Its close checks in the foreground: no reading names the job, and it works.
  assert!(mark(db, &Reading::default()).await.unwrap().is_empty());
  assert_eq!(free_everywhere(db, agent, item_for(82, "second", agent)).await, BUSY);

  // Its program ends its turn on a long run left in the background: the round's watch names the run parked.
  let resting = Reading {
    parked: ["job-71".to_owned()].into(),
    ..Reading::default()
  };

  assert_eq!(mark(db, &resting).await.unwrap(), vec![71]);
  assert_eq!(free_everywhere(db, agent, item_for(82, "second", agent)).await, FREE);

  // The route still shows the job's slot carried.
  let seats = agency_server::control::role_agents::Standing::of_role(db, "worker").await.unwrap();
  let shown = agency_server::control::role_agents::view(&agents[0], false, &seats);

  assert_eq!((&shown["carries"], &shown["busy"]), (&json!(true), &json!(false)), "{shown}");

  // The run's notice wakes the program, and the watch names it no longer.
  assert_eq!(mark(db, &Reading::default()).await.unwrap(), vec![71]);
  assert_eq!(free_everywhere(db, agent, item_for(82, "second", agent)).await, BUSY);
}

/// a job under review frees its agent; rejected, it reworks in its review's second round and keeps its agent busy
/// though its earlier commit still waits for its deployment, until its turn waits on that deployment alone
#[tokio::test]
async fn a_job_reworking_in_its_review_s_second_round_keeps_its_agent_busy_while_its_earlier_commit_waits()
{
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let ground = seeded(scratch.db(), home.path()).await;
  let db = &ground.db;

  deepseek_balance(&ground, 5.0).await;
  repository(db, "first", "/checkouts/first", &[]).await;
  repository(db, "second", "/checkouts/second", &[]).await;

  let agents = agency_server::role_agents::of_role(db, "worker").await.unwrap();
  let agent = agents[0].name.as_str();

  // Its first round ended with its report: under review, though it keeps its seat, the agent is free.
  job(&scratch, 61, 91, "first", "reviewing", agent).await;
  agency_server::control::work::job_seat(&ground, 61, &ask(61, "/checkouts/first", agent))
    .await
    .unwrap()
    .unwrap();
  mark(db, &Reading::default()).await.unwrap();
  assert_eq!(free_everywhere(db, agent, item_for(92, "second", agent)).await, FREE);

  // The review rejects it: it runs its second round while its first round's commit waits for its deployment.
  scratch
    .run(
      r#"UPDATE "jobs" SET "state" = 'running', "review_round" = 2, "rejections" = 1 WHERE "id" = 61"#,
      vec![],
    )
    .await;

  let merged = Reading::awaiting(&closes_at(91, "waiting-batch"));
  let reworking = Reading {
    awaiting_deployment: merged.clone(),
    ..Reading::default()
  };

  // It writes and tests in the foreground: at work, whatever its item's labels say.
  assert!(mark(db, &reworking).await.unwrap().is_empty());
  assert_eq!(free_everywhere(db, agent, item_for(92, "second", agent)).await, BUSY);

  // Its rework's close checks while its turn still names the record: the testing close keeps it at work.
  let closing = Reading {
    on_deployment: ["job-61".to_owned()].into(),
    awaiting_deployment: Reading::awaiting(&closes_at(91, "testing")),
    ..Reading::default()
  };

  assert!(mark(db, &closing).await.unwrap().is_empty());
  assert_eq!(free_everywhere(db, agent, item_for(92, "second", agent)).await, BUSY);

  // The rework merged and its turn waits on the deploy tree's record alone: the agent is free.
  let waiting = Reading {
    on_deployment: ["job-61".to_owned()].into(),
    awaiting_deployment: merged,
    ..Reading::default()
  };

  assert_eq!(mark(db, &waiting).await.unwrap(), vec![61]);
  assert_eq!(free_everywhere(db, agent, item_for(92, "second", agent)).await, FREE);

  // Back under review the mark goes, and the agent stays free.
  scratch.run(r#"UPDATE "jobs" SET "state" = 'reviewing' WHERE "id" = 61"#, vec![]).await;
  assert_eq!(mark(db, &waiting).await.unwrap(), vec![61]);
  assert_eq!(free_everywhere(db, agent, item_for(92, "second", agent)).await, FREE);
}

#[test]
fn a_repository_s_checkout_goes_by_the_name_its_declaration_gives() {
  let home = tempfile::tempdir().unwrap();
  let declared = home.path().join("declared");
  let plain = home.path().join("plain");

  std::fs::create_dir_all(&declared).unwrap();
  std::fs::create_dir_all(&plain).unwrap();
  std::fs::write(declared.join("testbed.toml"), "name = \"drive\"\n").unwrap();

  let checkouts = checkouts_by_name([("drive-row", declared.as_path()), ("web", plain.as_path())]);

  assert_eq!(checkouts.keys().collect::<Vec<_>>(), ["drive", "web"]);
}
