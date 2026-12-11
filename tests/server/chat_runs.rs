//! A chat turn's run in the ledger (docs/run-records.md, 「The run ledger」): a turn into a room's session
//! opens a run under the turn's run name with the room it runs for, the round its context names and the
//! latest message it answers, closes it however the turn ends, and the runs and log-lines routes answer it
//! by its room, its round and its id; the message its answer went out as is attached apart from its closing.

use std::collections::HashMap;
use std::sync::Arc;

use agency_server::Service;
use agency_server::config::Config;
use agency_server::herdr_backend::HerdrSessions;
use agency_server::places::{Ground, Places};
use agency_server::run_ledger;
use agency_server::seeds::deployment;
use agent_session::{RoomBlock, Scope, Sessions, Start, Turn, TurnContext};
use serde_json::{Value, json};

use crate::support::rows::supervisor;
use crate::support::scratch::Scratch;
use crate::support::standing;

fn machine(home: &std::path::Path) -> harness_providers::Machine {
  let at = |path: std::path::PathBuf| path.to_string_lossy().into_owned();

  harness_providers::Machine::with_env(
    [
      ("HOME".to_owned(), at(home.to_path_buf())),
      ("PATH".to_owned(), "/usr/bin:/bin".to_owned()),
    ],
    home.join("data"),
  )
}

fn ground(scratch: &Scratch, machine: &harness_providers::Machine) -> Ground {
  let variables: HashMap<String, String> = HashMap::new();
  let service =
    Service::new(scratch.db().clone(), Config::read(|name| variables.get(name).cloned()).unwrap());

  Ground::new(&service, machine, None)
}

#[tokio::test]
async fn a_chat_turn_s_run_carries_its_room_its_round_and_the_message_it_answers() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let machine = machine(home.path());

  store::seed::settle(scratch.db(), &deployment(&machine)).await.unwrap();
  supervisor(scratch.db(), "chat-agent", &[("session_scope", "room".into())]).await;

  let sessions = HerdrSessions::new(Places::new(ground(&scratch, &machine), Arc::default()));
  let session = sessions
    .start(Start {
      agent: "chat-agent".into(),
      scope: Scope::Room("-5".into()),
    })
    .await
    .unwrap();

  // The turn goes nowhere on a machine with no herdr, and its run still stands and closes.
  let _ = sessions
    .send_turn(Turn {
      session: session.id.clone(),
      prompt: "hello".into(),
      context: TurnContext {
        room: Some(RoomBlock {
          chat_id: -5,
          text: "the room's block".into(),
          mark: "[a]".into(),
        }),
        round: Some("round:-5:1000:1".into()),
        answers: vec![7, 9, 8],
        ..TurnContext::default()
      },
    })
    .await;

  let runs = run_ledger::search(
    scratch.db(),
    &run_ledger::Search {
      limit: 10,
      round: Some("round:-5:1000:1".into()),
      ..run_ledger::Search::default()
    },
  )
  .await
  .unwrap()
  .runs;

  assert_eq!(runs.len(), 1, "{runs:?}");

  let run = &runs[0];

  assert_eq!(run.agent, "chat-agent");
  assert!(run.work_unit.starts_with("chat:-5:"), "{}", run.work_unit);
  assert_eq!(run.chat_id, Some(-5));
  assert_eq!(run.round.as_deref(), Some("round:-5:1000:1"));
  assert_eq!(run.message_id, Some(9), "the latest message the turn answers");
  assert!(run.finished_at.is_some(), "the run closes as its turn ends");
  assert!(run.outcome.is_some());
}

async fn ask(
  port: u16,
  token: &str,
  method: reqwest::Method,
  path: &str,
  body: Option<Value>,
) -> (u16, Value) {
  let mut request = reqwest::Client::new()
    .request(method, format!("http://127.0.0.1:{port}{path}"))
    .bearer_auth(token);

  if let Some(body) = body {
    request = request.json(&body);
  }

  let answer = request.send().await.unwrap();

  (answer.status().as_u16(), answer.json().await.unwrap_or(Value::Null))
}

