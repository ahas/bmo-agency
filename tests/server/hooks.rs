//! The hooks: a point answers its default until a consumer registers there, and again once it is let
//! go; a consumer across the boundary registers by its address, and an address that fails answers the
//! default; a point that outlives a restart keeps its address in the store and its token in a file, and
//! stands again as the next server starts.

use std::sync::{Arc, Mutex};

use agency_server::events::Bus;
use agency_server::hooks::{HookPoint, Hooks, Remote, kept_token_path, register_remote, wired};
use agency_server::job_listener::{JobMoment, JobMomentTold, Moment, SessionHandedOver, tell};
use agency_server::places::Ground;
use agent_session::SendEnd;
use axum::Json;
use axum::http::StatusCode;
use serde_json::{Value, json};

use crate::support::bearers::{Callee, KEY, OLD, carrying, data_root_with_key};
use crate::support::grounds::ground_on;
use crate::support::scratch::Scratch;

struct Pick;

impl HookPoint for Pick {
  type Ask = u32;
  type Answer = String;
  const NAME: &'static str = "pick";

  fn default_answer(ask: u32) -> String {
    format!("default for {ask}")
  }
}

struct Other;

impl HookPoint for Other {
  type Ask = ();
  type Answer = bool;
  const NAME: &'static str = "other";

  fn default_answer(_ask: ()) -> bool {
    false
  }
}

#[tokio::test]
async fn a_point_nobody_registered_at_answers_its_default() {
  let hooks = Hooks::default();

  assert!(!hooks.registered::<Pick>());
  assert_eq!(hooks.ask::<Pick>(3).await, "default for 3");
}

#[tokio::test]
async fn a_registered_answer_is_asked_until_it_is_let_go() {
  let hooks = Hooks::default();

  hooks.clone().register::<Pick, _, _>(|ask| async move { format!("consumer's {ask}") });

  assert!(hooks.registered::<Pick>());
  assert_eq!(hooks.ask::<Pick>(4).await, "consumer's 4");
  assert!(!hooks.ask::<Other>(()).await, "another point keeps its default");

  hooks.register::<Pick, _, _>(|ask| async move { format!("replaced {ask}") });

  assert_eq!(hooks.ask::<Pick>(5).await, "replaced 5");

  hooks.unregister::<Pick>();

  assert_eq!(hooks.ask::<Pick>(6).await, "default for 6");
}

// A consumer standing on the loopback, answering each ask with what `answer` makes of it.
async fn consumer<F>(answer: F) -> String
where
  F: Fn(Value) -> (StatusCode, Value) + Clone + Send + Sync + 'static,
{
  let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
  let address = format!("http://{}/hook", listener.local_addr().unwrap());
  let app = axum::Router::new().fallback(move |Json(body): Json<Value>| async move {
    let (status, body) = answer(body);

    (status, Json(body))
  });

  tokio::spawn(async move { axum::serve(listener, app).await });

  address
}

#[tokio::test]
async fn a_remote_answer_is_the_consumer_s_and_a_failing_one_the_default() {
  let hooks = Hooks::default();
  let url =
    consumer(|body| (StatusCode::OK, json!({ "answer": format!("{} {}", body["point"], body["ask"]) })))
      .await;

  register_remote::<Pick>(&hooks, Remote { url, token: None }).expect("nothing here answers pick");

  assert!(hooks.registered::<Pick>());
  assert_eq!(hooks.ask::<Pick>(3).await, "\"pick\" 3");

  let url = consumer(|_| (StatusCode::INTERNAL_SERVER_ERROR, json!({}))).await;

  register_remote::<Pick>(&hooks, Remote { url, token: None }).expect("nothing here answers pick");

  assert_eq!(hooks.ask::<Pick>(4).await, "default for 4");
}

#[test]
fn the_points_a_consumer_registers_at_are_each_named_once() {
  let mut names: Vec<&str> = wired().map(|point| point.name).collect();

  names.sort_unstable();

  let count = names.len();

  names.dedup();

  assert_eq!(names.len(), count);

  for wanted in ["pane-claims", "road-verbs", "room-queue", "room-title", "typed-line"] {
    assert!(names.contains(&wanted), "{wanted} is not a point a consumer registers at");
  }
}

