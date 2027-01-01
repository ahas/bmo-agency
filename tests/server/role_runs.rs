//! A role session's send is a run of the ledger (docs/run-records.md, 「The run ledger」): opened as the send goes
//! out, under the name its log lines are written under, with its title and its room; listed while it goes and its
//! log read by its id; and closed as its send ends.

use std::sync::Arc;
use std::time::Duration;

use agency_server::apart_places::{account_of, place_name};
use agency_server::control::{Front, router};
use agency_server::herdr_backend::HerdrSessions;
use agency_server::places::Places;
use agency_server::run_ledger;
use agency_server::run_log::lines::Line;
use agency_server::run_log::{RunLog, Target};
use agency_server::run_pickup;
use agency_server::watches::links::place_node;
use agent_session::{
  Apart, Mapping, Resume, Scope, Send, SendContext, SessionId, Sessions, Start, WorkParts,
};
use sea_orm::{ConnectionTrait, DbBackend, Statement, TransactionTrait};
use serde_json::{Value, json};
use tokio::net::TcpListener;

use crate::support::grounds::seeded;
use crate::support::requests::call;
use crate::support::scratch::Scratch;
use crate::support::waits::within;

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

// The work parts of a role session's send as the session's route lays them on it.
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
      subagent_model: None,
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
async fn a_role_session_s_send_is_a_run_under_its_title_and_room_closed_as_its_send_ends() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let sessions = HerdrSessions::new(Places::new(seeded(scratch.db(), home.path()).await, Arc::default()));
  let session = role_session(&sessions, home.path()).await;
  let send = |work: WorkParts| Send {
    session: session.clone(),
    prompt: "Draw the figures.".into(),
    context: SendContext {
      work: Some(work),
      ..SendContext::default()
    },
  };

  // The send goes nowhere on a machine with no herdr, and its run still stands and closes.
  let _ = sessions.send(send(asked("role-tester-1", None))).await;

  let runs = runs_of(&scratch).await;

  assert_eq!(runs.len(), 1, "{runs:?}");
  assert_eq!(runs[0].work_unit, "role-tester-1");
  assert_eq!(runs[0].title.as_deref(), Some("asked by tester: draw the figures"));
  assert_eq!(runs[0].chat_id, Some(-5));
  assert!(runs[0].finished_at.is_some(), "the run closes as its send ends");
  assert!(runs[0].outcome.is_some());

  // A send naming the unit its lines stand under is a run under that unit.
  let _ = sessions.send(send(asked("role-tester-2", Some("a-unit-of-its-own")))).await;

  assert_eq!(runs_of(&scratch).await[0].work_unit, "a-unit-of-its-own");
}

async fn ask(port: u16, method: reqwest::Method, path: &str, body: Option<Value>) -> (u16, Value) {
  call(method, port, TOKEN, path, body).await
}

#[tokio::test(flavor = "multi_thread")]
async fn a_running_role_session_send_is_listed_among_the_runs_and_its_log_read_by_its_id() {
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

  // The send is held just past its run's opening: the key it is kept in flight under is taken by a write
  // the test has not committed, so the send goes on only once the test lets that write go.
  let run = "role-tester-1";
  let hold = scratch.db().begin().await.unwrap();

  hold
    .execute(Statement::from_sql_and_values(
      DbBackend::Postgres,
      r#"INSERT INTO "settings" ("key", "value") VALUES ($1, '{}')"#,
      vec![format!("{}{run}", run_pickup::PREFIX).into()],
    ))
    .await
    .unwrap();

  // The send as its caller sends it.
  let body = json!({
    "prompt": "Work in the folder.\n\nDraw the figures.",
    "resume": { "kind": "auto" },
    "name": run,
    "title": "asked by tester: draw the figures",
    "chat": -5,
    "hearsWords": true,
    "variables": {},
  });
  let path = format!("/sessions/{}/messages", session.0);
  let sent = tokio::spawn(async move { ask(port, reqwest::Method::POST, &path, Some(body)).await });
  let listed = within("the running send among the open runs", async {
    loop {
      let (_, page) = ask(port, reqwest::Method::GET, "/runs?live=true&agentName=helper", None).await;

      if let Some(first) = page["items"].as_array().and_then(|items| items.first()) {
        break first.clone();
      }

      tokio::time::sleep(Duration::from_millis(50)).await;
    }
  })
  .await;

  assert_eq!(listed["unitName"], run, "the running send is listed among the open runs: {listed}");
  assert_eq!(listed["title"], "asked by tester: draw the figures");
  assert_eq!(listed["roomId"], -5);
  assert_eq!(listed["state"], "open");

  // The session says the send it carries, by the id words are pushed into and the run it goes out as.
  let held_path = format!("/sessions/{}", session.0);
  let (status, held) = ask(port, reqwest::Method::GET, &held_path, None).await;

  assert_eq!(status, 200, "{held}");
  assert_eq!(held["runGoing"], run, "{held}");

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

  let (status, lines) = ask(port, reqwest::Method::GET, &format!("/log-lines?runId={id}"), None).await;

  assert_eq!(status, 200, "{lines}");
  assert!(
    lines["items"]
      .as_array()
      .unwrap()
      .iter()
      .any(|line| line["text"] == "drew the first figure" && line["runId"] == id),
    "{lines}"
  );

  // Let go, the send ends on a machine with no herdr, and its run is closed with how it ended.
  hold.rollback().await.unwrap();
  tokio::time::timeout(Duration::from_secs(60), sent)
    .await
    .expect("the send ended")
    .unwrap();

  let (_, closed) = ask(port, reqwest::Method::GET, &format!("/runs/{id}"), None).await;

  assert_eq!(closed["state"], "closed", "{closed}");
  assert!(closed["outcome"].is_string(), "{closed}");

  let (_, ended) = ask(port, reqwest::Method::GET, &held_path, None).await;

  assert_eq!(ended.get("runGoing"), Some(&Value::Null), "{ended}");
}

