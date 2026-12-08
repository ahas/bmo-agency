//! A supervisor's answered turn keeps the windows its status reading named (docs/usage-windows.md, 「Where readings
//! come from」): the reading after the turn names the login the program ran on, and the windows it carries are kept
//! under that login, as a job's turn keeps them. A person's own login, read off its turns' answers alone, has its
//! windows this way. The program is played here as Claude Code writes a turn and its status line's call after it.

use std::io::Write as _;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use agency_server::door::endpoint::session_named;
use agency_server::herdr_backend::HerdrSessions;
use agency_server::lines::place::Place;
use agency_server::now_ms;
use agency_server::places::{Ground, Places};
use agent_host::identity::ProcessIdentity;
use agent_session::{Outcome, RoomBlock, Scope, SessionId, Sessions, Start, Turn, TurnContext};
use harness_providers::Machine;
use harness_providers::claude_code::ClaudeCode;
use serde_json::{Value, json};

use crate::integration::common;
use crate::integration::common::Scratch;
use crate::integration::common::herdr::HerdrModel;
use crate::support::grounds::{seeded, signed_in};
use crate::support::rows::supervisor;

const AGENT: &str = "windows-agent";
const TOOL_TOKEN: &str = "a tool token";
// The weekly window the reading after the turn carries, in percent, and when it starts over.
const WEEKLY_USED: f64 = 42.0;
const WEEKLY_RESETS: i64 = 1_900_000_000;

// The login the program stands on, as its launch named it.
fn home_of(place: &Place) -> Option<String> {
  place.program()?.command.env.get("CLAUDE_CONFIG_DIR").cloned()
}

// The record of the session the program stands on.
fn record_of(place: &Place) -> Option<PathBuf> {
  let program = place.program()?;
  let session = session_named(&program.command.args)?.to_owned();
  let home = PathBuf::from(home_of(place)?);

  Some(ClaudeCode::records_under(&home, &program.command.cwd, &session).swap_remove(0))
}

fn written(path: &std::path::Path, lines: &[Value]) {
  std::fs::create_dir_all(path.parent().unwrap()).unwrap();

  let mut file = std::fs::OpenOptions::new().create(true).append(true).open(path).unwrap();

  for line in lines {
    writeln!(file, "{line}").unwrap();
  }
}

// The program as its place and its record see it: stood on whatever the place holds, a process of its own, and
// each prompt answered, its turn closed with its `Stop` hook and its status line called after it, naming the login
// it runs on and the windows that login has used.
struct Played {
  herdr: HerdrModel,
  place: Place,
  pane: String,
}

impl Played {
  fn stood(&self) {
    let Some(program) = self.place.program() else { return };

    if self.place.program_alive().is_some_and(|running| running.identity == program.identity) {
      return;
    }

    // The stand-in outlives its test, so it holds none of the test run's streams.
    let mut process = std::process::Command::new("sleep")
      .arg("600")
      .stdin(std::process::Stdio::null())
      .stdout(std::process::Stdio::null())
      .stderr(std::process::Stdio::null())
      .spawn()
      .unwrap();
    let identity = ProcessIdentity::of(process.id() as i32).unwrap();
    let at = now_ms();

    std::thread::spawn(move || process.wait());
    std::fs::write(
      self.place.path.join("running.json"),
      json!({ "identity": program.identity, "pid": identity.pid, "birth": identity.birth, "loop": identity,
              "starts": 1, "startedAt": at, "paneId": self.pane, "recent": [] })
      .to_string(),
    )
    .unwrap();
    // The call as the program draws itself, which says it is up.
    written(&self.place.path.join("status.jsonl"), &[json!({ "at": at, "payload": {} })]);
  }