#[tokio::test]
async fn an_address_neither_takes_over_nor_lets_go_a_point_this_process_answers() {
  use agency_server::hooks::HeldHere;

  let hooks = Hooks::default();

  hooks.register::<Pick, _, _>(|ask| async move { format!("here {ask}") });

  let url = consumer(|body| (StatusCode::OK, json!({ "answer": format!("there {}", body["ask"]) }))).await;

  assert_eq!(register_remote::<Pick>(&hooks, Remote { url, token: None }), Err(HeldHere));
  assert_eq!(hooks.ask::<Pick>(3).await, "here 3");

  hooks.unregister::<Pick>();

  assert!(!hooks.held_here::<Pick>());
}

#[test]
fn the_job_points_are_registered_by_address_and_outlive_a_restart() {
  for wanted in ["job-moment", "job-road-left", "job-session-handed-over", "agents-changed"] {
    let point =
      agency_server::hooks::wired_named(wanted).unwrap_or_else(|| panic!("{wanted} is not wired"));

    assert!(point.kept, "{wanted} does not outlive a restart");
  }
}

fn an_end_with_every_field() -> SendEnd {
  use agent_session::{
    AccountFailure, EngineError, Failure, LiveTask, Opened, Reply, RequestUsage, SendEnd, SpannedAnswer,
    Spend, WentOut, Workflow,
  };

  SendEnd {
    ending: Some("answered".into()),
    reason: Some("why".into()),
    engine_error: Some(EngineError {
      kind: Some("overloaded".into()),
    }),
    went_out: Some(WentOut {
      provider: "claude-code".into(),
      model: "m".into(),
      effort: Some("high".into()),
      tier: None,
    }),
    reply: Some(Box::new(Reply {
      mode: "print".into(),
      model: Some("m".into()),
      effort: None,
      text: "done".into(),
      session_id: Some("s".into()),
      account: Some("a1".into()),
      context_ratio: Some(0.5),
      context_tokens: Some(10),
      session_usage: Some(json!({ "tokens": 1 })),
      spend: vec![Spend {
        mode: None,
        model: "m".into(),
        tokens: 7,
        input_tokens: Some(3),
        output_tokens: Some(4),
        cache_read_tokens: None,
        cache_write_tokens: None,
        cost: Some(0.25),
      }],
      live_tasks: vec![LiveTask {
        id: "t".into(),
        description: "d".into(),
      }],
      workflows: vec![Workflow {
        call: "c".into(),
        name: "n".into(),
        status: None,
      }],
      upstream: None,
      request_usages: Some(vec![RequestUsage {
        input_tokens: 1,
        output_tokens: 2,
        cache_read_tokens: 3,
        cache_write_tokens: 4,
      }]),
    })),
    failure: Some(Failure::Account {
      failure: AccountFailure::Login,
      detail: "signed out".into(),
    }),
    compacted: true,
    continues: Some("s".into()),
    ..SendEnd::answered_of(
      "run-1",
      "done",
      vec![SpannedAnswer {
        text: "done".into(),
        opened: Opened::Program,
        ended_at: None,
      }],
    )
  }
}

// One moment of every kind, each with every part it can carry.
fn every_moment() -> Vec<Moment> {
  use agency_server::door::resident::RoundStanding;
  use agency_server::door::stall::{RestingWait, StallChange, Stalled, Waits};
  use agency_server::door::tool_clock::runlog::{Counts, LogRead};
  use agency_server::door::tool_clock::{FailingCommand, FinishedRun};
  use agency_server::job_hold::{Hold, SEAT};
  use agency_server::job_listener::Resumed;

  let log = LogRead {
    path: "/tmp/run.log".into(),
    grew_at: 5,
    lines: vec!["test a ... FAILED".into()],
    counts: Some(Counts {
      passed: 3,
      failed: 1,
    }),
  };
  let stood = RoundStanding {
    waited: 90,
    sends_owed: 1,
    queued: 2,
  };
  let worked = Resumed {
    provider: "claude-code".into(),
    account: Some("a1".into()),
    model: "m".into(),
    session: "s".into(),
    effort: Some("high".into()),
    prefix: Some("key".into()),
  };
  let end = an_end_with_every_field();

  vec![
    Moment::Stall(StallChange::Stalled(Stalled {
      since: 1,
      at: 2,
      waits: vec![Waits {
        tool: "Bash".into(),
        lines: vec!["running".into()],
        resting: Some(RestingWait {
          minutes: 3,
          log: Some(log.clone()),
        }),
      }],
    })),
    Moment::Stall(StallChange::Resumed),
    Moment::RunFailing(FailingCommand {
      task: "b1".into(),
      command: "cargo test".into(),
      minutes: 4,
      log: log.clone(),
    }),
    Moment::RunFinished(FinishedRun {
      command: "cargo test".into(),
      started_at: 1,
      at: 2,
      rested: true,
      errored: Some(false),
      counts: Some(Counts {
        passed: 2,
        failed: 0,
      }),
    }),
    Moment::Woken(stood),
    Moment::Killed(stood),
    Moment::Looped,
    Moment::Waits {
      hold: Hold::naming(SEAT, "coder", "every seat is taken"),
      begins: true,
    },
    Moment::WaitsNoMore,
    Moment::Ended,
    Moment::Resumes {
      worked: worked.clone(),
      words: "go on".into(),
    },
    Moment::PickedUpEnded {
      worked: Some(worked),
      // The key travels beside the end, which keeps it to agency's own process.
      end: Box::new(SendEnd {
        prefix: None,
        ..end
      }),
      prefix: Some("key".into()),
    },
  ]
}

