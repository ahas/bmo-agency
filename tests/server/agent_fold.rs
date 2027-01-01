//! A supervisor's session across rooms folded in the program standing on it (docs/sessions.md, 「Session
//! compaction」; docs/agent-control.md, 「How a command of the program's own ends」): the fold word reaches that
//! program bare and on the command it stands on, the send ends on what the record says though the program closes
//! no send and fires no stop, the session keeps its id, and a fold that did not happen is a fault that leaves the
//! context the session's last send left. The program is played here as Claude Code 2.1.318 was measured to write.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use agency_server::apart_places::place_name;
use agency_server::apart_sessions;
use agency_server::door::endpoint::session_named;
use agency_server::herdr_backend::{HerdrSessions, agent_session, apart_id, keep_agent_session};
use agency_server::lines::place::Place;
use agency_server::now_ms;
use agency_server::places::{Ground, Places};
use agency_server::run_pickup::{InFlight, forget, in_flight, keep};
use agency_server::supervisor_run::handoff::Why;
use agency_server::supervisor_run::sessions;
use agent_session::{
  Apart, FaultKind, Mapping, Outcome, Resume, Scope, Send, SendContext, SessionId, Sessions, Start,
  WorkParts,
};
use serde_json::{Value, json};

use crate::support::common::Scratch;
use crate::support::common::herdr::HerdrModel;
use crate::support::grounds::{deepseek_balance, seeded};
use crate::support::resident::{ground_over_herdr, read_working, record_of, room_send, stood, written};
use crate::support::rows::supervisor;
use crate::support::waits::within;

pub(crate) const AGENT: &str = "chat-agent";

// What the program played here does with the fold word.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Compact {
  Folds,
  TooShort,
  RequestFails,
  CutShort,
}

fn user(content: &str) -> Value {
  json!({ "type": "user", "message": { "role": "user", "content": content } })
}

fn caveat() -> Value {
  json!({ "type": "user", "isMeta": true, "message": { "content":
    "<local-command-caveat>The command below was run directly in Claude Code.</local-command-caveat>" } })
}

fn command_name() -> Value {
  user(
    "<command-name>/compact</command-name>\n<command-message>compact</command-message>\n<command-args></command-args>",
  )
}

// The program as its place and its record see it: stood on whatever the place holds, a process of its own for
// each standing, answering what is put into its pane.
struct Played {
  herdr: HerdrModel,
  place: Place,
  pane: String,
  compact: Arc<Mutex<Compact>>,
  stands: Arc<AtomicUsize>,
  held_send: Arc<Mutex<bool>>,
  // Whether the system's own lines wait to be answered.
  held_lines: Arc<Mutex<bool>>,
  // Whether the next words end in the program's failure rather than an answer.
  fails: Arc<Mutex<bool>>,
}

impl Played {
  fn hooked(&self, kind: &str, payload: Value) {
    written(
      &self.place.path.join("hooks.jsonl"),
      &[json!({ "at": now_ms(), "kind": kind, "payload": payload })],
    );
  }

  fn stood(&self) {
    let Some(at) = stood(&self.place, &self.pane) else { return };

    written(&self.place.path.join("status.jsonl"), &[json!({ "at": at, "payload": {} })]);
    self.stands.fetch_add(1, Ordering::SeqCst);
  }

  async fn answers(&self, record: &std::path::Path, words: &str) {
    self.herdr.agent_status(&self.pane, "working");
    written(record, &[user(words)]);

    while *self.held_send.lock().unwrap()
      || (words.starts_with("[session]") && *self.held_lines.lock().unwrap())
    {
      tokio::time::sleep(Duration::from_millis(20)).await;
    }

    read_working(&self.herdr).await;

    if *self.fails.lock().unwrap() {
      self.hooked("failure", json!({ "error": "unknown" }));
      self.herdr.agent_status(&self.pane, "idle");
      return;
    }

    let session = record.file_stem().unwrap().to_string_lossy().into_owned();

    written(
      record,
      &[
        json!({ "type": "assistant", "message": {
          "id": format!("m-{}", now_ms()), "model": "deepseek-flash", "role": "assistant",
          "content": [{ "type": "text", "text": "an answer" }],
          "usage": { "input_tokens": 830_000, "output_tokens": 5 },
        }}),
        json!({ "type": "system", "subtype": "turn_duration" }),
      ],
    );
    self.hooked("stop", json!({ "session_id": session }));
    self.herdr.agent_status(&self.pane, "idle");
    tokio::time::sleep(Duration::from_millis(5)).await;
    written(
      &self.place.path.join("status.jsonl"),
      &[json!({ "at": now_ms(), "payload": { "session_id": session } })],
    );
  }

