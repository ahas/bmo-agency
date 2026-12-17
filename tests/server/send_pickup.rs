//! A job's send picked up after agency's restart and stopped from outside is cut at once with the surface's
//! interrupt: the Escape key goes into its pane, no stop's words are typed into the program, and the send ends
//! on the interrupted marker the program writes (docs/sessions.md, 「A restart hands the session over」).

use std::io::Write as _;
use std::path::Path;
use std::process::Child;
use std::sync::Arc;
use std::time::Duration;

use agency_server::door::aside;
use agency_server::door::liveness::Program as LiveProgram;
use agency_server::door::place_run::{pushing_file, read_run, record_call};
use agency_server::door::resident::AsideOutcome;
use agency_server::lines::place::Place;
use agency_server::now_ms;
use agency_server::places::Ground;
use agency_server::queue::running::EXECUTION_CANCEL_PREFIX;
use agency_server::queue::settings;
use agency_server::run_pickup::{InFlight, OwnPane, keep, kept, waited};
use agent_host::identity::ProcessIdentity;
use harness_providers::Machine;
use serde_json::{Value, json};

use crate::support::common;
use crate::support::common::Scratch;
use crate::support::common::herdr::HerdrModel;

// The send's program, standing for as long as the test does and taken down with it however the test ends.
struct Program(Child);

impl Program {
  fn stand() -> Self {
    Self(std::process::Command::new("sleep").arg("300").spawn().unwrap())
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

// The shape a live picked-up job send has after a restart: its hooks write into a place while its program
// stands in a pane of its own, named by an execution row marked resident, so the send is read off the place's
// run and hooks, and its transcript ends on the error a failed request wrote in the answer's place.
#[tokio::test(flavor = "multi_thread")]
async fn a_picked_up_job_send_read_off_its_place_ends_stopped_at_once() {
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

  append(
    &transcript,
    &[
      handed("the work", now_ms()),
      json!({ "type": "assistant", "timestamp": stamp(now_ms()), "isApiErrorMessage": true,
        "message": { "id": "e", "model": "<synthetic>",
          "content": [{ "type": "text", "text": "API Error: 503 Service Unavailable" }] } }),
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

  let waited_ground = ground.clone();
  let clock = send.clock();
  let following = tokio::spawn(async move {
    waited(&waited_ground, &place, None, None, &send, clock).await;
  });

  tokio::time::timeout(Duration::from_secs(10), following)
    .await
    .expect("the picked-up job send ends at once without waiting on the stop bound")
    .expect("the wait does not panic");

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
    started_at,
  };

  keep(scratch.db(), &send).await;

  let waited_ground = ground.clone();
  let waited_place = Place::of(&ground.roots.data, "worker-1");
  let clock = send.clock();
  let following = tokio::spawn(async move {
    waited(&waited_ground, &waited_place, None, None, &send, clock).await;
  });
  let comes_to = async |what: &str, held: &dyn Fn() -> bool| {
    for _ in 0..600 {
      if held() {
        return;
      }

      tokio::time::sleep(Duration::from_millis(10)).await;
    }

    panic!("{what}");
  };

  comes_to("the picked-up send listens for words", &|| aside::listens(&run)).await;

  let offer = aside::offer(&run, "one more thing").expect("the send listens");

  comes_to("the words are put into the program", &|| !herdr_model.prompts().is_empty()).await;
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

  tokio::time::timeout(Duration::from_secs(10), following)
    .await
    .expect("the picked-up send ends off its place's record")
    .expect("the wait does not panic");
  assert!(!kept(scratch.db(), &run).await, "the send is no longer kept in flight");
}