#[test]
fn every_job_moment_reads_back_as_it_was_written() {
  use agency_server::door::resident::RoundStanding;

  let stood = RoundStanding {
    waited: 90,
    sends_owed: 1,
    queued: 2,
  };

  for moment in every_moment() {
    let written = serde_json::to_value((7_i64, &moment)).expect("a moment is written");
    let read: (i64, Moment) = serde_json::from_value(written.clone()).expect("a moment reads back");

    assert_eq!(read, (7, moment), "{written}");
  }

  // A hold of a kind a newer agency added still reads, as that kind.
  let newer =
    json!({ "waits": { "hold": { "kind": "newer-kind", "of": null, "why": "w" }, "begins": false } });
  let Moment::Waits { hold, .. } = serde_json::from_value::<Moment>(newer).expect("a newer hold reads")
  else {
    panic!("not a wait");
  };

  assert_eq!(hold.kind, "newer-kind");

  // What crosses is written in the boundary's own case.
  let written = serde_json::to_value(Moment::Woken(stood)).expect("a moment is written");

  assert_eq!(written, json!({ "woken": { "waited": 90, "sendsOwed": 1, "queued": 2 } }));
}

#[tokio::test]
async fn a_typed_line_registration_keeps_its_address_and_stands_again_as_the_server_starts() {
  use agency_server::control::typed_line::{Typed, TypedLine};
  use agency_server::hooks::{keep, restore};

  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let data_root = home.path().to_path_buf();
  let url = consumer(|_| (StatusCode::OK, json!({ "answer": "<round of the owner's chat>" }))).await;
  let registered = Remote {
    url,
    token: Some("receiver-token".to_owned()),
  };
  let hooks = Hooks::default();

  register_remote::<TypedLine>(&hooks, registered.clone()).expect("nothing here answers typed-line");

  assert_eq!(
    hooks
      .ask::<TypedLine>(Typed {
        text: "sort it out".to_owned(),
        session_id: "s-1".to_owned()
      })
      .await,
    Some("<round of the owner's chat>".to_owned()),
  );

  keep(scratch.db(), &data_root, "typed-line", &registered).await.unwrap();
  assert_eq!(
    std::fs::read_to_string(kept_token_path(&data_root, "typed-line")).unwrap(),
    "receiver-token"
  );

  // A fresh set of hooks, as the next server starts, is registered again from what the store keeps and
  // asks under the kept token.
  let fresh = Hooks::default();

  assert_eq!(restore(&fresh, scratch.db()).await.unwrap(), 1, "the kept registration stands again");
  assert_eq!(
    fresh
      .ask::<TypedLine>(Typed {
        text: "sort it out".to_owned(),
        session_id: "s-1".to_owned()
      })
      .await,
    Some("<round of the owner's chat>".to_owned()),
  );
}

// A ground on a scratch store whose events are kept there, as the server keeps them.
async fn kept_ground(scratch: &Scratch, home: &std::path::Path) -> Ground {
  let ground = ground_on(scratch.db().clone(), home);

  ground.events.durable(scratch.db(), 100).await.unwrap();

  ground
}