// A role run seated on an agent of a unit that nothing places on a node of its own is refused before it starts,
// `foreign-machine`, naming the agent and its unit: this machine's own space is the administrator's
// (docs/role-agents.md, 「What an agent is」; docs/account-isolation.md, 「The scope」).
#[tokio::test]
async fn a_send_seated_on_a_unit_s_agent_with_no_node_of_its_own_is_refused_as_foreign() {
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
    .send(Send {
      session: session.clone(),
      prompt: "Draw the figures.".into(),
      context: SendContext {
        work: Some(asked("foreign-probe-1", None)),
        ..SendContext::default()
      },
    })
    .await;
  let said = format!("{ended:?}");

  assert!(said.contains("foreign-machine"), "{said}");
  assert!(said.contains(&seat) && said.contains("unit 4"), "{said}");
}

// A role session's send on a person's seat chooses its supply as a supervisor's send does (docs/supply.md,
// 「Choosing a source as a run starts」): a closed order fails the send with the one sentence that says so, an
// open one is kept under the seat's name, and a send on no person's seat or a job's goes as it went.
#[tokio::test(flavor = "multi_thread")]
async fn a_role_session_s_send_on_a_person_s_seat_chooses_its_supply_and_keeps_it_under_the_seat() {
  use super::supply::{Consumer, PERSON, organisation_ground};

  let until = agency_server::now_ms() / 1000 + 3600;

  // A closed order, the person's login resting at its limit, and an open one.
  for (sources, rests, closed) in [
    (json!([]), false, Some(("withheld", None))),
    (json!(["personal"]), true, Some(("limit", Some(until)))),
    (json!(["personal"]), false, None),
  ] {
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

    if rests {
      scratch
        .run(
          r#"INSERT INTO "settings" ("key", "value") VALUES ('rest_until:mine', $1)"#,
          vec![format!("{until} limit {}", until - 3600).into()],
        )
        .await;
    }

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
      .send(Send {
        session,
        prompt: "Draw the figures.".into(),
        context: SendContext {
          work: Some(asked("role-tester-1", None)),
          ..SendContext::default()
        },
      })
      .await;

    if let Some((word, opens)) = closed {
      assert!(format!("{ended:?}").contains("No supply is left"), "{ended:?}");

      let failure = ended.as_ref().ok().and_then(|end| end.failure.as_ref());
      let Some(agent_session::Failure::Closed {
        why,
        until,
        sent: false,
        ..
      }) = failure
      else {
        panic!("nothing went out, so the end says the road is closed: {ended:?}");
      };

      assert_eq!((why.as_str(), *until), (word, opens));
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

// A run on no seat a supervisor asks goes out on a login of the supervisor's account, its place on that account's
// node (docs/api.md, 「sessions」).
#[tokio::test(flavor = "multi_thread")]
async fn a_send_on_no_seat_a_supervisor_asked_is_carried_for_the_supervisor_s_account() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let ground = seeded(scratch.db(), home.path()).await;
  let data = ground.roots.data.clone();
  let roots = ground.roots.clone();
  let login = home.path().join("login");

  std::fs::create_dir_all(&login).unwrap();
  scratch.run(r#"DELETE FROM "claude_accounts""#, vec![]).await;
  scratch
    .run(
      r#"INSERT INTO "claude_accounts"
           ("id", "name", "place", "enabled", "credential_kind", "credential_path", "added_at", "owner_account")
         VALUES ('mine', 'mine', 1, 1, 'directory', $1, 0, 7)"#,
      vec![login.to_string_lossy().into_owned().into()],
    )
    .await;
  scratch
    .run(
      r#"INSERT INTO "supervisors"
           ("name", "session_scope", "prompt_shape", "owner_account", "created_at", "updated_at")
         VALUES ('asker', 'room', 'supervisor', 7, 0, 0)"#,
      vec![],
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
        asked_by: Some("asker".into()),
        ..Apart::default()
      }),
    })
    .await
    .unwrap()
    .id;
  let ended = sessions
    .send(Send {
      session: session.clone(),
      prompt: "Draw the figures.".into(),
      context: SendContext {
        work: Some(asked("role-tester-1", None)),
        ..SendContext::default()
      },
    })
    .await;
  let said = format!("{ended:?}");
  let place = place_name(&session);

  assert!(!said.contains("no login of it belongs"), "{said}");
  assert_eq!(account_of(&data, &place).as_deref(), Some("7"), "{said}");
  assert_eq!(place_node(&roots.place(&place)).as_deref(), Some("account-7"), "{said}");
}