  async fn folds(&self, record: &std::path::Path) {
    let working = || async move {
      self.herdr.agent_status(&self.pane, "working");
      written(record, &[user("/compact")]);
      read_working(&self.herdr).await;
    };
    let compact = *self.compact.lock().unwrap();

    self.hooked("pre-compact", json!({}));

    match compact {
      Compact::Folds => {
        working().await;
        written(
          record,
          &[
            json!({ "type": "system", "subtype": "compact_boundary", "content": "Conversation compacted" }),
            json!({ "type": "user", "isCompactSummary": true, "message": { "content": "This session is being continued." } }),
            caveat(),
            command_name(),
            user(
              "<local-command-stdout>\u{1b}[2mCompacted (ctrl+o to see full summary)\u{1b}[22m</local-command-stdout>",
            ),
          ],
        );
      }
      // Read at rest throughout, as a program that had nothing to fold is.
      Compact::TooShort => written(
        record,
        &[
          user("/compact"),
          caveat(),
          command_name(),
          json!({ "type": "system", "subtype": "local_command", "isMeta": false,
                  "content": "<local-command-stdout>Not enough messages to compact.</local-command-stdout>" }),
        ],
      ),
      Compact::RequestFails => {
        working().await;
        written(
          record,
          &[
            caveat(),
            command_name(),
            json!({ "type": "system", "subtype": "local_command", "isMeta": false, "content":
              "<local-command-stderr>Error during compaction: API Error: Connection refused</local-command-stderr>" }),
          ],
        );
        self.hooked("failure", json!({ "error": "unknown" }));
      }
      Compact::CutShort => {
        working().await;
        written(record, &[caveat()]);
      }
    }

    self.herdr.agent_status(&self.pane, "idle");
  }

  // The program for as long as the test stands.
  async fn run(self) {
    let mut seen = 0;

    loop {
      self.stood();

      let prompts = self.herdr.prompts();

      for (_, words) in prompts.iter().skip(seen) {
        let record = record_of(&self.place).expect("a prompt goes into a program standing on a session");

        if words == "/compact" {
          self.folds(&record).await;
        } else {
          self.answers(&record, words).await;
        }
      }

      seen = prompts.len();
      tokio::time::sleep(Duration::from_millis(20)).await;
    }
  }
}

pub(crate) struct Stand {
  pub(crate) scratch: Scratch,
  pub(crate) ground: Arc<Ground>,
  pub(crate) sessions: Arc<HerdrSessions>,
  pub(crate) herdr: HerdrModel,
  pub(crate) place: Place,
  compact: Arc<Mutex<Compact>>,
  stands: Arc<AtomicUsize>,
  held_send: Arc<Mutex<bool>>,
  held_lines: Arc<Mutex<bool>>,
  pub(crate) fails: Arc<Mutex<bool>>,
  pub(crate) session: SessionId,
  _home: tempfile::TempDir,
}

impl Stand {
  async fn up() -> Self {
    Self::up_with(Scope::Agent, vec![]).await
  }

