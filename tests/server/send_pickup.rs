//! A job's send picked up after agency's restart and stopped from outside is cut at once with the surface's
//! interrupt: the Escape key goes into its pane, no stop's words are typed into the program, and the send ends
//! on the interrupted marker the program writes (docs/sessions.md, 「A restart hands the session over」).

use std::io::Write as _;
use std::path::Path;
use std::process::Child;
use std::sync::Arc;
use std::time::Duration;

use crate::support::grounds::deployment;
use agency_server::door::aside;
use agency_server::door::liveness::Program as LiveProgram;
use agency_server::door::place_run::{pushed_messages, pushing_file, read_run, record_call};
use agency_server::door::resident::{AsideOutcome, RoundRest};
use agency_server::door::stall::StallChange;
use agency_server::herdr_backend::{HerdrSessions, forget_picked_up};
use agency_server::job_listener::{JobMoment, Moment};
use agency_server::lines::place::Place;
use agency_server::now_ms;
use agency_server::places::{Ground, Places};
use agency_server::queue::running::EXECUTION_CANCEL_PREFIX;
use agency_server::queue::settings;
use agency_server::run_groups::{KeptShell, kept_records};
use agency_server::run_pickup::{
  HookEnd, InFlight, OwnPane, at_start, hook_round_end, hooked_round, keep, kept, waited,
};
use agency_server::send_keys::{Claim, Settled};
use agency_server::supervisor_run::handoff::Why;
use agency_server::supervisor_run::replacement::{RoomOwed, owe_room, room_owed};
use agency_server::supervisor_run::{prompt_change, sessions};
use agency_testing::door::{answer, send_end};
use agent_host::identity::ProcessIdentity;
use agent_session::{Aside, FaultKind, SessionId, Sessions};
use harness_providers::Machine;
use policy::handoff::HANDOFF;
use serde_json::{Value, json};

use crate::support::common;
use crate::support::common::Scratch;
use crate::support::common::herdr::HerdrModel;
use crate::support::rows::supervisor;
use crate::support::shell::Shelled;

// The send's program, standing for as long as the test does and taken down with it however the test ends.
struct Program(Child);

impl Program {
  fn stand() -> Self {
    Self(std::process::Command::new("sleep").arg("300").spawn().unwrap())
  }
}

impl Program {
  fn identity(&self) -> ProcessIdentity {
    ProcessIdentity::of(self.0.id() as i32).unwrap()
  }
}

impl Drop for Program {
  fn drop(&mut self) {
    let _ = self.0.kill();
    let _ = self.0.wait();
  }
}

fn stamp(at: i64) -> String {
  chrono::DateTime::from_timestamp_millis(at).unwrap().to_rfc3339()
}

fn append(path: &Path, labels: &[Value]) {
  std::fs::create_dir_all(path.parent().unwrap()).unwrap();

  let mut file = std::fs::OpenOptions::new().create(true).append(true).open(path).unwrap();

  for label in labels {
    writeln!(file, "{label}").unwrap();
  }
}

fn handed(words: &str, at: i64) -> Value {
  json!({ "type": "user", "timestamp": stamp(at), "message": { "role": "user", "content": words } })
}

// A program stamps every line it writes, which is how a picked-up send's reading finds where it began.
fn stamped(mut line: Value) -> Value {
  line["timestamp"] = json!(stamp(now_ms()));
  line
}

#[tokio::test(flavor = "multi_thread")]
async fn a_picked_up_job_send_is_cut_with_the_surface_interrupt_and_no_stop_words() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let config = home.path().join("config");
  let cwd = home.path().join("work");
  std::fs::create_dir_all(&cwd).unwrap();
  std::fs::create_dir_all(config.join("herdr")).unwrap();

  let herdr_model = HerdrModel::stand(config.join("herdr").join("herdr.sock"));
  let (_workspace, pane) = herdr_model.workspace("the worker", json!(null), None);
  let at = |path: &Path| path.to_string_lossy().into_owned();
  let machine = Machine::with_env(
    [
      ("HOME".to_owned(), at(home.path())),
      ("PATH".to_owned(), "/usr/bin:/bin".to_owned()),
      ("XDG_CONFIG_HOME".to_owned(), at(&config)),
    ],
    home.path().join("data"),
  );
  let service = common::service(&scratch, &[]);
  let ground =
    Arc::new(Ground::new(&service, &machine, Some(herdr::Herdr::there(herdr_model.socket.clone()))));
  let place = Place::of(&ground.roots.data, "worker-1");
  let started_at = now_ms() - 1_000;
  let transcript = home.path().join("transcript.jsonl");

  append(&transcript, &[handed("the work", now_ms())]);

  let program = Program::stand();
  let identity = ProcessIdentity::of(program.0.id() as i32).unwrap();
  let send = InFlight {
    session: "worker-session".to_owned(),
    run: "job-51-1".to_owned(),
    key: None,
    agent: "worker".to_owned(),
    chat_id: None,
    ledger: None,
    job: Some(51),
    seat: None,
    handoff: None,
    started_at,
  };

  keep(scratch.db(), &send).await;
  settings::set(scratch.db(), &format!("{EXECUTION_CANCEL_PREFIX}{}", send.run), &now_ms().to_string())
    .await
    .unwrap();

  let own = OwnPane {
    execution: "execution-1".to_owned(),
    pane: Some(pane.clone()),
    transcript: transcript.clone(),
    session: send.session.clone(),
    program: Some(LiveProgram {
      pid: identity.pid,
      birth: Some(identity.birth),
    }),
    started_at,
    provider: "claude-code".to_owned(),
    model: "claude-sonnet-5".to_owned(),
    effort: None,
    role: Some("worker".to_owned()),
    line: Some("worker".to_owned()),
    cwd: Some(at(&cwd)),
  };
  let run = send.run.clone();
  let waited_ground = ground.clone();
  let clock = send.clock();
  let following = tokio::spawn(async move {
    waited(&waited_ground, &place, Some(&own), None, &send, clock).await;
  });

  let mut cut = false;

  for _ in 0..600 {
    if herdr_model.keys().iter().any(|(_, keys)| keys.iter().any(|key| key == "escape")) {
      cut = true;
      break;
    }

    tokio::time::sleep(Duration::from_millis(10)).await;
  }

  assert!(
    cut,
    "the picked-up job send is cut with the surface's interrupt: {:?}",
    herdr_model.keys()
  );
  assert!(
    herdr_model.prompts().is_empty(),
    "no stop's words are typed into the program: {:?}",
    herdr_model.prompts()
  );

  tokio::time::timeout(Duration::from_secs(10), following)
    .await
    .expect("the picked-up send ends without an interrupted marker on its transcript")
    .expect("the wait does not panic");

  assert!(
    herdr_model.prompts().is_empty(),
    "no stop's words are typed into the program: {:?}",
    herdr_model.prompts()
  );
  assert!(!kept(scratch.db(), &run).await, "the send is no longer kept in flight");
}

// A job's send picked up in the shape it has after a restart, a stop already standing over it: its hooks write
// into a place while its program stands in a pane of its own, named by an execution row marked resident, so it
// is read off the place's run, still open, and hooks.
struct PlacedJob {
  scratch: Scratch,
  _home: tempfile::TempDir,
  _program: Program,
  herdr: HerdrModel,
  pane: String,
  ground: Arc<Ground>,
  place: Place,
  send: InFlight,
}

async fn stopped_placed_job(said: impl FnOnce() -> Vec<Value>) -> PlacedJob {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let config = home.path().join("config");
  let cwd = home.path().join("work");
  std::fs::create_dir_all(&cwd).unwrap();
  std::fs::create_dir_all(config.join("herdr")).unwrap();

  let herdr_model = HerdrModel::stand(config.join("herdr").join("herdr.sock"));
  let (_workspace, pane) = herdr_model.workspace("the worker", json!(null), None);
  herdr_model.agent_status(&pane, "done");
  let at = |path: &Path| path.to_string_lossy().into_owned();
  let machine = Machine::with_env(
    [
      ("HOME".to_owned(), at(home.path())),
      ("PATH".to_owned(), "/usr/bin:/bin".to_owned()),
      ("XDG_CONFIG_HOME".to_owned(), at(&config)),
      ("BMO_DEPLOY_DIR".to_owned(), env!("CARGO_MANIFEST_DIR").to_owned()),
    ],
    home.path().join("data"),
  );
  let service = common::service(&scratch, &[]);
  let ground =
    Arc::new(Ground::new(&service, &machine, Some(herdr::Herdr::there(herdr_model.socket.clone()))));
  let place = Place::of(&ground.roots.data, "worker-1");
  let started_at = now_ms() - 1_000;
  let transcript = home.path().join("transcript.jsonl");
  let session = "worker-session".to_owned();
  let run = "job-51-1".to_owned();

  // Said only now, so no line is stamped before the send began, however long the setup above took.
  append(&transcript, &said());

  let program = Program::stand();
  let identity = ProcessIdentity::of(program.0.id() as i32).unwrap();
  std::fs::create_dir_all(&place.path).unwrap();
  std::fs::write(
    place.path.join("running.json"),
    json!({ "identity": "old", "pid": identity.pid, "birth": identity.birth, "loop": identity,
            "starts": 1, "startedAt": started_at, "paneId": pane, "recent": [] })
    .to_string(),
  )
  .unwrap();
  std::fs::write(
    place.path.join("run.json"),
    json!({ "name": run, "title": "the work", "person": false, "startedAt": started_at, "endedAt": null })
      .to_string(),
  )
  .unwrap();
  append(&place.path.join("status.jsonl"), &[json!({ "at": now_ms(), "payload": {} })]);
  append(
    &place.path.join("hooks.jsonl"),
    &[json!({ "at": now_ms(), "kind": "submit",
              "payload": { "session_id": session, "transcript_path": at(&transcript) } })],
  );

  let send = InFlight {
    session: session.clone(),
    run: run.clone(),
    key: None,
    agent: "worker-1".to_owned(),
    chat_id: None,
    ledger: None,
    job: Some(51),
    seat: None,
    handoff: None,
    started_at,
  };

  store::run(
    scratch.db(),
    r#"INSERT INTO "agent_executions" ("id", "body") VALUES ('execution-1', $1)"#,
    vec![
      json!({ "id": "execution-1", "agent": "worker-1", "provider": "claude-code",
                  "model": "claude-sonnet-5", "paneId": pane, "sessionId": session,
                  "startedAt": started_at, "resident": { "record": at(&transcript) } })
      .to_string()
      .into(),
    ],
  )
  .await
  .unwrap();
  store::run(
    scratch.db(),
    r#"INSERT INTO "run_liveness" ("execution", "run", "line", "session", "phase", "pane", "opened_at",
         "written_at") VALUES ('execution-1', $1, 'worker', $2, 'working', $3, $4, $4)"#,
    vec![run.clone().into(), session.into(), pane.clone().into(), started_at.into()],
  )
  .await
  .unwrap();

  keep(scratch.db(), &send).await;
  settings::set(scratch.db(), &format!("{EXECUTION_CANCEL_PREFIX}{}", send.run), &now_ms().to_string())
    .await
    .unwrap();

  PlacedJob {
    scratch,
    _home: home,
    _program: program,
    herdr: herdr_model,
    pane,
    ground,
    place,
    send,
  }
}