#[tokio::test(flavor = "multi_thread")]
async fn the_routes_answer_a_chat_run_by_its_room_and_round_and_its_lines_by_its_id() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let data = home.path().join("data");
  let token = "secret";

  std::fs::create_dir_all(&data).unwrap();

  // Begun just now, so the server's start leaves them open rather than closing them as left behind.
  let id = run_ledger::open(
    scratch.db(),
    &run_ledger::Opening {
      agent: "chat-agent".into(),
      kind: agency_server::run_log::AgentKind::Unnamed,
      chat_id: Some(-5),
      work_unit: "chat:-5:1000".into(),
      depth: 0,
      cap_ms: None,
      started_at: agency_server::now_ms(),
      started_by: None,
      search_id: None,
      round: Some("round:-5:1000:1".into()),
      message_id: Some(9),
      title: None,
      stage: None,
      carried: false,
    },
  )
  .await
  .unwrap();

  run_ledger::open(
    scratch.db(),
    &run_ledger::Opening {
      agent: "chat-agent".into(),
      kind: agency_server::run_log::AgentKind::Unnamed,
      chat_id: Some(-6),
      work_unit: "chat:-6:1000".into(),
      depth: 0,
      cap_ms: None,
      started_at: agency_server::now_ms(),
      started_by: None,
      search_id: None,
      round: Some("round:-6:1000:2".into()),
      message_id: None,
      title: None,
      stage: None,
      carried: false,
    },
  )
  .await
  .unwrap();
  scratch
    .run(
      r#"INSERT INTO "agent_log" ("agent", "run", "chat_id", "at", "kind", "text")
         VALUES ('chat-agent', 'chat:-5:1000', -5, $1, 'tool', 'called'),
                ('chat-agent', 'chat:-6:1000', -6, $1, 'tool', 'elsewhere')"#,
      // Written now, so the server's prune of old lines as it starts leaves them.
      vec![agency_server::now_ms().into()],
    )
    .await;

  let server = standing::stand_server(home.path(), &data, &scratch.address(), token);
  let port = server.port;
  let get = |path: &'static str| ask(port, token, reqwest::Method::GET, path, None);

  let (status, by_round) = get("/runs?round=round:-5:1000:1").await;

  assert_eq!(status, 200, "{by_round}");
  assert_eq!(by_round["items"].as_array().unwrap().len(), 1);
  assert_eq!(by_round["items"][0]["id"], id);
  assert_eq!(by_round["items"][0]["roomId"], -5);
  assert_eq!(by_round["items"][0]["round"], "round:-5:1000:1");
  assert_eq!(by_round["items"][0]["messageId"], 9);

  let (_, by_room) = get("/runs?roomId=-6").await;

  assert_eq!(by_room["items"].as_array().unwrap().len(), 1);
  assert_eq!(by_room["items"][0]["round"], "round:-6:1000:2");

  let (_, by_names) = get("/runs?names=round:-5:1000:1&limit=1").await;

  assert_eq!(by_names["items"][0]["id"], id, "a run's names are its unit and its round");

  // The run's own line; a note the server's sweep may have added by now, where the test ran long enough for the
  // sweep to find the run with no turn going, is the server's and is read past.
  let lines_path = format!("/log-lines?runId={id}&agentName=chat-agent&kinds=tool");
  let (_, lines) = ask(port, token, reqwest::Method::GET, &lines_path, None).await;

  assert_eq!(lines["items"].as_array().unwrap().len(), 1, "{lines}");
  assert_eq!(lines["items"][0]["text"], "called");
  assert_eq!(lines["items"][0]["runId"], id);
  assert_eq!(lines["items"][0]["roomId"], -5);
  assert_eq!(lines["items"][0]["round"], "round:-5:1000:1");
  assert_eq!(lines["items"][0]["messageId"], 9);

  // The answer's message attached apart from the closing, on a closed run alike.
  let run_path = format!("/runs/{id}");
  let (status, closed) =
    ask(port, token, reqwest::Method::PATCH, &run_path, Some(json!({ "outcome": "answered" }))).await;

  assert_eq!(status, 200, "{closed}");

  let (status, attached) =
    ask(port, token, reqwest::Method::PATCH, &run_path, Some(json!({ "messageId": 12 }))).await;

  assert_eq!(status, 200, "{attached}");
  assert_eq!(attached["messageId"], 12);
  assert_eq!(attached["outcome"], "answered");
  assert_eq!(attached["state"], "closed");
  assert_eq!(
    ask(port, token, reqwest::Method::PATCH, "/runs/999999", Some(json!({ "messageId": 12 })))
      .await
      .0,
    404
  );
}

// A run of a round opened at a second and closed with what its turn spent, where it reported anything.
async fn spent_turn(
  scratch: &Scratch,
  unit: &str,
  round: &str,
  at: i64,
  spent: Option<run_ledger::Spent>,
) -> i64 {
  let id = run_ledger::open(
    scratch.db(),
    &run_ledger::Opening {
      agent: "chat-agent".into(),
      kind: agency_server::run_log::AgentKind::Unnamed,
      chat_id: Some(-5),
      work_unit: unit.into(),
      depth: 0,
      cap_ms: None,
      started_at: at,
      started_by: None,
      search_id: None,
      round: Some(round.into()),
      message_id: None,
      title: None,
      stage: None,
      carried: false,
    },
  )
  .await
  .unwrap();

  run_ledger::close(
    scratch.db(),
    id,
    &run_ledger::Closing {
      finished_at: at + 1,
      outcome: "answered".into(),
      context_tokens: None,
      spent,
    },
  )
  .await
  .unwrap();

  id
}

