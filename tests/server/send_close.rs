//! A send whose program ended it while the reading of its price never came (docs/agent-control.md, 「What a
//! resident send reads」, 「Telling that a send's program is gone」): a program on a node answers its status line
//! through the home bridge, and a call made while the node's link is being made again is lost. The send the record
//! closed ends answered with what the program wrote, within the bound on that reading, and a stop put to it while
//! it waits on that reading ends it stopped at once, so the session takes its next send. The program is played here
//! as Claude Code writes a send, with the status line's call after the send never arriving.

use std::sync::Arc;
use std::time::{Duration, Instant};

use agency_server::door::place_run::handed_file;
use agency_server::herdr_backend::HerdrSessions;
use agency_server::lines::place::Place;
use agency_server::now_ms;
use agency_server::places::{Ground, Places};
use agent_session::{Outcome, Scope, Send, SessionId, Sessions, Start};
use policy::resident_run::RESIDENT_RUN;
use serde_json::{Value, json};

use crate::support::common::Scratch;
use crate::support::common::herdr::HerdrModel;
use crate::support::grounds::{deepseek_balance, seeded};
use crate::support::resident::{ground_over_herdr, read_working, record_of, room_send, stood, written};
use crate::support::rows::supervisor;

const AGENT: &str = "node-agent";

// The program as its place and its record see it: stood on whatever the place holds, a process of its own, and
// each prompt answered and its send closed with its `Stop` hook, but no status-line call after it.
struct Played {
  herdr: HerdrModel,
  place: Place,
  pane: String,
}

impl Played {
  fn stood(&self) {
    let Some(at) = stood(&self.place, &self.pane) else { return };

    // The call as the program draws itself, which says it is up; none follows a send.
    written(&self.place.path.join("status.jsonl"), &[json!({ "at": at, "payload": {} })]);
  }

  async fn answers(&self, record: &std::path::Path, words: &str) {
    self.herdr.agent_status(&self.pane, "working");
    written(record, &[json!({ "type": "user", "message": { "role": "user", "content": words } })]);
    read_working(&self.herdr).await;

    let session = record.file_stem().unwrap().to_string_lossy().into_owned();

    written(
      record,
      &[
        json!({ "type": "assistant", "message": {
          "id": format!("m-{}", now_ms()), "model": "deepseek-flash", "role": "assistant",
          "content": [{ "type": "text", "text": "the answer written on the node" }],
          "usage": { "input_tokens": 1_000, "output_tokens": 5 },
        }}),
        json!({ "type": "system", "subtype": "turn_duration" }),
      ],
    );
    written(
      &self.place.path.join("hooks.jsonl"),
      &[json!({ "at": now_ms(), "kind": "stop", "payload": { "session_id": session } })],
    );
    self.herdr.agent_status(&self.pane, "idle");
  }

  async fn run(self) {
    let mut seen = 0;

    loop {
      self.stood();

      let prompts = self.herdr.prompts();

      for (_, words) in prompts.iter().skip(seen) {
        let record = record_of(&self.place).expect("a prompt goes into a program standing on a session");

        self.answers(&record, words).await;
      }

      seen = prompts.len();
      tokio::time::sleep(Duration::from_millis(20)).await;
    }
  }
}

struct Stand {
  _scratch: Scratch,
  sessions: Arc<HerdrSessions>,
  place: Place,
  session: SessionId,
  _ground: Arc<Ground>,
  _home: tempfile::TempDir,
}

