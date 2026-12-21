//! The herdr backend's session ids: each names its agent and its scope, and reads back as both, but for a
//! thrown-away session's, which only its start numbers; and a failed
//! send's ending, which carries the engine's error kind where its engine ended it with one; and the stamp a
//! run name carries, which no two sends share.

use agency_server::herdr_backend::{
  SessionChanged, apart_id, conversation_id, failure_of, id_of, is_apart, is_conversation, run_stamp,
  scope_of,
};
use agency_server::supervisor_run::run::NoAnswer;
use agent_session::{Apart, Scope, SendEnd, SessionId};
use serde_json::json;

#[test]
fn run_stamps_taken_at_once_are_all_distinct_and_none_is_behind_the_clock() {
  let before = agency_server::now_ms();
  let takers: Vec<_> = (0..8)
    .map(|_| std::thread::spawn(|| (0..500).map(|_| run_stamp()).collect::<Vec<_>>()))
    .collect();
  let stamps: Vec<i64> = takers.into_iter().flat_map(|taker| taker.join().expect("a taker ends")).collect();

  assert_eq!(stamps.iter().collect::<std::collections::HashSet<_>>().len(), stamps.len());
  assert!(stamps.iter().all(|stamp| *stamp >= before));
}

#[test]
fn a_session_id_names_its_agent_and_scope_and_reads_back() {
  for scope in [Scope::Agent, Scope::Worker, Scope::Room("-1001".into())] {
    let id = id_of("supervisor-a", &scope).expect("the scope names a session");

    assert_eq!(scope_of(&id), ("supervisor-a".to_owned(), scope));
  }

  assert_eq!(id_of("worker-a", &Scope::Worker), Some(SessionId("worker-a@worker".into())));
  assert_eq!(
    id_of("supervisor-a", &Scope::Room("7".into())),
    Some(SessionId("supervisor-a@7".into()))
  );
}

// A node checkout is named `base@node`, so its session ids carry two `@`: the agent runs to the last one and
// the scope marker reads there (docs/api.md, 「sessions」).
#[test]
fn a_node_checkouts_scope_reads_from_its_id_after_the_last_at() {
  let node = "bmo-agency@node-1";

  assert_eq!(scope_of(&id_of(node, &Scope::Worker).unwrap()), (node.to_owned(), Scope::Worker));

  let apart = apart_id(node, 3);

  assert_eq!(apart, SessionId("bmo-agency@node-1@run:3".into()));
  assert!(is_apart(&apart), "the run marker reads after the checkout's own @");
  assert!(!is_conversation(&apart));

  let conversation = conversation_id(node, 4);

  assert_eq!(conversation, SessionId("bmo-agency@node-1@conversation:4".into()));
  assert!(is_conversation(&conversation));
  assert!(!is_apart(&conversation));

  // A plain-named agent's room session reads unchanged, its room being a number with no @ in it.
  assert_eq!(
    scope_of(&SessionId("supervisor-a@7".into())),
    ("supervisor-a".to_owned(), Scope::Room("7".into()))
  );
}

#[test]
fn no_id_is_named_for_a_thrown_away_session_ahead_of_its_start() {
  let apart = Apart {
    provider: "claude-code".into(),
    model: "claude-opus-5".into(),
    cwd: "/checkouts/a".into(),
    todo: Some(1802),
    role: Some("build".into()),
    ..Apart::default()
  };

  assert_eq!(id_of("branch-a", &Scope::Apart(apart)), None);
}

