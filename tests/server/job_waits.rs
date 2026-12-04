//! What a job under way waits on, told as one kind and its facts and never as a sentence (docs/api.md,
//! 「assignments and jobs」, 「item states」): the six waits written before a turn goes out, the answer a person
//! owes, and the two parts of the machine's turn, each with what it stands on, from when, how far it has come and
//! when it last wrote. A shell command younger than the span the policy names is a step of the work going on, and
//! a wait held of a place this machine cannot see is told with its kind and no facts.

use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

use agency_server::Service;
use agency_server::config::Config;
use agency_server::control::work::hold_job;
use agency_server::door::place_run::Launch;
use agency_server::job_waits::{self, Held, Hold, Job};
use agency_server::places::Ground;
use agency_server::watches::machine_turn;
use harness_providers::Machine;
use serde_json::{Value, json};

use crate::support::scratch::Scratch;

fn now() -> i64 {
  chrono::Utc::now().timestamp_millis()
}

const MINUTE: i64 = 60_000;

/// A turn's record holding one shell call open, made `ago` milliseconds before now and answered nowhere.
fn open_command(run: &str, command: &str, said: Option<&str>, ago: i64) -> Vec<Value> {
  let stamp = chrono::DateTime::from_timestamp_millis(now() - ago)
    .expect("a moment near now")
    .to_rfc3339();
  let mut input = json!({ "command": command });

  if let Some(said) = said {
    input["description"] = json!(said);
  }

  vec![json!({
    "type": "assistant",
    "timestamp": stamp,
    "message": {
      "content": [ { "type": "tool_use", "id": format!("{run}-call"), "name": "Bash", "input": input } ]
    }
  })]
}

/// A job under way, on its own run and its agent's seat, held by `held` where a hold stands on its row.
fn job(state: &str, run: &str, held: Option<Held>) -> Job {
  Job {
    state: state.to_owned(),
    run: Some(run.to_owned()),
    agent: Some("worker-01".to_owned()),
    held,
    parked: false,
    question: None,
  }
}

/// A task the agent's place launched `ago` milliseconds ago for the run `run` and still runs.
fn task(id: &str, kind: &str, said: &str, command: &str, ago: i64, run: &str) -> Launch {
  Launch {
    at: now() - ago,
    task: id.to_owned(),
    kind: kind.to_owned(),
    description: said.to_owned(),
    command: Some(command.to_owned()),
    room: None,
    agent: Some("worker-01".to_owned()),
    run: Some(run.to_owned()),
    session: None,
    transcript: None,
  }
}

#[test]
fn a_round_resting_on_its_own_work_says_each_task_and_how_far_it_has_come() {
  let run = "job-waits-rest";
  let resting = task("t1", "shell", "the suite of bmo-agency", "bmo test suite", 40 * MINUTE, run);
  let another_run = task("t2", "subagent", "another job's own work", "", MINUTE, "job-of-another");
  let wrote_at = now() - MINUTE;

  machine_turn::park(run, true);
  machine_turn::note_logs(
    run,
    BTreeMap::from([(
      "t1".to_owned(),
      machine_turn::LogFacts {
        wrote_at,
        passed: Some(2_228),
        failed: Some(0),
      },
    )]),
  );

  let waiting =
    job_waits::read(&job("running", run, None), &[resting, another_run]).expect("a resting round waits");

  assert_eq!(waiting.kind, job_waits::BACKGROUND_WORK);
  assert_eq!(waiting.resting, Some(true), "its program rests while its round waits");
  assert_eq!(waiting.waits.len(), 1, "only the tasks of its own run stand on it: {:?}", waiting.waits);
  assert_eq!(waiting.waits[0].id.as_deref(), Some("t1"));
  assert_eq!(waiting.waits[0].description.as_deref(), Some("the suite of bmo-agency"));
  assert_eq!(waiting.waits[0].command.as_deref(), Some("bmo test suite"));
  assert_eq!(waiting.waits[0].passed, Some(2_228), "how far the runner counted is told");
  assert_eq!(waiting.waits[0].failed, Some(0));
  assert_eq!(waiting.waits[0].wrote_at, Some(wrote_at), "and when its log last grew");
  assert_eq!(waiting.since, Some(waiting.waits[0].since), "the wait began with its oldest task");

  machine_turn::released(run);
}

#[test]
fn a_task_whose_runner_prints_no_counts_is_told_as_printing_none() {
  let run = "job-waits-nocounts";
  let quiet = task("t9", "shell", "a run that prints no summary", "make check", 10 * MINUTE, run);

  machine_turn::park(run, true);

  let waiting = job_waits::read(&job("running", run, None), &[quiet]).expect("a resting round waits");

  assert_eq!(
    waiting.waits[0].passed, None,
    "a runner that prints none is no run with nothing failing"
  );
  assert_eq!(waiting.waits[0].failed, None);
  assert_eq!(waiting.waits[0].wrote_at, None, "and nothing was read of a log the watch never saw");

  machine_turn::released(run);
}

