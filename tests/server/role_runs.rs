//! A role session's turn is a run of the ledger (docs/run-records.md, 「The run ledger」): opened as the turn goes
//! out, under the name its log lines are written under, with its title and its room; listed while it goes and its
//! log read by its id; and closed as its turn ends.

use std::sync::Arc;
use std::time::Duration;

use agency_server::control::{Front, router};
use agency_server::herdr_backend::HerdrSessions;
use agency_server::places::Places;
use agency_server::run_ledger;
use agency_server::run_log::lines::Line;
use agency_server::run_log::{RunLog, Target};
use agency_server::turn_pickup;
use agent_session::{
  Apart, Mapping, Resume, Scope, SessionId, Sessions, Start, Turn, TurnContext, WorkParts,
};
use sea_orm::{ConnectionTrait, DbBackend, Statement, TransactionTrait};
use serde_json::{Value, json};
use tokio::net::TcpListener;

use crate::support::grounds::seeded;
use crate::support::scratch::Scratch;

const TOKEN: &str = "secret";
const ROLE: &str = "helper";

// The role's session at a folder, on Claude Code, as its caller starts it.
async fn role_session(sessions: &HerdrSessions, folder: &std::path::Path) -> SessionId {
  sessions
    .start(Start {
      agent: ROLE.into(),
      scope: Scope::Apart(Apart {
        provider: "claude-code".into(),
        model: "claude-sonnet-5".into(),
        cwd: folder.to_string_lossy().into_owned(),
        role: Some(ROLE.into()),
        ..Apart::default()
      }),
    })
    .await
    .unwrap()
    .id
}

// The work parts of a role session's turn as the session's route lays them on it.
fn asked(name: &str, unit: Option<&str>) -> WorkParts {
  WorkParts {
    accounts: Default::default(),
    provider: "claude-code".into(),
    model: "claude-sonnet-5".into(),
    mapping: Mapping {
      model: "claude-sonnet-5".into(),
      effort: None,
      tier: None,
      answer_tokens: None,
      thinking: None,
      thinking_budget: None,
    },
    resume: Resume::Auto,
    cwd: String::new(),
    name: name.into(),
    title: "asked by tester: draw the figures".into(),
    chat: -5,
    unit: unit.map(str::to_owned),
    user: None,
    work_key: ROLE.into(),
    hears_words: true,
    variables: Default::default(),
  }
}

async fn runs_of(scratch: &Scratch) -> Vec<run_ledger::Run> {
  let search = run_ledger::Search {
    limit: 10,
    agent: Some(ROLE.into()),
    ..run_ledger::Search::default()
  };

  run_ledger::search(scratch.db(), &search).await.unwrap().runs
}

#[tokio::test]
async fn a_role_session_s_turn_is_a_run_under_its_title_and_room_closed_as_its_turn_ends() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let sessions = HerdrSessions::new(Places::new(seeded(scratch.db(), home.path()).await, Arc::default()));
  let session = role_session(&sessions, home.path()).await;
  let turn = |work: WorkParts| Turn {
    session: session.clone(),
    prompt: "Draw the figures.".into(),
    context: TurnContext {
      work: Some(work),
      ..TurnContext::default()
    },
  };

  // The turn goes nowhere on a machine with no herdr, and its run still stands and closes.
  let _ = sessions.send_turn(turn(asked("role-tester-1", None))).await;

  let runs = runs_of(&scratch).await;

  assert_eq!(runs.len(), 1, "{runs:?}");
  assert_eq!(runs[0].work_unit, "role-tester-1");
  assert_eq!(runs[0].title.as_deref(), Some("asked by tester: draw the figures"));
  assert_eq!(runs[0].chat_id, Some(-5));
  assert!(runs[0].finished_at.is_some(), "the run closes as its turn ends");
  assert!(runs[0].outcome.is_some());

  // A turn naming the unit its lines stand under is a run under that unit.
  let _ = sessions.send_turn(turn(asked("role-tester-2", Some("a-unit-of-its-own")))).await;

  assert_eq!(runs_of(&scratch).await[0].work_unit, "a-unit-of-its-own");
}

async fn call(port: u16, method: reqwest::Method, path: &str, body: Option<Value>) -> (u16, Value) {
  let mut request = reqwest::Client::new()
    .request(method, format!("http://127.0.0.1:{port}{path}"))
    .bearer_auth(TOKEN);

  if let Some(body) = body {
    request = request.json(&body);
  }

  let answer = request.send().await.unwrap();

  (answer.status().as_u16(), answer.json().await.unwrap_or(Value::Null))
}

