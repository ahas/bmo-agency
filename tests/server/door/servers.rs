//! A standing program whose MCP servers changed is started again once its session is cold (docs/agent-control.md,
//! 「The command is the program's identity」): a server's link pointed at a new release ends the program before the
//! next send only where the session's cache is past its lifetime and no background task runs.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use agency_server::herdr_backend::HerdrSessions;
use agency_server::lines::place::Place;
use agency_server::now_ms;
use agency_server::places::Places;
use agent_host::identity::ProcessIdentity;
use agent_session::{Outcome, Scope, SessionId, Sessions, Start};
use chrono::{SecondsFormat, Utc};
use serde_json::{Value, json};

use crate::support::common::Scratch;
use crate::support::common::herdr::HerdrModel;
use crate::support::grounds::{deepseek_balance, seeded};
use crate::support::resident::{ground_over_herdr, read_working, record_of, room_send, stood, written};
use crate::support::rows::supervisor;

const AGENT: &str = "server-agent";

// The program as its place and its record see it: stood again on whatever the place holds once the one before is
// gone, each prompt answered and its send closed with its `Stop` hook.
struct Played {
  herdr: HerdrModel,
  place: Place,
  pane: String,
}

impl Played {
  async fn run(self) {
    let mut seen = 0;

    loop {
      if let Some(at) = stood(&self.place, &self.pane) {
        written(&self.place.path.join("status.jsonl"), &[json!({ "at": at, "payload": {} })]);
      }

      let prompts = self.herdr.prompts();

      for (_, words) in prompts.iter().skip(seen) {
        let record = record_of(&self.place).expect("a prompt goes into a program standing on a session");

        self.answers(&record, words).await;
      }

      seen = prompts.len();
      tokio::time::sleep(Duration::from_millis(20)).await;
    }
  }

  async fn answers(&self, record: &Path, words: &str) {
    self.herdr.agent_status(&self.pane, "working");
    written(record, &[json!({ "type": "user", "message": { "role": "user", "content": words } })]);
    read_working(&self.herdr).await;
    written(record, &answer(None));

    let session = record.file_stem().unwrap().to_string_lossy().into_owned();

    written(
      &self.place.path.join("hooks.jsonl"),
      &[json!({ "at": now_ms(), "kind": "stop", "payload": { "session_id": session } })],
    );
    self.herdr.agent_status(&self.pane, "idle");
  }
}

// An answer and the line ending its send, stamped as a request of the model's where an age is given.
fn answer(answered: Option<chrono::Duration>) -> [Value; 2] {
  let mut line = json!({ "type": "assistant", "message": {
    "id": format!("m-{}", now_ms()), "model": "deepseek-flash", "role": "assistant",
    "content": [{ "type": "text", "text": "done" }],
    "usage": { "input_tokens": 10, "output_tokens": 5 },
  }});

  if let Some(age) = answered {
    line["requestId"] = json!("r-1");
    line["timestamp"] = json!((Utc::now() - age).to_rfc3339_opts(SecondsFormat::Millis, true));
  }

  [line, json!({ "type": "system", "subtype": "turn_duration" })]
}

struct Stand {
  _scratch: Scratch,
  sessions: Arc<HerdrSessions>,
  place: Place,
  session: SessionId,
  server: PathBuf,
  home: tempfile::TempDir,
  player: tokio::task::JoinHandle<()>,
}

impl Stand {
  async fn up() -> Self {
    let scratch = Scratch::new().await;
    let home = tempfile::tempdir().unwrap();
    let line = seeded(scratch.db(), home.path()).await;

    deepseek_balance(&line, 5.0).await;
    crate::support::rows::own_key(scratch.db(), crate::support::rows::OWNER, "deepseek").await;
    crate::support::relations::Stub::on(scratch.db(), &home.path().join("data")).await;
    supervisor(
      scratch.db(),
      AGENT,
      &[
        ("provider", "deepseek".into()),
        ("model", "deepseek-flash".into()),
        ("serves_platform", 1i64.into()),
      ],
    )
    .await;

    let server = home.path().join("job-server");
    let extra = vec![
      ("BMO_JOB_PLUGIN".to_owned(), server.to_string_lossy().into_owned()),
      ("BMO_JOB_URL".to_owned(), "http://127.0.0.1:9".to_owned()),
    ];

    release(home.path(), &server, "first");

    let (herdr, ground) = ground_over_herdr(&scratch, home.path(), AGENT, extra);
    let ground = ground.with_status_after(Duration::from_millis(100));
    let place = Place::of(&ground.roots.data, AGENT);
    let (_, pane) = herdr.workspace("played", Value::Null, None);

    herdr.agent_status(&pane, "idle");
    std::fs::create_dir_all(&place.path).unwrap();
    let player = tokio::spawn(
      Played {
        herdr: herdr.clone(),
        place: Place::of(&ground.roots.data, AGENT),
        pane,
      }
      .run(),
    );

    let sessions = Arc::new(HerdrSessions::new(Places::new(ground, Arc::default())));
    let session = sessions
      .start(Start {
        agent: AGENT.into(),
        scope: Scope::Agent,
      })
      .await
      .unwrap()
      .id;

    Self {
      _scratch: scratch,
      sessions,
      place,
      session,
      server,
      home,
      player,
    }
  }

  // Sends once and answers the process standing after it, with the session it stands on.
  async fn send(&self) -> (i32, String) {
    let sent = self.sessions.send(room_send(&self.session));
    let ended = tokio::time::timeout(Duration::from_secs(90), sent)
      .await
      .expect("the send ends")
      .unwrap();

    assert_eq!(ended.outcome, Outcome::Answered, "{ended:?}");

    let session = self.place.program().unwrap().resumed().unwrap().to_owned();

    (self.place.program_alive().unwrap().pid, session)
  }

  fn answered(&self, age: chrono::Duration) {
    written(&record_of(&self.place).unwrap(), &answer(Some(age)));
  }
}

// The server's link pointed at a release of its own.
fn release(home: &Path, link: &Path, name: &str) {
  let built = home.join(name);

  std::fs::write(&built, name).unwrap();
  let _ = std::fs::remove_file(link);
  std::os::unix::fs::symlink(&built, link).unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn a_changed_server_reaches_a_standing_program_only_once_its_session_is_cold() {
  let stand = Stand::up().await;
  let cold = chrono::Duration::days(400);
  let (first, session) = stand.send().await;

  assert!(stand.place.path.join("servers.json").is_file());

  stand.answered(cold);
  assert_eq!(stand.send().await.0, first, "nothing changed");

  release(stand.home.path(), &stand.server, "second");
  stand.answered(chrono::Duration::zero());
  assert_eq!(stand.send().await.0, first, "the session is warm");

  // The record's last stamped answer is the last one written, so this one makes the session cold again.
  stand.answered(cold);
  written(
    &stand.place.path.join("hooks.jsonl"),
    &[json!({ "at": now_ms(), "kind": "stop", "payload": {
      "background_tasks": [{ "id": "b1", "type": "shell", "status": "running", "description": "a watch" }],
    }})],
  );
  assert_eq!(stand.send().await.0, first, "a background task still runs");

  stand.answered(cold);

  let (second, on) = stand.send().await;
  let gone = !ProcessIdentity::of(first).is_some_and(|process| process.alive());

  stand.player.abort();

  // SAFETY: a signal to the stand-in this test's player started.
  unsafe { libc::kill(second, libc::SIGKILL) };

  assert_ne!(second, first);
  assert!(gone);
  assert_eq!(on, session);
}