#[test]
fn a_round_resting_on_a_place_this_machine_cannot_see_says_its_kind_and_no_facts() {
  let run = "job-waits-node";

  machine_turn::park(run, true);

  let waiting =
    job_waits::read(&job("running", run, None), &[]).expect("a resting round waits on something");

  assert_eq!(waiting.kind, job_waits::BACKGROUND_WORK);
  assert_eq!(waiting.since, None, "no task of it could be read here");
  assert!(waiting.waits.is_empty(), "{waiting:?}");

  machine_turn::released(run);
}

#[test]
fn a_short_shell_command_of_a_turn_is_a_step_of_the_work_and_no_wait() {
  let run = "job-waits-short";

  machine_turn::read_calls(run, &open_command(run, "git status", Some("the working tree"), 10_000), 0);

  assert!(
    job_waits::read(&job("running", run, None), &[]).is_none(),
    "a command younger than the span is no wait a person is told"
  );

  machine_turn::released(run);
}

#[test]
fn a_command_stood_past_the_span_says_what_it_runs_its_own_words_and_from_when() {
  let run = "job-waits-long";
  let began = now() - 20 * MINUTE;

  machine_turn::read_calls(
    run,
    &open_command(run, "bmo check", Some("the change's check"), 20 * MINUTE),
    0,
  );

  let waiting = job_waits::read(&job("running", run, None), &[]).expect("a long command is a wait");

  assert_eq!(waiting.kind, job_waits::COMMAND);
  assert_eq!(waiting.resting, Some(false), "its turn holds the command open itself");
  assert_eq!(waiting.waits[0].command.as_deref(), Some("bmo check"));
  assert_eq!(waiting.waits[0].description.as_deref(), Some("the change's check"));
  assert!(
    waiting.since.is_some_and(|since| (since - began).abs() < 5_000),
    "{since:?}",
    since = waiting.since
  );

  machine_turn::released(run);
}

#[test]
fn a_command_waiting_on_the_jobs_own_question_is_told_as_waiting_for_an_answer() {
  let run = "job-waits-answer";

  machine_turn::park(run, true);
  machine_turn::note_answer(run, 91, now() - 10 * MINUTE);

  let waiting = job_waits::read(&job("running", run, None), &[]).expect("a command waits on its question");

  assert_eq!(waiting.kind, job_waits::ANSWER, "whoever owes the answer is the wait, not the command");
  assert_eq!(waiting.question, Some(91));
  assert_eq!(waiting.parked, Some(false), "it holds its checkout while it waits");

  machine_turn::released(run);
}

#[test]
fn a_review_that_gave_its_checkout_up_waits_on_the_owners_word() {
  let mut review = job("reviewing", "job-waits-parked", None);

  review.parked = true;
  review.question = Some(91);

  let waiting = job_waits::read(&review, &[]).expect("a parked review waits on a word");

  assert_eq!(waiting.kind, job_waits::ANSWER);
  assert_eq!(waiting.question, Some(91));
  assert_eq!(waiting.parked, Some(true), "it gave its checkout up while it waited");
}

#[test]
fn each_hold_names_its_own_wait_and_the_one_thing_it_names() {
  let since = 400;
  let cases = [
    (job_waits::SEAT, Some("worker-01")),
    (job_waits::CHECKOUT, Some("bmo-web")),
    (job_waits::CARD, Some("arbiter")),
    (job_waits::ROAD, None),
    (job_waits::SUPPLY, None),
    (job_waits::WORK_ORDER, None),
  ];

  for (kind, named) in cases {
    let held = Held {
      kind: kind.to_owned(),
      of: named.map(str::to_owned),
      since: Some(since),
    };
    let waiting =
      job_waits::read(&job("running", "job-waits-held", Some(held)), &[]).expect("a hold is a wait");

    assert_eq!((kind, waiting.kind), (kind, kind), "each hold is told as the wait it is");
    assert_eq!(waiting.since, Some(since));
    assert_eq!(waiting.seat.as_deref(), (kind == job_waits::SEAT).then_some("worker-01"), "{kind}");
    assert_eq!(
      waiting.checkout.as_deref(),
      (kind == job_waits::CHECKOUT).then_some("bmo-web"),
      "{kind}"
    );
    assert_eq!(waiting.service.as_deref(), (kind == job_waits::CARD).then_some("arbiter"), "{kind}");
    assert!(waiting.waits.is_empty(), "a hold names no task of its own: {waiting:?}");
  }
}

