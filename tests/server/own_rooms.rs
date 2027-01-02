//! A room with a program of its own (docs/supervisors.md, 「A room with a program of its own」): its session id
//! names the room apart from the supervisor's main sessions, its place is keyed apart from the main one and
//! holds a lock of its own, and a room that moves between the two marks its session row and stands where it
//! moved to. Its sends reach the room's own place on every road: the settings, the status line and the hooks
//! name that place, so the door sees the program drawn and takes its prompt, and a replacement the lane owes
//! is settled before a waiting send goes out, so the send stands the road the row names now.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use agent_host::identity::ProcessIdentity;
use axum::Router;
use axum::extract::Request;
use axum::response::IntoResponse;
use serde_json::{Value, json};
use tokio::net::TcpListener;
use tokio::sync::Notify;

use agency_server::Service;
use agency_server::config::Config;
use agency_server::control::{Front, router};
use agency_server::door::place_run::{BackgroundLine, Launch, background_file, read_run};
use agency_server::herdr_backend::{HerdrSessions, SessionChanged, id_of, scope_of};
use agency_server::lines::chat::{ChatLaunch, RoomContext, chat_run};
use agency_server::lines::place::{Place, Program};
use agency_server::now_ms;
use agency_server::personal_apps::POCKET_VARIABLE;
use agency_server::places::locks::{agent_lock_path, try_hold};
use agency_server::places::{Ground, Places};
use agency_server::run_pickup::{InFlight, keep};
use agency_server::supervisor_run::handoff::Why;
use agency_server::supervisor_run::own_rooms::{
  Lane, held_rooms, live_place_key, mark, moved_to, place_key, place_named, places_of, room_place,
  supervisor_of,
};
use agency_server::supervisor_run::replacement;
use agency_server::supervisor_run::room_settings::{supervisor_at, supply_name};
use agency_server::supervisor_run::sessions::{self, open_generation};
use agency_server::supply::chosen_for;
use agent_host::place::ResidentCommand;
use agent_session::{FaultKind, Outcome, RoomBlock, Scope, Send, SendContext, SessionId, Sessions};
use harness_providers::claude_code::ClaudeCode;

use crate::server::reopening::record;
use crate::support::access;
use crate::support::common::herdr::HerdrModel;
use crate::support::grounds::{empty_registry, seeded, signed_in};
use crate::support::resident::{ground_over_herdr, read_working, record_of, stood, written};
use crate::support::rows::{own_key, room_settings, supervisor};
use crate::support::scratch::Scratch;

fn ground(scratch: &Scratch, data: &std::path::Path) -> Ground {
  let variables: HashMap<String, String> = HashMap::new();
  let service =
    Service::new(scratch.db().clone(), Config::read(|name| variables.get(name).cloned()).unwrap());
  let machine = harness_providers::Machine::with_env(
    [
      ("PATH".to_owned(), "/usr/bin:/bin".to_owned()),
      ("HOME".to_owned(), data.to_string_lossy().into_owned()),
    ],
    data.to_path_buf(),
  );

  Ground::new(&service, &machine, None)
}

#[test]
fn a_rooms_own_session_reads_back_as_its_own_scope_and_a_plain_room_does_not() {
  let own = id_of("supervisor-a", &Scope::OwnRoom("7".into())).unwrap();

  assert_eq!(own, SessionId("supervisor-a@own-7".into()));
  assert_eq!(scope_of(&own), ("supervisor-a".to_owned(), Scope::OwnRoom("7".into())));
  assert_eq!(
    scope_of(&SessionId("supervisor-a@-1001".into())),
    ("supervisor-a".to_owned(), Scope::Room("-1001".into()))
  );
}

#[test]
fn a_rooms_own_place_names_its_supervisor_and_room_and_no_other_name_reads_as_one() {
  let key = place_key("supervisor-a", "-1001");

  assert_eq!(key, "own--1001_supervisor-a");
  assert_eq!(place_named(&key), Some(("supervisor-a", "-1001")));
  assert_eq!(supervisor_of(&key), "supervisor-a");
  assert_eq!(supervisor_of("supervisor-a"), "supervisor-a");

  for other in ["supervisor-a", "own-7", "checkout_own-7_a", "own-x_supervisor-a"] {
    assert_eq!(place_named(other), None, "{other}");
  }
}

#[test]
fn a_live_talk_s_session_and_place_read_back_as_its_own_and_not_as_a_room_s() {
  let live = id_of("supervisor-a", &Scope::LiveTalk("-1001".into())).unwrap();

  assert_eq!(live, SessionId("supervisor-a@live--1001".into()));
  assert_eq!(scope_of(&live), ("supervisor-a".to_owned(), Scope::LiveTalk("-1001".into())));

  let key = live_place_key("supervisor-a", "-1001");

  assert_eq!(key, "live--1001_supervisor-a");
  assert_eq!(place_named(&key), Some(("supervisor-a", "-1001")));
  assert_eq!(supervisor_of(&key), "supervisor-a");
}

#[tokio::test]
async fn a_live_lane_keeps_its_session_apart_from_the_room_s_and_is_no_room_with_a_program_of_its_own() {
  let scratch = Scratch::new().await;
  let db = scratch.db();
  let live = Lane::Live {
    agent: "supervisor-a",
    chat_id: 7,
  };
  let own = Lane::Own {
    agent: "supervisor-a",
    chat_id: 7,
  };

  live.keep(db, Some(("harness-live", 7))).await.unwrap();

  assert_eq!(live.held(db).await.unwrap().as_deref(), Some("harness-live"));
  assert_eq!(own.held(db).await.unwrap(), None);
  assert!(held_rooms(db, "supervisor-a").await.is_empty());
}

// Two programs of one supervisor stand at once: the room's own place keeps a lock of its own, so a send holding
// the main program's lock never holds a send of that room, and the supervisor's places are listed from disk.
#[test]
fn a_rooms_own_program_takes_a_lock_the_main_program_does_not_hold() {
  let data = tempfile::tempdir().unwrap();
  let own = place_key("supervisor-a", "7");
  let main_held = try_hold(&agent_lock_path(data.path(), "supervisor-a")).expect("the main lock is free");

  assert!(try_hold(&agent_lock_path(data.path(), &own)).is_some());
  assert!(try_hold(&agent_lock_path(data.path(), "supervisor-a")).is_none());
  drop(main_held);

  let places = agency_server::lines::place::places_dir(data.path());

  for name in [own.as_str(), "supervisor-b", &place_key("supervisor-b", "8")] {
    std::fs::create_dir_all(places.join(name)).unwrap();
  }

  assert_eq!(places_of(data.path(), "supervisor-a"), vec!["supervisor-a".to_owned(), own]);
}

#[tokio::test]
async fn a_room_that_comes_to_keep_a_program_of_its_own_is_marked_and_stands_in_its_own_place() {
  let scratch = Scratch::new().await;
  let data = tempfile::tempdir().unwrap();
  let ground = ground(&scratch, data.path());
  let db = scratch.db();

  // A room with no session yet stands where its send says and marks nothing.
  assert_eq!(moved_to(&ground, "supervisor-a", 7, true).await, place_key("supervisor-a", "7"));
  assert_eq!(room_place(db, "supervisor-a", 7).await.unwrap(), "supervisor-a");

  open_generation(db, "supervisor-a", 7).await.unwrap();
  mark(db, "supervisor-a", 7, true).await.unwrap();
  assert_eq!(room_place(db, "supervisor-a", 7).await.unwrap(), place_key("supervisor-a", "7"));

  // The room going back to the main program is marked so, and its handover stands there.
  assert_eq!(moved_to(&ground, "supervisor-a", 7, false).await, "supervisor-a");
  assert_eq!(room_place(db, "supervisor-a", 7).await.unwrap(), "supervisor-a");
}

