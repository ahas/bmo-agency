//! A turn of a live talk (docs/supervisors.md, 「The live talk」): its words told as they come, a hand-over, the
//! owner's call key, the room's messages sent only while their switch is on, a refused, full or slow model told
//! apart, reasoning keeping a turn alive, and a caller that lets go cutting the request.

use std::collections::{BTreeMap, VecDeque};
use std::convert::Infallible;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use agency_server::config::Config;
use agency_server::control::supervisor_settings::saved;
use agency_server::live_answer::{Failure, Patience, Told, answer};
use agency_server::peers::Peers;
use agency_server::places::Ground;
use axum::body::{Body, Bytes};
use axum::extract::{Path as Route, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::Response;
use axum::routing::{get, post};
use bmo_agency_client::{LiveAnswerAsk, LiveLine};
use futures_util::{StreamExt, stream};
use policy::prompt_layers::PROMPT_LAYERS;
use serde_json::{Value, json};
use tokio::net::TcpListener;
use tokio::sync::{mpsc, oneshot};

use crate::support::rows::{OWNER, supervisor};
use crate::support::scratch::Scratch;

enum Reply {
  Stream(Vec<Value>),
  /// A stream whose first chunk goes at once and each later one the gap after the one before.
  Paced(Vec<Value>, Duration),
  Status(u16),
  Nothing,
  /// One chunk, then held open; told when the request is dropped.
  Held(Value, oneshot::Sender<()>),
}

#[derive(Default)]
struct Gateway {
  replies: VecDeque<Reply>,
  asked: Vec<(String, Value)>,
}

struct Dropped(Option<oneshot::Sender<()>>);

impl Drop for Dropped {
  fn drop(&mut self) {
    if let Some(told) = self.0.take() {
      let _ = told.send(());
    }
  }
}

fn event(chunk: &Value) -> Result<Bytes, Infallible> {
  Ok(format!("data: {chunk}\n\n").into())
}

async fn chat(State(gateway): State<Arc<Mutex<Gateway>>>, headers: HeaderMap, body: String) -> Response {
  let key = headers.get("authorization").and_then(|value| value.to_str().ok()).unwrap_or_default();
  let reply = {
    let mut gateway = gateway.lock().unwrap();

    gateway.asked.push((key.to_owned(), serde_json::from_str(&body).unwrap()));
    gateway.replies.pop_front().expect("a reply was laid")
  };
  let streamed =
    |body: Body| Response::builder().header("content-type", "text/event-stream").body(body).unwrap();

  match reply {
    Reply::Stream(chunks) => {
      let mut events: Vec<_> = chunks.iter().map(event).collect();

      events.push(Ok("data: [DONE]\n\n".into()));
      streamed(Body::from_stream(stream::iter(events)))
    }
    Reply::Paced(chunks, gap) => {
      let paced = stream::iter(chunks.into_iter().enumerate()).then(move |(at, chunk)| async move {
        if at > 0 {
          tokio::time::sleep(gap).await;
        }

        event(&chunk)
      });
      let done = stream::iter([Ok("data: [DONE]\n\n".into())]);

      streamed(Body::from_stream(paced.chain(done)))
    }
    Reply::Status(status) => Response::builder()
      .status(StatusCode::from_u16(status).unwrap())
      .body(Body::empty())
      .unwrap(),
    Reply::Nothing => std::future::pending().await,
    Reply::Held(chunk, told) => {
      let held = stream::unfold(Dropped(Some(told)), |held| async move {
        std::future::pending::<()>().await;
        Some((Ok::<Bytes, Infallible>(Bytes::new()), held))
      });

      streamed(Body::from_stream(stream::iter([event(&chunk)]).chain(held)))
    }
  }
}

fn words(text: &str) -> Value {
  json!({ "choices": [{ "delta": { "content": text } }] })
}

fn reasoning(field: &str) -> Value {
  json!({ "choices": [{ "delta": { field: "hmm" } }] })
}

fn finished() -> Value {
  json!({ "choices": [{ "delta": {}, "finish_reason": "stop" }] })
}

fn call(function: Value) -> Value {
  call_at(0, function)
}

fn call_at(index: u64, function: Value) -> Value {
  json!({ "choices": [{ "delta": { "tool_calls": [{ "index": index, "function": function }] } }] })
}

struct Talk {
  scratch: Scratch,
  ground: Arc<Ground>,
  gateway: Arc<Mutex<Gateway>>,
  _home: tempfile::TempDir,
}

async fn talk() -> Talk {
  talk_beside(BTreeMap::new(), None).await
}

// A talk whose ground has these variables beside its own, and calls this brain where one is given.
async fn talk_beside(mut more: BTreeMap<String, String>, brain: Option<Peers>) -> Talk {
  let gateway: Arc<Mutex<Gateway>> = Arc::default();
  let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
  let base = format!("http://{}", listener.local_addr().unwrap());
  let app = axum::Router::new()
    .route("/v1/chat/completions", post(chat))
    .with_state(gateway.clone());

  tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });

  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  more.insert("BMO_LLM_GATEWAY_URL".to_owned(), base);

  let mut ground = crate::support::grounds::seeded_with(scratch.db(), home.path(), &more).await;

  if let Some(peers) = brain {
    ground.peers = peers;
  }

  supervisor(scratch.db(), "supervisor-a", &[]).await;
  scratch
    .run(
      r#"INSERT INTO "registered_models" ("name", "label", "model", "context_tokens", "answer_tokens",
           "thinking", "walked", "added_at", "keeps_research")
         VALUES ('talker', 'Talker', 'talker-model', 8192, 512, 0, 0, 1, 0)"#,
      vec![],
    )
    .await;
  scratch
    .run(
      r#"INSERT INTO "registered_model_addresses" ("registration", "node", "url", "position")
         VALUES ('talker', 'node-a', 'http://model.invalid/v1', 0)"#,
      vec![],
    )
    .await;

  let talk = Talk {
    scratch,
    ground: Arc::new(ground),
    gateway,
    _home: home,
  };

  talk.switched(json!({ "liveOn": true })).await;

  talk
}