  /// The supervisor stood with sessions of `scope`, its machine holding `env` beside its own.
  pub(crate) async fn up_with(scope: Scope, env: Vec<(String, String)>) -> Self {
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
        ("session_scope", if scope == Scope::Agent { "agent" } else { "room" }.into()),
        ("prompt_shape", "pieces".into()),
      ],
    )
    .await;

    let (herdr, ground) = ground_over_herdr(&scratch, home.path(), AGENT, env);
    // A thrown-away session's program stands in a place of its own, named for the session's number.
    let placed = match &scope {
      Scope::Apart(_) => place_name(&apart_id(AGENT, 1)),
      _ => AGENT.to_owned(),
    };
    let place = Place::of(&ground.roots.data, &placed);
    let (_, pane) = herdr.workspace("played", Value::Null, None);
    let compact = Arc::new(Mutex::new(Compact::Folds));
    let stands = Arc::new(AtomicUsize::new(0));
    let held_send = Arc::new(Mutex::new(false));
    let held_lines = Arc::new(Mutex::new(false));
    let fails = Arc::new(Mutex::new(false));

    herdr.agent_status(&pane, "idle");
    std::fs::create_dir_all(&place.path).unwrap();
    tokio::spawn(
      Played {
        herdr: herdr.clone(),
        place: Place::of(&ground.roots.data, &placed),
        pane,
        compact: compact.clone(),
        stands: stands.clone(),
        held_send: held_send.clone(),
        held_lines: held_lines.clone(),
        fails: fails.clone(),
      }
      .run(),
    );

    let places = Places::new(ground, Arc::default());
    let ground = places.ground.clone();
    let sessions = Arc::new(HerdrSessions::new(places));
    let session = sessions
      .start(Start {
        agent: AGENT.into(),
        scope,
      })
      .await
      .unwrap()
      .id;

    Self {
      scratch,
      ground,
      sessions,
      herdr,
      place,
      compact,
      stands,
      held_send,
      held_lines,
      fails,
      session,
      _home: home,
    }
  }

  pub(crate) fn send(&self) -> Send {
    room_send(&self.session)
  }

  async fn fold(&self) -> Result<(), agent_session::Fault> {
    tokio::time::timeout(Duration::from_secs(60), self.sessions.fold(&self.session))
      .await
      .expect("a fold's send ends though the program closes no send and fires no stop")
  }

  async fn context(&self) -> Option<agent_session::Context> {
    self.sessions.read_state(&self.session, None).await.unwrap().context
  }

  fn compacts(&self, compact: Compact) {
    *self.compact.lock().unwrap() = compact;
  }

  fn fold_words(&self) -> usize {
    self.herdr.prompts().iter().filter(|(_, words)| words == "/compact").count()
  }

  async fn held(&self) -> String {
    agent_session(self.scratch.db(), AGENT)
      .await
      .unwrap()
      .expect("the supervisor keeps its session")
  }

  // Whether the place's own run of the fold's send has ended, as every send's does.
  fn run_ended(&self) -> bool {
    agency_server::door::place_run::read_run(&self.place.path).is_some_and(|run| run.ended_at.is_some())
  }
}

// A supervisor's session with one send ended, and the context that send left.
async fn after_a_send() -> (Stand, agent_session::Context) {
  let stand = Stand::up().await;

  // A send's end leaves the session with its context, on the provider's own road.
  let ended = tokio::time::timeout(Duration::from_secs(60), stand.sessions.send(stand.send()))
    .await
    .expect("the send ends")
    .unwrap();

  assert_eq!(ended.outcome, agent_session::Outcome::Answered, "{ended:?}");

  let left = stand.context().await.expect("the send's end left its context");

  (stand, left)
}

