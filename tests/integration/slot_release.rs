//! A slot given back under a running send (docs/role-slots.md, 「The line」): the owner's release gives back the
//! lease at once, puts the stop to the send running in the role session the lease was bound to, and ends that
//! session only once its send has ended — never under it — the send ending `stopped`, never failed, with the reason
//! `released`, and the stop taken back once it has, so a later send under the same name is never refused for it.

use crate::support::common;

use std::sync::Arc;
use std::time::Duration;

use agency_server::herdr_backend::{HerdrSessions, SessionChanged};
use agency_server::order_run::dispatch;
use agency_server::order_run::dispatch::{Asked, Wanted};
use agency_server::places::{Ground, Places};
use agency_server::queue::running::EXECUTION_CANCEL_PREFIX;
use agent_session::{
  Apart, FaultKind, Mapping, Resume, Scope, Send, SendContext, Sessions, Start, WorkParts,
};
use common::Scratch;
use common::herdr::HerdrModel;
use harness_providers::Machine;

use crate::support::grounds::{deepseek_balance, seeded};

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
  let mut ends = service.events.subscribe::<SessionChanged>();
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

  // The session is ended under its send only once the send has ended: the stop is put to the send first.
  let cutting = sessions.clone();
  let session = started.id.clone();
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
  assert_eq!(sessions.read_state(&started.id, None).await.unwrap_err().kind, FaultKind::Unknown);
  assert_eq!(
    agency_server::queue::settings::get(&line.db, &marker).await.unwrap(),
    None,
    "the stop is taken back once its send has ended, refusing no later send"
  );
}