impl Talk {
  async fn switched(&self, settings: Value) {
    let mut settings = settings;

    settings["agent"] = "supervisor-a".into();
    saved(self.scratch.db(), &self.ground.roots.data, &settings, "tester").await.unwrap();
  }

  async fn asks(&self, reply: Reply, patience: Duration) -> mpsc::Receiver<Told> {
    let patience = Patience {
      first: patience,
      stall: patience,
    };

    self.asks_with(reply, patience).await
  }

  async fn asks_with(&self, reply: Reply, patience: Patience) -> mpsc::Receiver<Told> {
    self.gateway.lock().unwrap().replies.push_back(reply);

    let asked = LiveAnswerAsk {
      talk: vec![
        LiveLine {
          own: false,
          text: "hello".into(),
        },
        LiveLine {
          own: true,
          text: "hi there".into(),
        },
      ],
      recent: vec![LiveLine {
        own: false,
        text: "a room message".into(),
      }],
      said: "what is on the list".into(),
    };

    answer(self.ground.clone(), "supervisor-a", asked, patience).await.unwrap()
  }

  async fn told(&self, reply: Reply, patience: Duration) -> Vec<Told> {
    let mut receiver = self.asks(reply, patience).await;
    let mut told = vec![];

    while let Some(one) = receiver.recv().await {
      told.push(one);
    }

    told
  }
}

const AMPLE: Duration = Duration::from_secs(30);

#[tokio::test(flavor = "multi_thread")]
async fn words_are_told_in_order_and_the_room_s_messages_go_only_while_their_switch_is_on() {
  let talk = talk().await;

  talk.switched(json!({ "liveModel": "talker" })).await;

  let told = talk.told(Reply::Stream(vec![words("One. "), words("Two."), finished()]), AMPLE).await;

  assert_eq!(told[..2], [Told::Words("One. ".into()), Told::Words("Two.".into())]);
  assert!(
    matches!(
      told[2..],
      [Told::Ended {
        first_word_ms: Some(_),
        ..
      }]
    ),
    "{told:?}"
  );

  talk.switched(json!({ "liveRecentOn": true })).await;
  talk.told(Reply::Stream(vec![words("Yes."), finished()]), AMPLE).await;

  let asked = talk.gateway.lock().unwrap().asked.clone();
  let key =
    std::fs::read_to_string(agency_server::call_keys::path(&talk.ground.roots.data, OWNER)).unwrap();
  let (bearer, request) = &asked[0];

  assert_eq!(bearer, &format!("Bearer {}", key.trim()), "the owner's call key");
  assert_eq!(request["model"], "talker");
  assert_eq!(request["stream"], true);
  assert_eq!(request["chat_template_kwargs"]["enable_thinking"], false);
  let tools: Vec<&Value> = request["tools"]
    .as_array()
    .unwrap()
    .iter()
    .map(|tool| &tool["function"]["name"])
    .collect();

  assert_eq!(tools, ["hand_over", "let_pass", "claim_voice", "correct_hearing"]);
  assert_eq!(
    request["messages"].as_array().unwrap()[1..],
    [
      json!({ "role": "user", "content": "hello" }),
      json!({ "role": "assistant", "content": "hi there" }),
      json!({ "role": "user", "content": "what is on the list" }),
    ]
  );
  assert!(!request.to_string().contains("a room message"));
  assert!(asked[1].1.to_string().contains("a room message"));
}

