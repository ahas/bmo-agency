//! A supervisor's sessions replaced through their handoff whenever its settings move them (docs/supervisors.md,
//! 「Where a supervisor's send runs」, 「A session in each room」, 「Clearing it」; docs/sessions.md, 「A restart
//! hands the session over」): a road moved on a room's supervisor hands each room's session over, a road moved
//! while a room carries a send waits for the send, a reset of a room's session is carried out by its handover, and
//! an ask for the one session across rooms paced by the last one waits rather than being skipped. A clean reset of a
//! room's session opens its generation on no note and marks no handoff lost, and every room handover is told to the
//! receiver so the room shows its line (docs/session-resets.md, 「What a reset is」). A session gone cold is replaced
//! without being asked, unless a person pressed its reset (docs/sessions.md, 「A session gone cold is not asked」).

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use axum::Router;
use axum::extract::Request;
use axum::response::IntoResponse;
use serde_json::{Value, json};
use tokio::net::TcpListener;

use crate::server::reopening::record;
use crate::support::grounds::deployment;
use crate::support::rows::supervisor;
use crate::support::scratch::Scratch;
use agency_server::Service;
use agency_server::config::Config;
use agency_server::herdr_backend::{HerdrSessions, agent_session};
use agency_server::lines::place::{Place, Program};
use agency_server::places::{Ground, Places};
use agency_server::supervisor_run::handoff::Why;
use agency_server::supervisor_run::own_rooms::{mark, session_id};
use agency_server::supervisor_run::replacement;
use agency_server::supervisor_run::sessions;
use agent_host::place::ResidentCommand;
use agent_session::{Send, SendContext, SessionId, Sessions};
use harness_providers::Machine;
use harness_providers::claude_code::ClaudeCode;

const AGENT: &str = "pal-chat";
const CHAT: i64 = -7;

// A deployment of the test's own, with a room's supervisor whose road is Claude Code's opus model and whose room
// session still stands on the sonnet model it was opened on, its program standing on that session.
struct Room {
  scratch: Scratch,
  _home: tempfile::TempDir,
  sessions: HerdrSessions,
  place: Place,
}

async fn room(vars: &[(&str, String)]) -> Room {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let mut env = vec![
    ("HOME".to_owned(), home.path().to_string_lossy().into_owned()),
    ("PATH".to_owned(), "/nowhere".to_owned()),
  ];

  env.extend(vars.iter().map(|(name, value)| ((*name).to_owned(), value.clone())));

  let machine = Machine::with_env(env, home.path().join("data"));

  store::seed::settle(scratch.db(), &deployment(&machine)).await.unwrap();
  supervisor(
    scratch.db(),
    AGENT,
    &[("session_scope", "room".into()), ("prompt_shape", "pieces".into())],
  )
  .await;
  scratch
    .run(
      r#"INSERT INTO "room_sessions" ("agent", "chat_id", "generation", "opened_at", "harness_session", "harness_road")
         VALUES ($1, $2, 1, 1, 's-9', 'claude-code::claude-sonnet-5')"#,
      vec![AGENT.into(), CHAT.into()],
    )
    .await;

  let variables: HashMap<String, String> = HashMap::new();
  let service =
    Service::new(scratch.db().clone(), Config::read(|name| variables.get(name).cloned()).unwrap());
  let ground = Ground::new(&service, &machine, None);
  let place = Place::of(&ground.roots.data, AGENT);
  let resumed = |args: &[&str]| ResidentCommand {
    args: args.iter().map(|arg| (*arg).to_owned()).collect(),
    cwd: home.path().to_path_buf(),
    env: [].into(),
    login_file: None,
  };
  let standing = Program {
    identity: "old-road".into(),
    command: resumed(&["claude", "--model", "claude-sonnet-5"]),
    restart: Some(resumed(&["claude", "--model", "claude-sonnet-5", "--resume", "s-9"])),
    opened: None,
  };

  std::fs::create_dir_all(&place.path).unwrap();
  std::fs::write(place.path.join("program.json"), serde_json::to_vec(&standing).unwrap()).unwrap();

  let sessions = HerdrSessions::new(Places::new(ground, Arc::default()));

  Room {
    scratch,
    _home: home,
    sessions,
    place,
  }
}