#[test]
fn a_hold_naming_no_kind_that_is_known_tells_no_wait() {
  let held = Held {
    kind: "something-new".to_owned(),
    of: None,
    since: Some(400),
  };

  assert_eq!(
    job_waits::read(&job("running", "job-waits-unknown", Some(held)), &[]).map(|w| w.kind),
    None
  );
}

#[test]
fn a_job_whose_turn_goes_out_and_whose_row_names_nothing_waits_on_nothing() {
  assert!(job_waits::read(&job("running", "job-waits-clear", None), &[]).is_none());
  assert!(job_waits::read(&job("reviewing", "job-waits-reviewing", None), &[]).is_none());
}

#[test]
fn a_turn_released_from_the_machine_turn_tells_no_wait_of_its_commands() {
  let run = "job-waits-released";

  machine_turn::read_calls(
    run,
    &open_command(run, "bmo check", Some("the change's check"), 20 * MINUTE),
    0,
  );
  assert_eq!(
    job_waits::read(&job("running", run, None), &[]).map(|w| w.kind),
    Some(job_waits::COMMAND)
  );

  machine_turn::released(run);

  assert!(
    job_waits::read(&job("running", run, None), &[]).is_none(),
    "its turn ended, so nothing stands"
  );
}

/// A ground over the scratch store, telling nothing anywhere: enough for a hold to be written on a row.
fn writing_ground(db: &sea_orm::DatabaseConnection, home: &std::path::Path) -> Ground {
  let variables: HashMap<String, String> = HashMap::new();
  let service = Service::new(db.clone(), Config::read(|name| variables.get(name).cloned()).unwrap());
  let env = vec![
    ("HOME".to_owned(), home.to_string_lossy().into_owned()),
    ("PATH".to_owned(), "/nowhere".to_owned()),
  ];

  Ground::new(&service, &Machine::with_env(env, home.join("data")), None)
}

#[tokio::test]
async fn a_hold_marks_the_moment_its_wait_began_and_a_wait_of_other_words_begins_again() {
  let scratch = Scratch::new().await;
  let db = scratch.db();
  let home = tempfile::tempdir().unwrap();
  let ground = Arc::new(writing_ground(db, home.path()));

  scratch
    .run(
      r#"INSERT INTO "jobs" ("id", "item_id", "lease_id", "holder_name", "assignment_id", "worker_name",
                             "state", "started_at", "prompt", "held_for", "held_kind", "wait_since",
                             "wait_told_at", "wait_raised_at")
         VALUES (24, 14, 1, 'runner', 1, 'w1', 'running', 1000, 'the work',
                 'no provider of the order has quota', 'road', 1, 5, 6)"#,
      vec![],
    )
    .await;

  // The same wait written again marks nothing afresh: the moment a screen counts from is where the wait began,
  // not where it was last told.
  hold_job(
    &ground,
    24,
    Some(Hold::bare(job_waits::ROAD, "no provider of the order has quota")),
    false,
  )
  .await;
  assert_eq!(
    scratch
      .count(
        r#"SELECT COUNT(*) FROM "jobs"
           WHERE "id" = 24 AND "wait_since" = 1 AND "wait_told_at" = 5 AND "wait_raised_at" = 6"#,
        vec![],
      )
      .await,
    1,
    "the same wait keeps the moment it began and the clocks it had reached"
  );

  // Another kind, or the same kind with other words, is another wait: its moment begins again and its notice
  // clocks begin with it, so a wait that has only just begun is not told again at once.
  hold_job(
    &ground,
    24,
    Some(Hold::naming(job_waits::SEAT, "worker-01", "it waits for worker-01")),
    false,
  )
  .await;
  assert_eq!(
    scratch
      .count(
        r#"SELECT COUNT(*) FROM "jobs"
           WHERE "id" = 24 AND "held_kind" = 'seat' AND "held_of" = 'worker-01' AND "wait_since" > 1
             AND "wait_told_at" IS NULL AND "wait_raised_at" IS NULL"#,
        vec![],
      )
      .await,
    1,
    "a new wait begins with its own moment and its own clocks"
  );

  // The wait gone: the row names nothing, so the reading says no wait and the next hold marks a fresh moment.
  hold_job(&ground, 24, None, false).await;
  assert_eq!(
    scratch
      .count(
        r#"SELECT COUNT(*) FROM "jobs"
           WHERE "id" = 24 AND "held_for" IS NULL AND "held_kind" IS NULL AND "held_of" IS NULL
             AND "wait_since" IS NULL AND "wait_told_at" IS NULL AND "wait_raised_at" IS NULL"#,
        vec![],
      )
      .await,
    1,
    "a job that waits on nothing carries no wait and no moment of one"
  );
}