fn spent(input_tokens: i64, output_tokens: i64) -> Option<run_ledger::Spent> {
  Some(run_ledger::Spent {
    input_tokens: Some(input_tokens),
    output_tokens: Some(output_tokens),
    cache_read_tokens: Some(100),
    cache_write_tokens: Some(10),
    cost_micros: 0,
  })
}

#[tokio::test(flavor = "multi_thread")]
async fn every_turn_of_a_round_keeps_what_it_spent_and_the_usage_groups_it_by_round() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let data = home.path().join("data");
  let token = "secret";
  let now = agency_server::now_ms();

  std::fs::create_dir_all(&data).unwrap();

  // The round's own turn and two questions of its draft process, one of them on a road that reported nothing,
  // and another round's turn.
  let first = spent_turn(&scratch, "chat:-5:1", "round:-5:1", now - 30_000, spent(1000, 50)).await;
  spent_turn(&scratch, "chat:-5:2", "round:-5:1", now - 20_000, spent(200, 20)).await;
  let silent = spent_turn(&scratch, "chat:-5:3", "round:-5:1", now - 10_000, None).await;
  spent_turn(&scratch, "chat:-5:4", "round:-5:2", now - 5_000, spent(10, 1)).await;
  // A road that reports no cache: its round still counts, the cache kinds none.
  let uncached = run_ledger::Spent {
    input_tokens: Some(5),
    output_tokens: Some(1),
    ..run_ledger::Spent::default()
  };
  spent_turn(&scratch, "chat:-5:5", "round:-5:3", now - 4_000, Some(uncached)).await;

  let read = run_ledger::read(scratch.db(), first).await.unwrap().unwrap();

  assert_eq!(read.spent, spent(1000, 50));
  assert_eq!(run_ledger::read(scratch.db(), silent).await.unwrap().unwrap().spent, None);

  let rounds = run_ledger::spent_by_round(scratch.db(), now - 60_000, now, None).await.unwrap();

  assert_eq!(rounds.len(), 3, "{rounds:?}");
  assert_eq!(
    (rounds[0].round.as_str(), rounds[0].turns),
    ("round:-5:1", 2),
    "a silent turn is no part"
  );
  assert_eq!(rounds[0].spent.input_tokens, Some(1200));
  assert_eq!(rounds[0].spent.total(), 1200 + 70 + 200 + 20);
  assert_eq!((rounds[0].first_at, rounds[0].last_at), (now - 30_000, now - 20_000));

  let server = standing::stand_server(home.path(), &data, &scratch.address(), token);
  let port = server.port;
  let (status, runs) = ask(port, token, reqwest::Method::GET, "/runs?round=round:-5:1", None).await;

  assert_eq!(status, 200, "{runs}");
  assert_eq!(runs["items"].as_array().unwrap().len(), 3);
  // Newest first: the run opened last, which reported no figures, first, and the round's first run last.
  assert_eq!(
    runs["items"][2]["usage"],
    json!({ "inputTokens": 1000, "outputTokens": 50, "cacheReadTokens": 100, "cacheWriteTokens": 10 })
  );
  assert_eq!(runs["items"][2]["spentTokens"], 1160);
  assert_eq!(
    (&runs["items"][0]["usage"], &runs["items"][0]["spentTokens"]),
    (&Value::Null, &Value::Null)
  );

  let path = format!("/usage?groupBy=round&after={}&before={}", now - 60_000, now + 1_000);
  let (status, usage) = ask(port, token, reqwest::Method::GET, &path, None).await;
  let groups = usage["groups"].as_array().unwrap();

  assert_eq!(status, 200, "{usage}");
  assert_eq!(groups.len(), 3, "{usage}");
  assert_eq!((&groups[0]["key"], &groups[0]["turns"]), (&json!("round:-5:1"), &json!(2)));
  assert_eq!(groups[0]["tokens"], 1200 + 70 + 200 + 20);
  assert_eq!(groups[0]["outputTokens"], 70);
  assert_eq!((&groups[0]["unsplitJobs"], &groups[0]["unsplitTokens"]), (&json!(0), &json!(0)));
  assert_eq!(groups[0]["firstAt"], now - 30_000);
  assert_eq!(groups[1]["key"], "round:-5:2");
  assert_eq!(
    (&groups[2]["key"], &groups[2]["tokens"], &groups[2]["cacheReadTokens"]),
    (&json!("round:-5:3"), &json!(6), &Value::Null)
  );
}