impl Room {
  // The lines the handoff runs of the room wrote, oldest first.
  async fn handoff_lines(&self) -> Vec<String> {
    store::all(
      self.scratch.db(),
      r#"SELECT "text" FROM "agent_log" WHERE "agent" = $1 AND "run" LIKE 'handoff:%' ORDER BY "id""#,
      vec![AGENT.into()],
    )
    .await
    .unwrap()
    .iter()
    .map(|row| row.try_get::<String>("", "text").unwrap())
    .collect()
  }

  async fn held(&self) -> sessions::RoomSession {
    sessions::session(self.scratch.db(), AGENT, CHAT)
      .await
      .unwrap()
      .expect("the room's session")
  }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_road_moved_on_a_rooms_supervisor_hands_each_rooms_session_over_before_its_next_generation() {
  let room = room(&[]).await;

  room.sessions.road_moved(AGENT).await;

  // The session is asked for its note in one more send on the road it was opened on; with no program here to write
  // one, the next generation opens all the same, said to have lost its handoff, and the program goes with it.
  let lines = room.handoff_lines().await;

  assert!(lines.iter().any(|line| line.contains("handoff because its road changed")), "{lines:?}");

  let held = room.held().await;

  assert_eq!(held.generation, 2, "the next generation opened after the handover");
  assert!(held.harness.is_none(), "the next generation opens a fresh harness session");
  assert_eq!(
    replacement::room_owed(room.scratch.db(), AGENT, CHAT).await.unwrap(),
    None,
    "the debt is settled"
  );
  assert!(
    replacement::lost(room.scratch.db(), &sessions::room_session_id(AGENT, CHAT))
      .await
      .unwrap(),
    "a generation opened with no note says so on its state"
  );
  assert!(room.place.program().is_none(), "the program on the session that went is taken down");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_road_moved_while_the_room_carries_a_send_signals_nothing_and_hands_over_once_the_send_has_ended()
{
  let room = room(&[]).await;
  let db = room.scratch.db();
  let send = agency_server::run_pickup::InFlight {
    session: sessions::room_session_id(AGENT, CHAT),
    run: "chat:-7:1".into(),
    key: None,
    agent: AGENT.into(),
    chat_id: Some(CHAT),
    ledger: None,
    job: None,
    seat: None,
    handoff: None,
    started_at: agency_server::now_ms(),
  };

  agency_server::run_pickup::keep(db, &send).await;

  // A pin or a model of the catalogue moved while the room's send runs: the handover is owed, nothing is
  // signalled and the send's session stands.
  room.sessions.road_moved(AGENT).await;

  let owed = replacement::room_owed(db, AGENT, CHAT).await.unwrap().expect("the handover is owed");

  assert_eq!((owed.session.as_str(), owed.why), ("s-9", Why::Road));
  assert_eq!((owed.provider.as_str(), owed.model.as_str()), ("claude-code", "claude-sonnet-5"));
  assert!(room.place.program().is_some(), "the program the send stands on is not signalled");
  assert_eq!(room.held().await.generation, 1, "the send's session stands");
  assert!(room.handoff_lines().await.is_empty(), "no handoff runs under the send");

  // The send ended: the pass its end runs makes the handover.
  agency_server::run_pickup::forget(db, &send.run, "the send ended").await;
  room.sessions.settle_pass().await;

  assert!(
    room
      .handoff_lines()
      .await
      .iter()
      .any(|line| line.contains("handoff because its road changed"))
  );
  assert_eq!(room.held().await.generation, 2);
  assert!(room.place.program().is_none());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_reset_asked_of_a_room_session_is_carried_out_by_its_handover_and_settled_with_it() {
  let room = room(&[]).await;
  let db = room.scratch.db();

  room
    .scratch
    .run(
      r#"INSERT INTO "session_resets" ("agent", "chat_id", "asked_by", "asked_at", "reason")
         VALUES ($1, $2, 'owner', 1, 'the generation settings changed')"#,
      vec![AGENT.into(), CHAT.into()],
    )
    .await;

  room.sessions.replace_reset_rooms().await;

  assert!(
    room
      .handoff_lines()
      .await
      .iter()
      .any(|line| line.contains("a reset of its session was asked"))
  );
  assert_eq!(room.held().await.generation, 2);
  assert!(
    !sessions::reset_waiting(db, AGENT, CHAT).await.unwrap(),
    "the handover settled the reset"
  );
  assert!(room.place.program().is_none());
}

// A receiver of the test's own keeping the body of every ask, answering each 204.
async fn bodies() -> (Arc<Mutex<Vec<Value>>>, u16) {
  let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
  let port = listener.local_addr().unwrap().port();
  let heard: Arc<Mutex<Vec<Value>>> = Arc::default();
  let kept = heard.clone();
  let app = Router::new().fallback(move |request: Request| {
    let kept = kept.clone();

    async move {
      let path = request.uri().path().to_owned();

      // Composing a prompt asks who the owner is; that is no handoff the stand-in records.
      if path == "/owner" {
        return axum::Json(json!({ "sender": 7, "senders": [7] })).into_response();
      }

      let bytes = axum::body::to_bytes(request.into_body(), 1 << 20).await.unwrap();
      let body: Value = serde_json::from_slice(&bytes).unwrap_or(Value::Null);

      kept.lock().unwrap().push(json!({ "path": path, "body": body }));
      axum::http::StatusCode::NO_CONTENT.into_response()
    }
  });

  tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });

  (heard, port)
}

#[tokio::test(flavor = "multi_thread")]
async fn a_clean_reset_of_a_room_session_opens_on_no_note_and_is_told_to_the_receiver() {
  let (heard, port) = bodies().await;
  let room = room(&[
    ("BMO_RECEIVER_URL", format!("http://127.0.0.1:{port}")),
    ("BMO_RECEIVER_TOKEN", "receiver-token".to_owned()),
  ])
  .await;
  let db = room.scratch.db();

  room
    .scratch
    .run(
      r#"INSERT INTO "session_resets" ("agent", "chat_id", "asked_by", "asked_at", "reason", "clean")
         VALUES ($1, $2, '7', 1, 'the owner asked', true)"#,
      vec![AGENT.into(), CHAT.into()],
    )
    .await;

  room.sessions.replace_reset_rooms().await;

  let held = room.held().await;

  assert_eq!(held.generation, 2);
  assert_eq!(held.handoff, None, "a clean reset carries no note");
  assert!(
    !replacement::lost(db, &sessions::room_session_id(AGENT, CHAT)).await.unwrap(),
    "a clean start is no handoff lost"
  );
  assert!(!sessions::reset_waiting(db, AGENT, CHAT).await.unwrap(), "the reset is settled");
  assert!(
    room
      .handoff_lines()
      .await
      .iter()
      .any(|line| line.contains("consolidates its brain and writes no note"))
  );
  assert_eq!(
    heard.lock().unwrap().clone(),
    vec![json!({
      "path": format!("/handoffs/{AGENT}"),
      "body": {
        "reason": "a clean reset of its session was asked",
        "room": CHAT,
        "cause": "reset",
        "clean": true,
        "by": 7,
        "ask": false
      }
    })],
    "the receiver is told once, asking no session"
  );
}

// What a receiver of the test's own was asked for: each agent whose handoff was asked, when.
type Asked = Arc<Mutex<Vec<(String, Instant)>>>;

async fn receiver() -> (Asked, u16) {
  let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
  let port = listener.local_addr().unwrap().port();
  let asked: Asked = Arc::default();
  let kept = asked.clone();
  let app = Router::new().fallback(move |request: Request| {
    let kept = kept.clone();

    async move {
      if request.uri().path() == "/owner" {
        return axum::Json(json!({ "sender": 7, "senders": [7] })).into_response();
      }

      let agent = request.uri().path().rsplit('/').next().unwrap_or_default().to_owned();

      kept.lock().unwrap().push((agent, Instant::now()));
      axum::Json(json!({ "path": "/handoffs/agent.md", "bytes": 12 })).into_response()
    }
  });

  tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });

  (asked, port)
}

