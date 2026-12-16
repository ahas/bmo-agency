//! A job's turn picked up after agency's restart and stopped from outside is cut at once with the surface's
//! interrupt: the Escape key goes into its pane, no stop's words are typed into the program, and the turn ends
//! on the interrupted marker the program writes (docs/sessions.md, 「A restart hands the session over」).

use std::io::Write as _;
use std::path::Path;
use std::process::Child;
use std::sync::Arc;
use std::time::Duration;

use agency_server::door::liveness::Program as LiveProgram;
use agency_server::lines::place::Place;
use agency_server::now_ms;
use agency_server::places::Ground;
use agency_server::queue::running::EXECUTION_CANCEL_PREFIX;
use agency_server::queue::settings;
use agency_server::turn_pickup::{InFlight, OwnPane, keep, waited};
use agent_host::identity::ProcessIdentity;
use harness_providers::Machine;
use serde_json::{Value, json};

use crate::support::common;
use crate::support::common::Scratch;
use crate::support::common::herdr::HerdrModel;

// The turn's program, standing for as long as the test does and taken down with it however the test ends.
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
async fn a_picked_up_job_turn_is_cut_with_the_surface_interrupt_and_no_stop_words() {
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
  let turn = InFlight {
    session: "worker-session".to_owned(),
    turn: 1,
    run: "job-51-1".to_owned(),
    key: None,
    agent: "worker".to_owned(),
    chat_id: None,
    ledger: None,
    job: Some(51),
    seat: None,
    started_at,
  };

  keep(scratch.db(), &turn).await;
  settings::set(scratch.db(), &format!("{EXECUTION_CANCEL_PREFIX}{}", turn.run), &now_ms().to_string())
    .await
    .unwrap();

  let own = OwnPane {
    execution: "execution-1".to_owned(),
    pane: Some(pane.clone()),
    transcript: transcript.clone(),
    session: turn.session.clone(),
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
  let waited_ground = ground.clone();
  let clock = turn.clock();
  let following = tokio::spawn(async move {
    waited(&waited_ground, &place, Some(&own), None, &turn, clock).await;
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
    "the picked-up job turn is cut with the surface's interrupt: {:?}",
    herdr_model.keys()
  );
  assert!(
    herdr_model.prompts().is_empty(),
    "no stop's words are typed into the program: {:?}",
    herdr_model.prompts()
  );

  append(
    &transcript,
    &[json!({ "type": "user", "timestamp": stamp(now_ms()), "message": { "role": "user",
      "content": [{ "type": "text", "text": "[Request interrupted by user]" }] } })],
  );

  tokio::time::timeout(Duration::from_secs(10), following)
    .await
    .expect("the picked-up turn ends")
    .expect("the wait does not panic");

  assert!(
    herdr_model.prompts().is_empty(),
    "no stop's words are typed into the program: {:?}",
    herdr_model.prompts()
  );
}