#[test]
fn a_failed_send_carries_its_engines_error_kind_and_null_for_any_other_failure() {
  let ended = |no: NoAnswer| {
    let (reason, engine_error) = failure_of(no);

    serde_json::to_value(SessionChanged {
      session: "supervisor-a@-7".into(),
      run: "run-1".into(),
      at: 0,
      waiting: None,
      end: Some(SendEnd::failed("run-1", reason, engine_error)),
    })
    .unwrap()
  };
  let errored = |kind: Option<&str>| NoAnswer::Errored {
    error: "API Error".into(),
    kind: kind.map(str::to_owned),
  };

  assert_eq!(
    ended(errored(Some("rate_limit"))),
    json!({
      "session": "supervisor-a@-7",
      "run": "run-1",
      "at": 0,
      "end": {
        "delivery": "taken",
        "run": "run-1",
        "outcome": "failed",
        "ending": null,
        "answer": null,
        "answers": [],
        "reason": "API Error",
        "engineError": { "kind": "rate_limit" },
        "went_out": null,
        "reply": null,
        "failure": null,
        "spans": [],
        "compacted": false,
        "continues": null,
      },
    })
  );
  assert_eq!(ended(errored(None))["end"]["engineError"], json!({ "kind": null }));
  assert_eq!(ended(NoAnswer::Failed("the pane went away".into()))["end"]["engineError"], json!(null));
  assert_eq!(ended(NoAnswer::Cut("too many tool calls".into()))["end"]["engineError"], json!(null));
}

#[test]
fn a_road_sums_what_each_model_reported_and_none_where_none_reported() {
  use agency_server::door::record::ModelSpend;
  use agency_server::herdr_backend::RoadWalked;

  let spend = |model: &str, input: i64| ModelSpend {
    mode: "claude-code".into(),
    model: model.into(),
    tokens: input + 1,
    input_tokens: Some(input),
    output_tokens: Some(1),
    cache_read_tokens: Some(10),
    cache_write_tokens: Some(0),
    cost: 0.0,
  };
  let started = std::time::Instant::now();
  let answered = RoadWalked::of(
    -5,
    "run-1",
    "claude-code",
    "model-a",
    true,
    started,
    &[spend("a", 3), spend("b", 4)],
    Some(0.5),
  );

  assert_eq!(
    (
      answered.stage.as_str(),
      answered.outcome,
      answered.input_tokens,
      answered.output_tokens,
      answered.cache_read_tokens
    ),
    ("chat", "answered", Some(7), Some(2), Some(20))
  );

  let failed = RoadWalked::of(-5, "run-1", "claude-code", "model-a", false, started, &[], None);

  assert_eq!((failed.outcome, failed.input_tokens, failed.context_ratio), ("error", None, None));
}