  async fn answers(&self, record: &std::path::Path, words: &str) {
    self.herdr.agent_status(&self.pane, "working");
    written(record, &[json!({ "type": "user", "message": { "role": "user", "content": words } })]);
    tokio::time::sleep(Duration::from_millis(500)).await;

    let session = record.file_stem().unwrap().to_string_lossy().into_owned();

    written(
      record,
      &[
        json!({ "type": "assistant", "message": {
          "id": format!("m-{}", now_ms()), "model": "claude-opus-5", "role": "assistant",
          "content": [{ "type": "text", "text": "the supervisor's answer" }],
          "usage": { "input_tokens": 1_000, "output_tokens": 5 },
        }}),
        json!({ "type": "system", "subtype": "turn_duration" }),
      ],
    );
    written(
      &self.place.path.join("hooks.jsonl"),
      &[json!({ "at": now_ms(), "kind": "stop", "payload": { "session_id": session } })],
    );
    tokio::time::sleep(Duration::from_millis(20)).await;
    // The status line's call after the turn, as the home writes it for the program: the reading and the login.
    written(
      &self.place.path.join("status.jsonl"),
      &[json!({
        "at": now_ms(),
        "payload": { "session_id": session, "rate_limits": {
          "seven_day": { "used_percentage": WEEKLY_USED, "resets_at": WEEKLY_RESETS },
        }},
        "login": { "configDir": home_of(&self.place).expect("the program stands on a login") },
      })],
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

// A tool host that issues a program its session token.
fn tool_host(socket: &std::path::Path) {
  let listener = tokio::net::UnixListener::bind(socket).unwrap();
  let app = axum::Router::new().route(
    "/tool-sessions",
    axum::routing::post(|| async {
      (
        axum::http::StatusCode::CREATED,
        axum::Json(json!({
          "token": TOOL_TOKEN, "holderName": AGENT, "namespaces": [], "capabilities": [], "grants": [], "shown": [],
          "variables": {}, "variablesFile": null, "labels": {}, "expiresAt": null, "createdAt": 1,
        })),
      )
    }),
  );

  tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
}

#[tokio::test(flavor = "multi_thread")]
async fn a_supervisors_answered_turn_keeps_the_windows_its_reading_named_under_its_login() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();

  crate::support::grounds::standalone(&home.path().join("data"));
  seeded(scratch.db(), home.path()).await;

  // Two signed-in logins on this machine, as the accounts list holds them, the supervisor's owner's.
  for (id, place) in [("main", 1_i64), ("default", 2)] {
    let login = home.path().join("logins").join(id);

    signed_in(&login);
    scratch
      .run(
        r#"INSERT INTO "claude_accounts" ("id", "name", "place", "enabled", "credential_kind", "credential_path", "added_at",
             "owner_account")
           VALUES ($1, $1, $2, 1, 'directory', $3, 1, $4)
           ON CONFLICT ("id") DO UPDATE SET "place" = $2, "credential_path" = $3, "owner_account" = $4"#,
        vec![
          id.into(),
          place.into(),
          login.to_string_lossy().into_owned().into(),
          crate::support::grounds::SEED_OWNER.into(),
        ],
      )
      .await;
  }

  // A supervisor serving the platform, whose turns run here, on Claude Code's road naming the first login.
  supervisor(scratch.db(), AGENT, &[("serves_platform", 1i64.into()), ("account", "main".into())]).await;

  let config = home.path().join("config");

  std::fs::create_dir_all(config.join("herdr")).unwrap();

  let herdr = HerdrModel::stand(config.join("herdr").join("herdr.sock"));
  let at = |path: &std::path::Path| path.to_string_lossy().into_owned();
  let tools = home.path().join("tools.sock");

  tool_host(&tools);

  let machine = Machine::with_env(
    [
      ("HOME".to_owned(), at(home.path())),
      ("PATH".to_owned(), "/usr/bin:/bin".to_owned()),
      ("XDG_CONFIG_HOME".to_owned(), at(&config)),
      ("BMO_DEPLOY_DIR".to_owned(), env!("CARGO_MANIFEST_DIR").to_owned()),
      ("BMO_MCP_HOST_SOCKET".to_owned(), at(&tools)),
      ("BMO_MCP_HOST_ISSUER_TOKEN".to_owned(), "issuer".to_owned()),
    ],
    home.path().join("data"),
  );
  let service = common::service(&scratch, &[("AGENCY_SOURCE_DIR", at(&home.path().join("source")))]);
  let ground = Ground::new(&service, &machine, Some(herdr::Herdr::there(herdr.socket.clone())));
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
  let _ground = places.ground.clone();
  let sessions = Arc::new(HerdrSessions::new(places));
  let session: SessionId = sessions
    .start(Start {
      agent: AGENT.into(),
      scope: Scope::Agent,
    })
    .await
    .unwrap()
    .id;
  let turn = Turn {
    session,
    prompt: "hello".into(),
    context: TurnContext {
      room: Some(RoomBlock {
        chat_id: -5,
        text: "the room's block".into(),
        mark: "[a]".into(),
      }),
      ..TurnContext::default()
    },
  };
  let ended = tokio::time::timeout(Duration::from_secs(90), sessions.send_turn(turn))
    .await
    .expect("the turn ends")
    .unwrap();

  assert_eq!(ended.outcome, Outcome::Answered, "{ended:?}");

  // The login the program ran on is the one the windows stand under.
  let login = home_of(&place).expect("the program stood on a login");

  assert!(login.ends_with("/main"), "the program stood on the login its road names: {login}");
  assert_eq!(
    scratch
      .count(
        r#"SELECT count(*) FROM "usage_windows"
           WHERE "mode" = 'claude-code' AND "account" = $1 AND "name" = 'seven_day'
             AND abs("utilization" - $2) < 0.000001 AND "resets_at" = $3"#,
        vec!["main".into(), (WEEKLY_USED / 100.0).into(), WEEKLY_RESETS.into()],
      )
      .await,
    1,
    "the weekly window the reading named is kept under the login that answered"
  );
  // No other login's windows are touched.
  assert_eq!(
    scratch
      .count(r#"SELECT count(*) FROM "usage_windows" WHERE "account" = 'default'"#, vec![])
      .await,
    0
  );
}