#[tokio::test(flavor = "multi_thread")]
async fn what_the_model_hands_over_is_told_after_its_word() {
  let talk = talk().await;

  talk.switched(json!({ "liveModel": "talker" })).await;

  let chunks = vec![
    words("Let me look."),
    call(json!({ "name": "hand_over", "arguments": "{\"request\":" })),
    call(json!({ "arguments": "\"read the list\"}" })),
    finished(),
  ];
  let told = talk.told(Reply::Stream(chunks), AMPLE).await;

  assert_eq!(told[..2], [Told::Words("Let me look.".into()), Told::Handed("read the list".into())]);
  assert!(matches!(told[2..], [Told::Ended { .. }]), "{told:?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_passed_turn_and_a_claimed_voice_are_told_without_a_word() {
  let talk = talk().await;

  talk.switched(json!({ "liveModel": "talker" })).await;

  let claim = |arguments: &str| call(json!({ "name": "claim_voice", "arguments": arguments }));

  for (piece, expected) in [
    (call(json!({ "name": "let_pass", "arguments": "{}" })), Told::Passed),
    (claim("{}"), Told::Claimed(None)),
    (claim("{\"name\":\" Mina \"}"), Told::Claimed(Some("Mina".into()))),
  ] {
    let told = talk.told(Reply::Stream(vec![piece, finished()]), AMPLE).await;

    assert_eq!(told[..1], [expected]);
    assert!(matches!(told[1..], [Told::Ended { .. }]), "{told:?}");
  }

  // A claim cut short names nobody, which is not the same as naming the owner.
  let told = talk.told(Reply::Stream(vec![claim("{\"name\":\"Mi"), finished()]), AMPLE).await;

  assert!(matches!(told[..], [Told::Handed(_), Told::Ended { .. }]), "{told:?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_misheard_word_is_told_only_where_it_can_be_read_and_differs() {
  let talk = talk().await;

  talk.switched(json!({ "liveModel": "talker" })).await;

  let correct = |arguments: &str| call(json!({ "name": "correct_hearing", "arguments": arguments }));
  let chunks = vec![correct("{\"heard\":\" lost \",\"meant\":\" list \"}"), finished()];
  let told = talk.told(Reply::Stream(chunks), AMPLE).await;

  assert_eq!(
    told[..1],
    [Told::Misheard {
      heard: "lost".into(),
      meant: "list".into(),
    }]
  );
  assert!(matches!(told[1..], [Told::Ended { .. }]), "{told:?}");

  for arguments in [
    "{\"heard\":\"lo",
    "{\"heard\":\"lost\",\"meant\":\" \"}",
    "{\"heard\":\"list\",\"meant\":\" list\"}",
  ] {
    let told = talk.told(Reply::Stream(vec![correct(arguments), finished()]), AMPLE).await;

    assert!(
      matches!(&told[..], [Told::Handed(said), Told::Ended { .. }] if said == "what is on the list"),
      "{arguments}: {told:?}"
    );
  }
}

#[tokio::test(flavor = "multi_thread")]
async fn two_tools_called_in_one_turn_are_each_read() {
  let talk = talk().await;

  talk.switched(json!({ "liveModel": "talker" })).await;

  let chunks = vec![
    call_at(0, json!({ "name": "claim_voice", "arguments": "{\"name\":" })),
    call_at(1, json!({ "name": "hand_over", "arguments": "{\"request\":" })),
    call_at(0, json!({ "arguments": "\"Mina\"}" })),
    call_at(1, json!({ "arguments": "\"read the list\"}" })),
    finished(),
  ];
  let told = talk.told(Reply::Stream(chunks), AMPLE).await;

  assert_eq!(told[..2], [Told::Claimed(Some("Mina".into())), Told::Handed("read the list".into())]);
  assert!(matches!(told[2..], [Told::Ended { .. }]), "{told:?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_refused_a_full_and_a_slow_model_are_told_apart() {
  let talk = talk().await;

  talk.switched(json!({ "liveModel": "talker" })).await;

  for (reply, patience, failure) in [
    (Reply::Status(403), AMPLE, Failure::Refused),
    (Reply::Status(429), AMPLE, Failure::Full),
    // Last, since a wait of nothing may end before the gateway takes its reply.
    (Reply::Nothing, Duration::ZERO, Failure::Slow),
  ] {
    assert_eq!(talk.told(reply, patience).await, [Told::Failed(failure)]);
  }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_model_that_said_nothing_has_the_whole_of_what_was_said_handed_back() {
  let talk = talk().await;

  talk.switched(json!({ "liveModel": "talker" })).await;

  let told = talk.told(Reply::Stream(vec![finished()]), AMPLE).await;

  assert!(
    matches!(&told[..], [Told::Handed(said), Told::Ended { .. }] if said == "what is on the list"),
    "{told:?}"
  );
}

#[tokio::test(flavor = "multi_thread")]
async fn reasoning_keeps_a_turn_alive_without_being_a_word() {
  let talk = talk().await;

  talk.switched(json!({ "liveModel": "talker" })).await;

  // Reasoning alone runs on past the first wait, which also has to cover what the turn does before asking.
  let first = Duration::from_millis(1000);
  let chunks = vec![
    reasoning("reasoning_content"),
    reasoning("reasoning"),
    reasoning("reasoning_content"),
    reasoning("reasoning"),
    words("Yes."),
    finished(),
  ];
  let mut receiver = talk
    .asks_with(
      Reply::Paced(chunks, first / 2),
      Patience {
        first,
        stall: AMPLE,
      },
    )
    .await;

  assert_eq!(receiver.recv().await, Some(Told::Words("Yes.".into())));

  let ended = receiver.recv().await;

  assert!(
    matches!(ended, Some(Told::Ended { first_word_ms: Some(ms), .. }) if ms > first.as_millis() as i64),
    "{ended:?}"
  );

  let chunks = vec![reasoning("reasoning_content"), finished()];

  let told = talk.told(Reply::Stream(chunks), AMPLE).await;

  assert!(
    matches!(&told[..], [Told::Handed(said), Told::Ended { .. }] if said == "what is on the list"),
    "{told:?}"
  );

  // With no stall to wait, only a reasoning piece that moves the deadline ends the turn before the first wait.
  for field in ["reasoning_content", "reasoning"] {
    let (dropped, _cut) = oneshot::channel();

    talk.gateway.lock().unwrap().replies.push_back(Reply::Held(reasoning(field), dropped));

    let asked = LiveAnswerAsk {
      talk: vec![],
      recent: vec![],
      said: "hello".into(),
    };
    let patience = Patience {
      first: AMPLE * 2,
      stall: Duration::ZERO,
    };
    let mut told = answer(talk.ground.clone(), "supervisor-a", asked, patience).await.unwrap();
    let last = tokio::time::timeout(AMPLE, told.recv()).await.expect("the deadline moved");

    assert_eq!(last, Some(Told::Failed(Failure::Slow)));
  }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_caller_that_lets_go_cuts_the_model_s_request() {
  let talk = talk().await;

  talk.switched(json!({ "liveModel": "talker" })).await;

  let (dropped, cut) = oneshot::channel();
  let mut told = talk.asks(Reply::Held(words("One."), dropped), AMPLE).await;

  assert_eq!(told.recv().await, Some(Told::Words("One.".into())));
  drop(told);
  tokio::time::timeout(AMPLE, cut).await.expect("the request is cut").unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn a_supervisor_answering_alone_hands_what_was_said_back_and_asks_no_model() {
  let talk = talk().await;
  let asked = LiveAnswerAsk {
    talk: vec![],
    recent: vec![],
    said: "what is on the list".into(),
  };
  let mut receiver =
    answer(talk.ground.clone(), "supervisor-a", asked, Patience::standing()).await.unwrap();

  assert_eq!(receiver.recv().await, Some(Told::Handed("what is on the list".into())));
  assert_eq!(
    receiver.recv().await,
    Some(Told::Ended {
      first_word_ms: None,
      total_ms: 0,
    })
  );
  assert_eq!(receiver.recv().await, None);
  assert!(talk.gateway.lock().unwrap().asked.is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_member_answers_by_its_name_with_thinking_off() {
  let talk = talk().await;

  crate::support::members::write(&talk.ground.roots.data, &[("claude-a", "anthropic", Some(OWNER))]);
  talk.switched(json!({ "liveModel": "claude-a" })).await;

  let told = talk.told(Reply::Stream(vec![words("Yes."), finished()]), AMPLE).await;

  assert_eq!(told[0], Told::Words("Yes.".into()));

  let asked = talk.gateway.lock().unwrap().asked.clone();

  assert_eq!(asked[0].1["model"], "claude-a");
  assert_eq!(asked[0].1["thinking"]["type"], "disabled");
  assert!(asked[0].1.get("chat_template_kwargs").is_none());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_talk_switched_off_or_with_a_model_and_no_account_answers_no_turn() {
  let talk = talk().await;
  let asked = LiveAnswerAsk {
    talk: vec![],
    recent: vec![],
    said: "hello".into(),
  };
  talk.switched(json!({ "liveOn": false, "liveModel": "talker" })).await;

  let refused = answer(talk.ground.clone(), "supervisor-a", asked.clone(), Patience::standing()).await;

  assert_eq!(refused.unwrap_err().status, StatusCode::CONFLICT);

  supervisor(talk.scratch.db(), "supervisor-b", &[("owner_account", None::<i64>.into())]).await;
  saved(
    talk.scratch.db(),
    &talk.ground.roots.data,
    &json!({ "agent": "supervisor-b", "liveOn": true, "liveModel": "talker" }),
    "tester",
  )
  .await
  .unwrap();

  let refused = answer(talk.ground.clone(), "supervisor-b", asked, Patience::standing()).await;

  assert_eq!(refused.unwrap_err().status, StatusCode::CONFLICT);
}

const PERSONA: &str = "You are the tester's cheerful companion.";

async fn served(app: axum::Router) -> String {
  let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
  let address = format!("http://{}", listener.local_addr().unwrap());

  tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });

  address
}

// A brain keeping the supervisor's persona.
async fn brain() -> Peers {
  let app = axum::Router::new()
    .route(
      "/brains",
      get(|| async {
        let brain =
          json!({ "id": 5, "accountKey": "1", "agentKey": "supervisor-a", "name": "a", "createdAt": 1 });

        axum::Json(json!({ "items": [brain], "more": false }))
      }),
    )
    .route("/brains/5/persona", get(|| async { PERSONA }));
  let address = served(app).await;
  let config = Config::read(|name| (name == "AGENCY_BRAIN_URL").then(|| address.clone())).unwrap();

  Peers::of(&config.peers)
}

// The system message of one turn asked on a talk.
async fn system_of(talk: &Talk) -> String {
  talk.switched(json!({ "liveModel": "talker" })).await;
  talk.told(Reply::Stream(vec![words("Yes."), finished()]), AMPLE).await;

  let asked = talk.gateway.lock().unwrap().asked.clone();

  asked[0].1["messages"][0]["content"].as_str().unwrap().to_owned()
}

fn page() -> String {
  std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/prompts/agents/live/system.md")).unwrap()
}

#[tokio::test(flavor = "multi_thread")]
async fn the_supervisor_s_persona_stands_before_the_talk_s_instructions() {
  let talk = talk_beside(BTreeMap::new(), Some(brain().await)).await;
  let system = system_of(&talk).await;

  assert!(system.starts_with(&format!("{PERSONA}\n\n")), "{system}");
  assert_eq!(system[PERSONA.len()..].trim(), page().trim());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_chain_choosing_no_persona_leaves_the_talk_s_instructions_alone() {
  let chain = axum::Router::new().route(
    "/chain/kinds/{key}/resolve",
    get(|Route(key): Route<String>| async move {
      let value = match key == PROMPT_LAYERS.persona.kind.key {
        true => json!([PROMPT_LAYERS.persona.none]),
        false => Value::Null,
      };

      axum::Json(json!({ "kind": key, "value": value, "layers": [] }))
    }),
  );
  let more = BTreeMap::from([
    ("WEB_ADDRESS".to_owned(), served(chain).await),
    ("WEB_TOKEN".to_owned(), "chain-token".to_owned()),
  ]);
  let talk = talk_beside(more, Some(brain().await)).await;

  assert_eq!(system_of(&talk).await.trim(), page().trim());
}
