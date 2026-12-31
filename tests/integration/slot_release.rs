//! A slot given back under a running send (docs/role-slots.md, 「The line」): the owner's release gives back the
//! lease at once, puts the stop to the send running in the role session the lease was bound to, and ends that
//! session only once its send has ended — never under it — the send ending `stopped`, never failed, with the reason
//! `released`, and the stop taken back once it has, so a later send under the same name is never refused for it.
//! A send that ends its session gives its slot back itself, though its sender let go of the request.

use crate::support::common;

use std::sync::Arc;
use std::time::Duration;

use agency_server::control::{Front, router};
use agency_server::events::Subscription;
use agency_server::herdr_backend::{HerdrSessions, SessionChanged};
use agency_server::order_run::dispatch;
use agency_server::order_run::dispatch::{Asked, Wanted};
use agency_server::places::{Ground, Places};
use agency_server::queue::running::EXECUTION_CANCEL_PREFIX;
use agency_server::run_pickup;
use agent_session::{
  Apart, Fault, FaultKind, Mapping, Resume, Scope, Send, SendContext, SendEnd, SessionId, Sessions, Start,
  WorkParts,
};
use common::Scratch;
use common::herdr::HerdrModel;
use harness_providers::Machine;
use reqwest::Method;
use sea_orm::{ConnectionTrait, DbBackend, Statement, TransactionTrait};
use serde_json::{Value, json};

use crate::support::grounds::{deepseek_balance, seeded};
use crate::support::requests::call;
use crate::support::waits::within;

// A tool host that issues every program's token it is asked for, so a send goes on to stand its program.
fn issuing_host(socket: &std::path::Path) {
  let listener = tokio::net::UnixListener::bind(socket).unwrap();
  let app = axum::Router::new().route(
    "/tool-sessions",
    axum::routing::post(|axum::Json(mut record): axum::Json<serde_json::Value>| async move {
      record["token"] = serde_json::json!("a-token");
      record["createdAt"] = serde_json::json!(1);
      record["expiresAt"] = serde_json::Value::Null;

      (axum::http::StatusCode::CREATED, axum::Json(record))
    }),
  );

  tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
}

// A role's send's work parts, under the run name given.
fn work(cwd: &str, run: &str) -> WorkParts {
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
    resume: Resume::Fresh,
    cwd: cwd.into(),
    name: run.into(),
    title: "a round".into(),
    chat: 0,
    unit: None,
    user: None,
    work_key: "worker".into(),
    hears_words: false,
    variables: Default::default(),
  }
}

// A send running in the session whose lease was just given back.
struct Release {
  sessions: Arc<HerdrSessions>,
  id: SessionId,
  going: tokio::task::JoinHandle<Result<SendEnd, Fault>>,
  ends: Subscription<SessionChanged>,
  line: Ground,
}

async fn the_session_ends_once_its_send_has_ended(release: Release) {
  let Release {
    sessions,
    id,
    going,
    mut ends,
    line,
  } = release;

  // The session is ended under its send only once the send has ended: the stop is put to the send first.
  let cutting = sessions.clone();
  let session = id.clone();
  let cut = tokio::spawn(async move { cutting.end_under_runs(&session, "released").await });
  let marker = format!("{EXECUTION_CANCEL_PREFIX}research-9-round");

  for _ in 0..250 {
    if going.is_finished() {
      break;
    }

    tokio::time::sleep(Duration::from_millis(20)).await;
  }

  assert!(going.is_finished(), "the send reads the stop and ends");

  let end = going.await.unwrap().unwrap();

  assert_eq!(
    (end.ending.as_deref(), end.reason.as_deref(), &end.failure),
    (Some("stopped"), Some("released"), &None),
    "a stop, never a failure: {end:?}"
  );
  cut.await.unwrap().unwrap();
  let ended = loop {
    match ends.ready() {
      Some(change) if change.end.is_some() => break change,
      Some(_) => continue,
      None => panic!("the end is published"),
    }
  };

  assert_eq!(ended.end.and_then(|end| end.reason), Some("released".to_owned()));
  assert_eq!(sessions.read_state(&id, None).await.unwrap_err().kind, FaultKind::Unknown);
  assert_eq!(
    agency_server::queue::settings::get(&line.db, &marker).await.unwrap(),
    None,
    "the stop is taken back once its send has ended, refusing no later send"
  );
}