#[tokio::test(flavor = "multi_thread")]
async fn an_ask_sooner_than_the_pace_after_the_last_waits_out_the_rest_and_is_made_never_skipped() {
  let (asked, port) = receiver().await;
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let agent = "chat-agent";
  let machine = Machine::with_env(
    [
      ("HOME".to_owned(), home.path().to_string_lossy().into_owned()),
      ("PATH".to_owned(), "/nowhere".to_owned()),
      ("BMO_RECEIVER_URL".to_owned(), format!("http://127.0.0.1:{port}")),
      ("BMO_RECEIVER_TOKEN".to_owned(), "receiver-token".to_owned()),
    ],
    home.path().join("data"),
  );

  store::seed::settle(scratch.db(), &deployment(&machine)).await.unwrap();
  supervisor(
    scratch.db(),
    agent,
    &[("session_id", "s-1".into()), ("system_hash", "the prompt".into())],
  )
  .await;

  let variables: HashMap<String, String> = HashMap::new();
  let service =
    Service::new(scratch.db().clone(), Config::read(|name| variables.get(name).cloned()).unwrap());
  let sessions = HerdrSessions::new(Places::new(Ground::new(&service, &machine, None), Arc::default()));
  let pace = Duration::from_millis(300);

  sessions.pace_handoffs(pace);

  // The session was asked for its handoff a moment ago, and its road moves again now.
  let began = Instant::now();

  agency_server::queue::settings::set(
    scratch.db(),
    &format!("handoff_asked:{agent}:0"),
    &agency_server::now_ms().to_string(),
  )
  .await
  .unwrap();
  sessions.replaced_road(agent).await;

  let asked = asked.lock().unwrap().clone();

  assert_eq!(asked.len(), 1, "the ask is made, not skipped: {asked:?}");
  assert!(
    asked[0].1.duration_since(began) >= pace - Duration::from_millis(50),
    "the ask waited out the rest of the pace"
  );
  assert!(
    agent_session(scratch.db(), agent).await.unwrap().is_none(),
    "the old session is let go after it"
  );
  assert_eq!(replacement::owed(scratch.db(), agent).await.unwrap(), None, "the debt is settled");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_lost_handoff_is_told_until_a_send_begun_after_it_answers_and_survives_the_send_it_was_lost_under()
 {
  let scratch = Scratch::new().await;
  let db = scratch.db();
  let session = sessions::room_session_id(AGENT, CHAT);
  let under = agency_server::now_ms() - 1;

  // A send that began before the handover at its head lost the note: the receiver composed it without the
  // transcript, so its answer leaves the word for the next send.
  replacement::lose(db, &session).await.unwrap();
  replacement::answered_since(db, &session, under).await.unwrap();
  assert!(
    replacement::lost(db, &session).await.unwrap(),
    "the send it was lost under keeps it told"
  );

  // The next send, begun after, opened on the transcript: its answer lets the word go.
  let after = agency_server::now_ms() + 1;

  replacement::answered_since(db, &session, after).await.unwrap();
  assert!(!replacement::lost(db, &session).await.unwrap());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_room_being_moved_takes_no_send_and_hands_nothing_over_until_the_move_is_done() {
  let room = room(&[]).await;
  let db = room.scratch.db();
  let busy = agent_session::FaultKind::Busy;
  let held = room.sessions.hold_rooms(CHAT, -8).await.unwrap_or_else(|why| panic!("{why:?}"));
  let sent = room
    .sessions
    .send(Send {
      session: SessionId(sessions::room_session_id(AGENT, CHAT)),
      prompt: "hello".into(),
      context: SendContext::default(),
    })
    .await;

  assert_eq!(sent.unwrap_err().kind, busy);
  assert_eq!(room.sessions.hold_rooms(-8, -6).await.err().map(|why| why.kind), Some(busy));

  room.sessions.road_moved(AGENT).await;

  assert!(
    replacement::room_owed(db, AGENT, CHAT).await.unwrap().is_some(),
    "the handover stays owed"
  );
  assert_eq!(room.held().await.generation, 1);

  drop(held);
  room.sessions.settle_pass().await;

  assert_eq!(room.held().await.generation, 2, "the pass after the move makes it");
}

// The room's session as one that last answered at `at`.
async fn room_answered(room: &Room, at: i64) {
  room
    .scratch
    .run(
      r#"UPDATE "room_sessions" SET "answered_at" = $1 WHERE "agent" = $2"#,
      vec![at.into(), AGENT.into()],
    )
    .await;
}

async fn reset_asked(scratch: &Scratch, agent: &str, chat_id: Option<i64>, reason: &str, clean: bool) {
  scratch
    .run(
      r#"INSERT INTO "session_resets" ("agent", "chat_id", "asked_by", "asked_at", "reason", "clean")
         VALUES ($1, $2, '7', 1, $3, $4)"#,
      vec![agent.into(), chat_id.into(), reason.into(), clean.into()],
    )
    .await;
}

fn saved() -> &'static str {
  &policy::control_words::CONTROL_WORDS.supervisors.reset_reason
}

fn pressed() -> &'static str {
  &policy::control_words::CONTROL_WORDS.sessions.asked
}