impl Stand {
  // `status_after` stands for the policy's bound on the reading after a send where one is given.
  async fn up(status_after: Option<Duration>) -> Self {
    let scratch = Scratch::new().await;
    let home = tempfile::tempdir().unwrap();
    let line = seeded(scratch.db(), home.path()).await;

    deepseek_balance(&line, 5.0).await;
    // The supervisor's person holds a key of their own on the road, as its runs are their account's.
    crate::support::rows::own_key(scratch.db(), crate::support::rows::OWNER, "deepseek").await;
    // The account service answers the console mode's judgements (docs/account-isolation.md, 「The platform mode」).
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

    let (herdr, mut ground) = ground_over_herdr(&scratch, home.path(), AGENT, vec![]);

    if let Some(bound) = status_after {
      ground = ground.with_status_after(bound);
    }

    let place = Place::of(&ground.roots.data, AGENT);
    let (_, pane) = herdr.workspace("played", Value::Null, None);

    herdr.agent_status(&pane, "idle");
    std::fs::create_dir_all(&place.path).unwrap();
    tokio::spawn(
      Played {
        herdr: herdr.clone(),
        place: Place::of(&ground.roots.data, AGENT),
        pane,
      }
      .run(),
    );

    let places = Places::new(ground, Arc::default());
    let ground = places.ground.clone();
    let sessions = Arc::new(HerdrSessions::new(places));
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
      _ground: ground,
      _home: home,
    }
  }

  fn send(&self) -> Send {
    room_send(&self.session)
  }

  // Whether the program's `Stop` hook has been written since `since`.
  fn stopped_since(&self, since: i64) -> bool {
    agency_server::door::place_run::read_hooks(&self.place.path, since)
      .iter()
      .any(|hook| hook.kind == "stop")
  }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_send_its_program_ended_is_answered_though_the_status_line_s_call_after_it_never_comes() {
  let bound = Duration::from_secs(1);
  let stand = Stand::up(Some(bound)).await;
  let began = Instant::now();
  let ended = tokio::time::timeout(Duration::from_secs(90), stand.sessions.send(stand.send()))
    .await
    .expect("a send its record closed is not held on a reading that never comes")
    .unwrap();

  assert_eq!(ended.outcome, Outcome::Answered, "{ended:?}");
  assert_eq!(ended.ending.as_deref(), Some("answered"));
  assert_eq!(ended.answer.as_deref(), Some("the answer written on the node"));
  assert!(
    began.elapsed() >= bound,
    "the reading is waited for up to its bound: {:?}",
    began.elapsed()
  );

  // The session takes its next send.
  let next = tokio::time::timeout(Duration::from_secs(90), stand.sessions.send(stand.send()))
    .await
    .expect("the next send goes in")
    .unwrap();

  assert_eq!(next.outcome, Outcome::Answered, "{next:?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn an_interrupt_while_the_reading_after_a_send_is_waited_on_ends_the_send_stopped_at_once() {
  let stand = Stand::up(None).await;
  let since = now_ms();
  let sessions = stand.sessions.clone();
  let send = stand.send();
  let sent = tokio::spawn(async move { sessions.send(send).await });

  // The program has ended its send and the door has read the round to its end, taking its mark of the send
  // off the place: it now waits on the status line's call that does not come.
  let deadline = Instant::now() + Duration::from_secs(60);

  while !stand.stopped_since(since) || handed_file(&stand.place.path).exists() {
    assert!(Instant::now() < deadline, "the program's send is read to its end");
    tokio::time::sleep(Duration::from_millis(50)).await;
  }

  let going = stand.sessions.output(&stand.session).await.unwrap();

  assert!(going.running, "the send still waits on the reading after its end");

  let asked = Instant::now();

  stand.sessions.interrupt(&stand.session).await.unwrap();

  let ended = tokio::time::timeout(Duration::from_secs(5), sent)
    .await
    .expect("the interrupt ends the send's wait whatever it waits on")
    .unwrap()
    .unwrap();

  assert_eq!(ended.ending.as_deref(), Some("stopped"), "{ended:?}");
  assert_eq!(ended.answer, None, "a send ended stopped hands on no answer");
  assert!(
    asked.elapsed() < Duration::from_millis(RESIDENT_RUN.status_after_ms),
    "ended by the stop, not the bound: {:?}",
    asked.elapsed()
  );
  assert!(!stand.sessions.output(&stand.session).await.unwrap().running);
}