async fn waited_within_bound(job: PlacedJob) -> (Scratch, HerdrModel, String) {
  let PlacedJob {
    scratch,
    _home,
    _program,
    herdr,
    pane,
    ground,
    place,
    send,
  } = job;
  let clock = send.clock();
  let following = tokio::spawn(async move {
    waited(&ground, &place, None, None, &send, clock).await;
  });

  tokio::time::timeout(Duration::from_secs(10), following)
    .await
    .expect("the picked-up job send ends at once without waiting on the stop bound")
    .expect("the wait does not panic");

  (scratch, herdr, pane)
}

// Its transcript ends on the error a failed request wrote in the answer's place.
#[tokio::test(flavor = "multi_thread")]
async fn a_picked_up_job_send_read_off_its_place_ends_stopped_at_once() {
  let job = stopped_placed_job(|| {
    vec![
      handed("the work", now_ms()),
      json!({ "type": "assistant", "timestamp": stamp(now_ms()), "isApiErrorMessage": true,
        "message": { "id": "e", "model": "<synthetic>",
          "content": [{ "type": "text", "text": "API Error: 503 Service Unavailable" }] } }),
    ]
  })
  .await;
  let run = job.send.run.clone();
  let told = Arc::new(std::sync::Mutex::new(Vec::<(i64, Moment)>::new()));
  let taken = told.clone();

  job.ground.hooks.register::<JobMoment, _, _>(move |ask| {
    taken.lock().unwrap().push(ask);

    async { None }
  });

  let (scratch, herdr_model, pane) = waited_within_bound(job).await;

  assert!(
    herdr_model
      .keys()
      .iter()
      .any(|(target, keys)| target == &pane && keys.iter().any(|key| key == "escape")),
    "the surface's interrupt goes into the row's pane: {:?}",
    herdr_model.keys()
  );
  assert!(
    herdr_model.prompts().is_empty(),
    "no stop's words are typed into the program: {:?}",
    herdr_model.prompts()
  );
  assert!(!kept(scratch.db(), &run).await, "the send is no longer kept in flight");

  let ends: Vec<agent_session::Outcome> = told
    .lock()
    .unwrap()
    .iter()
    .filter_map(|(_, moment)| match moment {
      Moment::PickedUpEnded { end, .. } => Some(end.outcome),
      _ => None,
    })
    .collect();

  assert_eq!(ends, [agent_session::Outcome::Stopped], "the end handed back says it was stopped");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_picked_up_job_send_that_had_answered_when_its_stop_landed_hands_that_answer_back() {
  let job = stopped_placed_job(|| {
    vec![
      handed("the work", now_ms()),
      stamped(answer("Where the next run picks up.")),
      stamped(send_end()),
    ]
  })
  .await;
  let told = Arc::new(std::sync::Mutex::new(Vec::<(i64, Moment)>::new()));
  let taken = told.clone();

  job.ground.hooks.register::<JobMoment, _, _>(move |ask| {
    taken.lock().unwrap().push(ask);

    async { None }
  });
  waited_within_bound(job).await;

  let answers: Vec<Option<String>> = told
    .lock()
    .unwrap()
    .iter()
    .filter_map(|(_, moment)| match moment {
      Moment::PickedUpEnded { end, .. } => Some(end.answer.clone()),
      _ => None,
    })
    .collect();

  assert_eq!(answers, [Some("Where the next run picks up.".to_owned())]);
}

// A picked-up job send resting on Claude's weekly limit menu: the hooks report the failure, the rest rule closes
// the open run, and the send is handed back with the structured limit failure and engine kind a live job send
// carries, so the job's pipeline walks on to the next load.
#[tokio::test(flavor = "multi_thread")]
async fn a_picked_up_job_send_at_the_limit_menu_hands_back_a_limit_failure() {
  use agency_server::job_listener::{JobMoment, Moment};
  use agent_session::{EngineError, Failure, Outcome, SendEnd};

  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let config = home.path().join("config");
  let cwd = home.path().join("work");
  std::fs::create_dir_all(&cwd).unwrap();
  std::fs::create_dir_all(config.join("herdr")).unwrap();

  let herdr_model = HerdrModel::stand(config.join("herdr").join("herdr.sock"));
  let (_workspace, pane) = herdr_model.workspace("the worker", json!(null), None);
  herdr_model.agent_status(&pane, "done");
  let at = |path: &Path| path.to_string_lossy().into_owned();
  let machine = Machine::with_env(
    [
      ("HOME".to_owned(), at(home.path())),
      ("PATH".to_owned(), "/usr/bin:/bin".to_owned()),
      ("XDG_CONFIG_HOME".to_owned(), at(&config)),
      ("BMO_DEPLOY_DIR".to_owned(), env!("CARGO_MANIFEST_DIR").to_owned()),
    ],
    home.path().join("data"),
  );
  let service = common::service(&scratch, &[]);
  let ground =
    Arc::new(Ground::new(&service, &machine, Some(herdr::Herdr::there(herdr_model.socket.clone()))));
  let told = Arc::new(std::sync::Mutex::new(Vec::<(i64, Moment)>::new()));
  let taken = told.clone();
  ground.hooks.register::<JobMoment, _, _>(move |ask| {
    taken.lock().unwrap().push(ask);

    async { None }
  });
  let place = Place::of(&ground.roots.data, "worker-1");
  let started_at = now_ms() - 1_000;
  let transcript = home.path().join("transcript.jsonl");
  let session = "worker-session".to_owned();
  let run = "job-51-1".to_owned();
  let limit_words = "You've hit your weekly limit · resets Dec 21, 2am (Asia/Seoul)";

  append(
    &transcript,
    &[
      handed("the work", now_ms()),
      json!({ "type": "assistant", "timestamp": stamp(now_ms()), "isApiErrorMessage": true,
        "error": "rate_limit",
        "message": { "id": "e", "model": "<synthetic>",
          "content": [{ "type": "text", "text": format!("API Error: {limit_words}") }] } }),
    ],
  );

  let program = Program::stand();
  let identity = ProcessIdentity::of(program.0.id() as i32).unwrap();
  std::fs::create_dir_all(&place.path).unwrap();
  std::fs::write(
    place.path.join("running.json"),
    json!({ "identity": "old", "pid": identity.pid, "birth": identity.birth, "loop": identity,
            "starts": 1, "startedAt": started_at, "paneId": pane, "recent": [] })
    .to_string(),
  )
  .unwrap();
  std::fs::write(
    place.path.join("run.json"),
    json!({ "name": run, "title": "the work", "person": false, "startedAt": started_at, "endedAt": null })
      .to_string(),
  )
  .unwrap();
  append(&place.path.join("status.jsonl"), &[json!({ "at": now_ms(), "payload": {} })]);
  append(
    &place.path.join("hooks.jsonl"),
    &[
      json!({ "at": now_ms(), "kind": "submit",
              "payload": { "session_id": session, "transcript_path": at(&transcript) } }),
      json!({ "at": now_ms(), "kind": "failure",
              "payload": { "session_id": session, "transcript_path": at(&transcript),
                           "error": "rate_limit", "last_assistant_message": limit_words } }),
    ],
  );

  let send = InFlight {
    session: session.clone(),
    run: run.clone(),
    key: None,
    agent: "worker-1".to_owned(),
    chat_id: None,
    ledger: None,
    job: Some(51),
    seat: None,
    handoff: None,
    started_at,
  };

  keep(scratch.db(), &send).await;

  let clock = send.clock();
  tokio::time::timeout(Duration::from_secs(10), waited(&ground, &place, None, None, &send, clock))
    .await
    .expect("the picked-up job send ends off its place's record");

  let ends: Vec<SendEnd> = told
    .lock()
    .unwrap()
    .iter()
    .filter_map(|(_, moment)| match moment {
      Moment::PickedUpEnded { end, .. } => Some(end.as_ref().clone()),
      _ => None,
    })
    .collect();

  assert_eq!(ends.len(), 1, "the send's picked-up end is told once");
  let end = &ends[0];

  assert_eq!(end.outcome, Outcome::Failed);
  assert_eq!(
    end.failure,
    Some(Failure::Limit {
      resets_at: None,
      account: None,
      silenced: false,
      model: None,
    })
  );
  assert_eq!(
    end.engine_error,
    Some(EngineError {
      kind: Some("rate_limit".into())
    })
  );
  assert_eq!(end.ending.as_deref(), Some("errored"));
  assert!(
    agency_server::road::stopped_answering(end, "job-51").is_some(),
    "the road reads the send as stopped answering"
  );
  assert!(!kept(scratch.db(), &run).await, "the send is no longer kept in flight");
}

// The program standing at the limit menu under subagents it ran and notices it queued after them: the send ends
// once as a limit, the menu is closed with the interrupt alone, and the login it ran on rests for its model.
#[tokio::test(flavor = "multi_thread")]
async fn a_picked_up_send_standing_at_the_limit_menu_closes_it_and_rests_its_login() {
  picked_up_at_the_menu(true).await;
  picked_up_at_the_menu(false).await;
}

// The job's record as it stands: two subagents sent out, the limit met, and their notices after it.
fn the_work_ends_at_the_limit(transcript: &Path, model: &str, limit_words: &str) {
  let subagent = |id: &str| {
    json!({ "type": "assistant", "timestamp": stamp(now_ms()), "message": { "id": id, "model": model,
      "content": [{ "type": "tool_use", "id": id, "name": "Agent", "input": { "prompt": "look" } }] } })
  };
  let notice = |id: &str| {
    json!({ "type": "queue-operation", "operation": "enqueue", "timestamp": stamp(now_ms()),
      "content": format!("<task-notification>\n<task-id>{id}</task-id>\n<status>completed</status>\n</task-notification>") })
  };

  append(
    transcript,
    &[
      handed("the work", now_ms()),
      subagent("toolu_1"),
      subagent("toolu_2"),
      json!({ "type": "assistant", "timestamp": stamp(now_ms()), "isApiErrorMessage": true,
        "error": "rate_limit",
        "message": { "id": "e", "model": "<synthetic>",
          "content": [{ "type": "text", "text": format!("API Error: {limit_words}") }] } }),
      json!({ "type": "system", "subtype": "turn_duration", "timestamp": stamp(now_ms()) }),
      notice("a1"),
      notice("a2"),
    ],
  );
}

async fn the_end_is_the_login_s_limit(
  told: &std::sync::Mutex<Vec<(i64, agency_server::job_listener::Moment)>>,
  herdr_model: &HerdrModel,
  ground: &Ground,
  pane: &str,
  model: &str,
  failure_hook: bool,
) {
  use agency_server::control::claude_accounts::{Judging, accounts, reopens_at};
  use agency_server::job_listener::Moment;
  use agent_session::{Failure, SendEnd};

  let scratch_db = &ground.db;
  let ends: Vec<SendEnd> = told
    .lock()
    .unwrap()
    .iter()
    .filter_map(|(_, moment)| match moment {
      Moment::PickedUpEnded { end, .. } => Some(end.as_ref().clone()),
      _ => None,
    })
    .collect();

  assert_eq!(ends.len(), 1, "the send's picked-up end is told once");
  assert!(
    matches!(&ends[0].failure, Some(Failure::Limit { account: Some(account), .. }) if account == "met"),
    "the send ends as that login's limit: {:?}",
    ends[0].failure
  );
  assert_eq!(
    herdr_model.keys(),
    vec![(pane.to_owned(), vec!["escape".to_owned()])],
    "the menu is closed with the interrupt and nothing else is typed"
  );
  assert!(herdr_model.prompts().is_empty(), "no words go into the menu");

  let held = accounts(scratch_db).await.unwrap();

  assert!(
    reopens_at(Judging::of(ground), &held, Some(model)).await.unwrap().is_some(),
    "the login is closed to the model"
  );

  let slot = usage_windows::Slot {
    mode: "claude-code",
    account: "met",
  };
  let kept = ground.windows.read(slot).await.unwrap().windows;

  assert_eq!(
    kept
      .iter()
      .map(|kept| (kept.window.name.as_str(), kept.window.utilization))
      .collect::<Vec<_>>(),
    if failure_hook { vec![("seven_day", 1.0)] } else { vec![] },
    "a token account's windows are kept as the send is handed back"
  );
}

async fn picked_up_at_the_menu(failure_hook: bool) {
  use agency_server::control::claude_accounts::accounts;
  use agency_server::job_listener::{JobMoment, Moment};

  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let config = home.path().join("config");
  let login_home = home.path().join("login");
  std::fs::create_dir_all(config.join("herdr")).unwrap();

  let herdr_model = HerdrModel::stand(config.join("herdr").join("herdr.sock"));
  let (_workspace, pane) = herdr_model.workspace("the worker", json!(null), None);
  herdr_model.agent_status(&pane, "blocked");
  let at = |path: &Path| path.to_string_lossy().into_owned();
  let machine = Machine::with_env(
    [
      ("HOME".to_owned(), at(home.path())),
      ("PATH".to_owned(), "/usr/bin:/bin".to_owned()),
      ("XDG_CONFIG_HOME".to_owned(), at(&config)),
      ("BMO_DEPLOY_DIR".to_owned(), env!("CARGO_MANIFEST_DIR").to_owned()),
    ],
    home.path().join("data"),
  );
  let service = common::service(&scratch, &[]);
  let ground =
    Arc::new(Ground::new(&service, &machine, Some(herdr::Herdr::there(herdr_model.socket.clone()))));
  let told = Arc::new(std::sync::Mutex::new(Vec::<(i64, Moment)>::new()));
  let taken = told.clone();
  ground.hooks.register::<JobMoment, _, _>(move |ask| {
    taken.lock().unwrap().push(ask);

    async { None }
  });
  scratch.run(r#"DELETE FROM "claude_accounts""#, vec![]).await;
  scratch
    .run(
      r#"INSERT INTO "claude_accounts" ("id", "name", "place", "enabled", "credential_kind", "credential_path", "added_at")
         VALUES ('met', 'met', 1, 1, 'directory', $1, 0)"#,
      vec![at(&login_home).into()],
    )
    .await;

  // One of the two runs on a login that ended, carried by the account's token for the work nodes.

  if failure_hook {
    scratch.run(r#"UPDATE "claude_accounts" SET "needs_login_at" = 1"#, vec![]).await;

    let file = accounts(scratch.db()).await.unwrap()[0].node_token_file(&ground.roots.data).unwrap();

    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(file, "node-token").unwrap();
  }

  let place = Place::of(&ground.roots.data, "worker-1");
  let started_at = now_ms() - 1_000;
  let transcript = home.path().join("transcript.jsonl");
  let session = "worker-session".to_owned();
  let run = "job-51-1".to_owned();
  let model = "claude-sonnet-5";
  let limit_words = "You've hit your weekly limit · resets 2am (Asia/Seoul)";

  the_work_ends_at_the_limit(&transcript, model, limit_words);

  let program = Program::stand();
  let identity = ProcessIdentity::of(program.0.id() as i32).unwrap();
  std::fs::create_dir_all(&place.path).unwrap();
  std::fs::write(
    place.path.join("running.json"),
    json!({ "identity": "old", "pid": identity.pid, "birth": identity.birth, "loop": identity,
            "starts": 1, "startedAt": started_at, "paneId": pane, "recent": [] })
    .to_string(),
  )
  .unwrap();
  std::fs::write(
    place.path.join("run.json"),
    json!({ "name": run, "title": "the work", "person": false, "startedAt": started_at, "endedAt": null })
      .to_string(),
  )
  .unwrap();
  append(
    &place.path.join("status.jsonl"),
    &[json!({ "at": now_ms(), "login": { "configDir": at(&login_home), "token": null },
              "payload": { "rate_limits": { "seven_day": { "used_percentage": 100 } } } })],
  );
  append(
    &place.path.join("hooks.jsonl"),
    &[json!({ "at": now_ms(), "kind": "submit",
              "payload": { "session_id": session, "transcript_path": at(&transcript) } })],
  );

  if failure_hook {
    append(
      &place.path.join("hooks.jsonl"),
      &[json!({ "at": now_ms(), "kind": "failure",
                "payload": { "session_id": session, "transcript_path": at(&transcript),
                             "error": "rate_limit", "last_assistant_message": limit_words } })],
    );
  }

  let send = InFlight {
    session: session.clone(),
    run: run.clone(),
    key: None,
    agent: "worker-1".to_owned(),
    chat_id: None,
    ledger: None,
    job: Some(51),
    seat: None,
    handoff: None,
    started_at,
  };

  scratch
    .run(
      r#"INSERT INTO "agent_executions" ("id", "body") VALUES ('execution-1', $1)"#,
      vec![
        json!({ "id": "execution-1", "agent": "worker-1", "provider": "claude-code", "model": model,
                "paneId": pane, "sessionId": session, "startedAt": started_at,
                "inboxSend": { "name": run } })
        .to_string()
        .into(),
      ],
    )
    .await;
  keep(scratch.db(), &send).await;

  let clock = send.clock();
  tokio::time::timeout(Duration::from_secs(10), waited(&ground, &place, None, None, &send, clock))
    .await
    .expect("the picked-up job send ends at the menu");

  the_end_is_the_login_s_limit(&told, &herdr_model, &ground, &pane, model, failure_hook).await;
}

// A word put into a picked-up send just before its turn ends: the stop hook run before the program has written
// the word down closes nothing, and the mark goes once the record holds it.
#[tokio::test(flavor = "multi_thread")]
async fn a_word_put_into_a_picked_up_send_holds_its_run_open_until_the_record_holds_it() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let config = home.path().join("config");
  std::fs::create_dir_all(config.join("herdr")).unwrap();

  let herdr_model = HerdrModel::stand(config.join("herdr").join("herdr.sock"));
  let (_workspace, pane) = herdr_model.workspace("the worker", json!(null), None);
  herdr_model.agent_status(&pane, "working");
  let at = |path: &Path| path.to_string_lossy().into_owned();
  let machine = Machine::with_env(
    [
      ("HOME".to_owned(), at(home.path())),
      ("PATH".to_owned(), "/usr/bin:/bin".to_owned()),
      ("XDG_CONFIG_HOME".to_owned(), at(&config)),
      ("BMO_DEPLOY_DIR".to_owned(), env!("CARGO_MANIFEST_DIR").to_owned()),
    ],
    home.path().join("data"),
  );
  let service = common::service(&scratch, &[]);
  let ground =
    Arc::new(Ground::new(&service, &machine, Some(herdr::Herdr::there(herdr_model.socket.clone()))));
  let place = Place::of(&ground.roots.data, "worker-1");
  let started_at = now_ms() - 1_000;
  let transcript = home.path().join("transcript.jsonl");
  let session = "worker-session".to_owned();
  let run = "job-52-1".to_owned();
  let hook = json!({ "session_id": session, "transcript_path": at(&transcript) });

  append(&transcript, &[handed("the work", now_ms())]);

  let program = Program::stand();
  let identity = ProcessIdentity::of(program.0.id() as i32).unwrap();
  std::fs::create_dir_all(&place.path).unwrap();
  std::fs::write(
    place.path.join("running.json"),
    json!({ "identity": "old", "pid": identity.pid, "birth": identity.birth, "loop": identity,
            "starts": 1, "startedAt": started_at, "paneId": pane, "recent": [] })
    .to_string(),
  )
  .unwrap();
  std::fs::write(
    place.path.join("run.json"),
    json!({ "name": run, "title": "the work", "person": false, "startedAt": started_at, "endedAt": null })
      .to_string(),
  )
  .unwrap();
  append(&place.path.join("status.jsonl"), &[json!({ "at": now_ms(), "payload": {} })]);
  record_call(&place.path, "submit", &hook, now_ms(), false, None).unwrap();

  let send = InFlight {
    session,
    run: run.clone(),
    key: None,
    agent: "worker-1".to_owned(),
    chat_id: None,
    ledger: None,
    job: Some(52),
    seat: None,
    handoff: None,
    started_at,
  };

  keep(scratch.db(), &send).await;

  let waited_ground = ground.clone();
  let waited_place = Place::of(&ground.roots.data, "worker-1");
  let clock = send.clock();
  let following = tokio::spawn(async move {
    waited(&waited_ground, &waited_place, None, None, &send, clock).await;
  });
  comes_to("the picked-up send listens for words", || aside::listens(&run)).await;

  let offer = aside::offer(&run, "one more thing", vec![31, 32], false).expect("the send listens");

  comes_to("the words are put into the program", || !herdr_model.prompts().is_empty()).await;
  assert_eq!(
    pushed_messages(&place.path, &run),
    vec![31, 32],
    "the numbers are noted as the word goes in"
  );
  record_call(&place.path, "stop", &hook, now_ms(), false, None).unwrap();
  assert_eq!(read_run(&place.path).unwrap().ended_at, None, "the word is on its way");

  append(
    &transcript,
    &[
      json!({ "type": "system", "subtype": "turn_duration", "timestamp": stamp(now_ms()) }),
      json!({ "type": "queue-operation", "operation": "enqueue", "content": "one more thing",
              "timestamp": stamp(now_ms()) }),
    ],
  );
  assert_eq!(offer.answer.await.unwrap(), AsideOutcome::Delivered);
  assert!(!pushing_file(&place.path).exists(), "the record holds the word");
  assert_eq!(aside::unread(&run), vec![31, 32], "the word stands queued");

  append(
    &transcript,
    &[
      json!({ "type": "queue-operation", "operation": "dequeue", "timestamp": stamp(now_ms()) }),
      handed("one more thing", now_ms()),
      json!({ "type": "system", "subtype": "turn_duration", "timestamp": stamp(now_ms()) }),
    ],
  );
  assert_eq!(aside::unread(&run), Vec::<i64>::new(), "the program took it off its queue");
  herdr_model.agent_status(&pane, "done");
  record_call(&place.path, "stop", &hook, now_ms(), false, None).unwrap();

  tokio::time::timeout(Duration::from_secs(10), following)
    .await
    .expect("the picked-up send ends off its place's record")
    .expect("the wait does not panic");
  assert!(!kept(scratch.db(), &run).await, "the send is no longer kept in flight");
}

// A chat send adopted at the start takes the words pushed into its session, its program working or resting
// with its turn never ended, until its end is handed back.
const CHAT_SESSION: &str = "chat-agent@-5";

// A round of a room's session standing in its pane, kept in flight as agency's restart finds it.
struct PickedUpChat {
  ground: Arc<Ground>,
  sessions: HerdrSessions,
  place: Place,
  transcript: std::path::PathBuf,
  herdr_model: HerdrModel,
  pane: String,
  run: String,
  hook: Value,
  scratch: Scratch,
  _program: Program,
  _home: tempfile::TempDir,
}

async fn picked_up_chat(status: &str) -> PickedUpChat {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let config = home.path().join("config");
  std::fs::create_dir_all(config.join("herdr")).unwrap();

  let herdr_model = HerdrModel::stand(config.join("herdr").join("herdr.sock"));
  let (_workspace, pane) = herdr_model.workspace("the supervisor", json!(null), None);
  herdr_model.agent_status(&pane, status);
  let at = |path: &Path| path.to_string_lossy().into_owned();
  let machine = Machine::with_env(
    [
      ("HOME".to_owned(), at(home.path())),
      ("PATH".to_owned(), "/usr/bin:/bin".to_owned()),
      ("XDG_CONFIG_HOME".to_owned(), at(&config)),
      ("BMO_DEPLOY_DIR".to_owned(), env!("CARGO_MANIFEST_DIR").to_owned()),
    ],
    home.path().join("data"),
  );

  store::seed::settle(scratch.db(), &deployment(&machine)).await.unwrap();
  supervisor(scratch.db(), "chat-agent", &[("session_scope", "room".into())]).await;

  let service = common::service(&scratch, &[]);
  let places = Places::new(
    Ground::new(&service, &machine, Some(herdr::Herdr::there(herdr_model.socket.clone()))),
    Arc::default(),
  );
  let ground = places.ground.clone();
  let sessions = HerdrSessions::new(places);
  let place = Place::of(&ground.roots.data, "chat-agent");
  let started_at = now_ms() - 1_000;
  let transcript = home.path().join("transcript.jsonl");
  let run = format!("chat:-5:{status}");
  let hook = json!({ "session_id": "harness", "transcript_path": at(&transcript) });

  append(&transcript, &[handed("the round", now_ms())]);

  let program = Program::stand();
  let identity = program.identity();
  std::fs::create_dir_all(&place.path).unwrap();
  std::fs::write(
    place.path.join("running.json"),
    json!({ "identity": "old", "pid": identity.pid, "birth": identity.birth, "loop": identity,
            "starts": 1, "startedAt": started_at, "paneId": pane, "recent": [] })
    .to_string(),
  )
  .unwrap();
  std::fs::write(
    place.path.join("run.json"),
    json!({ "name": run, "title": "a round", "person": false, "startedAt": started_at, "endedAt": null })
      .to_string(),
  )
  .unwrap();
  append(&place.path.join("status.jsonl"), &[json!({ "at": now_ms(), "payload": {} })]);
  record_call(&place.path, "submit", &hook, now_ms(), false, None).unwrap();

  keep(
    scratch.db(),
    &InFlight {
      session: CHAT_SESSION.to_owned(),
      run: run.clone(),
      key: None,
      agent: "chat-agent".to_owned(),
      chat_id: Some(-5),
      ledger: None,
      job: None,
      seat: None,
      handoff: None,
      started_at,
    },
  )
  .await;

  PickedUpChat {
    ground,
    sessions,
    place,
    transcript,
    herdr_model,
    pane,
    run,
    hook,
    scratch,
    _program: program,
    _home: home,
  }
}

#[tokio::test(flavor = "multi_thread")]
async fn words_pushed_into_a_picked_up_chat_session_reach_its_send() {
  for status in ["working", "done"] {
    let PickedUpChat {
      ground,
      sessions,
      place,
      transcript,
      herdr_model,
      pane,
      run,
      hook,
      scratch: _scratch,
      _program,
      _home,
    } = picked_up_chat(status).await;
    let session = SessionId(CHAT_SESSION.into());

    assert_eq!(at_start(&ground).await.unwrap(), 1);
    comes_to("the picked-up send listens for words", || aside::listens(&run)).await;
    // The end of another send of the session leaves this one's run in place.
    forget_picked_up(&ground, &session, "chat:-5:another");

    let (answered, ()) = tokio::time::timeout(Duration::from_secs(10), async {
      tokio::join!(sessions.push(&session, "one more thing", &[], &[31], false), async {
        comes_to("the words are put into the program", || !herdr_model.prompts().is_empty()).await;
        append(
          &transcript,
          &[
            json!({ "type": "system", "subtype": "turn_duration", "timestamp": stamp(now_ms()) }),
            json!({ "type": "queue-operation", "operation": "enqueue", "content": "one more thing",
                    "timestamp": stamp(now_ms()) }),
          ],
        );
      })
    })
    .await
    .expect("the words are answered");

    assert_eq!(answered.unwrap(), Aside::Delivered, "{status}");

    append(
      &transcript,
      &[
        json!({ "type": "queue-operation", "operation": "dequeue", "timestamp": stamp(now_ms()) }),
        handed("one more thing", now_ms()),
        json!({ "type": "system", "subtype": "turn_duration", "timestamp": stamp(now_ms()) }),
      ],
    );
    herdr_model.agent_status(&pane, "done");
    record_call(&place.path, "stop", &hook, now_ms(), false, None).unwrap();
    comes_to("the send's end is handed back", || {
      ground.outputs.read(&session).is_some_and(|output| !output.running)
    })
    .await;
    assert!(ground.picked_up.lock().unwrap().is_empty(), "{status}");

    let refused = sessions.push(&session, "after the end", &[], &[], false).await.unwrap_err();

    assert_eq!(refused.kind, FaultKind::RunEnded, "{status}: {refused}");
  }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_picked_up_send_that_compacted_its_session_has_its_moved_prompt_told_again() {
  let chat = picked_up_chat("done").await;
  let db = chat.scratch.db();

  prompt_change::keep_opened(db, "chat-agent", CHAT_SESSION, "harness", "the opening prompt")
    .await
    .unwrap();
  chat
    .scratch
    .run(
      r#"INSERT INTO "room_sessions" ("agent", "chat_id", "generation", "opened_at", "system_hash")
         VALUES ('chat-agent', -5, 1, 1, 'told')"#,
      vec![],
    )
    .await;
  append(
    &chat.transcript,
    &[
      stamped(json!({ "type": "system", "subtype": "compact_boundary" })),
      stamped(
        json!({ "type": "user", "isCompactSummary": true, "message": { "role": "user", "content": "a summary" } }),
      ),
      said("a", "done"),
      stamped(json!({ "type": "system", "subtype": "turn_duration" })),
    ],
  );
  record_call(&chat.place.path, "stop", &chat.hook, now_ms(), false, None).unwrap();

  assert_eq!(at_start(&chat.ground).await.unwrap(), 1);
  comes_to("the send's end is handed back", || {
    chat
      .ground
      .outputs
      .read(&SessionId(CHAT_SESSION.into()))
      .is_some_and(|output| !output.running)
  })
  .await;

  let room = sessions::session(db, "chat-agent", -5).await.unwrap().unwrap();

  assert_eq!(room.system_hash, None);
}

// The role session the sends on a node are held under, and the place that session's id names.
const ROLE_SESSION: &str = "worker-1@run:1";

fn node_place(ground: &Ground) -> Place {
  Place::of(
    &ground.roots.data,
    &agency_server::apart_places::place_name(&SessionId(ROLE_SESSION.to_owned())),
  )
}

// A send of no job whose place stands on a node, its program in a pane of the node's herdr while this machine's
// herdr has a pane under the same number.
struct OnNode {
  ground: Arc<Ground>,
  send: InFlight,
  transcript: std::path::PathBuf,
  pane: String,
  own_herdr: HerdrModel,
  node_herdr: HerdrModel,
  _program: Program,
  _scratch: Scratch,
  _home: tempfile::TempDir,
}

async fn on_a_node(run: &str, records: &[Value], node_status: &str) -> OnNode {
  on_a_node_begun(run, records, node_status, 60_000).await
}

// The same, the send begun `ago` before now and held under a role session's id.
async fn on_a_node_begun(run: &str, records: &[Value], node_status: &str, ago: i64) -> OnNode {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let config = home.path().join("config");
  let data = home.path().join("data");
  std::fs::create_dir_all(config.join("herdr")).unwrap();
  std::fs::create_dir_all(data.join("nodes").join("pc")).unwrap();

  let own_herdr = HerdrModel::stand(config.join("herdr").join("herdr.sock"));
  let node_herdr = HerdrModel::stand(data.join("nodes").join("pc").join("herdr.sock"));
  let (_workspace, pane) = node_herdr.workspace("the role", json!(null), None);
  let (_workspace, own_pane) = own_herdr.workspace("another agent", json!(null), None);

  assert_eq!(pane, own_pane, "both herdrs number their panes alike");
  node_herdr.agent_status(&pane, node_status);
  own_herdr.agent_status(&own_pane, "working");

  let at = |path: &Path| path.to_string_lossy().into_owned();
  let machine = Machine::with_env(
    [
      ("HOME".to_owned(), at(home.path())),
      ("PATH".to_owned(), "/usr/bin:/bin".to_owned()),
      ("XDG_CONFIG_HOME".to_owned(), at(&config)),
      ("BMO_DEPLOY_DIR".to_owned(), env!("CARGO_MANIFEST_DIR").to_owned()),
    ],
    data,
  );
  let service = common::service(&scratch, &[]);
  let ground =
    Arc::new(Ground::new(&service, &machine, Some(herdr::Herdr::there(own_herdr.socket.clone()))));
  let place = node_place(&ground);
  // Before the records' stamps, which are taken ahead of the store's making.
  let started_at = now_ms() - ago;
  let transcript = home.path().join("transcript.jsonl");
  let program = Program::stand();
  let identity = program.identity();

  append(&transcript, records);
  std::fs::create_dir_all(&place.path).unwrap();
  agency_server::watches::links::mark_place_node(&place.path, Some("pc")).unwrap();
  std::fs::write(
    place.path.join("running.json"),
    json!({ "identity": "old", "pid": identity.pid, "birth": identity.birth, "loop": identity,
            "starts": 1, "startedAt": started_at, "paneId": pane, "recent": [] })
    .to_string(),
  )
  .unwrap();
  std::fs::write(
    place.path.join("run.json"),
    json!({ "name": run, "title": "the work", "person": false, "startedAt": started_at, "endedAt": null })
      .to_string(),
  )
  .unwrap();
  append(&place.path.join("status.jsonl"), &[json!({ "at": now_ms(), "payload": {} })]);

  let hook = json!({ "session_id": "worker-session", "transcript_path": at(&transcript) });

  record_call(&place.path, "submit", &hook, now_ms(), false, None).unwrap();

  let send = InFlight {
    session: ROLE_SESSION.to_owned(),
    run: run.to_owned(),
    key: Some("turn-1".to_owned()),
    agent: "worker-1".to_owned(),
    chat_id: None,
    ledger: None,
    job: None,
    seat: None,
    handoff: None,
    started_at,
  };

  keep(scratch.db(), &send).await;

  OnNode {
    ground,
    send,
    transcript,
    pane,
    own_herdr,
    node_herdr,
    _program: program,
    _scratch: scratch,
    _home: home,
  }
}

fn said(id: &str, text: &str) -> Value {
  json!({ "type": "assistant", "timestamp": stamp(now_ms()),
    "message": { "id": id, "model": "claude-sonnet-5", "content": [{ "type": "text", "text": text }] } })
}

// The send's stop hook never arrived, so its place's run stands open over a record that ended, and an idle
// compaction followed.
#[tokio::test(flavor = "multi_thread")]
async fn a_picked_up_send_on_a_node_whose_end_was_never_heard_is_handed_back_with_all_it_wrote() {
  let system =
    |subtype: &str| json!({ "type": "system", "subtype": subtype, "timestamp": stamp(now_ms()) });
  let records = [
    handed("the work", now_ms()),
    said("a", "the long answer"),
    json!({ "type": "user", "isMeta": true, "timestamp": stamp(now_ms()),
      "message": { "role": "user", "content": "the hook's words" } }),
    said("b", "one line after it"),
    system("turn_duration"),
    system("compact_boundary"),
    json!({ "type": "user", "isCompactSummary": true, "timestamp": stamp(now_ms()),
      "message": { "role": "user", "content": "a summary" } }),
    json!({ "type": "attachment", "timestamp": stamp(now_ms()) }),
  ];
  let on = on_a_node("role:1", &records, "done").await;
  let session = SessionId(on.send.session.clone());

  assert_eq!(at_start(&on.ground).await.unwrap(), 1);

  let ended = tokio::time::timeout(Duration::from_secs(20), async {
    match on.ground.send_keys.claim(&on.ground.db, &session.0, "turn-1").await {
      Claim::Standing(waiting) | Claim::New(waiting) => match waiting.settled().await {
        Some(Settled::Ended(end)) => end,
        other => panic!("the send ended: {other:?}"),
      },
      Claim::Kept(end) => end,
    }
  })
  .await
  .expect("the send's end is handed back");

  assert_eq!(ended.end.answer.as_deref(), Some("one line after it"), "{:?}", ended.end);
  assert_eq!(on.ground.outputs.read(&session).unwrap().text, "the long answer\n\none line after it");
  assert!(on.own_herdr.prompts().is_empty() && on.own_herdr.keys().is_empty());
}

// The end a repeat of the send is answered with, once the pickup hands it back.
async fn handed_back(on: &OnNode) -> agent_session::SendEnd {
  let ended = tokio::time::timeout(Duration::from_secs(20), async {
    match on.ground.send_keys.claim(&on.ground.db, &on.send.session, "turn-1").await {
      Claim::Standing(waiting) | Claim::New(waiting) => match waiting.settled().await {
        Some(Settled::Ended(end)) => end,
        other => panic!("the send ended: {other:?}"),
      },
      Claim::Kept(end) => end,
    }
  })
  .await
  .expect("the send's end is handed back");

  ended.end.clone()
}

const HOUR: i64 = 60 * 60 * 1_000;

fn escaped(herdr: &HerdrModel) -> bool {
  herdr.keys().iter().any(|(_, keys)| keys.iter().any(|key| key == "escape"))
}

#[tokio::test(flavor = "multi_thread")]
async fn a_picked_up_role_send_that_stood_still_past_its_span_ends_stalled() {
  let at = now_ms() - 2 * HOUR;
  let records = [
    handed("the work", at),
    json!({ "type": "assistant", "timestamp": stamp(at),
      "message": { "id": "a", "model": "claude-sonnet-5", "content": [{ "type": "text", "text": "looking" }] } }),
  ];
  let on = on_a_node_begun("role:3", &records, "working", 6 * HOUR).await;

  // The row the send's door opened, which names the pane its program is interrupted in.
  store::run(
    &on.ground.db,
    r#"INSERT INTO "agent_executions" ("id", "body") VALUES ('execution-3', $1)"#,
    vec![
      json!({ "id": "execution-3", "paneId": on.pane, "inboxSend": { "name": on.send.run } })
        .to_string()
        .into(),
    ],
  )
  .await
  .unwrap();

  assert_eq!(at_start(&on.ground).await.unwrap(), 1);

  let end = handed_back(&on).await;

  assert_eq!((end.ending.as_deref(), end.answer), (Some("stalled"), None));
  assert!(escaped(&on.node_herdr));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_picked_up_role_send_that_stands_still_after_a_finished_answer_is_handed_back_with_it() {
  let at = now_ms() - 2 * HOUR;
  let records = [
    handed("the work", at),
    json!({ "type": "assistant", "timestamp": stamp(at),
      "message": { "id": "a", "model": "claude-sonnet-5", "content": [{ "type": "text", "text": "found it" }] } }),
    json!({ "type": "system", "subtype": "turn_duration", "timestamp": stamp(at) }),
  ];
  // Read as working, so no rest rule of the round ends it.
  let on = on_a_node_begun("role:4", &records, "working", 6 * HOUR).await;

  assert_eq!(at_start(&on.ground).await.unwrap(), 1);

  let end = handed_back(&on).await;

  assert_eq!(end.answer.as_deref(), Some("found it"), "{end:?}");
}

// The answer is written and the pane still reads working when the node says the program is no more.
#[tokio::test(flavor = "multi_thread")]
async fn a_picked_up_send_whose_program_left_its_node_after_answering_is_handed_back_with_the_answer() {
  let records = [
    handed("the work", now_ms()),
    said("a", "found it"),
    json!({ "type": "system", "subtype": "turn_duration", "timestamp": stamp(now_ms()) }),
  ];
  let on = on_a_node("role:7", &records, "working").await;

  std::fs::write(
    node_place(&on.ground).path.join("node-alive.json"),
    json!({ "at": now_ms(), "alive": [] }).to_string(),
  )
  .unwrap();

  assert_eq!(at_start(&on.ground).await.unwrap(), 1);

  let end = handed_back(&on).await;

  assert_eq!(end.answer.as_deref(), Some("found it"), "{end:?}");
}

// The node's program reported its end and none of its record came back.
#[tokio::test(flavor = "multi_thread")]
async fn a_send_on_a_node_whose_record_never_comes_is_over_once_its_stop_has_stood() {
  let on = on_a_node("role:8", &[], "done").await;
  let place = node_place(&on.ground);
  // Looks this far apart make the bound three of them.
  let every = Duration::from_secs(10);
  let looks = |rest: &mut RoundRest| {
    let round = hooked_round(&place, &on.send);

    hook_round_end(&place, &on.send, round.as_ref(), true, rest, every)
  };
  let mut rest = RoundRest::default();

  for _ in 0..5 {
    assert_eq!(looks(&mut rest), None, "no stop has come");
  }

  // The hook keeps the run open, as it does for a node whose record is behind.
  record_call(&place.path, "stop", &json!({}), now_ms(), true, None).unwrap();

  assert_eq!(looks(&mut rest), None);
  assert_eq!(looks(&mut rest), None);
  assert!(matches!(looks(&mut rest), Some(HookEnd::Round(_))));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_picked_up_role_send_that_moves_goes_on_past_the_bound_of_an_adopted_send() {
  let records = [handed("the work", now_ms())];
  let on = on_a_node_begun("role:5", &records, "working", 6 * HOUR).await;

  assert_eq!(at_start(&on.ground).await.unwrap(), 1);

  comes_to("the send is looked at", || on.node_herdr.asked("agent.list") >= 5).await;

  assert!(kept(&on.ground.db, &on.send.run).await, "the send goes on");
  assert!(!escaped(&on.node_herdr));
}

// The record says nothing while a subagent works, and its own record is read only from the pickup on.
#[tokio::test(flavor = "multi_thread")]
async fn a_picked_up_role_send_with_a_subagent_still_going_is_not_ended_on_its_old_record() {
  let at = now_ms() - 2 * HOUR;
  let records = [
    handed("the work", at),
    json!({ "type": "assistant", "timestamp": stamp(at), "message": { "id": "a", "content": [
      { "type": "tool_use", "id": "toolu_a", "name": "Agent", "input": {} }] } }),
    json!({ "type": "user", "timestamp": stamp(at), "message": { "content": [
      { "type": "tool_result", "tool_use_id": "toolu_a",
        "content": "Async agent launched successfully.\nagentId: a1" }] } }),
  ];
  let on = on_a_node_begun("role:6", &records, "working", 6 * HOUR).await;

  assert_eq!(at_start(&on.ground).await.unwrap(), 1);

  comes_to("the send is looked at", || on.node_herdr.asked("agent.list") >= 5).await;

  assert!(kept(&on.ground.db, &on.send.run).await, "the send goes on");
  assert!(!escaped(&on.node_herdr));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_stop_of_a_picked_up_send_on_a_node_reaches_the_node_s_pane_alone() {
  let on = on_a_node("role:2", &[handed("the work", now_ms())], "working").await;

  settings::set(
    &on.ground.db,
    &format!("{EXECUTION_CANCEL_PREFIX}{}", on.send.run),
    &now_ms().to_string(),
  )
  .await
  .unwrap();

  let own = OwnPane {
    execution: "execution-1".to_owned(),
    pane: Some(on.pane.clone()),
    transcript: on.transcript.clone(),
    session: on.send.session.clone(),
    program: None,
    started_at: on.send.started_at,
    provider: "claude-code".to_owned(),
    model: "claude-sonnet-5".to_owned(),
    effort: None,
    role: None,
    line: None,
    cwd: None,
  };
  let (ground, send) = (on.ground.clone(), on.send.clone());
  let place = node_place(&on.ground);
  let following = tokio::spawn(async move {
    waited(&ground, &place, None, Some(&own), &send, send.clock()).await;
  });

  comes_to("the stop reaches the node's pane", || !on.node_herdr.prompts().is_empty()).await;
  following.abort();
  let _ = following.await;

  assert!(on.own_herdr.prompts().is_empty(), "{:?}", on.own_herdr.prompts());
  assert!(on.own_herdr.keys().is_empty(), "{:?}", on.own_herdr.keys());
}

// A wait on a condition, bounded.
async fn comes_to(what: &str, held: impl Fn() -> bool) {
  for _ in 0..600 {
    if held() {
      return;
    }

    tokio::time::sleep(Duration::from_millis(10)).await;
  }

  panic!("{what}");
}

// The bytes this thread has read by now, its reads of files among them.
fn read_by_this_thread() -> u64 {
  let io = std::fs::read_to_string("/proc/thread-self/io").unwrap();

  io.lines().find_map(|line| line.strip_prefix("rchar: ")).unwrap().parse().unwrap()
}

// A picked-up job send whose session's record holds a long history before the send: every look after the first
// reading takes only what was written since, so what the wait reads does not grow with its looks. The runtime is
// the test's own thread, so that thread's reads are the wait's.
#[tokio::test]
async fn a_picked_up_job_send_reads_its_long_record_once_and_then_what_it_gains() {
  use agency_server::job_listener::{JobMoment, Moment};

  const HISTORY_BYTES: usize = 4_000_000;
  const LOOKS: usize = 10;

  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let config = home.path().join("config");
  std::fs::create_dir_all(config.join("herdr")).unwrap();

  let herdr_model = HerdrModel::stand(config.join("herdr").join("herdr.sock"));
  let (_workspace, pane) = herdr_model.workspace("the worker", json!(null), None);
  herdr_model.agent_status(&pane, "working");
  let at = |path: &Path| path.to_string_lossy().into_owned();
  let machine = Machine::with_env(
    [
      ("HOME".to_owned(), at(home.path())),
      ("PATH".to_owned(), "/usr/bin:/bin".to_owned()),
      ("XDG_CONFIG_HOME".to_owned(), at(&config)),
      ("BMO_DEPLOY_DIR".to_owned(), env!("CARGO_MANIFEST_DIR").to_owned()),
    ],
    home.path().join("data"),
  );
  let service = common::service(&scratch, &[]);
  let ground =
    Arc::new(Ground::new(&service, &machine, Some(herdr::Herdr::there(herdr_model.socket.clone()))));
  let ends = Arc::new(std::sync::Mutex::new(Vec::<agent_session::SendEnd>::new()));
  let taken = ends.clone();
  ground.hooks.register::<JobMoment, _, _>(move |(_, moment)| {
    if let Moment::PickedUpEnded { end, .. } = moment {
      taken.lock().unwrap().push(*end);
    }

    async { None }
  });
  let place = Place::of(&ground.roots.data, "worker-1");
  let started_at = now_ms() - 1_000;
  let transcript = home.path().join("transcript.jsonl");
  let session = "worker-session".to_owned();
  let run = "job-54-1".to_owned();
  let hook = json!({ "session_id": session, "transcript_path": at(&transcript) });
  let said = |id: &str, text: &str, at: i64| {
    json!({ "type": "assistant", "timestamp": stamp(at), "message": { "id": id,
      "content": [{ "type": "text", "text": text }] } })
  };
  let earlier = started_at - 60_000;
  let filler = "x".repeat(4_000);
  let mut history: Vec<Value> = (0..HISTORY_BYTES / filler.len())
    .map(|n| said(&format!("h{n}"), &filler, earlier))
    .collect();

  history.push(handed("the work", now_ms()));
  append(&transcript, &history);

  let program = Program::stand();
  let identity = program.identity();
  std::fs::create_dir_all(&place.path).unwrap();
  std::fs::write(
    place.path.join("running.json"),
    json!({ "identity": "old", "pid": identity.pid, "birth": identity.birth, "loop": identity,
            "starts": 1, "startedAt": started_at, "paneId": pane, "recent": [] })
    .to_string(),
  )
  .unwrap();
  std::fs::write(
    place.path.join("run.json"),
    json!({ "name": run, "title": "the work", "person": false, "startedAt": started_at, "endedAt": null })
      .to_string(),
  )
  .unwrap();
  append(&place.path.join("status.jsonl"), &[json!({ "at": now_ms(), "payload": {} })]);
  record_call(&place.path, "submit", &hook, now_ms(), false, None).unwrap();

  let send = InFlight {
    session,
    run: run.clone(),
    key: None,
    agent: "worker-1".to_owned(),
    chat_id: None,
    ledger: None,
    job: Some(54),
    seat: None,
    handoff: None,
    started_at,
  };

  keep(scratch.db(), &send).await;

  let size = std::fs::metadata(&transcript).unwrap().len();
  let before = read_by_this_thread();
  let waited_ground = ground.clone();
  let waited_place = Place::of(&ground.roots.data, "worker-1");
  let clock = send.clock();
  let following = tokio::spawn(async move {
    waited(&waited_ground, &waited_place, None, None, &send, clock).await;
  });

  tokio::time::timeout(Duration::from_secs(60), async {
    while herdr_model.asked("agent.list") < LOOKS {
      tokio::time::sleep(Duration::from_millis(10)).await;
    }
  })
  .await
  .expect("the send is looked at");

  append(
    &transcript,
    &[
      said("done", "Done.", now_ms()),
      json!({ "type": "system", "subtype": "turn_duration", "timestamp": stamp(now_ms()) }),
    ],
  );
  herdr_model.agent_status(&pane, "done");
  record_call(&place.path, "stop", &hook, now_ms(), false, None).unwrap();

  tokio::time::timeout(Duration::from_secs(60), following)
    .await
    .expect("the picked-up send ends off its place's record")
    .expect("the wait does not panic");

  let read = read_by_this_thread() - before;

  assert!(read <= 4 * size, "read {read} bytes of a record of {size}");
  assert_eq!(ends.lock().unwrap()[0].answer.as_deref(), Some("Done."));
}

// The hooks of a picked-up send name another record than the one its reader began on: the send ends on what
// that record says.
#[tokio::test(flavor = "multi_thread")]
async fn a_picked_up_job_send_ends_on_the_record_its_hooks_turn_to() {
  use agency_server::job_listener::{JobMoment, Moment};

  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let config = home.path().join("config");
  std::fs::create_dir_all(config.join("herdr")).unwrap();

  let herdr_model = HerdrModel::stand(config.join("herdr").join("herdr.sock"));
  let (_workspace, pane) = herdr_model.workspace("the worker", json!(null), None);
  herdr_model.agent_status(&pane, "working");
  let at = |path: &Path| path.to_string_lossy().into_owned();
  let machine = Machine::with_env(
    [
      ("HOME".to_owned(), at(home.path())),
      ("PATH".to_owned(), "/usr/bin:/bin".to_owned()),
      ("XDG_CONFIG_HOME".to_owned(), at(&config)),
      ("BMO_DEPLOY_DIR".to_owned(), env!("CARGO_MANIFEST_DIR").to_owned()),
    ],
    home.path().join("data"),
  );
  let service = common::service(&scratch, &[]);
  let ground =
    Arc::new(Ground::new(&service, &machine, Some(herdr::Herdr::there(herdr_model.socket.clone()))));
  let ends = Arc::new(std::sync::Mutex::new(Vec::<agent_session::SendEnd>::new()));
  let taken = ends.clone();
  ground.hooks.register::<JobMoment, _, _>(move |(_, moment)| {
    if let Moment::PickedUpEnded { end, .. } = moment {
      taken.lock().unwrap().push(*end);
    }

    async { None }
  });
  let place = Place::of(&ground.roots.data, "worker-1");
  let started_at = now_ms() - 1_000;
  let first = home.path().join("first.jsonl");
  let second = home.path().join("second.jsonl");
  let session = "worker-session".to_owned();
  let run = "job-55-1".to_owned();
  let hook = |path: &Path| json!({ "session_id": session, "transcript_path": at(path) });

  append(&first, &[handed("the work", now_ms())]);

  let program = Program::stand();
  let identity = program.identity();
  std::fs::create_dir_all(&place.path).unwrap();
  std::fs::write(
    place.path.join("running.json"),
    json!({ "identity": "old", "pid": identity.pid, "birth": identity.birth, "loop": identity,
            "starts": 1, "startedAt": started_at, "paneId": pane, "recent": [] })
    .to_string(),
  )
  .unwrap();
  std::fs::write(
    place.path.join("run.json"),
    json!({ "name": run, "title": "the work", "person": false, "startedAt": started_at, "endedAt": null })
      .to_string(),
  )
  .unwrap();
  append(&place.path.join("status.jsonl"), &[json!({ "at": now_ms(), "payload": {} })]);
  record_call(&place.path, "submit", &hook(&first), now_ms(), false, None).unwrap();

  let send = InFlight {
    session: session.clone(),
    run: run.clone(),
    key: None,
    agent: "worker-1".to_owned(),
    chat_id: None,
    ledger: None,
    job: Some(55),
    seat: None,
    handoff: None,
    started_at,
  };

  keep(scratch.db(), &send).await;

  let waited_ground = ground.clone();
  let waited_place = Place::of(&ground.roots.data, "worker-1");
  let clock = send.clock();
  let following = tokio::spawn(async move {
    waited(&waited_ground, &waited_place, None, None, &send, clock).await;
  });

  tokio::time::timeout(Duration::from_secs(10), async {
    while herdr_model.asked("agent.list") < 2 {
      tokio::time::sleep(Duration::from_millis(10)).await;
    }
  })
  .await
  .expect("the send is looked at");

  append(
    &second,
    &[
      handed("the work", now_ms()),
      json!({ "type": "assistant", "timestamp": stamp(now_ms()), "message": { "id": "b",
        "content": [{ "type": "text", "text": "From the second record." }] } }),
      json!({ "type": "system", "subtype": "turn_duration", "timestamp": stamp(now_ms()) }),
    ],
  );
  herdr_model.agent_status(&pane, "done");
  record_call(&place.path, "stop", &hook(&second), now_ms(), false, None).unwrap();

  tokio::time::timeout(Duration::from_secs(10), following)
    .await
    .expect("the picked-up send ends off its place's record")
    .expect("the wait does not panic");
  assert_eq!(ends.lock().unwrap()[0].answer.as_deref(), Some("From the second record."));
  let filed = store::all(
    scratch.db(),
    r#"SELECT "source_id" FROM "agent_log" WHERE "run" = $1 AND "source_id" = 'b'"#,
    vec![run.clone().into()],
  )
  .await
  .unwrap();
  assert!(!filed.is_empty(), "the second record's lines reach the run's log");
  assert!(!kept(scratch.db(), &run).await, "the send is no longer kept in flight");
}

// What the record of an overdue job send holds: a send that started background work of its own, answered and
// wrote its end, or one still at that call with no end written.
fn overdue_record(answered: bool) -> Vec<Value> {
  background_record(answered, now_ms())
}

// The same record, written at `at`.
fn background_record(answered: bool, at: i64) -> Vec<Value> {
  let call = json!({ "type": "assistant", "timestamp": stamp(at), "message": { "id": "a",
    "content": [{ "type": "tool_use", "id": "t", "name": "Bash",
      "input": { "command": "make", "run_in_background": true } }] } });
  let launched = json!({ "type": "user", "timestamp": stamp(at), "message": { "content": [
    { "type": "tool_result", "tool_use_id": "t", "content": "Command running in background with ID: b1" }] } });
  let mut lines = vec![handed("the work", at), call, launched];

  if answered {
    lines.push(json!({ "type": "assistant", "timestamp": stamp(at), "message": { "id": "b",
      "content": [{ "type": "text", "text": "Waiting on the build." }] } }));
    lines.push(json!({ "type": "system", "subtype": "turn_duration", "timestamp": stamp(at) }));
  }

  lines
}

// How an overdue send is read: off its place's hooks with its run open, off them with its run already closed by
// the hooks, or off a pane of its own.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Read {
  Hooks,
  ClosedRun,
  OwnPane,
}

// A job's send picked up and waited on, with what its test reads of it.
struct PickedUp {
  following: tokio::task::JoinHandle<()>,
  ends: Arc<std::sync::Mutex<Vec<agent_session::SendEnd>>>,
  stalls: Arc<std::sync::Mutex<Vec<StallChange>>>,
  herdr_model: HerdrModel,
  ground: Arc<Ground>,
  scratch: Scratch,
  _home: tempfile::TempDir,
}

// A job's send begun long past its bound picked up over `records`, its program the one named and read as at rest
// or at work.
async fn picked_up(
  read: Read,
  records: &[Value],
  at_rest: bool,
  run: &str,
  identity: &ProcessIdentity,
) -> PickedUp {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let config = home.path().join("config");
  std::fs::create_dir_all(config.join("herdr")).unwrap();

  let herdr_model = HerdrModel::stand(config.join("herdr").join("herdr.sock"));
  let (_workspace, pane) = herdr_model.workspace("the worker", json!(null), None);
  herdr_model.agent_status(&pane, if at_rest { "done" } else { "working" });
  let at = |path: &Path| path.to_string_lossy().into_owned();
  let machine = Machine::with_env(
    [
      ("HOME".to_owned(), at(home.path())),
      ("PATH".to_owned(), "/usr/bin:/bin".to_owned()),
      ("XDG_CONFIG_HOME".to_owned(), at(&config)),
      ("BMO_DEPLOY_DIR".to_owned(), env!("CARGO_MANIFEST_DIR").to_owned()),
    ],
    home.path().join("data"),
  );
  let service = common::service(&scratch, &[]);
  let ground =
    Arc::new(Ground::new(&service, &machine, Some(herdr::Herdr::there(herdr_model.socket.clone()))));
  let ends = Arc::new(std::sync::Mutex::new(Vec::<agent_session::SendEnd>::new()));
  let stalls = Arc::new(std::sync::Mutex::new(Vec::<StallChange>::new()));
  let (taken, told) = (ends.clone(), stalls.clone());
  ground.hooks.register::<JobMoment, _, _>(move |(_, moment)| {
    match moment {
      Moment::PickedUpEnded { end, .. } => taken.lock().unwrap().push(*end),
      Moment::Stall(change) => told.lock().unwrap().push(change),
      _ => {}
    }

    async { None }
  });
  let place = Place::of(&ground.roots.data, "worker-1");
  let started_at = now_ms() - 5 * 60 * 60 * 1_000;
  let transcript = home.path().join("transcript.jsonl");
  let session = "worker-session".to_owned();

  append(&transcript, records);

  let send = InFlight {
    session: session.clone(),
    run: run.to_owned(),
    key: None,
    agent: "worker-1".to_owned(),
    chat_id: None,
    ledger: None,
    job: Some(53),
    seat: None,
    handoff: None,
    started_at,
  };
  // The program stands in a pane of its own on every reading, as the send's execution row names it.
  let own = OwnPane {
    execution: "execution-1".to_owned(),
    pane: Some(pane.clone()),
    transcript: transcript.clone(),
    session: session.clone(),
    program: Some(LiveProgram {
      pid: identity.pid,
      birth: Some(identity.birth.clone()),
    }),
    started_at,
    provider: "claude-code".to_owned(),
    model: "claude-sonnet-5".to_owned(),
    effort: None,
    role: Some("worker".to_owned()),
    line: Some("worker".to_owned()),
    cwd: Some(at(home.path())),
  };

  if read != Read::OwnPane {
    let hook = json!({ "session_id": session, "transcript_path": at(&transcript) });
    let ended_at = (read == Read::ClosedRun).then(now_ms);

    std::fs::create_dir_all(&place.path).unwrap();
    std::fs::write(
      place.path.join("running.json"),
      json!({ "identity": "old", "pid": identity.pid, "birth": identity.birth, "loop": identity,
              "starts": 1, "startedAt": started_at, "paneId": pane, "recent": [] })
      .to_string(),
    )
    .unwrap();
    std::fs::write(
      place.path.join("run.json"),
      json!({ "name": run, "title": "the work", "person": false, "startedAt": started_at, "endedAt": ended_at })
        .to_string(),
    )
    .unwrap();
    append(&place.path.join("status.jsonl"), &[json!({ "at": now_ms(), "payload": {} })]);
    append(
      &place.path.join("hooks.jsonl"),
      &[json!({ "at": now_ms(), "kind": "submit", "payload": hook })],
    );
  }

  keep(scratch.db(), &send).await;

  let waited_ground = ground.clone();
  let clock = send.clock();
  let following = tokio::spawn(async move {
    let pane = (read == Read::OwnPane).then_some(&own);

    waited(&waited_ground, &place, pane, Some(&own), &send, clock).await;
  });

  PickedUp {
    following,
    ends,
    stalls,
    herdr_model,
    ground,
    scratch,
    _home: home,
  }
}

// A job's send picked up long past its bound, its program the one named, waited on until a word offered to it is
// reached. Answers how the send ended, where it did, and the shells recorded as kept.
async fn overdue_send(
  read: Read,
  answered: bool,
  run: &str,
  identity: &ProcessIdentity,
) -> (Option<agent_session::SendEnd>, Vec<KeptShell>) {
  let PickedUp {
    following,
    ends,
    herdr_model,
    ground,
    scratch,
    _home,
    ..
  } = picked_up(read, &overdue_record(answered), answered, run, identity).await;

  for _ in 0..600 {
    if aside::listens(run) {
      break;
    }

    tokio::time::sleep(Duration::from_millis(10)).await;
  }

  // A look reaches the word only past the bound check, and a send that ends answers it as it goes: it went
  // into the program or has its answer.
  let mut offer = aside::offer(run, "one more thing", vec![], false).expect("the send listens");
  let mut reached = false;

  for _ in 0..600 {
    reached = !herdr_model.prompts().is_empty() || offer.answer.try_recv().is_ok();

    if reached {
      break;
    }

    tokio::time::sleep(Duration::from_millis(10)).await;
  }

  assert!(reached, "{read:?}: the offered word is reached");

  let ended = ends.lock().unwrap().first().cloned();

  assert_eq!(
    herdr_model.keys().iter().any(|(_, keys)| keys.iter().any(|key| key == "escape")),
    ended.is_some(),
    "{read:?}: only a send that is cut is interrupted"
  );
  assert_eq!(
    kept(scratch.db(), run).await,
    ended.is_none(),
    "{read:?}: a send not cut stays in flight"
  );
  following.abort();
  let _ = following.await;

  let shells = kept_records(&ground.roots.data).into_iter().flat_map(|(_, shells)| shells).collect();

  (ended, shells)
}

// What a send picked up resting on a shell it left running, its record twenty minutes still, was told of its
// stalls: read until the first telling, then over further looks.
async fn resting_stalls(read: Read, run: &str, shelled: &Shelled) -> Vec<StallChange> {
  let records = background_record(true, now_ms() - 20 * 60 * 1_000);
  let stage = picked_up(read, &records, true, run, &shelled.program).await;

  for _ in 0..600 {
    if !stage.stalls.lock().unwrap().is_empty() {
      break;
    }

    tokio::time::sleep(Duration::from_millis(10)).await;
  }

  let looks = stage.herdr_model.asked("agent.list");

  for _ in 0..600 {
    if stage.herdr_model.asked("agent.list") >= looks + 2 {
      break;
    }

    tokio::time::sleep(Duration::from_millis(10)).await;
  }

  stage.following.abort();
  let _ = stage.following.await;

  stage.stalls.lock().unwrap().clone()
}

#[tokio::test(flavor = "multi_thread")]
async fn a_picked_up_job_send_resting_on_a_run_that_takes_a_turn_is_not_told_as_stalled() {
  for (read, run) in [(Read::Hooks, "job-53-8"), (Read::OwnPane, "job-53-9")] {
    let dir = tempfile::tempdir().unwrap();
    let shelled = Shelled::stand_as(dir.path(), "b1", "bmo-testbed check");

    assert_eq!(resting_stalls(read, run, &shelled).await, [StallChange::Resumed], "{read:?}");
  }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_picked_up_job_send_resting_on_a_still_command_is_told_as_stalled_once_with_it() {
  for (read, run) in [(Read::Hooks, "job-53-10"), (Read::OwnPane, "job-53-11")] {
    let dir = tempfile::tempdir().unwrap();
    let shelled = Shelled::stand(dir.path(), "b1", &[]);
    let told = resting_stalls(read, run, &shelled).await;

    let [StallChange::Stalled(stall)] = told.as_slice() else {
      panic!("{read:?}: one stall is told: {told:?}");
    };

    assert_eq!(stall.waits.len(), 1, "{read:?}: {stall:?}");
    assert!(stall.waits[0].tool.contains("make"), "{read:?}: {stall:?}");
  }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_picked_up_job_send_that_answered_is_not_cut_at_its_bound_while_its_background_work_goes() {
  for (read, run) in [(Read::Hooks, "job-53-1"), (Read::ClosedRun, "job-53-2"), (Read::OwnPane, "job-53-3")]
  {
    let program = Program::stand();
    let (end, _) = overdue_send(read, read != Read::ClosedRun, run, &program.identity()).await;

    assert_eq!(end, None, "{read:?}");
  }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_picked_up_job_send_still_working_is_cut_at_its_bound() {
  for (read, run) in [(Read::Hooks, "job-53-4"), (Read::OwnPane, "job-53-5")] {
    let program = Program::stand();
    let (end, _) = overdue_send(read, false, run, &program.identity()).await;
    let end = end.expect("the send past its bound is cut");

    assert_eq!(end.outcome, agent_session::Outcome::Failed, "{read:?}");
    assert!(format!("{end:?}").contains("240-minute bound"), "{read:?}: {end:?}");
  }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_picked_up_job_send_cut_over_a_running_shell_keeps_it_and_kills_its_program() {
  for (read, run) in [(Read::Hooks, "job-53-6"), (Read::OwnPane, "job-53-7")] {
    let dir = tempfile::tempdir().unwrap();
    let shelled = Shelled::stand(dir.path(), "b1", &[]);
    let (end, shells) = overdue_send(read, false, run, &shelled.program).await;

    assert!(end.is_some(), "{read:?}: the send past its bound is cut");
    assert!(!shelled.program.alive(), "{read:?}: the send's program still runs");
    assert!(shelled.shell.alive(), "{read:?}: the running shell was ended");

    let kept: Vec<(i64, &str, &str)> = shells
      .iter()
      .map(|shell| (shell.job, shell.run.as_str(), shell.task.as_str()))
      .collect();

    assert_eq!(kept, [(53, run, "b1")], "{read:?}");
  }
}

// The receiver's handoff send goes out in the place where the send it cuts in on waits: picking up after a restart,
// the waiting send is lost and ended, and the one writing keeps its run.
#[tokio::test(flavor = "multi_thread")]
async fn a_send_lost_in_a_place_leaves_the_run_of_the_send_writing_there() {
  let chat = picked_up_chat("working").await;

  keep(
    chat.scratch.db(),
    &InFlight {
      session: CHAT_SESSION.to_owned(),
      run: "chat:-5:waiting".to_owned(),
      key: None,
      agent: "chat-agent".to_owned(),
      chat_id: Some(-5),
      ledger: None,
      job: None,
      seat: None,
      handoff: None,
      started_at: now_ms() - 2_000,
    },
  )
  .await;

  assert_eq!(at_start(&chat.ground).await.unwrap(), 2);
  assert!(!kept(chat.scratch.db(), "chat:-5:waiting").await);
  assert!(kept(chat.scratch.db(), &chat.run).await);
  assert_eq!(read_run(&chat.place.path).unwrap().ended_at, None);
}

// A handoff send the restart left the program writing: nothing is taken until it ends answered, and then the next
// generation opens on the whole note.
#[tokio::test(flavor = "multi_thread")]
async fn a_picked_up_handoff_send_hands_its_whole_note_to_the_next_generation() {
  let chat = picked_up_chat("working").await;
  let db = chat.scratch.db();
  let room = async || sessions::session(db, "chat-agent", -5).await.unwrap().unwrap();

  kept_handoff(&chat, now_ms()).await;
  owe_handover(db).await;
  chat
    .scratch
    .run(
      r#"INSERT INTO "session_resets" ("agent", "chat_id", "asked_by", "asked_at", "reason")
         VALUES ('chat-agent', -5, '7', 1, 'asked')"#,
      vec![],
    )
    .await;
  assert_eq!(at_start(&chat.ground).await.unwrap(), 1);
  assert_eq!(room().await.generation, 1);

  append(&chat.transcript, &[said("a", "The first half,")]);
  assert_eq!(room().await.generation, 1);

  append(
    &chat.transcript,
    &[
      said("b", "the whole note."),
      stamped(json!({ "type": "system", "subtype": "turn_duration" })),
    ],
  );
  record_call(&chat.place.path, "stop", &chat.hook, now_ms(), false, None).unwrap();
  chat.herdr_model.agent_status(&chat.pane, "done");

  tokio::time::timeout(Duration::from_secs(10), async {
    while kept(db, &chat.run).await {
      tokio::time::sleep(Duration::from_millis(20)).await;
    }
  })
  .await
  .expect("the handoff send's end is taken");

  let room = room().await;

  assert_eq!(room.generation, 2);
  assert!(room.handoff.as_deref().is_some_and(|note| note.contains("the whole note.")), "{room:?}");
  // The reset the handover carried out waits no more, so no later send opens past the note.
  assert!(!sessions::reset_waiting(db, "chat-agent", -5).await.unwrap());
  assert_eq!(room_owed(db, "chat-agent", -5).await.unwrap(), None);
}

// A room's session and the handoff send kept for it, begun at `started_at`, as a restart leaves them.
async fn kept_handoff(chat: &PickedUpChat, started_at: i64) {
  chat
    .scratch
    .run(
      r#"INSERT INTO "room_sessions"
           ("agent", "chat_id", "generation", "opened_at", "harness_session", "harness_road")
         VALUES ('chat-agent', -5, 1, 1, 's-1', 'claude-code::claude-sonnet-5')"#,
      vec![],
    )
    .await;
  keep(
    chat.scratch.db(),
    &InFlight {
      session: CHAT_SESSION.to_owned(),
      run: chat.run.clone(),
      key: None,
      agent: "chat-agent".to_owned(),
      chat_id: Some(-5),
      ledger: None,
      job: None,
      seat: None,
      handoff: Some(Why::Limit),
      started_at,
    },
  )
  .await;
}

// A room's handover owed for its documents, of the session the room holds.
async fn owe_handover(db: &sea_orm::DatabaseConnection) {
  let owed = RoomOwed {
    supervisor: "chat-agent".into(),
    label: None,
    pinned_model: None,
    provider: "claude-code".into(),
    model: "claude-sonnet-5".into(),
    system: String::new(),
    generation: indexmap::IndexMap::new(),
    session: "s-1".into(),
    placement: None,
    why: Why::Documents,
  };

  owe_room(db, "chat-agent", -5, &owed).await.unwrap();
}

async fn comes_to_end(db: &sea_orm::DatabaseConnection, run: &str) {
  tokio::time::timeout(Duration::from_secs(10), async {
    while kept(db, run).await {
      tokio::time::sleep(Duration::from_millis(20)).await;
    }
  })
  .await
  .expect("the handoff send is ended");
}

// A handoff send still waiting for its turn, behind the send writing in the place, as the restart came asked the
// session nothing, so the handover stays owed.
#[tokio::test(flavor = "multi_thread")]
async fn a_handoff_send_cut_before_it_reached_its_program_leaves_the_handover_owed() {
  let mut chat = picked_up_chat("working").await;
  let db = chat.scratch.db().clone();

  owe_handover(&db).await;
  chat.run = "handoff:-5:waiting".to_owned();
  kept_handoff(&chat, now_ms()).await;
  assert_eq!(at_start(&chat.ground).await.unwrap(), 2);
  comes_to_end(&db, &chat.run).await;

  let room = sessions::session(&db, "chat-agent", -5).await.unwrap().unwrap();

  assert_eq!(room.generation, 1);
  assert!(room_owed(&db, "chat-agent", -5).await.unwrap().is_some());
}

// One still writing past the handoff's wait is stopped and hands nothing over: the session goes on as it was, or,
// where the handover was owed, is not asked twice and opens on no note.
#[tokio::test]
async fn a_picked_up_handoff_send_past_its_bound_is_cut_and_leaves_no_note() {
  let past = i64::try_from(HANDOFF.wait_seconds + 60).unwrap() * 1_000;

  for (owed, generation) in [(false, 1), (true, 2)] {
    let chat = picked_up_chat("working").await;
    let db = chat.scratch.db();

    if owed {
      owe_handover(db).await;
    }

    kept_handoff(&chat, now_ms() - past).await;
    append(&chat.transcript, &[said("a", "The first half,")]);
    assert_eq!(at_start(&chat.ground).await.unwrap(), 1);
    comes_to_end(db, &chat.run).await;

    let room = sessions::session(db, "chat-agent", -5).await.unwrap().unwrap();

    assert_eq!((room.generation, room.handoff), (generation, None), "owed: {owed}");
    assert_eq!(room_owed(db, "chat-agent", -5).await.unwrap(), None);
  }
}