#[test]
fn a_session_is_cold_past_its_providers_cache_lifetime_and_never_where_that_is_unknown() {
  let hour = 3_600_000;
  let cold = |provider, answered_at| replacement::cold(provider, "claude-sonnet-5", answered_at, 10 * hour);

  assert!(!cold("claude-code", Some(10 * hour - 1)));
  assert!(cold("claude-code", Some(9 * hour)));
  assert!(!cold("no-such-provider", Some(1)), "no lifetime declared");
  assert!(!cold("claude-code", None), "no answer known");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_cold_rooms_session_is_replaced_without_being_asked() {
  for reset in [false, true] {
    let (heard, port) = bodies().await;
    let room = room(&[
      ("BMO_RECEIVER_URL", format!("http://127.0.0.1:{port}")),
      ("BMO_RECEIVER_TOKEN", "receiver-token".to_owned()),
    ])
    .await;
    let db = room.scratch.db();
    let session = sessions::room_session_id(AGENT, CHAT);

    room_answered(&room, 1).await;

    if reset {
      reset_asked(&room.scratch, AGENT, Some(CHAT), saved(), false).await;
      room.sessions.replace_reset_rooms().await;
    } else {
      room.sessions.road_moved(AGENT).await;
    }

    assert!(room.handoff_lines().await.is_empty(), "no handoff runs");
    assert_eq!(room.held().await.generation, 2);
    assert!(room.place.program().is_none(), "the program on the session that went is taken down");
    assert!(replacement::lost(db, &session).await.unwrap());
    assert!(replacement::skipped(db, &session).await.unwrap(), "lost on purpose");
    assert!(!sessions::reset_waiting(db, AGENT, CHAT).await.unwrap());
    assert_eq!(heard.lock().unwrap().len(), 1, "the room is told once");
    assert_eq!(heard.lock().unwrap()[0]["body"]["ask"], json!(false));
  }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_cold_rooms_session_is_still_asked_for_a_pressed_or_clean_reset_and_a_warm_one_for_any() {
  for (reason, clean, at) in [(pressed(), false, 1), (saved(), true, 1), (saved(), false, i64::MAX)] {
    let room = room(&[]).await;

    room_answered(&room, at).await;
    reset_asked(&room.scratch, AGENT, Some(CHAT), reason, clean).await;
    room.sessions.replace_reset_rooms().await;

    assert!(!room.handoff_lines().await.is_empty(), "{reason} {clean} {at}");
    assert!(
      !replacement::skipped(room.scratch.db(), &sessions::room_session_id(AGENT, CHAT))
        .await
        .unwrap()
    );
  }
}

// A supervisor of the agent scope holding a session that last answered at `at`, its receiver keeping every ask.
async fn across(at: i64) -> (Scratch, tempfile::TempDir, HerdrSessions, Arc<Mutex<Vec<Value>>>) {
  let (heard, port) = bodies().await;
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let machine = Machine::with_env(
    [
      ("HOME".to_owned(), home.path().to_string_lossy().into_owned()),
      ("PATH".to_owned(), "/nowhere".to_owned()),
      ("BMO_RECEIVER_URL".to_owned(), format!("http://127.0.0.1:{port}")),
      ("BMO_RECEIVER_TOKEN".to_owned(), "receiver-token".to_owned()),
    ],
    home.path().join("data"),
  );

  store::seed::settle(scratch.db(), &deployment(&machine)).await.unwrap();
  supervisor(
    scratch.db(),
    AGENT,
    &[
      ("session_id", "s-1".into()),
      ("last_mode", "claude-code".into()),
      ("last_model", "claude-sonnet-5".into()),
      ("answered_at", at.into()),
    ],
  )
  .await;

  let variables: HashMap<String, String> = HashMap::new();
  let service =
    Service::new(scratch.db().clone(), Config::read(|name| variables.get(name).cloned()).unwrap());
  let sessions = HerdrSessions::new(Places::new(Ground::new(&service, &machine, None), Arc::default()));

  (scratch, home, sessions, heard)
}

#[tokio::test(flavor = "multi_thread")]
async fn the_one_session_across_rooms_is_asked_only_while_warm_or_where_a_person_pressed() {
  for (at, press, asks) in [(1, false, false), (i64::MAX, false, true), (1, true, true)] {
    let (scratch, _home, sessions, heard) = across(at).await;

    if press {
      reset_asked(&scratch, AGENT, None, pressed(), false).await;
    }

    replacement::owe(scratch.db(), AGENT, &policy::handoff::HANDOFF.reasons.road)
      .await
      .unwrap();
    assert!(sessions.settle_owed(AGENT).await);

    let heard = heard.lock().unwrap().clone();

    assert_eq!(heard.len(), 1, "{heard:?}");
    assert_eq!(heard[0]["body"]["ask"] == json!(false), !asks, "{at} {press}: {heard:?}");
    assert_eq!(replacement::skipped(scratch.db(), AGENT).await.unwrap(), !asks);
    assert!(agent_session(scratch.db(), AGENT).await.unwrap().is_none(), "the session is let go");
  }
}

// The record of a supervisor's session on the machine's own login, its last answer `idle_ms` ago and long.
fn long_record(home: &std::path::Path, session: &str, idle_ms: i64) -> i64 {
  let roots = harness_machine::supervisor_prompt::Roots {
    assets: home.to_path_buf(),
    data: home.join("data"),
  };
  let cwd = harness_machine::supervisor_prompt::folder(&roots, AGENT);
  let answered = agency_server::now_ms() - idle_ms;

  record(
    &ClaudeCode::records_under(&home.join(".claude"), &cwd, session).remove(0),
    answered,
    200_000,
  );
  answered
}

#[tokio::test(flavor = "multi_thread")]
async fn a_cooled_long_session_across_rooms_is_replaced_unasked_with_no_room_line() {
  let (scratch, home, sessions, heard) = across(1).await;

  long_record(home.path(), "s-1", 2 * 3_600_000);
  sessions.reopen_cooled().await;

  let heard = heard.lock().unwrap().clone();

  assert_eq!(heard.len(), 1, "{heard:?}");
  assert_eq!(
    (&heard[0]["body"]["ask"], &heard[0]["body"]["line"], &heard[0]["body"]["cause"]),
    (&json!(false), &json!(false), &json!("other"))
  );
  assert!(replacement::skipped(scratch.db(), AGENT).await.unwrap());
  assert!(agent_session(scratch.db(), AGENT).await.unwrap().is_none());
  assert_eq!(replacement::owed(scratch.db(), AGENT).await.unwrap(), None);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_cooled_debt_is_dropped_once_the_session_is_warm_and_gives_way_to_any_other() {
  let (scratch, home, sessions, heard) = across(1).await;
  let db = scratch.db();
  let reasons = &policy::handoff::HANDOFF.reasons;

  long_record(home.path(), "s-1", 0);
  replacement::owe(db, AGENT, &reasons.cold).await.unwrap();

  assert!(!sessions.settle_owed(AGENT).await);
  assert_eq!(replacement::owed(db, AGENT).await.unwrap(), None);
  assert_eq!(agent_session(db, AGENT).await.unwrap().as_deref(), Some("s-1"));
  assert!(heard.lock().unwrap().is_empty());

  replacement::owe(db, AGENT, &reasons.cold).await.unwrap();
  replacement::owe(db, AGENT, &reasons.road).await.unwrap();
  replacement::owe(db, AGENT, &reasons.cold).await.unwrap();

  assert_eq!(replacement::owed(db, AGENT).await.unwrap().as_ref(), Some(&reasons.road));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_cooled_long_rooms_session_opens_anew_marked_under_the_id_its_sends_go_by() {
  for own in [false, true] {
    let (heard, port) = bodies().await;
    let room = room(&[
      ("BMO_RECEIVER_URL", format!("http://127.0.0.1:{port}")),
      ("BMO_RECEIVER_TOKEN", "receiver-token".to_owned()),
    ])
    .await;
    let db = room.scratch.db();

    if own {
      mark(db, AGENT, CHAT, true).await.unwrap();
    }

    let answered = long_record(room._home.path(), "s-9", 2 * 3_600_000);

    room_answered(&room, answered).await;
    room.sessions.reopen_cooled().await;

    let id = if own {
      session_id(AGENT, &CHAT.to_string())
    } else {
      sessions::room_session_id(AGENT, CHAT)
    };

    assert_eq!(room.held().await.generation, 2, "{own}");
    assert!(room.handoff_lines().await.is_empty(), "no handoff runs");
    assert!(replacement::skipped(db, &id).await.unwrap(), "{own}");
    assert_eq!(replacement::room_owed(db, AGENT, CHAT).await.unwrap(), None);
    assert_eq!(heard.lock().unwrap().len(), 1);
    assert_eq!(heard.lock().unwrap()[0]["body"]["line"], json!(false));
  }
}