#[tokio::test(flavor = "multi_thread")]
async fn a_running_role_session_turn_is_listed_among_the_runs_and_its_log_read_by_its_id() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let places = Places::new(seeded(scratch.db(), home.path()).await, Arc::default());
  let front =
    Arc::new(Front::new(TOKEN.to_owned(), places.ground.clone()).unwrap().with_places(places, None));
  let session = role_session(&front.sessions().unwrap(), home.path()).await;
  let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
  let port = listener.local_addr().unwrap().port();
  let app = router(front);

  tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });

  // The turn is held just past its run's opening: the key it is kept in flight under is taken by a write
  // the test has not committed, so the turn goes on only once the test lets that write go.
  let run = "role-tester-1";
  let hold = scratch.db().begin().await.unwrap();

  hold
    .execute(Statement::from_sql_and_values(
      DbBackend::Postgres,
      r#"INSERT INTO "settings" ("key", "value") VALUES ($1, '{}')"#,
      vec![format!("{}{run}", turn_pickup::PREFIX).into()],
    ))
    .await
    .unwrap();

  // The turn as its caller sends it.
  let body = json!({
    "prompt": "Work in the folder.\n\nDraw the figures.",
    "resume": { "kind": "auto" },
    "name": run,
    "title": "asked by tester: draw the figures",
    "chat": -5,
    "hearsWords": true,
    "variables": {},
  });
  let path = format!("/sessions/{}/turns", session.0);
  let sent = tokio::spawn(async move { call(port, reqwest::Method::POST, &path, Some(body)).await });
  let mut listed = Value::Null;

  for _ in 0..200 {
    let (_, page) = call(port, reqwest::Method::GET, "/runs?live=true&agentName=helper", None).await;

    if page["items"].as_array().is_some_and(|items| !items.is_empty()) {
      listed = page["items"][0].clone();
      break;
    }

    tokio::time::sleep(Duration::from_millis(50)).await;
  }

  assert_eq!(listed["unitName"], run, "the running turn is listed among the open runs: {listed}");
  assert_eq!(listed["title"], "asked by tester: draw the figures");
  assert_eq!(listed["roomId"], -5);
  assert_eq!(listed["state"], "open");

  // The session says the turn it carries, by the id words are pushed into and the run it goes out as.
  let held_path = format!("/sessions/{}", session.0);
  let (status, held) = call(port, reqwest::Method::GET, &held_path, None).await;

  assert_eq!(status, 200, "{held}");
  assert_eq!(held["turnGoing"]["run"], run, "{held}");
  assert!(held["turnGoing"]["turnId"].is_i64(), "{held}");

  // A line of its transcript, written under its run as the runner writes it, is read by the run's id.
  let id = listed["id"].as_i64().unwrap();

  RunLog::new(Target {
    agent: ROLE.into(),
    kind: agency_server::run_log::AgentKind::Unnamed,
    run: run.into(),
    chat_id: Some(-5),
    job_id: None,
  })
  .write(scratch.db(), Line::note("drew the first figure"))
  .await;

  let (status, lines) = call(port, reqwest::Method::GET, &format!("/log-lines?runId={id}"), None).await;

  assert_eq!(status, 200, "{lines}");
  assert!(
    lines["items"]
      .as_array()
      .unwrap()
      .iter()
      .any(|line| line["text"] == "drew the first figure" && line["runId"] == id),
    "{lines}"
  );

  // Let go, the turn ends on a machine with no herdr, and its run is closed with how it ended.
  hold.rollback().await.unwrap();
  tokio::time::timeout(Duration::from_secs(60), sent)
    .await
    .expect("the turn ended")
    .unwrap();

  let (_, closed) = call(port, reqwest::Method::GET, &format!("/runs/{id}"), None).await;

  assert_eq!(closed["state"], "closed", "{closed}");
  assert!(closed["outcome"].is_string(), "{closed}");

  let (_, ended) = call(port, reqwest::Method::GET, &held_path, None).await;

  assert_eq!(ended.get("turnGoing"), Some(&Value::Null), "{ended}");
}