// A supervisor's session whose program stands but never comes to rest: the turn waits for it before its words
// go in, the state the program of a turn that never started was left in.
struct Waiting {
  scratch: crate::integration::common::Scratch,
  sessions: Arc<HerdrSessions>,
  ground: Arc<Ground>,
  session: agent_session::SessionId,
  _herdr: crate::integration::common::herdr::HerdrModel,
  _home: tempfile::TempDir,
}

const AGENT: &str = "chat-agent";

// A tool host that issues a program its session token.
fn tool_host(socket: &std::path::Path) {
  let listener = tokio::net::UnixListener::bind(socket).unwrap();
  let app = axum::Router::new().route(
    "/tool-sessions",
    axum::routing::post(|| async {
      (
        axum::http::StatusCode::CREATED,
        axum::Json(json!({
          "token": "a tool token", "holderName": AGENT, "namespaces": [], "capabilities": [], "grants": [],
          "shown": [], "variables": {}, "variablesFile": null, "labels": {}, "expiresAt": null, "createdAt": 1,
        })),
      )
    }),
  );

  tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
}

// The program's place as a program standing there leaves it, which never reads at rest.
async fn stands(place: agency_server::lines::place::Place, pane: String) {
  loop {
    if let Some(program) = place.program()
      && !place.program_alive().is_some_and(|running| running.identity == program.identity)
    {
      let mut process = std::process::Command::new("sleep")
        .arg("600")
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .unwrap();
      let identity = agent_host::identity::ProcessIdentity::of(process.id() as i32).unwrap();
      let at = agency_server::now_ms();

      std::thread::spawn(move || process.wait());
      std::fs::write(
        place.path.join("running.json"),
        json!({ "identity": program.identity, "pid": identity.pid, "birth": identity.birth, "loop": identity,
                "starts": 1, "startedAt": at, "paneId": pane, "recent": [] })
        .to_string(),
      )
      .unwrap();
    }

    tokio::time::sleep(std::time::Duration::from_millis(20)).await;
  }
}

impl Waiting {
  async fn up(scope: Scope, arbiter: Option<&str>) -> Self {
    let scoped = matches!(scope, Scope::Room(_));

    let scratch = crate::integration::common::Scratch::new().await;
    let home = tempfile::tempdir().unwrap();
    let line = crate::support::grounds::seeded(scratch.db(), home.path()).await;

    crate::support::grounds::deepseek_balance(&line, 5.0).await;
    crate::support::rows::own_key(scratch.db(), crate::support::rows::OWNER, "deepseek").await;
    crate::support::relations::Stub::on(scratch.db(), &home.path().join("data")).await;
    supervisor(
      scratch.db(),
      AGENT,
      &[
        ("provider", "deepseek".into()),
        ("model", "deepseek-flash".into()),
        ("serves_platform", 1i64.into()),
        ("session_scope", if scoped { "room" } else { "agent" }.into()),
      ],
    )
    .await;

    let config = home.path().join("config");

    std::fs::create_dir_all(config.join("herdr")).unwrap();

    let herdr =
      crate::integration::common::herdr::HerdrModel::stand(config.join("herdr").join("herdr.sock"));
    let at = |path: &std::path::Path| path.to_string_lossy().into_owned();
    let tools = home.path().join("tools.sock");

    tool_host(&tools);

    let machine = harness_providers::Machine::with_env(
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
    let mut variables = vec![("AGENCY_SOURCE_DIR", at(&home.path().join("source")))];

    if let Some(arbiter) = arbiter {
      variables.push(("AGENCY_ARBITER_URL", arbiter.to_owned()));
    }

    let service = crate::integration::common::service(&scratch, &variables);
    let ground = Ground::new(&service, &machine, Some(herdr::Herdr::there(herdr.socket.clone())));
    let place = agency_server::lines::place::Place::of(&ground.roots.data, AGENT);
    let (_, pane) = herdr.workspace("played", serde_json::Value::Null, None);

    herdr.agent_status(&pane, "working");
    std::fs::create_dir_all(&place.path).unwrap();
    tokio::spawn(stands(place, pane));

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
      sessions,
      ground,
      session,
      _herdr: herdr,
      _home: home,
    }
  }