#[tokio::test]
async fn an_agents_session_across_rooms_is_kept_on_its_row_and_let_go() {
  use agency_server::herdr_backend::{agent_session, keep_agent_session};

  let scratch = crate::support::scratch::Scratch::new().await;

  crate::support::rows::supervisor(scratch.db(), "chat-agent", &[]).await;

  assert_eq!(agent_session(scratch.db(), "chat-agent").await.unwrap(), None);

  keep_agent_session(scratch.db(), "chat-agent", Some(("s-1", -5))).await.unwrap();

  assert_eq!(agent_session(scratch.db(), "chat-agent").await.unwrap(), Some("s-1".into()));

  keep_agent_session(scratch.db(), "chat-agent", None).await.unwrap();

  assert_eq!(agent_session(scratch.db(), "chat-agent").await.unwrap(), None);
  assert_eq!(
    scratch
      .count(r#"SELECT "chat_id" FROM "supervisors" WHERE "name" = 'chat-agent'"#, vec![])
      .await,
    -5,
    "the room its last send answered stays"
  );
}

// A role session's send that its provider would not answer leaves its road blocked, so the next run of that
// road is carried elsewhere while the provider cannot answer; a request refused for its shape blocks nothing,
// and a credential refused on a person's own source rests that source rather than the road
// (docs/provider-order.md, 「A road that fails」; docs/supply.md, 「Running out mid-send」).
#[tokio::test]
async fn a_role_sessions_send_that_its_provider_would_not_answer_leaves_its_road_blocked() {
  use agency_server::herdr_backend::left_blocked;
  use agency_server::places::Ground;
  use agency_server::queue::routes::standing_block;
  use agency_server::supply::{Chosen, Source};
  use agent_session::EngineError;

  async fn stands(ground: &Ground, model: &str) -> bool {
    standing_block(&ground.db, &format!("deepseek::{model}"), agency_server::now_ms())
      .await
      .unwrap()
      .is_some()
  }

  let scratch = crate::support::scratch::Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let ground = crate::support::grounds::seeded(scratch.db(), home.path()).await;
  let seat = "blocked-seat";
  let session = SessionId("blocked-seat@run:1".to_owned());
  let apart = |model: &str| Apart {
    provider: "deepseek".into(),
    model: model.into(),
    ..Apart::default()
  };

  left_blocked(
    &ground,
    seat,
    &session,
    &apart("flash-outage"),
    "run-1",
    &SendEnd::failed("run-1", "API Error: 503 litellm.ServiceUnavailableError: Service is too busy.", None),
  )
  .await;
  assert!(
    stands(&ground, "flash-outage").await,
    "an outage met by a role session's send blocks its road"
  );
  // A block stands on the road a provider answers for as a whole, so the next case asks over a clean one.
  agency_server::queue::routes::clear_route_block(&ground.db, "deepseek::flash-outage")
    .await
    .unwrap();

  left_blocked(
    &ground,
    seat,
    &session,
    &apart("flash-shape"),
    "run-1",
    &SendEnd::failed(
      "run-1",
      "API Error: 400 messages: text content blocks must be non-empty",
      Some(EngineError {
        kind: Some("invalid_request".into()),
      }),
    ),
  )
  .await;
  assert!(
    !stands(&ground, "flash-shape").await,
    "a request refused for its shape is the work's own"
  );

  // The same credential refused where the run goes out on a person's own source waits for its person to set
  // it again, and the road stands open for every other run.
  agency_server::supply::remember(
    &ground.roots.data,
    seat,
    &Chosen {
      source: Source::Personal,
      ..Chosen::deployment("run-1".into(), "deepseek", "flash-key")
    },
  );
  left_blocked(
    &ground,
    seat,
    &session,
    &apart("flash-key"),
    "run-1",
    &SendEnd::failed("run-1", "Please run /login", None),
  )
  .await;
  assert!(!stands(&ground, "flash-key").await, "a person's own credential refused blocks no road");

  // On the platform's own credential the same refusal is the road's.
  agency_server::supply::remember(
    &ground.roots.data,
    seat,
    &Chosen::deployment("run-1".into(), "deepseek", "flash-platform"),
  );
  left_blocked(
    &ground,
    seat,
    &session,
    &apart("flash-platform"),
    "run-1",
    &SendEnd::failed("run-1", "Please run /login", None),
  )
  .await;
  assert!(
    stands(&ground, "flash-platform").await,
    "the platform's credential refused blocks its road"
  );

  agency_server::queue::routes::clear_route_block(&ground.db, "deepseek::flash-platform")
    .await
    .unwrap();

  // A run stands on its seat's own choice where the send names a seat: the person's own source it chose for the
  // seat is what the refusal is read against, not the platform's one kept under the agent's name.
  agency_server::supply::remember(
    &ground.roots.data,
    "person-seat",
    &Chosen {
      source: Source::Personal,
      ..Chosen::deployment("run-2".into(), "deepseek", "flash-seat")
    },
  );
  left_blocked(
    &ground,
    seat,
    &session,
    &Apart {
      seat: Some("person-seat".into()),
      ..apart("flash-seat")
    },
    "run-2",
    &SendEnd::failed("run-2", "Please run /login", None),
  )
  .await;
  assert!(
    !stands(&ground, "flash-seat").await,
    "the seat's person's own credential refused blocks no road, whatever the agent's name was kept as"
  );
}