// A role run seated on an agent of a unit that nothing places on a node of its own is refused before it starts,
// `foreign-machine`, naming the agent and its unit: this machine's own space is the administrator's
// (docs/role-agents.md, 「What an agent is」; docs/account-isolation.md, 「The scope」).
#[tokio::test]
async fn a_turn_seated_on_a_unit_s_agent_with_no_node_of_its_own_is_refused_as_foreign() {
  use agency_server::order_run::dispatch;
  use agency_server::order_run::dispatch::{Asked, Wanted};

  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let places = Places::new(seeded(scratch.db(), home.path()).await, Arc::default());
  let ground = places.ground.clone();
  let sessions = HerdrSessions::new(places);

  crate::support::grounds::deepseek_balance(&ground, 5.0).await;

  let asked_slot = Asked {
    request_key: "test:foreign".into(),
    owner: "owner:foreign".into(),
    wanted: Wanted {
      role: "worker",
      path: None,
      fixed: None,
      agent: None,
    },
    ..Asked::default()
  };
  let held = dispatch::enqueue(&ground, &asked_slot, "job", async |_, _| Ok(())).await.unwrap();
  let active = dispatch::acquire(&ground, &held).await.unwrap().expect("let in");
  let seat = active.seat.clone().expect("seated");

  scratch
    .run(
      r#"UPDATE "role_agents" SET "owner_account" = NULL, "owner_unit" = 4, "home_node" = NULL WHERE "name" = $1"#,
      vec![seat.clone().into()],
    )
    .await;

  let session = sessions
    .start(Start {
      agent: "worker".into(),
      scope: Scope::Apart(Apart {
        provider: "claude-code".into(),
        model: "claude-sonnet-5".into(),
        cwd: home.path().to_string_lossy().into_owned(),
        role: Some("worker".into()),
        ..Apart::default()
      }),
    })
    .await
    .unwrap()
    .id;

  dispatch::bind_session(&ground.db, &ground.events, &active.token, &session.0)
    .await
    .unwrap();

  let ended = sessions
    .send_turn(Turn {
      session: session.clone(),
      prompt: "Draw the figures.".into(),
      context: TurnContext {
        work: Some(asked("foreign-probe-1", None)),
        ..TurnContext::default()
      },
    })
    .await;
  let said = format!("{ended:?}");

  assert!(said.contains("foreign-machine"), "{said}");
  assert!(said.contains(&seat) && said.contains("unit 4"), "{said}");
}

// A role session's turn on a person's seat chooses its supply as a supervisor's turn does (docs/supply.md,
// 「Choosing a source as a run starts」): a closed order fails the turn with the one sentence that says so, an
// open one is kept under the seat's name, and a turn on no person's seat or a job's goes as it went.
#[tokio::test(flavor = "multi_thread")]
async fn a_role_session_s_turn_on_a_person_s_seat_chooses_its_supply_and_keeps_it_under_the_seat() {
  use super::supply::{Consumer, PERSON, organisation_ground};

  for (sources, closed) in [(json!([]), true), (json!(["personal"]), false)] {
    let scratch = Scratch::new().await;
    let home = tempfile::tempdir().unwrap();
    let (ground, serving) = organisation_ground(&scratch, home.path()).await;
    let data = ground.roots.data.clone();
    let consumer = Consumer::stand().await;
    let login = home.path().join("login");

    // The person's own login, signed in with a credential an hour from its moment.
    std::fs::create_dir_all(&login).unwrap();
    std::fs::write(
      login.join(agency_server::control::claude_accounts::CREDENTIAL_FILE),
      json!({ "claudeAiOauth": {
        "accessToken": "a", "refreshToken": "r", "expiresAt": agency_server::now_ms() + 3_600_000,
      } })
      .to_string(),
    )
    .unwrap();
    scratch.run(r#"DELETE FROM "claude_accounts""#, vec![]).await;
    scratch
      .run(
        r#"INSERT INTO "claude_accounts"
             ("id", "name", "place", "enabled", "credential_kind", "credential_path", "added_at", "owner_account")
           VALUES ('mine', 'mine', 1, 1, 'directory', $1, 0, $2)"#,
        vec![login.to_string_lossy().into_owned().into(), PERSON.into()],
      )
      .await;
    consumer.register(&ground);
    consumer.answers("order", json!({ "sources": sources }));
    scratch
      .run(
        r#"INSERT INTO "role_agents" ("name", "role", "owner_account") VALUES ('helper-p', $1, $2)"#,
        vec![ROLE.into(), PERSON.into()],
      )
      .await;

    let sessions = HerdrSessions::new(Places::new(ground, Arc::default()));
    let session = sessions
      .start(Start {
        agent: ROLE.into(),
        scope: Scope::Apart(Apart {
          provider: "claude-code".into(),
          model: "claude-sonnet-5".into(),
          cwd: home.path().to_string_lossy().into_owned(),
          role: Some(ROLE.into()),
          seat: Some("helper-p".into()),
          ..Apart::default()
        }),
      })
      .await
      .unwrap()
      .id;
    let ended = sessions
      .send_turn(Turn {
        session,
        prompt: "Draw the figures.".into(),
        context: TurnContext {
          work: Some(asked("role-tester-1", None)),
          ..TurnContext::default()
        },
      })
      .await;

    if closed {
      assert!(format!("{ended:?}").contains("No supply is left"), "{ended:?}");
      assert!(agency_server::supply::chosen_for(&data, "helper-p").is_none());
    } else {
      let chosen = agency_server::supply::chosen_for(&data, "helper-p")
        .unwrap_or_else(|| panic!("the seat's choice is kept: {ended:?}"));

      assert_eq!(chosen.source, agency_server::supply::Source::Personal);
      assert!(agency_server::supply::chosen_for(&data, ROLE).is_none(), "never under the agent's name");
    }

    consumer.down().await;
    serving.abort();
  }
}