  fn turn(&self) -> Turn {
    Turn {
      session: self.session.clone(),
      prompt: "hello".into(),
      context: TurnContext {
        room: Some(RoomBlock {
          chat_id: -5,
          text: "the room's block".into(),
          mark: "[a]".into(),
        }),
        round: Some("round:-5:1000:1".into()),
        ..TurnContext::default()
      },
    }
  }

  // The turn sent and its run's name, once the turn stands.
  async fn going(
    &self,
  ) -> (tokio::task::JoinHandle<Result<agent_session::TurnEnd, agent_session::Fault>>, String) {
    let sessions = self.sessions.clone();
    let turn = self.turn();
    let sent = tokio::spawn(async move { sessions.send_turn(turn).await });
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);

    loop {
      if let Some(run) = self.sessions.turn_run(&self.session) {
        tokio::time::sleep(std::time::Duration::from_secs(2)).await;

        return (sent, run);
      }

      assert!(std::time::Instant::now() < deadline, "the turn stands");
      tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }
  }

  async fn ledger_outcome(&self) -> Option<String> {
    let runs = run_ledger::search(
      self.scratch.db(),
      &run_ledger::Search {
        limit: 10,
        round: Some("round:-5:1000:1".into()),
        ..run_ledger::Search::default()
      },
    )
    .await
    .unwrap()
    .runs;

    assert_eq!(runs.len(), 1, "{runs:?}");
    runs[0].outcome.clone()
  }
}

async fn stopped_by_its_run_name(scope: Scope) {
  let waiting = Waiting::up(scope, None).await;
  let (sent, run) = waiting.going().await;

  agency_server::queue::stops::Stops::of(&waiting.ground, None)
    .cancel(&run)
    .await
    .unwrap();

  let ended = tokio::time::timeout(std::time::Duration::from_secs(30), sent)
    .await
    .expect("the stop ends the turn")
    .unwrap()
    .unwrap();

  assert_eq!(ended.outcome, agent_session::Outcome::Stopped, "{ended:?}");
  assert_eq!(ended.ending.as_deref(), Some("stopped"));
  assert_eq!(waiting.ledger_outcome().await.as_deref(), Some("stopped"));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_chat_turn_of_a_room_session_stopped_by_its_run_name_before_its_program_comes_to_rest_ends_stopped()
 {
  stopped_by_its_run_name(Scope::Room("-5".into())).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_chat_turn_of_an_agent_session_stopped_by_its_run_name_before_its_program_comes_to_rest_ends_stopped()
 {
  stopped_by_its_run_name(Scope::Agent).await;
}

// An arbiter that holds each demand's answer open until a better rank takes its card, then says so.
async fn arbiter(taken: Arc<std::sync::atomic::AtomicBool>) -> String {
  let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
  let base = format!("http://{}", listener.local_addr().unwrap());
  let app = axum::Router::new().route(
    "/demands/{id}",
    axum::routing::get(move |axum::extract::Path(id): axum::extract::Path<i64>| {
      let taken = taken.clone();

      async move {
        let gone = taken.load(std::sync::atomic::Ordering::Acquire);

        if !gone {
          tokio::time::sleep(std::time::Duration::from_millis(50)).await;
        }

        axum::Json(json!({
          "id": id, "serviceName": "arena", "cards": [], "state": "waiting",
          "taken": if gone { json!("agency a-better-rank") } else { Value::Null }, "outranked": gone,
        }))
      }
    }),
  );

  tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
  base
}

#[tokio::test(flavor = "multi_thread")]
async fn a_chat_turn_whose_card_was_taken_ends_failed_and_the_ledger_does_not_close_it_stopped() {
  let taken = Arc::new(std::sync::atomic::AtomicBool::new(false));
  let waiting = Waiting::up(Scope::Room("-5".into()), Some(&arbiter(taken.clone()).await)).await;
  let (sent, run) = waiting.going().await;
  let held = agency_server::cards::Held {
    demand: 1,
    node: "n1".into(),
    service: "arena".into(),
    asked: false,
    within: None,
    lent: false,
    context_tokens: None,
  };
  let watching = agency_server::cards::watch_turn(&waiting.ground, &held, &run);

  taken.store(true, std::sync::atomic::Ordering::Release);

  let ended = tokio::time::timeout(std::time::Duration::from_secs(30), sent)
    .await
    .expect("the taken card ends the turn")
    .unwrap()
    .unwrap();

  watching.finish(&waiting.ground).await;
  assert_ne!(ended.outcome, agent_session::Outcome::Stopped, "{ended:?}");
  assert_eq!(ended.ending.as_deref(), Some(agency_server::cards::CARD_TAKEN), "{ended:?}");
  assert_ne!(waiting.ledger_outcome().await.as_deref(), Some("stopped"));
}