#[tokio::test]
async fn a_job_s_state_moments_wait_on_the_stream_for_a_keeper_that_does_not_answer() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let ground = kept_ground(&scratch, home.path()).await;
  let posted = Arc::new(Mutex::new(Vec::<Value>::new()));
  let asked = posted.clone();
  let url = consumer(move |body| {
    asked.lock().unwrap().push(body);

    (StatusCode::INTERNAL_SERVER_ERROR, json!({}))
  })
  .await;

  register_remote::<JobMoment>(&ground.hooks, Remote { url, token: None })
    .expect("nothing here answers job-moment");

  let pick = |wanted: fn(&Moment) -> bool| every_moment().into_iter().find(wanted).unwrap();
  let waits = pick(|moment| matches!(moment, Moment::Waits { .. }));
  let ended = pick(|moment| matches!(moment, Moment::Ended));
  let picked = pick(|moment| matches!(moment, Moment::PickedUpEnded { .. }));
  let finished = pick(|moment| matches!(moment, Moment::RunFinished(_)));
  let before = ground.events.newest();

  for moment in [&waits, &ended, &picked, &finished] {
    assert_eq!(tell(&ground, Some(7), moment.clone()).await, None);
  }

  assert_eq!(
    *posted.lock().unwrap(),
    [json!({ "point": "job-moment", "ask": [7, finished] })],
    "a finished command alone is asked at the address"
  );

  // The server started again: what it answers is the store's.
  let after = Bus::default();

  after.durable(scratch.db(), 100).await.unwrap();

  let missed = after.replay(Some(before), Some(&["job.moment".to_owned()]), 10).await;
  let read: Vec<Moment> = missed
    .events
    .iter()
    .map(|event| {
      let told: JobMomentTold =
        serde_json::from_value(event.body.clone()).expect("a published moment reads back");

      assert_eq!(told.job, 7);
      told.moment
    })
    .collect();

  assert_eq!(read, [waits, ended, picked]);
  assert_eq!((missed.more, missed.missed), (false, None));
}

#[tokio::test]
async fn a_keeper_in_this_process_is_asked_every_moment_and_none_is_published() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let ground = kept_ground(&scratch, home.path()).await;
  let asked = Arc::new(Mutex::new(Vec::<(i64, Moment)>::new()));
  let taken = asked.clone();

  ground.hooks.register::<JobMoment, _, _>(move |ask| {
    taken.lock().unwrap().push(ask);

    async { None }
  });

  let before = ground.events.newest();

  for moment in every_moment() {
    tell(&ground, Some(7), moment).await;
  }

  let all: Vec<(i64, Moment)> = every_moment().into_iter().map(|moment| (7, moment)).collect();

  assert_eq!(*asked.lock().unwrap(), all);

  ground.events.flushed().await;

  let published = ground.events.replay(Some(before), Some(&["job.moment".to_owned()]), 10).await;

  assert!(published.events.is_empty(), "{:?}", published.events);
}

#[tokio::test]
async fn a_hand_over_is_taken_where_nobody_follows_it_and_not_where_its_keeper_does_not_answer() {
  let hooks = Hooks::default();

  assert!(hooks.ask::<SessionHandedOver>("a-session".to_owned()).await);

  let url = consumer(|_| (StatusCode::INTERNAL_SERVER_ERROR, json!({}))).await;

  register_remote::<SessionHandedOver>(&hooks, Remote { url, token: None })
    .expect("nothing here answers job-session-handed-over");

  assert!(!hooks.ask::<SessionHandedOver>("a-session".to_owned()).await);
}

#[tokio::test]
async fn a_consumer_on_this_machine_is_asked_under_agency_s_key_with_its_token_behind_it() {
  let root = data_root_with_key();

  for (callee, asked) in [(Callee::old(401).await, &[KEY, OLD][..]), (Callee::new().await, &[KEY][..])] {
    let hooks = Hooks::default();
    let token = Some(OLD.to_owned());

    // The key is the hooks' to read, whether it was set before a consumer registered or after.
    register_remote::<Pick>(
      &hooks,
      Remote {
        url: format!("{}/hook", callee.address),
        token,
      },
    )
    .unwrap();
    hooks.under_key(root.path());
    hooks.ask::<Pick>(3).await;

    assert_eq!(callee.bearers(), carrying(asked));
  }
}

#[tokio::test]
async fn a_consumer_off_the_loopback_is_never_sent_agency_s_key() {
  let root = data_root_with_key();
  let callee = Callee::old(401).await;
  let hooks = Hooks::default();
  // The wildcard address reaches this machine and is no loopback address.
  let url = format!("{}/hook", callee.address.replace("127.0.0.1", "0.0.0.0"));

  hooks.under_key(root.path());
  register_remote::<Pick>(
    &hooks,
    Remote {
      url,
      token: Some(OLD.to_owned()),
    },
  )
  .unwrap();
  hooks.ask::<Pick>(3).await;

  assert_eq!(callee.bearers(), carrying(&[OLD]));
}