#[tokio::test(flavor = "multi_thread")]
async fn an_owner_s_release_under_a_running_send_cuts_it_and_ends_its_session_only_once_it_has_ended() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let line = seeded(scratch.db(), home.path()).await;

  deepseek_balance(&line, 5.0).await;
  // The worker the session stands for is the test's person's, whose login its sends walk.
  crate::support::grounds::owned_session_agent(scratch.db(), "worker", "worker").await;

  // The slot, let in under its owner.
  let asked = Asked {
    request_key: "research:9".into(),
    owner: "research:9".into(),
    wanted: Wanted {
      role: "worker",
      path: None,
      fixed: None,
      agent: None,
    },
    ..Asked::default()
  };
  let held = dispatch::enqueue(&line, &asked, "search", async |_, _| Ok(())).await.unwrap();
  let held = dispatch::acquire(&line, &held).await.unwrap().expect("let in");

  // The sessions, over a herdr of the test's own.
  let config = home.path().join("config");

  std::fs::create_dir_all(config.join("herdr")).unwrap();

  let herdr = HerdrModel::stand(config.join("herdr").join("herdr.sock"));
  let socket = home.path().join("mcp-host.sock");

  issuing_host(&socket);

  let at = |path: &std::path::Path| path.to_string_lossy().into_owned();
  let machine = Machine::with_env(
    [
      ("HOME".to_owned(), at(home.path())),
      ("PATH".to_owned(), "/usr/bin:/bin".to_owned()),
      ("XDG_CONFIG_HOME".to_owned(), at(&config)),
      ("BMO_DEPLOY_DIR".to_owned(), env!("CARGO_MANIFEST_DIR").to_owned()),
      ("BMO_MCP_HOST_SOCKET".to_owned(), at(&socket)),
      ("BMO_MCP_HOST_ISSUER_TOKEN".to_owned(), "issuer".to_owned()),
    ],
    home.path().join("data"),
  );
  let service = common::service(&scratch, &[("AGENCY_SOURCE_DIR", at(&home.path().join("source")))]);
  let ends = service.events.subscribe::<SessionChanged>();
  let ground = Ground::new(&service, &machine, Some(herdr::Herdr::there(herdr.socket.clone())));
  let sessions = Arc::new(HerdrSessions::new(Places::new(ground, Arc::default())));
  let started = sessions
    .start(Start {
      agent: "worker".into(),
      scope: Scope::Apart(Apart {
        provider: "claude-code".into(),
        model: "claude-sonnet-5".into(),
        cwd: at(home.path()),
        role: Some("worker".into()),
        todo: Some(1),
        ..Apart::default()
      }),
    })
    .await
    .unwrap();

  dispatch::bind_session(&line.db, &line.events, &held.token, &started.id.0)
    .await
    .unwrap();

  // A round's send running in it.
  let send = Send {
    session: started.id.clone(),
    prompt: "work".into(),
    context: SendContext {
      work: Some(work(&at(home.path()), "research-9-round")),
      ..SendContext::default()
    },
  };
  let sending = sessions.clone();
  let going = tokio::spawn(async move { sending.send(send).await });

  // Its program's pane standing: from here the send reads a stop put to it.
  for _ in 0..250 {
    if !herdr.panes().is_empty() || going.is_finished() {
      break;
    }

    tokio::time::sleep(Duration::from_millis(20)).await;
  }

  if going.is_finished() {
    panic!("the send ended before it could be cut: {:?}", going.await);
  }

  assert!(!herdr.panes().is_empty(), "the send stands its program's pane");

  assert_eq!(
    sessions.session_run(&started.id).as_deref(),
    Some("research-9-round"),
    "a tile names its run"
  );

  // The owner gives back what it holds: the lease at once, as the owner's, and the session bound to it named.
  let done = dispatch::release_owner(&line.db, &line.events, "research:9").await.unwrap();
  let given = dispatch::request(&line.db, &held.token).await.unwrap().unwrap();

  assert_eq!(done.sessions, vec![started.id.0.clone()]);
  assert_eq!(
    (given.state.as_str(), given.ended_by.as_deref()),
    ("released", Some(dispatch::BY_OWNER))
  );

  the_session_ends_once_its_send_has_ended(Release {
    sessions,
    id: started.id,
    going,
    ends,
    line,
  })
  .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_send_that_ends_its_session_gives_its_slot_back_after_its_sender_let_go() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let places = Places::new(seeded(scratch.db(), home.path()).await, Arc::default());
  let line = places.ground.clone();

  deepseek_balance(&line, 5.0).await;
  crate::support::grounds::owned_session_agent(scratch.db(), "worker", "worker").await;

  let asked = |owner: &str| Asked {
    request_key: owner.into(),
    owner: owner.into(),
    wanted: Wanted {
      role: "worker",
      path: None,
      fixed: None,
      agent: None,
    },
    ..Asked::default()
  };
  let held = dispatch::enqueue(&line, &asked("ask:1"), "search", async |_, _| Ok(())).await.unwrap();
  let held = dispatch::acquire(&line, &held).await.unwrap().expect("let in");
  // The waiting request asks for the very seat the first was let in on.
  let seat = held.seat.clone().expect("a seat");
  let mut waiting = asked("ask:2");

  waiting.wanted.agent = Some(&seat);

  let next = dispatch::enqueue(&line, &waiting, "search", async |_, _| Ok(())).await.unwrap();

  assert!(dispatch::acquire(&line, &next).await.unwrap().is_none(), "the seat is held");

  let front = Arc::new(Front::new("secret".to_owned(), line.clone()).unwrap().with_places(places, None));
  let sessions = front.sessions().unwrap();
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

  dispatch::bind_session(&line.db, &line.events, &held.token, &session.0).await.unwrap();

  let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
  let port = listener.local_addr().unwrap().port();
  let app = router(front);

  tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });

  // The send is held just past its run's opening by an uncommitted write of the key it is kept in flight under.
  let run = "ask-1";
  let hold = scratch.db().begin().await.unwrap();

  hold
    .execute(Statement::from_sql_and_values(
      DbBackend::Postgres,
      r#"INSERT INTO "settings" ("key", "value") VALUES ($1, '{}')"#,
      vec![format!("{}{run}", run_pickup::PREFIX).into()],
    ))
    .await
    .unwrap();

  let body = json!({ "prompt": "work", "name": run, "title": "a small task", "endsSession": true });
  let path = format!("/sessions/{}/messages", session.0);
  let sender = tokio::spawn(async move { call(Method::POST, port, "secret", &path, Some(body)).await });

  within("the held send among the open runs", async {
    loop {
      let (_, page) = call(Method::GET, port, "secret", "/runs?live=true", None).await;

      if page["items"].as_array().is_some_and(|items| !items.is_empty()) || sender.is_finished() {
        break;
      }

      tokio::time::sleep(Duration::from_millis(20)).await;
    }
  })
  .await;

  assert!(!sender.is_finished(), "the send is held: {:?}", sender.await);
  sender.abort();
  assert!(sender.await.is_err_and(|why| why.is_cancelled()));

  // Let go, the send ends on a machine with no herdr.
  hold.rollback().await.unwrap();

  let mut let_in = None;

  for _ in 0..500 {
    let_in = dispatch::acquire(&line, &next).await.unwrap();

    if let_in.is_some() {
      break;
    }

    tokio::time::sleep(Duration::from_millis(20)).await;
  }

  assert!(let_in.is_some(), "the waiting request is let in");

  let given = dispatch::request(&line.db, &held.token).await.unwrap().unwrap();

  assert_eq!(given.state, "released");

  let (status, ended): (u16, Value) =
    call(Method::GET, port, "secret", &format!("/sessions/{}", session.0), None).await;

  assert_eq!(status, 404, "{ended}");
}