#[tokio::test]
async fn a_rooms_own_lane_keeps_its_session_and_its_road_apart_from_another_rooms() {
  let scratch = Scratch::new().await;
  let db = scratch.db();
  let seven = Lane::Own {
    agent: "supervisor-a",
    chat_id: 7,
  };
  let eight = Lane::Own {
    agent: "supervisor-a",
    chat_id: 8,
  };

  assert_eq!(seven.session(), "supervisor-a@own-7");
  assert_eq!(seven.place(), place_key("supervisor-a", "7"));
  assert_eq!(seven.reset_room(), Some(7));
  assert_eq!(seven.held(db).await.unwrap(), None);

  seven.keep(db, Some(("harness-7", 7))).await.unwrap();
  seven.note_answer(db, "provider-a", Some("model-a"), Some("high")).await.unwrap();
  seven.mark_system(db, "hash-7").await.unwrap();

  assert_eq!(seven.held(db).await.unwrap().as_deref(), Some("harness-7"));
  assert_eq!(seven.last_mode(db).await.unwrap().as_deref(), Some("provider-a"));
  assert_eq!(seven.last_answered(db).await, Some(("provider-a".to_owned(), "model-a".to_owned())));
  assert_eq!(seven.system_hash(db).await.unwrap().as_deref(), Some("hash-7"));
  assert_eq!(eight.held(db).await.unwrap(), None);
  assert_eq!(held_rooms(db, "supervisor-a").await, vec![7]);

  let answered = seven.answered_at(db).await.unwrap().expect("the kept session answered");

  sessions::touch_answered(db, "harness-7").await.unwrap();
  assert!(seven.answered_at(db).await.unwrap().is_some_and(|at| at >= answered));

  // Letting the session go keeps the row's road but holds no session any more.
  seven.keep(db, None).await.unwrap();
  assert_eq!(seven.answered_at(db).await.unwrap(), None);
  assert_eq!(seven.held(db).await.unwrap(), None);
  assert!(held_rooms(db, "supervisor-a").await.is_empty());
}

// --- The room's own program through a road move and an owed replacement.
//
// The door reads a room's own place for its send: the program is drawn by the status line its settings name,
// its send ends by the stop hook they name, and its words go in once it is drawn. So the settings, the status
// line and the hooks must name the room's own place, not the supervisor's main one (where another room's send
// would show and this room's program would read as never drawn, leaving its prompt unsubmitted); and a send
// that finds its lane owing a replacement must settle it before going out, so it stands the road the row
// names now rather than resuming the session that just went (docs/sessions.md, 「Session replacement」).

pub const AGENT: &str = "own-room-supervisor";
pub const CHAT: i64 = 7;
// The harness session the room held on the road its supervisor's row moved off.
const OLD_SESSION: &str = "harness-old";

// A deployment of the test's own: a supervisor of the agent scope whose room keeps a program of its own, a
// herdr of the test's own, and a tool host issuing the program its session token. Where `receiver` names a
// port, the handoff asks go there.
pub struct Stand {
  pub scratch: Scratch,
  pub _home: tempfile::TempDir,
  pub ground: Arc<Ground>,
  pub sessions: Arc<HerdrSessions>,
  pub places: Places,
  pub herdr: HerdrModel,
  pub pane: String,
}

pub async fn stand(receiver: Option<u16>) -> Stand {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();

  crate::support::grounds::standalone(&home.path().join("data"));
  seeded(scratch.db(), home.path()).await;

  // The supervisor's owner's Claude login, signed in, as the accounts list holds it.
  let login = home.path().join("logins/main");

  signed_in(&login);
  scratch
    .run(
      r#"INSERT INTO "claude_accounts" ("id", "name", "place", "enabled", "credential_kind", "credential_path",
                                         "added_at", "owner_account")
         VALUES ('main', 'main', 1, 1, 'directory', $1, 1, $2)
         ON CONFLICT ("id") DO UPDATE SET "credential_path" = $1, "owner_account" = $2"#,
      vec![login.to_string_lossy().into_owned().into(), crate::support::grounds::SEED_OWNER.into()],
    )
    .await;
  supervisor(scratch.db(), AGENT, &[("serves_platform", 1i64.into()), ("account", "main".into())]).await;

  // The room keeps a program of its own.
  open_generation(scratch.db(), AGENT, CHAT).await.unwrap();
  mark(scratch.db(), AGENT, CHAT, true).await.unwrap();

  let mut extra = vec![(POCKET_VARIABLE.to_owned(), empty_registry(home.path()))];

  if let Some(port) = receiver {
    extra.push(("BMO_RECEIVER_URL".to_owned(), format!("http://127.0.0.1:{port}")));
    extra.push(("BMO_RECEIVER_TOKEN".to_owned(), "receiver-token".to_owned()));
  }

  let (herdr, ground) = ground_over_herdr(&scratch, home.path(), AGENT, extra);
  let (_, pane) = herdr.workspace("own", Value::Null, None);

  herdr.agent_status(&pane, "idle");

  let places = Places::new(ground, Arc::default());
  let ground = places.ground.clone();
  let sessions = Arc::new(HerdrSessions::new(places.clone()));

  Stand {
    scratch,
    _home: home,
    ground,
    sessions,
    places,
    herdr,
    pane,
  }
}

// A receiver of the test's own: each handoff ask it hears is kept, and answered with a written note.
async fn receiver() -> (Arc<Mutex<Vec<String>>>, u16) {
  let heard: Arc<Mutex<Vec<String>>> = Arc::default();
  let kept = heard.clone();
  let port = receiver_doing(move |agent| {
    kept.lock().unwrap().push(agent);
    std::future::ready(())
  })
  .await;

  (heard, port)
}

// A receiver that does `asked` with the session it is asked about before it answers with a written note.
async fn receiver_doing<F>(asked: impl Fn(String) -> F + Clone + std::marker::Send + Sync + 'static) -> u16
where
  F: Future<Output = ()> + std::marker::Send + 'static,
{
  let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
  let port = listener.local_addr().unwrap().port();
  let app = Router::new().fallback(move |request: Request| {
    let asked = asked.clone();

    async move {
      if request.uri().path() == "/owner" {
        return axum::Json(json!({ "sender": 7, "senders": [7] })).into_response();
      }

      let agent = request.uri().path().rsplit('/').next().unwrap_or_default().to_owned();

      asked(agent).await;
      axum::Json(json!({ "path": "/handoffs/agent.md", "bytes": 12 })).into_response()
    }
  });

  tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });

  port
}

/// How a played program answers: the tokens its answer reads, and, where named, what it waits for between
/// writing its words and ending its send.
pub struct Played {
  pub input_tokens: i64,
  pub release: Option<Arc<tokio::sync::Notify>>,
}

impl Default for Played {
  fn default() -> Self {
    Self {
      input_tokens: 1_000,
      release: None,
    }
  }
}

// The room's own program, played as Claude Code stands: it reads the settings its launch names and writes its
// status line's calls and its stop hook where those commands are told to write, as the `bmo agent status` and
// hook verbs do with their `--place`. Where the composition named the supervisor's main place instead, the
// door reading the room's own place never sees the program drawn, and its prompt goes unsubmitted.
pub struct OwnProgram {
  pub herdr: HerdrModel,
  pub place: Place,
  pub pane: String,
}

impl OwnProgram {
  // The settings the standing program was launched with.
  fn settings(&self) -> Value {
    Self::settings_of(&self.place.program().expect("the program stands").command.args)
  }

  // The settings a launch names, by the `--settings` of its command.
  fn settings_of(args: &[String]) -> Value {
    let at = args.iter().position(|arg| arg == "--settings").expect("the launch names its settings");

    serde_json::from_str(&std::fs::read_to_string(&args[at + 1]).unwrap()).unwrap()
  }

  // The place a status-line or hook command of the settings writes into: the `--place` its quoted words name.
  fn written_to(&self, settings: &Value, event: &str) -> PathBuf {
    let command = match event {
      "status" => settings["statusLine"]["command"].as_str().unwrap_or_default().to_owned(),
      other => settings["hooks"][other][0]["hooks"][0]["command"]
        .as_str()
        .unwrap_or_default()
        .to_owned(),
    };
    let words: Vec<&str> = command.split('\'').filter(|word| !word.trim().is_empty()).collect();
    let at = words.iter().position(|word| *word == "--place");

    at.and_then(|at| words.get(at + 1))
      .map_or_else(|| self.place.path.clone(), PathBuf::from)
  }