#[tokio::test(flavor = "multi_thread")]
async fn a_fold_refused_leaves_the_session_its_context() {
  let (stand, left) = after_a_send().await;
  let held = stand.held().await;

  // While a send goes, the fold is told so and nothing is typed.
  *stand.held_send.lock().unwrap() = true;

  let sending = stand.sessions.clone();
  let send = stand.send();
  let going = tokio::spawn(async move { sending.send(send).await });

  within("the held send's run", async {
    while stand.sessions.session_run(&stand.session).is_none() {
      tokio::time::sleep(Duration::from_millis(20)).await;
    }
  })
  .await;

  assert_eq!(stand.fold().await.unwrap_err().kind, FaultKind::Busy);
  assert_eq!(stand.fold_words(), 0);
  *stand.held_send.lock().unwrap() = false;
  going.await.unwrap().unwrap();

  let left = stand.context().await.unwrap_or(left);

  // The program has too little to fold: a failed compaction, not a silent success.
  stand.compacts(Compact::TooShort);

  let refused = stand.fold().await.unwrap_err();

  assert_eq!(refused.kind, FaultKind::Refused);
  assert!(refused.message.contains("Not enough messages to compact"), "{refused:?}");
  assert_eq!(stand.context().await, Some(left), "a fold that did not happen leaves the context");

  // The request the fold goes out on fails: the program's own words, and the context stands.
  stand.compacts(Compact::RequestFails);

  let refused = stand.fold().await.unwrap_err();

  assert_eq!(refused.kind, FaultKind::Refused);
  assert!(refused.message.contains("Error during compaction"), "{refused:?}");
  assert_eq!(stand.context().await, Some(left));

  // A program standing on another session than the one the supervisor keeps is told nothing.
  let words = stand.fold_words();

  keep_agent_session(stand.scratch.db(), AGENT, Some(("another", -5))).await.unwrap();
  assert_eq!(stand.fold().await.unwrap_err().kind, FaultKind::Refused);
  assert_eq!(stand.fold_words(), words, "nothing is typed");
  assert_eq!(stand.context().await, Some(left));
  keep_agent_session(stand.scratch.db(), AGENT, Some((held.as_str(), -5))).await.unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn a_session_across_rooms_folds_in_its_program_keeping_its_id() {
  let (stand, _) = after_a_send().await;
  let held = stand.held().await;
  let standing = stand.place.program().unwrap();
  let pid = stand.place.running().unwrap().pid;
  let stands = stand.stands.load(Ordering::SeqCst);
  let typed = stand.herdr.typed().len();
  let words = stand.fold_words();

  assert_eq!(session_named(&standing.command.args), Some(held.as_str()));

  // The fold word goes in: bare, into the program standing, whose send ends on its record.
  let mut folded = stand.ground.events.subscribe::<agency_server::worker_session::told::SessionFolded>();

  stand.compacts(Compact::Folds);
  stand.fold().await.unwrap();

  assert_eq!(stand.fold_words(), words + 1);
  assert_eq!(
    stand.herdr.typed().len(),
    typed,
    "no lead stands before the word, which would make it words"
  );
  assert!(stand.run_ended(), "the place's run of the fold's send ended");
  assert!(stand.sessions.session_run(&stand.session).is_none());
  assert_eq!(stand.held().await, held, "the session keeps its id");
  assert_eq!(stand.place.program().unwrap().identity, standing.identity, "on the command it stood on");
  assert_eq!(stand.place.running().unwrap().pid, pid, "the program was not started again");
  assert_eq!(
    stand
      .place
      .program()
      .unwrap()
      .command
      .env
      .get(agency_server::lines::token::TOKEN_VARIABLE)
      .map(String::as_str),
    Some("a tool token"),
    "the program keeps the token its place handed it"
  );
  assert_eq!(stand.stands.load(Ordering::SeqCst), stands);
  assert_eq!(stand.context().await, None, "what its last send left is no longer what it carries");
  assert_eq!(folded.ready().map(|told| told.session), Some(held.clone()));

  let next = tokio::time::timeout(Duration::from_secs(60), stand.sessions.send(stand.send()))
    .await
    .expect("the send after a fold ends")
    .unwrap();

  assert_eq!(next.outcome, agent_session::Outcome::Answered, "{next:?}");
  assert!(stand.context().await.is_some(), "the send after a fold fills its context again");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_fold_cut_short_stands_the_program_again_on_the_same_session() {
  let (stand, _) = after_a_send().await;
  let held = stand.held().await;
  let stands = stand.stands.load(Ordering::SeqCst);

  // Cut short the word stands back in the box, so the program is stood again on the same session and the next
  // send finds it empty.
  stand.compacts(Compact::CutShort);
  assert_eq!(stand.fold().await.unwrap_err().kind, FaultKind::Refused);
  assert_eq!(stand.held().await, held);

  let again = tokio::time::timeout(Duration::from_secs(60), stand.sessions.send(stand.send()))
    .await
    .expect("the next send is not held up")
    .unwrap();

  assert_eq!(again.outcome, agent_session::Outcome::Answered, "{again:?}");
  assert!(stand.stands.load(Ordering::SeqCst) > stands, "the program stood again");
  assert_eq!(stand.held().await, held, "on the same session");
}

#[test]
fn only_a_program_that_folds_itself_is_refused_for_it() {
  let session = SessionId(AGENT.to_owned());
  let refused = agency_server::herdr_backend::folds_itself(&session, true).unwrap();

  assert_eq!(refused.kind, FaultKind::Refused);
  assert_eq!(
    agency_server::herdr_backend::folds_itself(&session, false).map(|fault| fault.kind),
    None
  );
}

// The handoff send agency asks itself stands among the sends in flight while it goes, so the server started after
// this one takes its note.
#[tokio::test(flavor = "multi_thread")]
async fn a_rooms_handoff_send_is_kept_in_flight_until_its_note_is_taken() {
  let stand = Stand::up_with(Scope::Room("-5".into()), vec![]).await;
  let db = stand.scratch.db();

  stand.scratch.run(r#"UPDATE "supervisors" SET "fold_ratio" = 0.1"#, vec![]).await;
  *stand.held_lines.lock().unwrap() = true;
  tokio::time::timeout(Duration::from_secs(60), stand.sessions.send(stand.send()))
    .await
    .expect("the send ends")
    .unwrap();

  let handing =
    async || in_flight(db).await.unwrap().into_iter().find(|send| send.handoff == Some(Why::Limit));

  within("the handoff send in flight", async {
    while handing().await.is_none() {
      tokio::time::sleep(Duration::from_millis(20)).await;
    }
  })
  .await;
  *stand.held_lines.lock().unwrap() = false;
  within("the note taken", async {
    while handing().await.is_some() {
      tokio::time::sleep(Duration::from_millis(20)).await;
    }
  })
  .await;

  let room = sessions::session(db, AGENT, -5).await.unwrap().unwrap();

  assert_eq!((room.generation, room.handoff.as_deref()), (2, Some("an answer")));
}

// A room's send waits out a handoff send standing for the room, one picked up after a restart among them, so the
// session is not asked for its note again and the send opens after it.
#[tokio::test(flavor = "multi_thread")]
async fn a_rooms_send_waits_out_a_handoff_send_standing_for_it() {
  let stand = Stand::up_with(Scope::Room("-5".into()), vec![]).await;
  let db = stand.scratch.db();
  let standing = InFlight {
    session: format!("{AGENT}@-5"),
    run: "handoff:-5:1".into(),
    key: None,
    agent: AGENT.into(),
    chat_id: Some(-5),
    ledger: None,
    job: None,
    seat: None,
    handoff: Some(Why::Limit),
    started_at: now_ms(),
  };

  keep(db, &standing).await;

  let send = stand.sessions.send(stand.send());

  tokio::pin!(send);
  assert!(
    tokio::time::timeout(Duration::from_millis(500), &mut send).await.is_err(),
    "the send waits"
  );
  forget(db, &standing.run, "its handoff came to an end").await;
  tokio::time::timeout(Duration::from_secs(60), send)
    .await
    .expect("the send ends")
    .unwrap();
}

// A room's session its program no longer holds is let go, and the same send asked again on a fresh one; the
// road walked is told as answered.
#[tokio::test(flavor = "multi_thread")]
async fn a_rooms_send_whose_session_was_lost_is_asked_again_on_a_fresh_one() {
  let stand = Stand::up_with(Scope::Room("-5".into()), vec![]).await;
  let sent = async || {
    tokio::time::timeout(Duration::from_secs(60), stand.sessions.send(stand.send()))
      .await
      .expect("the send ends")
      .unwrap()
  };

  assert_eq!(sent().await.outcome, agent_session::Outcome::Answered);

  let mut walked = stand.ground.events.subscribe::<agency_server::herdr_backend::RoadWalked>();

  let held = sessions::session(stand.scratch.db(), AGENT, -5).await.unwrap().unwrap();

  // A session whose record is gone is one the program would refuse to resume.
  forget_records(stand.ground.roots.data.parent().unwrap(), &held.harness.unwrap().id);

  let words = stand.herdr.prompts().len();
  let again = sent().await;

  assert_eq!(again.outcome, agent_session::Outcome::Answered, "{again:?}");
  assert_eq!(stand.herdr.prompts().len(), words + 1, "asked of the fresh session");
  assert!(walked.ready().is_some_and(|road| road.outcome == "answered"));

  let session = sessions::session(stand.scratch.db(), AGENT, -5).await.unwrap().unwrap();

  assert_eq!(session.generation, 2);
}

// A send of the worker role's session as the session's route lays its work parts on it.
fn role_send(session: &SessionId) -> Send {
  Send {
    session: session.clone(),
    prompt: "Draw the figures.".into(),
    context: SendContext {
      work: Some(WorkParts {
        accounts: Default::default(),
        provider: "deepseek".into(),
        model: "deepseek-flash".into(),
        mapping: Mapping {
          model: "deepseek-flash".into(),
          effort: None,
          tier: None,
          answer_tokens: None,
          thinking: None,
          thinking_budget: None,
          subagent_model: None,
        },
        resume: Resume::Auto,
        cwd: String::new(),
        name: "role-tester-1".into(),
        title: "a run under test".into(),
        chat: 0,
        unit: None,
        user: None,
        work_key: "worker".into(),
        hears_words: true,
        variables: Default::default(),
      }),
      ..SendContext::default()
    },
  }
}

// The one session the role's runs keep, and whether a run holds it.
async fn kept_of_role(stand: &Stand) -> Option<(String, bool)> {
  let rows = store::all(stand.scratch.db(), r#"SELECT "session" FROM "role_sessions""#, vec![])
    .await
    .unwrap();

  assert!(rows.len() <= 1, "one session a key");

  let session: String = rows.first()?.try_get("", "session").unwrap();
  let held = apart_sessions::kept(stand.scratch.db(), &session).await.unwrap().unwrap().held;

  Some((session, held))
}

// A role's run keeps the session it answered on for its next run, which takes it and, coming to no answer,
// gives it back (docs/sessions.md, 「A role's session」).
#[tokio::test(flavor = "multi_thread")]
async fn a_role_run_keeps_its_answered_session_and_gives_it_back_where_no_answer_came() {
  let home = tempfile::tempdir().unwrap();
  let scope = Scope::Apart(Apart {
    provider: "deepseek".into(),
    model: "deepseek-flash".into(),
    cwd: home.path().to_string_lossy().into_owned(),
    role: Some("worker".into()),
    seat: Some("worker-01".into()),
    ..Apart::default()
  });
  let stand = Stand::up_with(scope, vec![]).await;
  let sent = async || {
    tokio::time::timeout(Duration::from_secs(60), stand.sessions.send(role_send(&stand.session)))
      .await
      .expect("the send ends")
      .unwrap()
  };

  let first = sent().await;

  assert_eq!(first.outcome, Outcome::Answered, "{first:?}");

  let (session, held) = kept_of_role(&stand).await.expect("the answered run's session is kept");

  assert!(!held, "no run holds it between two");

  *stand.fails.lock().unwrap() = true;

  let second = sent().await;

  assert_eq!(second.outcome, Outcome::Failed, "{second:?}");
  assert_eq!(kept_of_role(&stand).await, Some((session, false)), "given back for the next run");
}

// A session across rooms on Claude Code's own road whose record is gone is let go, and the same send asked
// again on a fresh one.
#[tokio::test(flavor = "multi_thread")]
async fn a_send_across_rooms_whose_session_was_lost_is_asked_again_on_a_fresh_one() {
  let stand = Stand::up().await;

  store::run(
    stand.scratch.db(),
    r#"UPDATE "supervisors" SET "provider" = 'claude-code', "model" = 'claude-opus-5' WHERE "name" = $1"#,
    vec![AGENT.into()],
  )
  .await
  .unwrap();

  let sent = async || {
    tokio::time::timeout(Duration::from_secs(60), stand.sessions.send(stand.send()))
      .await
      .expect("the send ends")
      .unwrap()
  };

  assert_eq!(sent().await.outcome, Outcome::Answered);

  let held = agent_session(stand.scratch.db(), AGENT).await.unwrap().unwrap();

  forget_records(stand.ground.roots.data.parent().unwrap(), &held);

  let words = stand.herdr.prompts().len();
  let again = sent().await;

  assert_eq!(again.outcome, Outcome::Answered, "{again:?}");
  assert!(stand.herdr.prompts().len() > words);
  assert_ne!(
    agent_session(stand.scratch.db(), AGENT).await.unwrap(),
    Some(held),
    "on a fresh session"
  );
}

fn forget_records(folder: &std::path::Path, session: &str) {
  for entry in std::fs::read_dir(folder).unwrap().flatten() {
    let path = entry.path();

    if entry.file_type().unwrap().is_dir() {
      forget_records(&path, session);
    } else if path.file_stem().is_some_and(|stem| stem == session) {
      std::fs::remove_file(path).unwrap();
    }
  }
}