  fn stood(&self) {
    let Some(program) = self.place.program() else { return };

    // Only a launch of the line's own, which names its settings, is a program this room's door stands; the
    // old road's row left behind by a test is not played.
    if !program.command.args.iter().any(|arg| arg == "--settings") {
      return;
    }

    let Some(at) = stood(&self.place, &self.pane) else { return };

    // The call as the program draws itself, which says it is up — where its own settings tell it to.
    let status = self.written_to(&Self::settings_of(&program.command.args), "status");

    written(&status.join("status.jsonl"), &[json!({ "at": at, "payload": {} })]);
  }

  async fn answers(&self, record: &Path, words: &str, played: &Played) {
    self.herdr.agent_status(&self.pane, "working");
    written(record, &[json!({ "type": "user", "message": { "role": "user", "content": words } })]);
    read_working(&self.herdr).await;

    let session = record.file_stem().unwrap().to_string_lossy().into_owned();

    written(
      record,
      &[json!({ "type": "assistant", "message": {
        "id": format!("m-{}", now_ms()), "model": "claude-opus-5", "role": "assistant",
        "content": [{ "type": "text", "text": "the room's answer" }],
        "usage": { "input_tokens": played.input_tokens, "output_tokens": 5 },
      }})],
    );

    if let Some(release) = &played.release {
      release.notified().await;
    }

    written(record, &[json!({ "type": "system", "subtype": "turn_duration" })]);
    let settings = self.settings();
    let hooks = self.written_to(&settings, "Stop");

    written(
      &hooks.join("hooks.jsonl"),
      &[json!({ "at": now_ms(), "kind": "stop", "payload": { "session_id": session } })],
    );
    tokio::time::sleep(Duration::from_millis(20)).await;
    let status = self.written_to(&settings, "status");

    written(
      &status.join("status.jsonl"),
      &[json!({ "at": now_ms(), "payload": { "session_id": session } })],
    );
    self.herdr.agent_status(&self.pane, "idle");
  }

  pub async fn run(self) {
    self.run_as(Played::default()).await;
  }

  pub async fn run_as(self, played: Played) {
    let mut seen = 0;

    loop {
      self.stood();

      let prompts = self.herdr.prompts();

      for (_, words) in prompts.iter().skip(seen) {
        let record = record_of(&self.place).expect("a prompt goes into a program standing on a session");

        self.answers(&record, words, &played).await;
      }

      seen = prompts.len();
      tokio::time::sleep(Duration::from_millis(20)).await;
    }
  }
}

// The program as the door's place sees it before any send stood it: the old road's, resuming the session the
// lane still held.
fn old_program(home: &Path) -> Program {
  let command = |resume: bool| ResidentCommand {
    args: {
      let mut args = vec!["claude".into(), "--model".into(), "claude-sonnet-5".into()];

      if resume {
        args.extend(["--resume".into(), OLD_SESSION.into()]);
      }

      args
    },
    cwd: home.to_path_buf(),
    env: [].into(),
    login_file: None,
  };

  Program {
    identity: "old-road".into(),
    command: command(false),
    restart: Some(command(true)),
    opened: None,
  }
}

fn send(prompt: &str) -> Send {
  Send {
    session: SessionId(format!("{AGENT}@own-{CHAT}")),
    prompt: prompt.into(),
    context: SendContext {
      room: Some(RoomBlock {
        chat_id: CHAT,
        text: "the room's block".into(),
        mark: "[a]".into(),
      }),
      ..SendContext::default()
    },
  }
}

// After its supervisor's road moved, the room's first send stands a fresh program in the room's own place:
// the settings, the status line and the hooks name that place, so the door sees the program drawn, puts the
// prompt in and reads the answer — never leaving the words unsubmitted on a place the door does not read.
#[tokio::test(flavor = "multi_thread")]
async fn a_rooms_first_send_after_a_road_move_stands_its_program_in_its_own_place() {
  let stand = stand(None).await;
  let lane = Lane::Own {
    agent: AGENT,
    chat_id: CHAT,
  };
  let own = Place::of(&stand.ground.roots.data, &lane.place());
  let main = Place::of(&stand.ground.roots.data, AGENT);

  lane.keep(stand.scratch.db(), Some((OLD_SESSION, CHAT))).await.unwrap();
  std::fs::create_dir_all(&own.path).unwrap();
  std::fs::write(
    own.path.join("program.json"),
    serde_json::to_vec(&old_program(stand._home.path())).unwrap(),
  )
  .unwrap();

  // The road moves on the row: the room's program on the session that went is taken down with it.
  stand.sessions.replaced_road(AGENT).await;

  assert!(own.program().is_none(), "the old program went with the session");
  assert!(lane.held(stand.scratch.db()).await.unwrap().is_none(), "the session was let go");

  tokio::spawn(
    OwnProgram {
      herdr: stand.herdr.clone(),
      place: Place::of(&stand.ground.roots.data, &lane.place()),
      pane: stand.pane.clone(),
    }
    .run(),
  );

  let ended = tokio::time::timeout(Duration::from_secs(90), stand.sessions.send(send("hello")))
    .await
    .expect("the send ends")
    .unwrap();

  assert_eq!(ended.outcome, Outcome::Answered, "{ended:?}");

  // The program drew itself where the door reads it: the room's own place holds its settings, its status line
  // and its hooks, and the supervisor's main place holds none of them.
  assert!(
    own.path.join("settings.json").is_file(),
    "the run's settings stand in the room's own place"
  );
  assert!(
    own.path.join("status.jsonl").is_file(),
    "the status line called into the room's own place"
  );
  assert!(own.path.join("hooks.jsonl").is_file(), "the stop hook wrote into the room's own place");
  assert!(
    !main.path.join("settings.json").exists(),
    "the main place holds no settings of the room's run"
  );
  assert!(
    !main.path.join("status.jsonl").exists(),
    "no status call of the room reached the main place"
  );
  assert!(!main.path.join("hooks.jsonl").exists(), "no hook of the room reached the main place");
}

// A send that finds its lane owing a replacement — its road moved while the send was still to come — settles
// it before going out: the handoff is asked, the old session let go and its program taken down, and the send
// stands the road the row names now on a session of its own rather than resuming the one that just went, so
// what the receiver queued behind it is consumed rather than sent back pending.
#[tokio::test(flavor = "multi_thread")]
async fn a_send_on_a_lane_owing_its_replacement_settles_it_before_going_out() {
  let (heard, port) = receiver().await;
  let stand = stand(Some(port)).await;
  let lane = Lane::Own {
    agent: AGENT,
    chat_id: CHAT,
  };
  let own = Place::of(&stand.ground.roots.data, &lane.place());

  lane.keep(stand.scratch.db(), Some((OLD_SESSION, CHAT))).await.unwrap();
  std::fs::create_dir_all(&own.path).unwrap();
  std::fs::write(
    own.path.join("program.json"),
    serde_json::to_vec(&old_program(stand._home.path())).unwrap(),
  )
  .unwrap();
  replacement::owe(stand.scratch.db(), &lane.session(), &policy::handoff::HANDOFF.reasons.road)
    .await
    .unwrap();

  // The old session's record stands where its program kept it, so a send that resumed it would find a session
  // to resume: only the replacement going first keeps the send off the road that moved.
  let folder = harness_machine::supervisor_prompt::folder(
    &harness_machine::supervisor_prompt::Roots {
      assets: stand.ground.code_root(),
      data: stand.ground.roots.data.clone(),
    },
    AGENT,
  );
  let held_record =
    ClaudeCode::records_under(&stand._home.path().join("logins/main"), &folder, OLD_SESSION).swap_remove(0);

  std::fs::create_dir_all(held_record.parent().unwrap()).unwrap();
  std::fs::write(&held_record, "").unwrap();

  tokio::spawn(
    OwnProgram {
      herdr: stand.herdr.clone(),
      place: Place::of(&stand.ground.roots.data, &lane.place()),
      pane: stand.pane.clone(),
    }
    .run(),
  );

  let ended = tokio::time::timeout(Duration::from_secs(90), stand.sessions.send(send("hello")))
    .await
    .expect("the send ends")
    .unwrap();

  assert_eq!(ended.outcome, Outcome::Answered, "{ended:?}");

  // The replacement went before the send: the receiver was asked for the handoff, the debt is settled, and
  // the program the send stood resumes no session of the road that moved off — it opened one of its own.
  assert_eq!(heard.lock().unwrap().as_slice(), [lane.session()], "the handoff was asked once");
  assert!(
    replacement::owed(stand.scratch.db(), &lane.session()).await.unwrap().is_none(),
    "the replacement the send found owed is settled"
  );
  let program = own.program().expect("the send stands its program");

  assert_ne!(program.identity, "old-road", "the old program went with the replacement");
  for command in std::iter::once(&program.command).chain(program.restart.as_ref()) {
    assert!(
      !command.args.iter().any(|arg| arg == OLD_SESSION),
      "the send resumed the session that went: {:?}",
      command.args
    );
  }
  assert_ne!(
    lane.held(stand.scratch.db()).await.unwrap().as_deref(),
    Some(OLD_SESSION),
    "the lane holds the session the send opened, not the one that went"
  );
}

fn handoff_send(prompt: &str) -> Send {
  let mut send = send(prompt);

  send.context.handoff = true;
  send
}

// The room's lane holding the old road's session, its program standing and its record where a resume finds it.
async fn held_on_the_old_road(stand: &Stand, lane: Lane<'_>) {
  let own = Place::of(&stand.ground.roots.data, &lane.place());

  lane.keep(stand.scratch.db(), Some((OLD_SESSION, CHAT))).await.unwrap();
  std::fs::create_dir_all(&own.path).unwrap();
  std::fs::write(
    own.path.join("program.json"),
    serde_json::to_vec(&old_program(stand._home.path())).unwrap(),
  )
  .unwrap();

  let record = old_record(stand);

  std::fs::create_dir_all(record.parent().unwrap()).unwrap();
  std::fs::write(&record, "").unwrap();
}

// Where the old session's record stands.
fn old_record(stand: &Stand) -> PathBuf {
  let folder = harness_machine::supervisor_prompt::folder(
    &harness_machine::supervisor_prompt::Roots {
      assets: stand.ground.code_root(),
      data: stand.ground.roots.data.clone(),
    },
    AGENT,
  );

  ClaudeCode::records_under(&stand._home.path().join("logins/main"), &folder, OLD_SESSION).swap_remove(0)
}

// The room's lane holding a session that last answered two hours ago, its last request carrying `last` tokens.
async fn held_cooled(stand: &Stand, lane: Lane<'_>, last: i64) {
  let answered = now_ms() - 2 * 3_600_000;

  held_on_the_old_road(stand, lane).await;
  record(&old_record(stand), answered, last);
  lane
    .note_answer(stand.scratch.db(), "claude-code", Some("claude-sonnet-5"), None)
    .await
    .unwrap();
  stand
    .scratch
    .run(r#"UPDATE "own_room_sessions" SET "answered_at" = $1"#, vec![answered.into()])
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_cooled_long_room_is_opened_anew_while_quiet_and_its_next_word_goes_to_the_new_session() {
  let (heard, port) = receiver().await;
  let stand = stand(Some(port)).await;
  let lane = Lane::Own {
    agent: AGENT,
    chat_id: CHAT,
  };

  held_cooled(&stand, lane, 200_000).await;
  stand.sessions.reopen_cooled().await;

  assert_eq!(
    lane.held(stand.scratch.db()).await.unwrap(),
    None,
    "the session is let go before any word"
  );
  assert!(replacement::skipped(stand.scratch.db(), &lane.session()).await.unwrap());
  assert_eq!(replacement::owed(stand.scratch.db(), &lane.session()).await.unwrap(), None);

  let program = tokio::spawn(
    OwnProgram {
      herdr: stand.herdr.clone(),
      place: Place::of(&stand.ground.roots.data, &lane.place()),
      pane: stand.pane.clone(),
    }
    .run(),
  );
  let ended = tokio::time::timeout(Duration::from_secs(90), stand.sessions.send(send("hello")))
    .await
    .expect("the send ends")
    .unwrap();

  assert_eq!(ended.outcome, Outcome::Answered, "{ended:?}");
  assert_ne!(lane.held(stand.scratch.db()).await.unwrap().as_deref(), Some(OLD_SESSION));
  assert_eq!(heard.lock().unwrap().as_slice(), [lane.session()], "told once, by the pass");
  program.abort();
}

#[tokio::test(flavor = "multi_thread")]
async fn a_cooled_debt_a_send_meets_is_dropped_and_the_send_keeps_the_session() {
  let (heard, port) = receiver().await;
  let stand = stand(Some(port)).await;
  let lane = Lane::Own {
    agent: AGENT,
    chat_id: CHAT,
  };

  held_cooled(&stand, lane, 200_000).await;
  replacement::owe(stand.scratch.db(), &lane.session(), &policy::handoff::HANDOFF.reasons.cold)
    .await
    .unwrap();

  assert!(!stand.sessions.settle_owed_on(lane, Some("run")).await);
  assert_eq!(lane.held(stand.scratch.db()).await.unwrap().as_deref(), Some(OLD_SESSION));
  assert_eq!(replacement::owed(stand.scratch.db(), &lane.session()).await.unwrap(), None);
  assert!(heard.lock().unwrap().is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_cooled_room_that_is_short_or_runs_a_background_task_keeps_its_session() {
  for (last, task) in [(30_000, false), (200_000, true)] {
    let (heard, port) = receiver().await;
    let stand = stand(Some(port)).await;
    let lane = Lane::Own {
      agent: AGENT,
      chat_id: CHAT,
    };

    held_cooled(&stand, lane, last).await;

    let _program = task.then(|| {
      let place = Place::of(&stand.ground.roots.data, &lane.place());
      let process = tokio::process::Command::new("sleep").arg("60").kill_on_drop(true).spawn().unwrap();
      let identity = ProcessIdentity::of(process.id().unwrap() as i32).unwrap();

      std::fs::write(
        place.path.join("running.json"),
        json!({ "identity": "old-road", "pid": identity.pid, "birth": identity.birth, "loop": identity,
                "starts": 1, "startedAt": now_ms(), "paneId": stand.pane, "recent": [] })
        .to_string(),
      )
      .unwrap();
      let launch = BackgroundLine::Launched(Launch {
        // Later than the program's start, so the one standing is the one that launched it.
        at: now_ms() + 1_000,
        task: "b1".into(),
        kind: "shell".into(),
        description: "the tests".into(),
        command: None,
        room: None,
        agent: None,
        run: None,
        session: None,
        transcript: None,
      });

      std::fs::write(
        background_file(&place.path),
        format!("{}\n", serde_json::to_string(&launch).unwrap()),
      )
      .unwrap();
      process
    });

    stand.sessions.reopen_cooled().await;

    assert_eq!(
      lane.held(stand.scratch.db()).await.unwrap().as_deref(),
      Some(OLD_SESSION),
      "{last} {task}"
    );
    assert_eq!(replacement::owed(stand.scratch.db(), &lane.session()).await.unwrap(), None);
    assert!(heard.lock().unwrap().is_empty(), "{last} {task}");
  }
}

// A message arriving after the handoff's send ended, while the ask still stands, is no send of the handoff: it
// waits for the replacement and goes to the new session, while the handoff's further sends are still let in.
#[tokio::test(flavor = "multi_thread")]
async fn a_message_overlapping_a_replacement_waits_for_it_and_goes_to_the_new_session() {
  let asked_of: Arc<OnceLock<Arc<HerdrSessions>>> = Arc::default();
  let handed = Arc::new(Notify::new());
  let release = Arc::new(Notify::new());
  let port = {
    let (asked_of, handed, release) = (asked_of.clone(), handed.clone(), release.clone());

    receiver_doing(move |_| {
      let (sessions, handed, release) = (asked_of.get().unwrap().clone(), handed.clone(), release.clone());

      async move {
        let ended = sessions.send(handoff_send("HANDOFF ASK.")).await.unwrap();

        assert_eq!(ended.outcome, Outcome::Answered, "{ended:?}");
        handed.notify_one();
        release.notified().await;
      }
    })
    .await
  };
  let stand = stand(Some(port)).await;
  let lane = Lane::Own {
    agent: AGENT,
    chat_id: CHAT,
  };
  let own = Place::of(&stand.ground.roots.data, &lane.place());

  assert!(asked_of.set(stand.sessions.clone()).is_ok());
  held_on_the_old_road(&stand, lane).await;
  replacement::owe(stand.scratch.db(), &lane.session(), &policy::handoff::HANDOFF.reasons.road)
    .await
    .unwrap();

  let program = tokio::spawn(
    OwnProgram {
      herdr: stand.herdr.clone(),
      place: Place::of(&stand.ground.roots.data, &lane.place()),
      pane: stand.pane.clone(),
    }
    .run(),
  );
  let sessions = stand.sessions.clone();
  let replacing = tokio::spawn(async move {
    sessions
      .settle_owed_on(
        Lane::Own {
          agent: AGENT,
          chat_id: CHAT,
        },
        None,
      )
      .await
  });
  let bound = Duration::from_secs(90);

  tokio::time::timeout(bound, handed.notified()).await.expect("the handoff's send ends");

  let mut changes = stand.ground.events.subscribe::<SessionChanged>();
  let sessions = stand.sessions.clone();
  let message = tokio::spawn(async move { sessions.send(send("the overlapping message")).await });

  tokio::time::timeout(bound, changes.next())
    .await
    .expect("the message is let in")
    .unwrap();

  let second = stand.sessions.send(send("another message")).await;

  assert_eq!(second.unwrap_err().kind, FaultKind::Busy);

  let further = tokio::time::timeout(bound, stand.sessions.send(handoff_send("THE NOTE OWED.")))
    .await
    .expect("the further send ends")
    .unwrap();

  assert_eq!(further.outcome, Outcome::Answered, "{further:?}");
  assert!(!message.is_finished(), "the message waits while the ask stands");
  assert!(
    !stand.herdr.prompts().iter().any(|(_, words)| words.contains("the overlapping message")),
    "the message reached the program that is closing"
  );
  release.notify_one();

  assert!(tokio::time::timeout(bound, replacing).await.expect("the replacement ends").unwrap());

  let ended = tokio::time::timeout(bound, message).await.expect("the message ends").unwrap().unwrap();

  assert_eq!(ended.outcome, Outcome::Answered, "{ended:?}");

  let written = stand.sessions.output(&SessionId(lane.session())).await.unwrap();

  assert_eq!(written.run, ended.run, "the session's output is the message's own");

  let standing = own.program().expect("the message stands its program");

  for command in std::iter::once(&standing.command).chain(standing.restart.as_ref()) {
    assert!(!command.args.iter().any(|arg| arg == OLD_SESSION), "{:?}", command.args);
  }
  assert_ne!(lane.held(stand.scratch.db()).await.unwrap().as_deref(), Some(OLD_SESSION));
  program.abort();
}

// A road move writes every session's debt before it asks for the first handoff, so a message arriving in a room
// meanwhile finds its own session owed.
#[tokio::test(flavor = "multi_thread")]
async fn a_road_move_owes_every_session_before_it_replaces_the_first() {
  let scratch_db: Arc<OnceLock<sea_orm::DatabaseConnection>> = Arc::default();
  let seen: Arc<Mutex<Vec<(String, bool)>>> = Arc::default();
  let own_session = format!("{AGENT}@own-{CHAT}");
  let port = {
    let (scratch_db, seen, own_session) = (scratch_db.clone(), seen.clone(), own_session.clone());

    receiver_doing(move |asked| {
      let (db, seen, own) = (scratch_db.get().unwrap().clone(), seen.clone(), own_session.clone());

      async move {
        let owed = replacement::owed(&db, &own).await.unwrap().is_some();

        seen.lock().unwrap().push((asked, owed));
      }
    })
    .await
  };
  let stand = stand(Some(port)).await;

  assert!(scratch_db.set(stand.scratch.db().clone()).is_ok());
  Lane::Main(AGENT).keep(stand.scratch.db(), Some(("harness-main", CHAT))).await.unwrap();
  Lane::Own {
    agent: AGENT,
    chat_id: CHAT,
  }
  .keep(stand.scratch.db(), Some((OLD_SESSION, CHAT)))
  .await
  .unwrap();

  tokio::time::timeout(Duration::from_secs(90), stand.sessions.replaced_road(AGENT))
    .await
    .expect("the replacements end");

  let seen = seen.lock().unwrap().clone();

  assert_eq!(seen.first(), Some(&(AGENT.to_owned(), true)), "{seen:?}");
}

// One save moves the road and asks a reset of a cold session: neither wakes it, the reset finding the session gone
// asks nothing, and the send that carries it out was composed on the record, so its answer lets the word go.
#[tokio::test(flavor = "multi_thread")]
async fn a_cold_lane_owing_a_road_move_and_a_saved_reset_is_never_asked() {
  let (heard, port) = receiver().await;
  let stand = stand(Some(port)).await;
  let lane = Lane::Own {
    agent: AGENT,
    chat_id: CHAT,
  };

  held_on_the_old_road(&stand, lane).await;
  lane
    .note_answer(stand.scratch.db(), "claude-code", Some("claude-sonnet-5"), None)
    .await
    .unwrap();
  stand.scratch.run(r#"UPDATE "own_room_sessions" SET "answered_at" = 1"#, vec![]).await;
  stand
    .scratch
    .run(
      r#"INSERT INTO "session_resets" ("agent", "chat_id", "asked_by", "asked_at", "reason")
         VALUES ($1, $2, '7', 1, $3)"#,
      vec![
        AGENT.into(),
        CHAT.into(),
        policy::control_words::CONTROL_WORDS.supervisors.reset_reason.clone().into(),
      ],
    )
    .await;
  replacement::owe(stand.scratch.db(), &lane.session(), &policy::handoff::HANDOFF.reasons.road)
    .await
    .unwrap();

  let program = tokio::spawn(
    OwnProgram {
      herdr: stand.herdr.clone(),
      place: Place::of(&stand.ground.roots.data, &lane.place()),
      pane: stand.pane.clone(),
    }
    .run(),
  );
  let ended = tokio::time::timeout(Duration::from_secs(90), stand.sessions.send(send("hello")))
    .await
    .expect("the send ends")
    .unwrap();

  assert_eq!(ended.outcome, Outcome::Answered, "{ended:?}");
  assert_eq!(
    heard.lock().unwrap().as_slice(),
    [lane.session()],
    "the room is told once, with no ask after"
  );
  assert!(
    !replacement::lost(stand.scratch.db(), &lane.session()).await.unwrap(),
    "told and answered"
  );
  assert!(lane.answered_at(stand.scratch.db()).await.unwrap().is_some_and(|at| at > 1));
  program.abort();
}

// A clean reset waiting for a lane whose session already went still reaches the receiver, which opens on nothing.
#[tokio::test(flavor = "multi_thread")]
async fn a_clean_reset_of_a_lane_holding_no_session_is_still_told_to_the_receiver() {
  let (heard, port) = receiver().await;
  let stand = stand(Some(port)).await;
  let lane = Lane::Own {
    agent: AGENT,
    chat_id: CHAT,
  };

  stand
    .scratch
    .run(
      r#"INSERT INTO "session_resets" ("agent", "chat_id", "asked_by", "asked_at", "reason", "clean")
         VALUES ($1, $2, '7', 1, 'the owner asked', true)"#,
      vec![AGENT.into(), CHAT.into()],
    )
    .await;

  let program = tokio::spawn(
    OwnProgram {
      herdr: stand.herdr.clone(),
      place: Place::of(&stand.ground.roots.data, &lane.place()),
      pane: stand.pane.clone(),
    }
    .run(),
  );
  let ended = tokio::time::timeout(Duration::from_secs(90), stand.sessions.send(send("hello")))
    .await
    .expect("the send ends")
    .unwrap();

  assert_eq!(ended.outcome, Outcome::Answered, "{ended:?}");
  assert_eq!(heard.lock().unwrap().as_slice(), [lane.session()], "the clean reset was told");
  program.abort();
}

// --- What a room keeps over its supervisor's settings (docs/supervisors.md, 「A room's own settings」).

#[tokio::test]
async fn a_rooms_model_and_effort_lie_over_its_supervisors_in_that_rooms_places_alone() {
  let scratch = Scratch::new().await;
  let data = tempfile::tempdir().unwrap();
  let ground = ground(&scratch, data.path());
  let db = scratch.db();
  let later = r#"[{"provider":"claude-code","model":"claude-haiku-4-5"}]"#;
  let in_use = r#"{"provider":"claude-code","model":"claude-haiku-4-5","account":null}"#;

  supervisor(
    db,
    "supervisor-a",
    &[("effort", "high".into()), ("fallbacks", later.into()), ("road_in_use", in_use.into())],
  )
  .await;
  room_settings(
    db,
    "supervisor-a",
    7,
    &[("provider", "claude-code".into()), ("model", "claude-sonnet-5".into())],
  )
  .await;

  let roads = async |place: &str| {
    let held = supervisor_at(&ground, "supervisor-a", place).await.unwrap().unwrap();

    held.roads().into_iter().map(|road| (road.model, road.effort)).collect::<Vec<_>>()
  };
  let road = |model: &str, effort: Option<&str>| (model.to_owned(), effort.map(str::to_owned));
  let own = place_key("supervisor-a", "7");
  let row = vec![road("claude-haiku-4-5", None), road("claude-opus-5", Some("high"))];

  // The model goes first, the supervisor's roads behind it as they are walked, the one in use leading them.
  let laid = [vec![road("claude-sonnet-5", None)], row.clone()].concat();

  assert_eq!(roads(&own).await, laid);
  assert_eq!(roads(&live_place_key("supervisor-a", "7")).await, laid);
  assert_eq!(roads("supervisor-a").await, row);
  assert_eq!(roads(&place_key("supervisor-a", "8")).await, row);
  assert_eq!(supply_name(db, "supervisor-a", &own).await.unwrap(), own);
  assert_eq!(supply_name(db, "supervisor-a", "supervisor-a").await.unwrap(), "supervisor-a");

  let changed =
    async |set: &str| scratch.run(&format!(r#"UPDATE "room_session_settings" SET {set}"#), vec![]).await;

  // An effort alone changes the first road walked and leaves the supply under the supervisor's name.
  changed(r#""provider" = NULL, "model" = NULL, "effort" = 'low'"#).await;
  assert_eq!(
    roads(&own).await,
    [vec![road("claude-haiku-4-5", Some("low"))], row[1..].to_vec()].concat()
  );
  assert_eq!(supply_name(db, "supervisor-a", &own).await.unwrap(), "supervisor-a");

  // A level the model does not take is left to the model's default.
  changed(r#""effort" = 'no-such-level'"#).await;
  assert_eq!(roads(&own).await[0], road("claude-haiku-4-5", None));

  changed(r#""effort" = NULL"#).await;
  assert_eq!(roads(&own).await, row);
}

// A room's send goes out on the model and effort its room keeps, its supply kept under the room's place, while
// the supervisor's main program composes on the row's.
#[tokio::test(flavor = "multi_thread")]
async fn a_send_in_a_room_with_a_model_of_its_own_goes_out_on_it_and_leaves_the_main_one_as_it_was() {
  let stand = stand(None).await;
  let lane = Lane::Own {
    agent: AGENT,
    chat_id: CHAT,
  };
  let own = Place::of(&stand.ground.roots.data, &lane.place());

  room_settings(
    stand.scratch.db(),
    AGENT,
    CHAT,
    &[
      ("provider", "claude-code".into()),
      ("model", "claude-sonnet-5".into()),
      ("effort", "low".into()),
    ],
  )
  .await;
  tokio::spawn(
    OwnProgram {
      herdr: stand.herdr.clone(),
      place: Place::of(&stand.ground.roots.data, &lane.place()),
      pane: stand.pane.clone(),
    }
    .run(),
  );

  let ended = tokio::time::timeout(Duration::from_secs(90), stand.sessions.send(send("hello")))
    .await
    .expect("the send ends")
    .unwrap();

  assert_eq!(ended.outcome, Outcome::Answered, "{ended:?}");

  let args = own.program().expect("the room's program stands").command.args;

  assert!(args.windows(2).any(|pair| pair == ["--model", "claude-sonnet-5"]), "{args:?}");
  assert!(args.windows(2).any(|pair| pair == ["--effort", "low"]), "{args:?}");
  assert!(chosen_for(&stand.ground.roots.data, &lane.place()).is_some());
  assert!(chosen_for(&stand.ground.roots.data, AGENT).is_none());

  // The main program composes on the row's model, the room's place on its own. A model the caller names, as a
  // live talk's send does, takes its road's effort in the room alone.
  let composed = async |place: &str, model: Option<&str>| {
    let launch = ChatLaunch {
      agent: AGENT,
      place,
      session: AGENT,
      chat_id: CHAT,
      room: RoomContext {
        chat_id: CHAT,
        text: String::new(),
        mark: String::new(),
      },
      via: None,
      resume: None,
      ping: false,
      base_persona: None,
      model,
      cwd: None,
      talk: None,
    };
    chat_run(&stand.ground, &stand.ground.machine(), &launch, "", false).await.unwrap()
  };
  let launched = async |place: &str, model: Option<&str>| {
    let run = composed(place, model).await;

    (run.model, run.effort)
  };
  let went = |model: &str, effort: &str| (model.to_owned(), effort.to_owned());

  assert_eq!(launched(AGENT, None).await, went("claude-opus-5", ""));
  assert_eq!(launched(&lane.place(), None).await, went("claude-sonnet-5", "low"));
  assert_eq!(launched(&lane.place(), Some("claude-sonnet-5")).await.1, "low");
  assert_eq!(launched(AGENT, Some("claude-sonnet-5")).await.1, "");

  // Instructions the room adds move its own prompt and leave the main program's as it was.
  let main = composed(AGENT, None).await.system_hash;
  let room = composed(&lane.place(), None).await.system_hash;

  stand
    .scratch
    .run(r#"UPDATE "room_session_settings" SET "instructions" = 'Speak of the release.'"#, vec![])
    .await;

  let own = composed(&lane.place(), None).await;

  assert_eq!(composed(AGENT, None).await.system_hash, main);
  assert_ne!(own.system_hash, room);
  assert!(std::fs::read_to_string(&own.system_path).unwrap().contains("Speak of the release."));
}

// A room's model that cannot answer now is walked past: Claude Code is launched on the supervisor's model.
#[tokio::test(flavor = "multi_thread")]
async fn a_send_in_a_room_whose_model_cannot_answer_goes_out_on_the_supervisors() {
  let stand = stand(None).await;
  let lane = Lane::Own {
    agent: AGENT,
    chat_id: CHAT,
  };
  let own = Place::of(&stand.ground.roots.data, &lane.place());

  // The owner holds a source of the model's provider, so the send gets as far as walking its roads.
  own_key(stand.scratch.db(), crate::support::grounds::SEED_OWNER, "codex").await;
  room_settings(
    stand.scratch.db(),
    AGENT,
    CHAT,
    &[("provider", "codex".into()), ("model", "gpt-5.6-sol".into())],
  )
  .await;
  tokio::spawn(
    OwnProgram {
      herdr: stand.herdr.clone(),
      place: Place::of(&stand.ground.roots.data, &lane.place()),
      pane: stand.pane.clone(),
    }
    .run(),
  );

  let ended = tokio::time::timeout(Duration::from_secs(90), stand.sessions.send(send("hello")))
    .await
    .expect("the send ends")
    .unwrap();

  assert_eq!(ended.outcome, Outcome::Answered, "{ended:?}");

  let args = own.program().expect("the room's program stands").command.args;

  assert!(args.windows(2).any(|pair| pair == ["--model", "claude-opus-5"]), "{args:?}");
}

// A room with skills of its own starts its program on a plugin of its place, and stands it again on the same
// session where they change.
#[tokio::test(flavor = "multi_thread")]
async fn a_room_s_changed_skills_stand_its_program_again_on_the_same_session() {
  let stand = stand(None).await;
  let lane = Lane::Own {
    agent: AGENT,
    chat_id: CHAT,
  };
  let own = Place::of(&stand.ground.roots.data, &lane.place());
  let account = crate::support::grounds::SEED_OWNER.to_string();
  let skill = agency_server::skills::folder_of(&stand.ground.roots.data, &account).join("tidy");

  std::fs::create_dir_all(&skill).unwrap();
  std::fs::write(skill.join("SKILL.md"), "---\nname: tidy\ndescription: Tidies.\n---\nTidy.\n").unwrap();
  std::fs::write(skill.join(".version"), "1-aaaaaa").unwrap();
  room_settings(
    stand.scratch.db(),
    AGENT,
    CHAT,
    &[("extensions", r#"{"skills":{"added":[{"name":"tidy","builtIn":false}]}}"#.into())],
  )
  .await;
  tokio::spawn(
    OwnProgram {
      herdr: stand.herdr.clone(),
      place: Place::of(&stand.ground.roots.data, &lane.place()),
      pane: stand.pane.clone(),
    }
    .run(),
  );

  // The skills the program was started on, by the variable that names them and the plugin folder it was handed.
  let standing = async || {
    let ended = tokio::time::timeout(Duration::from_secs(90), stand.sessions.send(send("hello")))
      .await
      .expect("the send ends")
      .unwrap();

    assert_eq!(ended.outcome, Outcome::Answered, "{ended:?}");

    let command = own.program().expect("the room's program stands").command;
    let skills = command.env.get("BMO_ROOM_SKILLS").cloned().expect("the program names its skills");
    let folder = format!("room-skills/{}/plugin", lane.place());

    assert!(command.args.iter().any(|word| word.ends_with(&folder)));

    (skills, lane.held(stand.scratch.db()).await.unwrap().expect("the session is kept"))
  };
  let (skills, session) = standing().await;

  assert_eq!(standing().await, (skills.clone(), session.clone()));
  stand
    .scratch
    .run(
      r#"UPDATE "room_session_settings"
           SET "extensions" = '{"skills":{"removed":[{"name":"bmo-agency","builtIn":true}]}, "mcp":{}}'"#,
      vec![],
    )
    .await;
  stand
    .scratch
    .run(
      r#"INSERT INTO "agent_attachments" ("account", "holder_kind", "holder", "item_kind", "item", "attached_at")
           VALUES ($1, 'supervisor', $2, 'skill', 'tidy', 1)"#,
      vec![account.clone().into(), AGENT.into()],
    )
    .await;
  stand
    .scratch
    .run(
      r#"INSERT INTO "agent_attachments" ("account", "holder_kind", "holder", "item_kind", "item", "attached_at")
           VALUES ($1, 'supervisor', $2, 'skill', 'sweep', 1)"#,
      vec![account.clone().into(), AGENT.into()],
    )
    .await;

  let sweep = agency_server::skills::folder_of(&stand.ground.roots.data, &account).join("sweep");

  std::fs::create_dir_all(&sweep).unwrap();
  std::fs::write(sweep.join("SKILL.md"), "---\nname: sweep\ndescription: Sweeps.\n---\nSweep.\n").unwrap();

  let (changed, kept) = standing().await;

  assert_ne!(changed, skills);
  assert_eq!(kept, session);
}

// The program's next prompt past `seen`, standing it meanwhile, so the test says when it is answered.
async fn prompted(program: &OwnProgram, seen: usize) -> String {
  tokio::time::timeout(Duration::from_secs(90), async {
    loop {
      program.stood();

      if let Some((_, words)) = program.herdr.prompts().get(seen) {
        return words.clone();
      }

      tokio::time::sleep(Duration::from_millis(20)).await;
    }
  })
  .await
  .expect("the prompt reaches the program")
}

// A room's model changed while it carries a send: the send ends on the model it went out on, the next one goes
// out on the new model in a new session, and no other session of the supervisor's owes anything.
#[tokio::test(flavor = "multi_thread")]
async fn a_room_s_changed_model_takes_its_next_send_and_no_other_session() {
  let (heard, port) = receiver().await;
  let stand = stand(Some(port)).await;
  let lane = Lane::Own {
    agent: AGENT,
    chat_id: CHAT,
  };
  let other = Lane::Own {
    agent: AGENT,
    chat_id: CHAT + 1,
  };
  let own = Place::of(&stand.ground.roots.data, &lane.place());
  let program = OwnProgram {
    herdr: stand.herdr.clone(),
    place: Place::of(&stand.ground.roots.data, &lane.place()),
    pane: stand.pane.clone(),
  };
  let model = || {
    let args = own.program().expect("the room's program stands").command.args;
    let at = args.iter().position(|arg| arg == "--model").expect("the launch names its model");

    args[at + 1].clone()
  };
  let sending = |words: &'static str| {
    let sessions = stand.sessions.clone();

    tokio::spawn(async move { sessions.send(send(words)).await.unwrap() })
  };
  Lane::Main(AGENT).keep(stand.scratch.db(), Some(("harness-main", CHAT))).await.unwrap();
  other.keep(stand.scratch.db(), Some(("harness-other", CHAT + 1))).await.unwrap();

  let running = sending("first");
  let words = prompted(&program, 0).await;
  let went_out_on = model();
  let session = record_of(&program.place).unwrap();

  room_settings(
    stand.scratch.db(),
    AGENT,
    CHAT,
    &[("provider", "claude-code".into()), ("model", "claude-sonnet-5".into())],
  )
  .await;

  let sessions = stand.sessions.clone();
  let changed = tokio::spawn(async move { sessions.room_changed(AGENT, CHAT, Why::Road).await });

  tokio::time::timeout(Duration::from_secs(30), async {
    while replacement::owed(stand.scratch.db(), &lane.session()).await.unwrap().is_none() {
      tokio::time::sleep(Duration::from_millis(20)).await;
    }
  })
  .await
  .expect("the room's session owes its replacement");

  for untouched in [Lane::Main(AGENT), other] {
    assert!(replacement::owed(stand.scratch.db(), &untouched.session()).await.unwrap().is_none());
  }

  assert_eq!(model(), went_out_on, "the running send keeps its program");
  assert!(heard.lock().unwrap().is_empty(), "no handoff is asked while the send runs");
  program.answers(&session, &words, &Played::default()).await;

  let ended = tokio::time::timeout(Duration::from_secs(90), running)
    .await
    .expect("the send ends")
    .unwrap();

  assert_eq!(ended.outcome, Outcome::Answered, "{ended:?}");
  tokio::time::timeout(Duration::from_secs(90), changed)
    .await
    .expect("the change is applied")
    .unwrap();

  let running = sending("second");
  let words = prompted(&program, 1).await;

  program.answers(&record_of(&program.place).unwrap(), &words, &Played::default()).await;

  let ended = tokio::time::timeout(Duration::from_secs(90), running)
    .await
    .expect("the send ends")
    .unwrap();

  assert_eq!(ended.outcome, Outcome::Answered, "{ended:?}");

  assert!(went_out_on.starts_with("claude-opus-5"), "{went_out_on}");
  assert!(model().starts_with("claude-sonnet-5"), "{}", model());
  assert_ne!(record_of(&program.place).unwrap(), session, "a new session");
  assert_eq!(heard.lock().unwrap().as_slice(), [lane.session()], "the room alone is handed over");
}

// The session a handoff was asked of, with the debt it stood under.
type Asked = (String, Option<String>);

// A change saved through the front hands the room's session over for what moved, the road or the prompt, and a
// change of its skills alone asks nothing; the supervisor's main session is left as it stands.
#[tokio::test(flavor = "multi_thread")]
async fn a_saved_change_hands_the_room_s_session_over_for_what_moved() {
  let scratch_db: Arc<OnceLock<sea_orm::DatabaseConnection>> = Arc::default();
  let asked: Arc<Mutex<Vec<Asked>>> = Arc::default();
  let session = format!("{AGENT}@own-{CHAT}");
  let port = {
    let (scratch_db, asked, session) = (scratch_db.clone(), asked.clone(), session.clone());

    receiver_doing(move |of| {
      let (db, asked, session) = (scratch_db.get().unwrap().clone(), asked.clone(), session.clone());

      async move {
        let why = replacement::owed(&db, &session).await.unwrap();

        asked.lock().unwrap().push((of, why));
      }
    })
    .await
  };
  let stand = stand(Some(port)).await;
  let lane = Lane::Own {
    agent: AGENT,
    chat_id: CHAT,
  };
  let db = stand.scratch.db();
  let person = crate::support::grounds::SEED_OWNER;

  assert!(scratch_db.set(db.clone()).is_ok());
  own_key(db, person, "deepseek").await;
  held_on_the_old_road(&stand, lane).await;
  Lane::Main(AGENT).keep(db, Some(("harness-main", CHAT))).await.unwrap();

  // With the places, as the server stands its front, so a change reaches the sessions.
  let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
  let front = listener.local_addr().unwrap().port();
  let app = Front::new(access::TOKEN.to_owned(), stand.ground.clone())
    .unwrap()
    .with_places(stand.places.clone(), None);

  // Two handovers of one session follow each other here, with none of the policy's pause between them.
  app.sessions().expect("the front holds sessions").pace_handoffs(Duration::ZERO);

  let app = router(Arc::new(app));

  tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });

  let key = person.to_string();
  let path = format!("/own-room-settings/{CHAT}/{AGENT}");
  let change = async |body: Value| {
    let (status, answered) =
      access::send(front, reqwest::Method::PATCH, &path, Some(&key), Some("member"), body).await;

    assert_eq!(status, 200, "{answered}");
  };
  let handed_over = async |times: usize| {
    tokio::time::timeout(Duration::from_secs(90), async {
      while asked.lock().unwrap().len() < times
        || lane.held(db).await.unwrap().is_some()
        || replacement::owed(db, &session).await.unwrap().is_some()
      {
        tokio::time::sleep(Duration::from_millis(20)).await;
      }
    })
    .await
    .expect("the room's session is handed over");

    asked.lock().unwrap().last().cloned().unwrap()
  };
  let (status, offered) =
    access::call(front, reqwest::Method::GET, &format!("{path}/models"), Some(&key), Some("member")).await;
  let model = offered["providers"]
    .as_array()
    .into_iter()
    .flatten()
    .find(|provider| provider["provider"] == "deepseek")
    .and_then(|provider| provider["models"][0]["id"].as_str())
    .unwrap_or_else(|| panic!("a DeepSeek model is offered: {status} {offered}"));

  change(json!({ "provider": "deepseek", "model": model })).await;
  assert_eq!(handed_over(1).await, (session.clone(), Some(Why::Road.reason().to_owned())));

  lane.keep(db, Some(("harness-second", CHAT))).await.unwrap();
  change(json!({ "instructions": "Answer briefly." })).await;
  assert_eq!(handed_over(2).await, (session.clone(), Some(Why::Documents.reason().to_owned())));

  lane.keep(db, Some(("harness-third", CHAT))).await.unwrap();
  change(json!({ "skills": { "removed": [{ "name": "bmo-agency", "builtIn": true }] } })).await;
  assert!(replacement::owed(db, &session).await.unwrap().is_none());
  assert_eq!(lane.held(db).await.unwrap().as_deref(), Some("harness-third"));
  assert_eq!(asked.lock().unwrap().len(), 2);
  assert_eq!(Lane::Main(AGENT).held(db).await.unwrap().as_deref(), Some("harness-main"));
}

// A send of a room linked to an own room goes on that room's session, place and settings, and its run is of the
// linked room, whichever shape its supervisor's sessions have.
#[tokio::test(flavor = "multi_thread")]
async fn a_send_of_a_linked_room_goes_on_the_own_room_s_session_and_its_run_names_the_linked_one() {
  const LINKED: i64 = 8;

  for scope in ["agent", "room"] {
    let stand = stand(None).await;
    let lane = Lane::Own {
      agent: AGENT,
      chat_id: CHAT,
    };
    let own = Place::of(&stand.ground.roots.data, &lane.place());

    stand
      .scratch
      .run(
        r#"UPDATE "supervisors" SET "session_scope" = $2 WHERE "name" = $1"#,
        vec![AGENT.into(), scope.into()],
      )
      .await;

    for (room, model) in [(CHAT, "claude-sonnet-5"), (LINKED, "claude-haiku-4-5")] {
      room_settings(
        stand.scratch.db(),
        AGENT,
        room,
        &[("provider", "claude-code".into()), ("model", model.into())],
      )
      .await;
    }

    tokio::spawn(
      OwnProgram {
        herdr: stand.herdr.clone(),
        place: Place::of(&stand.ground.roots.data, &lane.place()),
        pane: stand.pane.clone(),
      }
      .run(),
    );

    let mut spoken = send("hello");

    spoken.context.room.as_mut().unwrap().chat_id = LINKED;

    let ended = tokio::time::timeout(Duration::from_secs(90), stand.sessions.send(spoken))
      .await
      .expect("the send ends")
      .unwrap();

    assert_eq!(ended.outcome, Outcome::Answered, "{scope}: {ended:?}");
    assert!(ended.run.starts_with(&format!("chat:{LINKED}:")), "{scope}: {}", ended.run);

    let args = own.program().expect("the own room's program stands").command.args;

    assert!(args.windows(2).any(|pair| pair == ["--model", "claude-sonnet-5"]), "{scope}: {args:?}");

    let told = read_run(&own.path).and_then(|run| run.env).expect("the run's variables");

    assert_eq!(told.get("BMO_RUN_CHAT"), Some(&LINKED.to_string()), "{scope}");

    let count = async |sql: &str| stand.scratch.count(sql, vec![]).await;

    assert_eq!(count(r#"SELECT COUNT(*) FROM "runs" WHERE "chat_id" = 8"#).await, 1, "{scope}");
    assert_eq!(count(r#"SELECT COUNT(*) FROM "runs" WHERE "chat_id" = 7"#).await, 0, "{scope}");
    assert_eq!(
      count(
        r#"SELECT (SELECT COUNT(*) FROM "room_sessions" WHERE "chat_id" = 8)
                    + (SELECT COUNT(*) FROM "own_room_sessions" WHERE "chat_id" = 8)"#
      )
      .await,
      0,
      "{scope}: the linked room holds no session of its own"
    );

    if scope == "agent" {
      assert!(lane.held(stand.scratch.db()).await.unwrap().is_some());
    } else {
      assert_eq!(
        count(
          r#"SELECT COUNT(*) FROM "room_sessions" WHERE "chat_id" = 7 AND "harness_session" IS NOT NULL"#
        )
        .await,
        1
      );
    }
  }
}

// A send of a linked room left in flight keeps the own room whose session carries it from moving.
#[tokio::test]
async fn a_linked_room_s_send_in_flight_holds_the_own_room_whose_session_carries_it() {
  let stand = stand(None).await;

  keep(
    stand.scratch.db(),
    &InFlight {
      session: format!("{AGENT}@own-{CHAT}"),
      run: "chat:8:1".into(),
      agent: AGENT.into(),
      key: None,
      chat_id: Some(8),
      ledger: None,
      job: None,
      seat: None,
      handoff: None,
      started_at: now_ms(),
    },
  )
  .await;

  let refused = stand.sessions.hold_rooms(CHAT, 99).await.err().expect("the own room is held");

  assert_eq!(refused.kind, FaultKind::Busy, "{}", refused.message);
  assert!(stand.sessions.hold_rooms(100, 99).await.is_ok());
}
