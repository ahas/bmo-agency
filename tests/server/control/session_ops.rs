//! A send's context as the send route reads it from a body: every part optional, the room's block whole,
//! the road and the persona trimmed and none where blank, a work send's parts whole by the names a job's
//! runner sends, and a body that does not read refused. A start's scope, its seat and its slot, a question's
//! answer, a session's state and a send's end as the routes read and write them. A send's work carried to
//! its end though its caller lets go. The interrupt's answer says stopped only of a send that ended. A
//! hand-over the job pipeline did not take is refused and leaves the role's session kept.

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Arc;

use agency_server::apart_sessions::{Answered, SessionKey, keep, kept};
use agency_server::control::session_ops::{
  WorkAsk, answer_read, carried, context_read, ended_within, interrupted, scope_asked, scope_read,
  settings_room_asked, work_asked, work_of,
};
use agency_server::control::{Front, router};
use agency_server::places::Places;
use agent_session::{
  AccountFailure, Answer, Apart, Asks, Conversation, Failure, GateAsk, JobMark, Mapping, Outcome, Question,
  Reply, Resume, RoadParts, RoomBlock, RunEnding, Scope, SendContext, SendEnd, SessionId, Span, Spend,
  WentOut, WorkParts,
};
use axum::Json;
use serde_json::{Value, json};

use crate::support::relations::Stub;
use crate::support::requests::call;
use crate::support::rows::seats;
use crate::support::scratch::Scratch;
use crate::support::standing;

#[test]
fn a_gates_one_send_reads_its_system_prompt_thinking_and_mapping() {
  assert_eq!(
    context_read(&json!({
      "gate": {
        "system": "  the gate's instructions  ",
        "thinking": false,
        "model": "a-model",
        "effort": " low ",
        "answerTokens": 2048,
      }
    }))
    .unwrap()
    .gate,
    Some(GateAsk {
      system: Some("the gate's instructions".into()),
      thinking: Some(false),
      model: Some("a-model".into()),
      effort: Some("low".into()),
      answer_tokens: Some(2048),
    })
  );
}

#[test]
fn a_live_talk_s_start_alone_names_the_room_whose_settings_it_reads() {
  let talk = Scope::LiveTalk("7".into());
  let read = |body: Value| settings_room_asked(&body, &talk).ok();

  assert_eq!(read(json!({ "settingsRoomId": -8 })), Some(Some(-8)));
  assert_eq!(read(json!({ "settingsRoomId": null })), Some(None));
  assert_eq!(read(json!({})), Some(None));
  assert_eq!(read(json!({ "settingsRoomId": "the other" })), None);
  assert!(settings_room_asked(&json!({ "settingsRoomId": 8 }), &Scope::OwnRoom("7".into())).is_err());
}

#[test]
fn a_sends_context_reads_every_part_it_names_and_none_of_what_it_does_not() {
  assert_eq!(context_read(&json!({ "session": "a", "prompt": "p" })).unwrap(), SendContext::default());
  assert_eq!(
    context_read(&json!({
      "room": { "chatId": -5, "text": "the room's block", "mark": "[a]" },
      "via": " console ",
      "basePersona": "  ",
      "answers": [7, 8],
      "began": 1_000,
      "round": " round:-5:1000:1 ",
    }))
    .unwrap(),
    SendContext {
      key: None,
      room: Some(RoomBlock {
        chat_id: -5,
        text: "the room's block".into(),
        mark: "[a]".into()
      }),
      via: Some("console".into()),
      base_persona: None,
      answers: vec![7, 8],
      began: Some(1_000),
      round: Some("round:-5:1000:1".into()),
      files: vec![],
      job: None,
      work: None,
      gate: None,
      handoff: false,
    }
  );
  assert!(context_read(&json!({ "handoff": true })).unwrap().handoff);
  assert!(context_read(&json!({ "room": { "text": "no room" } })).is_err());
  assert_eq!(
    context_read(&json!({ "job": 41, "item": 1802 })).unwrap().job,
    Some(JobMark {
      job: 41,
      item: Some(1802)
    })
  );
  assert_eq!(
    context_read(&json!({ "item": 1802 })).unwrap().job,
    None,
    "an item with no job names none"
  );

  assert_eq!(
    context_read(&json!({ "run": "a-run", "agent": "supervisor", "chatId": -7, "desk": "desk-1" }))
      .unwrap(),
    SendContext::default(),
    "a send carries no run parts"
  );
  assert!(context_read(&json!({ "answers": "7" })).is_err());
}

// A role's session's send as its caller sends it, every part of its own named, beside a folder the send does
// not read.
fn work_body() -> serde_json::Value {
  json!({
    "prompt": "p",
    "cwd": "/elsewhere",
    "resume": { "kind": "session", "id": "harness-1" },
    "name": "job-41",
    "title": "#1802 build",
    "job": 41,
    "item": 1802,
    "chat": -5,
    "unit": "bmo-job-41",
    "user": "7",
    "hearsWords": true,
    "variables": { "BMO_EXTRA": "1" },
  })
}

fn session_on_slot() -> Apart {
  Apart {
    provider: "claude-code".into(),
    model: "opus-5".into(),
    effort: Some("high".into()),
    cwd: "/checkouts/a".into(),
    role: Some("worker".into()),
    ..Apart::default()
  }
}

#[tokio::test]
async fn a_sessions_resolved_road_and_its_orderer_stand_in_its_sends_parts() {
  let scratch = Scratch::new().await;
  let apart = Apart {
    road: Some(RoadParts {
      answer_tokens: Some(64_000),
      thinking: Some(true),
      thinking_budget: Some(8_000),
      subagent_model: Some("haiku".into()),
      accounts: vec!["login-2".into()],
    }),
    ..session_on_slot()
  };
  let asked = WorkAsk {
    name: Some("job-41".into()),
    orderer: Some("nobody-filed".into()),
    ..WorkAsk::default()
  };
  let work = work_of(scratch.db(), Path::new("/data"), "worker", &apart, asked).await.unwrap();

  assert_eq!(
    (work.mapping.answer_tokens, work.mapping.thinking, work.mapping.thinking_budget),
    (Some(64_000), Some(true), Some(8_000)),
    "the road its caller resolved stands in place of the role's order"
  );
  assert_eq!(work.accounts, vec!["login-2".to_owned()]);
  assert_eq!(work.mapping.subagent_model.as_deref(), Some("haiku"));
  assert_eq!(
    work.variables,
    BTreeMap::from([("BMO_DATA_DIR".into(), "/data".into())]),
    "a run for an orderer holds the data root, and the orderer's own variables where the store names it"
  );
  assert_eq!(
    work_asked(&json!({ "orderer": "agent-a" })).unwrap().orderer.as_deref(),
    Some("agent-a"),
    "a send's body names the supervisor it is run for, which the route lets the control token's holder alone name"
  );
}

#[tokio::test]
async fn a_sessions_send_carries_the_subagent_model_of_the_road_it_takes_where_its_provider_takes_one() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();

  crate::support::grounds::seeded(scratch.db(), home.path()).await;
  seats(scratch.db(), "worker", &[("claude-code", "opus-5"), ("deepseek", "deepseek-flash")]).await;

  let on_gateway = Apart {
    provider: "deepseek".into(),
    model: "deepseek-flash".into(),
    ..session_on_slot()
  };
  let carried = async |apart: &Apart| {
    let asked = work_asked(&json!({ "prompt": "p" })).unwrap();

    work_of(scratch.db(), Path::new("/data"), "worker", apart, asked)
      .await
      .unwrap()
      .mapping
      .subagent_model
  };

  assert_eq!(carried(&session_on_slot()).await, None, "a road naming none");

  scratch
    .run(r#"UPDATE "role_agents" SET "subagent_model" = 'haiku' WHERE "role" = 'worker'"#, vec![])
    .await;

  assert_eq!(carried(&session_on_slot()).await.as_deref(), Some("haiku"));
  assert_eq!(carried(&on_gateway).await, None, "a provider that takes none carries none");

  // Two seats on one road: each run takes its own seat's, never the provider's first seat's.
  seats(scratch.db(), "worker", &[("claude-code", "opus-5"), ("claude-code", "opus-5")]).await;
  scratch
    .run(
      r#"UPDATE "role_agents" SET "subagent_model" = 'haiku' WHERE "name" = 'worker-02'"#,
      vec![],
    )
    .await;

  for (seat, own) in [("worker-01", None), ("worker-02", Some("haiku"))] {
    let seated = Apart {
      seat: Some(seat.into()),
      ..session_on_slot()
    };

    assert_eq!(carried(&seated).await.as_deref(), own, "{seat}");
  }
}

#[tokio::test]
async fn a_role_sessions_send_goes_out_on_the_sessions_road_with_the_parts_it_names_of_its_own() {
  let scratch = Scratch::new().await;
  let asked = work_asked(&work_body()).unwrap();
  let work = work_of(scratch.db(), Path::new("/data"), "worker", &session_on_slot(), asked)
    .await
    .unwrap();

  assert_eq!(
    context_read(&work_body()).unwrap().work,
    None,
    "the context carries no work parts of its own"
  );
  assert_eq!(
    work,
    WorkParts {
      accounts: Default::default(),
      provider: "claude-code".into(),
      model: "opus-5".into(),
      mapping: Mapping {
        model: "opus-5".into(),
        effort: Some("high".into()),
        tier: None,
        answer_tokens: work.mapping.answer_tokens,
        thinking: None,
        thinking_budget: None,
        subagent_model: None,
      },
      resume: Resume::Session {
        id: "harness-1".into()
      },
      cwd: "/checkouts/a".into(),
      name: "job-41".into(),
      title: "#1802 build".into(),
      chat: -5,
      unit: Some("bmo-job-41".into()),
      user: Some("7".into()),
      work_key: "worker".into(),
      hears_words: true,
      variables: BTreeMap::from([("BMO_EXTRA".into(), "1".into())]),
    },
    "the road and the folder are the session's, whatever the body names"
  );

  // A send naming a road field is refused: its road is its session's.
  for field in ["provider", "model", "mapping", "workKey", "tier"] {
    let mut body = work_body();

    body[field] = json!("another");
    assert!(work_asked(&body).is_err(), "a send naming {field} is refused");
  }

  let least = work_of(
    scratch.db(),
    Path::new("/data"),
    "worker",
    &session_on_slot(),
    work_asked(&json!({ "prompt": "p" })).unwrap(),
  )
  .await
  .unwrap();

  assert_eq!(least.resume, Resume::Auto);
  assert_eq!(
    (least.title.as_str(), least.chat, least.hears_words),
    ("worker", 0, true),
    "a run stands to be spoken to where its caller names no hearing"
  );
  assert!(least.name.starts_with("worker-") && least.variables.is_empty() && least.unit.is_none());

  assert!(
    work_asked(&json!({ "resume": { "kind": "latest" } })).is_err(),
    "a resume of no known kind is refused"
  );
  assert!(work_asked(&json!({ "hears_words": true })).unwrap().hears_words == Some(true));
}

#[test]
fn a_thrown_away_scope_reads_its_provider_model_and_folder_and_answers_as_it_read() {
  let scope = scope_read(&json!({
    "scope": { "kind": "role", "provider": "claude-code", "model": "sonnet", "cwd": "/places/p/01",
      "todo": 1816, "role": "scout" }
  }))
  .unwrap();
  let apart = Scope::Apart(Apart {
    provider: "claude-code".into(),
    model: "sonnet".into(),
    cwd: "/places/p/01".into(),
    todo: Some(1816),
    role: Some("scout".into()),
    ..Apart::default()
  });

  assert_eq!(scope, apart);
  assert_eq!(
    scope_read(&json!({ "scope": { "kind": "role", "provider": "claude-code", "model": "sonnet",
      "cwd": "/tmp/run", "todo": null } }))
    .unwrap(),
    Scope::Apart(Apart {
      provider: "claude-code".into(),
      model: "sonnet".into(),
      cwd: "/tmp/run".into(),
      todo: None,
      role: None,
      ..Apart::default()
    })
  );

  assert_eq!(
    scope_read(&json!({ "scope": { "kind": "role", "role": "scout" } })).unwrap(),
    Scope::Apart(Apart {
      role: Some("scout".into()),
      ..Apart::default()
    }),
    "a role's road and folder are its slot's, laid on it as the start is answered"
  );
  assert!(
    scope_read(&json!({ "scope": { "kind": "worker" } })).is_err(),
    "there is no worker scope"
  );

  assert!(
    scope_read(
      &json!({ "scope": { "kind": "role", "provider": "p", "model": "m", "cwd": "/c", "todo": "x" } })
    )
    .is_err()
  );
}

#[test]
fn a_conversations_scope_reads_its_provider_and_model() {
  let conversation = Conversation {
    provider: "openrouter".into(),
    model: "deepseek/deepseek-chat".into(),
    cwd: "/places/c/01".into(),
  };
  let scope = scope_read(&json!({
    "scope": { "kind": "conversation", "provider": "openrouter",
      "model": "deepseek/deepseek-chat", "cwd": "/places/c/01" }
  }))
  .unwrap();

  assert_eq!(scope, Scope::Conversation(conversation.clone()));
  assert_eq!(
    scope_read(&json!({ "scope": { "kind": "conversation", "provider": "codex", "model": "gpt-5" } }))
      .unwrap(),
    Scope::Conversation(Conversation {
      provider: "codex".into(),
      model: "gpt-5".into(),
      cwd: String::new(),
    }),
    "a conversation with no folder named takes the deployment's own"
  );

  assert_eq!(
    scope_read(&json!({ "scope": { "kind": "conversation", "model": "m" } })).unwrap(),
    Scope::Conversation(Conversation {
      provider: "claude-code".into(),
      model: "m".into(),
      cwd: String::new(),
    }),
    "a conversation naming no provider is Claude Code's"
  );
  assert!(
    scope_read(&json!({ "scope": { "kind": "conversation", "provider": "p" } })).is_err(),
    "a conversation with no model is refused"
  );
}

#[test]
fn a_questions_answer_reads_as_allow_leave_or_a_refusal_with_its_words() {
  let read = |given: serde_json::Value| answer_read(&json!({ "answer": given }));

  assert_eq!(read(json!({ "kind": "allow" })).unwrap(), Answer::Allow);
  assert_eq!(read(json!({ "kind": "leave" })).unwrap(), Answer::Leave);
  assert_eq!(
    read(json!({ "kind": "refuse", "words": "write it as a script" })).unwrap(),
    Answer::Refuse {
      words: Some("write it as a script".into())
    }
  );
  assert_eq!(read(json!({ "kind": "refuse" })).unwrap(), Answer::Refuse { words: None });
  assert!(read(json!({ "kind": "close" })).is_err());
  assert!(answer_read(&json!({})).is_err());
}

#[test]
fn a_question_names_its_kind_beside_what_it_asks() {
  assert_eq!(
    json!(Question {
      id: "q-1".into(),
      asks: Asks::Permission {
        text: "rm -f $S/*.md".into(),
        amendable: true,
      },
    }),
    json!({ "id": "q-1", "kind": "permission", "text": "rm -f $S/*.md", "amendable": true })
  );
  assert_eq!(
    json!(Question {
      id: "q-2".into(),
      asks: Asks::Unknown {
        screen: "Pick one".into()
      }
    }),
    json!({ "id": "q-2", "kind": "unknown", "screen": "Pick one" })
  );
}

#[test]
fn a_sends_end_writes_its_reply_in_camel_case_and_the_rest_in_snake_case() {
  let answered = SendEnd {
    went_out: Some(WentOut {
      provider: "claude-code".into(),
      model: "opus-5".into(),
      effort: Some("high".into()),
      tier: Some("frontier".into()),
    }),
    reply: Some(Box::new(Reply {
      mode: "claude-code".into(),
      model: Some("opus-5".into()),
      effort: Some("high".into()),
      text: "done".into(),
      session_id: Some("harness-1".into()),
      account: Some("acct-a".into()),
      context_ratio: Some(0.25),
      context_tokens: Some(50_000),
      session_usage: Some(json!({ "five_hour": 10 })),
      spend: vec![Spend {
        mode: Some("claude-code".into()),
        model: "opus-5".into(),
        tokens: 10,
        input_tokens: Some(4),
        output_tokens: Some(3),
        cache_read_tokens: Some(2),
        cache_write_tokens: Some(1),
        cost: Some(0.5),
      }],
      live_tasks: vec![],
      workflows: vec![],
      upstream: None,
      request_usages: None,
    })),
    spans: vec![Span {
      kind: "tool".into(),
      name: "Bash".into(),
      seconds: 1.5,
      times: 2,
      tokens: None,
      input_tokens: Some(4),
      output_tokens: None,
      cache_read_tokens: None,
      cache_write_tokens: None,
    }],
    compacted: true,
    ..SendEnd::answered("job-41", "done")
  };
  let value = json!(answered);

  assert_eq!((value["outcome"].as_str(), value["answer"].as_str()), (Some("answered"), Some("done")));
  assert_eq!(value["reply"]["sessionId"], "harness-1");
  assert_eq!(value["reply"]["contextTokens"], 50_000);
  assert_eq!(value["reply"]["spend"][0]["cacheReadTokens"], 2);
  assert_eq!(value["went_out"]["tier"], "frontier");
  assert_eq!(value["spans"][0]["input_tokens"], 4);
  assert_eq!(value["compacted"], true);

  let failure = |failure: Failure| {
    json!(SendEnd {
      failure: Some(failure),
      ..SendEnd::of("r", Outcome::Failed)
    })["failure"]
      .clone()
  };

  assert_eq!(
    failure(Failure::Limit {
      resets_at: Some(1_700),
      account: Some("acct-a".into()),
      silenced: false,
      model: None,
    }),
    json!({ "kind": "limit", "resets_at": 1_700, "account": "acct-a", "silenced": false })
  );
  assert_eq!(
    failure(Failure::Account {
      failure: AccountFailure::NodeToken,
      detail: "gone".into()
    }),
    json!({ "kind": "account", "failure": "node_token", "detail": "gone" })
  );
  assert_eq!(
    failure(Failure::Died {
      ending: RunEnding::Exit { code: 137 },
      said: None,
      message: "killed".into()
    }),
    json!({ "kind": "died", "ending": { "kind": "exit", "code": 137 }, "said": null, "message": "killed" })
  );
  assert_eq!(failure(Failure::Person), json!({ "kind": "person" }));

  let reprepared = SendEnd {
    continues: Some("harness-2".into()),
    ..SendEnd::of("job-41", Outcome::Reprepared)
  };

  assert_eq!(
    (json!(reprepared)["outcome"].as_str(), json!(reprepared)["continues"].as_str()),
    (Some("reprepared"), Some("harness-2"))
  );
  assert_eq!(json!(SendEnd::of("r", Outcome::Blocked))["delivery"], "blocked");
}

#[tokio::test]
async fn work_a_caller_lets_go_of_is_carried_to_its_end() {
  let (done, ended) = tokio::sync::oneshot::channel();
  let work = async move {
    tokio::time::sleep(std::time::Duration::from_millis(200)).await;
    let _ = done.send("ended");
    "answered"
  };

  // The caller waits a moment and lets go, as a sender whose connection drops does.
  let waited = tokio::time::timeout(std::time::Duration::from_millis(20), carried(work)).await;

  assert!(waited.is_err());
  assert_eq!(
    tokio::time::timeout(std::time::Duration::from_secs(5), ended).await.unwrap().unwrap(),
    "ended"
  );
  assert_eq!(carried(async { "answered" }).await, "answered");
}

// A role's start laid on the slot its caller was let in on: the slot's role, road, effort and path, the
// session's demand and rank, a slot not let in refused, and a field contradicting the slot refused.
#[tokio::test(flavor = "multi_thread")]
async fn a_roles_start_runs_on_the_slot_it_names() {
  use agency_server::control::session_ops::on_slot;
  use agency_server::order_run::dispatch;
  use agency_server::order_run::dispatch::{Asked, Wanted};

  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let ground = crate::support::grounds::seeded(scratch.db(), home.path()).await;

  crate::support::grounds::deepseek_balance(&ground, 5.0).await;

  let ask = |key: &str| Asked {
    request_key: format!("test:{key}"),
    owner: format!("owner:{key}"),
    wanted: Wanted {
      role: "worker",
      path: Some("/checkouts/slot"),
      fixed: None,
      agent: None,
    },
    ..Asked::default()
  };
  let held = dispatch::enqueue(&ground, &ask("start"), "job", async |_, _| Ok(())).await.unwrap();
  let refused_waiting = on_slot(&ground.db, &json!({ "slot": held.token }), &mut Apart::default()).await;

  assert_eq!(refused_waiting.unwrap_err().code.as_deref(), Some("slot-not-active"));

  let active = dispatch::acquire(&ground, &held).await.unwrap().expect("let in");
  let mut apart = Apart::default();

  on_slot(&ground.db, &json!({ "slot": active.token, "provider": active.provider }), &mut apart)
    .await
    .unwrap();
  assert_eq!(
    (apart.role.as_deref(), apart.provider.as_str(), apart.model.as_str(), apart.cwd.as_str()),
    (Some("worker"), active.provider.as_str(), active.model.as_str(), "/checkouts/slot")
  );
  assert_eq!(apart.effort, active.effort);

  // A slot whose lease holds a demand has its session stand on that demand, so the sends ask none of their own.
  sea_orm::ConnectionTrait::execute_unprepared(
    &ground.db,
    &format!(
      r#"INSERT INTO "card_demands" ("demand_id", "service", "registration", "holder", "lease", "within", "asked_at")
         VALUES (77, 'engine', 'a-registration', 'owner:start', '{}', NULL, 1)"#,
      active.token
    ),
  )
  .await
  .unwrap();
  let mut on_lease = Apart::default();

  on_slot(&ground.db, &json!({ "slot": active.token }), &mut on_lease).await.unwrap();
  assert_eq!(on_lease.demand, Some(77), "the session stands on its slot's demand");

  let mut handed_in = Apart {
    demand: Some(5),
    ..Apart::default()
  };

  on_slot(&ground.db, &json!({ "slot": active.token }), &mut handed_in).await.unwrap();
  assert_eq!(handed_in.demand, Some(5), "a demand the caller handed in stands over its slot's");

  // Named by no caller, the rank is the supervisor's that asked the slot.
  let supervisor = "a-supervisor".to_owned();

  crate::support::rows::supervisor(&ground.db, &supervisor, &[]).await;

  store::run(
    &ground.db,
    r#"UPDATE "supervisors" SET "card_rank" = 3 WHERE "name" = $1"#,
    vec![supervisor.as_str().into()],
  )
  .await
  .unwrap();
  store::run(
    &ground.db,
    r#"UPDATE "role_slot_requests" SET "asked_by" = $2 WHERE "token" = $1"#,
    vec![active.token.as_str().into(), supervisor.as_str().into()],
  )
  .await
  .unwrap();

  let mut for_supervisor = Apart::default();

  on_slot(&ground.db, &json!({ "slot": active.token }), &mut for_supervisor)
    .await
    .unwrap();
  assert_eq!(for_supervisor.card_rank, Some(3));

  let mut named_by_caller = Apart {
    card_rank: Some(1),
    ..Apart::default()
  };

  on_slot(&ground.db, &json!({ "slot": active.token }), &mut named_by_caller)
    .await
    .unwrap();
  assert_eq!(named_by_caller.card_rank, Some(1), "a rank its caller names stands");

  let mut other_road = Apart {
    model: "another-model".into(),
    ..Apart::default()
  };
  let mut other_role = Apart {
    role: Some("builder".into()),
    ..Apart::default()
  };

  for apart in [&mut other_road, &mut other_role] {
    let refused = on_slot(&ground.db, &json!({ "slot": active.token }), apart).await.unwrap_err();

    assert_eq!(refused.code.as_deref(), Some("contradicts-slot"));
  }
}

// The owner's switch for one provider, as the settings table keeps it.
async fn provider_switch(db: &sea_orm::DatabaseConnection, provider: &str, on: bool) {
  store::run(
    db,
    r#"INSERT INTO "settings" ("key", "value") VALUES ($1, $2)
       ON CONFLICT ("key") DO UPDATE SET "value" = EXCLUDED."value""#,
    vec![format!("provider_switch:{provider}").into(), (if on { "on" } else { "off" }).into()],
  )
  .await
  .unwrap();
}

// A start of the worker role naming only what the case names beside it.
fn start(named: serde_json::Value) -> serde_json::Value {
  let mut body = json!({ "scope": "role", "role": "worker" });

  for (field, value) in named.as_object().unwrap() {
    body[field] = value.clone();
  }

  body
}

// A role's start that names no slot, read as its route reads it, and answered on its role's configuration:
// the apart its road and role are laid on by the scope, then by the seat, or the refusal it answers with.
async fn started_without_a_slot(
  ground: &agency_server::places::Ground,
  body: serde_json::Value,
) -> Result<Apart, agency_server::control::Refused> {
  let Scope::Apart(mut apart) = scope_asked(&body)? else {
    panic!("a role's run names its role: {body}")
  };

  agency_server::control::session_ops::on_seat(&ground.db, ground, &body, &mut apart).await?;

  Ok(apart)
}

// A role's run that names no slot goes out on the seat and the road its role's configuration gives it: the
// seat its start names, with that seat's road and effort, else the agent its road was taken from. No seat
// stands for a road none of its agents stands on, or one held for the runs that name it outright. Naming
// neither seat nor road, it goes out on the first road of its order that can carry the line now.
#[tokio::test(flavor = "multi_thread")]
async fn a_roles_run_that_names_no_slot_goes_out_on_the_seat_and_road_its_role_gives_it() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let ground = crate::support::grounds::seeded(scratch.db(), home.path()).await;

  crate::support::grounds::deepseek_balance(&ground, 5.0).await;
  // Its first seat stands on a provider the owner has switched off, so the walk moves past that road.
  provider_switch(scratch.db(), "codex", false).await;
  // The platform's own seats, which a run no supervisor asks, of no account, is let in on.
  crate::support::rows::seats_of_no_owner(
    scratch.db(),
    "worker",
    &[("codex", "gpt-5"), ("deepseek", "deepseek-flash"), ("deepseek", "deepseek-reasoner")],
  )
  .await;
  scratch
    .run(r#"UPDATE "role_agents" SET "effort" = 'high' WHERE "name" = 'worker-02'"#, vec![])
    .await;
  // The last seat is held for the runs that name it outright, being of no place.
  scratch
    .run(r#"UPDATE "role_agents" SET "place" = NULL WHERE "name" = 'worker-03'"#, vec![])
    .await;

  let names_a_seat = start(json!({ "agentName": "worker-02" }));
  let as_seat = started_without_a_slot(&ground, names_a_seat).await.unwrap();

  assert_eq!(
    (
      as_seat.role.as_deref(),
      as_seat.provider.as_str(),
      as_seat.model.as_str(),
      as_seat.effort.as_deref(),
      as_seat.seat.as_deref()
    ),
    (Some("worker"), "deepseek", "deepseek-flash", Some("high"), Some("worker-02")),
    "the seat its start names gives the run its road and its effort"
  );

  let names_its_road =
    start(json!({ "agentName": "worker-02", "provider": "deepseek", "model": "deepseek-flash" }));
  let beside_its_road = started_without_a_slot(&ground, names_its_road).await.unwrap();

  assert_eq!(
    (
      beside_its_road.provider.as_str(),
      beside_its_road.model.as_str(),
      beside_its_road.seat.as_deref()
    ),
    ("deepseek", "deepseek-flash", Some("worker-02")),
    "a seat goes out on its own road whatever road the start names beside it"
  );

  let names_a_road = start(json!({ "provider": "deepseek", "model": "deepseek-flash" }));
  let from_a_seat = started_without_a_slot(&ground, names_a_road).await.unwrap();

  assert_eq!(
    (from_a_seat.model.as_str(), from_a_seat.effort.as_deref(), from_a_seat.seat.as_deref()),
    ("deepseek-flash", Some("high"), Some("worker-02")),
    "a road named outright goes out as the agent of it the order took it from"
  );

  let held_for_named = start(json!({ "provider": "deepseek", "model": "deepseek-reasoner" }));
  let unnamed_seat = started_without_a_slot(&ground, held_for_named).await.unwrap();

  assert_eq!(
    (unnamed_seat.model.as_str(), unnamed_seat.seat.as_deref()),
    ("deepseek-reasoner", None),
    "a seat held for the runs that name it answers none that name none"
  );

  let no_seat_stands = start(json!({ "provider": "deepseek", "model": "deepseek-quiet" }));
  let stranger_road = started_without_a_slot(&ground, no_seat_stands).await.unwrap();

  assert_eq!(
    (
      stranger_road.provider.as_str(),
      stranger_road.model.as_str(),
      stranger_road.effort.as_deref(),
      stranger_road.seat.as_deref()
    ),
    ("deepseek", "deepseek-quiet", None, None),
    "a road no agent of the role stands on is run by none of them"
  );

  // A start naming neither a seat nor a road.
  let names_nothing = start(serde_json::Map::new().into());
  let on_order = started_without_a_slot(&ground, names_nothing).await.unwrap();

  assert_eq!(
    (on_order.provider.as_str(), on_order.model.as_str(), on_order.seat.as_deref()),
    ("deepseek", "deepseek-flash", Some("worker-02")),
    "the order's first road that can carry the line now, with the seat it was taken from"
  );

  // None of these runs holds a lease of the line, so none of them seats an agent or fills the role's cap.
  assert!(
    agency_server::role_agents::carrying(scratch.db(), "worker").await.unwrap().is_empty(),
    "no seat of the role is taken by a run that holds no slot"
  );
}

// A role's run that names no slot is refused by what it names: a role the store does not hold, a name that
// is no agent of its role, an agent switched off, a road other than its seat's own, and a road that cannot
// carry the line now. Where it has no road to go out on at all, it is refused outright.
#[tokio::test(flavor = "multi_thread")]
async fn a_roles_run_that_names_no_slot_is_refused_by_its_seat_its_road_or_its_roles_order() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let ground = crate::support::grounds::seeded(scratch.db(), home.path()).await;

  crate::support::grounds::deepseek_balance(&ground, 5.0).await;
  provider_switch(scratch.db(), "codex", false).await;
  crate::support::rows::seats(scratch.db(), "worker", &[("deepseek", "deepseek-flash")]).await;

  let names_a_stranger = json!({ "scope": "role", "role": "nobody", "agentName": "worker-01" });
  let no_role = started_without_a_slot(&ground, names_a_stranger).await.unwrap_err();

  assert_eq!(
    (no_role.status.as_u16(), no_role.code.as_deref()),
    (422, Some("unknown-role")),
    "{}",
    no_role.error
  );

  let no_seat = started_without_a_slot(&ground, start(json!({ "agentName": "worker-09" })))
    .await
    .unwrap_err();

  assert_eq!(
    (no_seat.status.as_u16(), no_seat.code.as_deref()),
    (422, Some("unknown-agent")),
    "{}",
    no_seat.error
  );

  scratch
    .run(r#"UPDATE "role_agents" SET "enabled" = 0 WHERE "name" = 'worker-01'"#, vec![])
    .await;

  let switched_off = started_without_a_slot(&ground, start(json!({ "agentName": "worker-01" })))
    .await
    .unwrap_err();

  assert_eq!(
    (switched_off.status.as_u16(), switched_off.code.as_deref()),
    (422, Some("agent-off")),
    "{}",
    switched_off.error
  );
  scratch
    .run(
      r#"UPDATE "role_agents" SET "enabled" = 1, "owner_account" = 7 WHERE "name" = 'worker-01'"#,
      vec![],
    )
    .await;
  scratch
    .run(
      r#"INSERT INTO "role_layers" ("role", "account", "off", "updated_at") VALUES ('worker', 7, 1, 0)"#,
      vec![],
    )
    .await;

  let role_off = started_without_a_slot(&ground, start(json!({ "agentName": "worker-01" })))
    .await
    .unwrap_err();

  assert_eq!(
    (role_off.status.as_u16(), role_off.code.as_deref()),
    (403, Some("role-off")),
    "{}",
    role_off.error
  );
  scratch.run(r#"DELETE FROM "role_layers""#, vec![]).await;
  scratch
    .run(r#"UPDATE "role_agents" SET "owner_account" = NULL WHERE "name" = 'worker-01'"#, vec![])
    .await;

  // A seat goes out on its own road: a provider or a model other than that road's own is refused.
  for (provider, model) in [("codex", "deepseek-flash"), ("deepseek", "gpt-5")] {
    let mut body = start(json!({ "agentName": "worker-01" }));

    body["provider"] = provider.into();
    body["model"] = model.into();

    let refused = started_without_a_slot(&ground, body).await.unwrap_err();

    assert_eq!(
      (refused.status.as_u16(), refused.code.as_deref()),
      (422, Some("contradicts-seat")),
      "a seat on {provider} and {model} is refused: {}",
      refused.error
    );
  }

  // A road that cannot carry the line now is walked alone when the start names it: the run waits on it, and
  // its start refuses it for that.
  let closed = started_without_a_slot(&ground, start(json!({ "provider": "codex", "model": "gpt-5" })))
    .await
    .unwrap_err();

  assert_eq!(
    (closed.status.as_u16(), closed.code.as_deref()),
    (409, Some("road-closed")),
    "{}",
    closed.error
  );

  // The seat names no road, so the run goes out on the road of the supervisor that asks it, and a run that
  // holds no slot asks no supervisor.
  scratch
    .run(
      r#"UPDATE "role_agents" SET "provider" = NULL, "model" = NULL WHERE "name" = 'worker-01'"#,
      vec![],
    )
    .await;

  let follower = started_without_a_slot(&ground, start(json!({ "agentName": "worker-01" })))
    .await
    .unwrap_err();

  assert_eq!(follower.status.as_u16(), 422, "{}", follower.error);
  assert_eq!(
    follower.code, None,
    "a run with no road to follow answers no code of its own: {}",
    follower.error
  );

  // The role's order names no road either, so a start naming none has none to walk.
  crate::support::rows::seats(scratch.db(), "worker", &[]).await;
  let no_order = started_without_a_slot(&ground, start(serde_json::Map::new().into())).await.unwrap_err();

  assert_eq!(no_order.status.as_u16(), 422, "{}", no_order.error);
  assert_eq!(
    no_order.code, None,
    "a role with no road of its own answers no code of its own: {}",
    no_order.error
  );
}

// A start is refused for who asks it as well: a role it leaves unnamed, an asker that is no text, a seat the
// asking supervisor may not take, a model its seat does not hold, and a role the asker's own account switched off.
#[tokio::test(flavor = "multi_thread")]
async fn a_roles_run_is_refused_by_the_supervisor_that_asks_it() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let ground = crate::support::grounds::seeded(scratch.db(), home.path()).await;
  let refused = async |body| {
    let refused = started_without_a_slot(&ground, body).await.unwrap_err();

    (refused.status.as_u16(), refused.code)
  };

  crate::support::grounds::deepseek_balance(&ground, 5.0).await;
  crate::support::rows::seats(scratch.db(), "worker", &[("deepseek", "deepseek-flash")]).await;
  crate::support::rows::supervisor(
    scratch.db(),
    "a-supervisor",
    &[("provider", "deepseek".into()), ("model", "deepseek-reasoner".into())],
  )
  .await;

  assert_eq!(refused(json!({ "scope": "role", "agentName": "worker-01" })).await.0, 400);
  assert_eq!(refused(start(json!({ "askedBy": " " }))).await.0, 400);
  assert_eq!(
    refused(start(json!({ "agentName": "worker-01", "model": "gpt-5" }))).await,
    (422, Some("contradicts-seat".to_owned()))
  );

  scratch
    .run(
      r#"INSERT INTO "role_layers" ("role", "account", "off", "updated_at")
         SELECT 'worker', "owner_account", 1, 0 FROM "supervisors" WHERE "name" = 'a-supervisor'"#,
      vec![],
    )
    .await;
  assert_eq!(
    refused(start(json!({ "askedBy": "a-supervisor" }))).await,
    (403, Some("role-off".to_owned()))
  );
  scratch.run(r#"DELETE FROM "role_layers""#, vec![]).await;

  scratch
    .run(
      r#"UPDATE "role_agents" SET "owner_account" = $1 WHERE "name" = 'worker-01'"#,
      vec![(crate::support::grounds::SEED_OWNER + 1).into()],
    )
    .await;
  assert_eq!(
    refused(start(json!({ "agentName": "worker-01", "askedBy": "a-supervisor" }))).await,
    (422, Some("other-account".to_owned()))
  );
}

// A role's session started with no slot goes by its role's name, not the agent it names as its seat, stands
// on that seat's road, and shows on the seat without a lease for as long as it stands.
#[tokio::test(flavor = "multi_thread")]
async fn a_roles_session_started_with_no_slot_goes_by_its_roles_name_on_its_seats_road() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let data = home.path().join("data");
  let token = "secret";

  std::fs::create_dir_all(&data).unwrap();
  crate::support::grounds::deepseek_road(home.path());
  crate::support::rows::seats(scratch.db(), "producer", &[("deepseek", "deepseek-flash")]).await;
  crate::support::grounds::deepseek_balance(
    &crate::support::grounds::ground_on(scratch.db().clone(), home.path()),
    5.0,
  )
  .await;

  let server = crate::support::standing::stand_server(home.path(), &data, &scratch.address(), token);
  let answer = reqwest::Client::new()
    .post(format!("http://127.0.0.1:{}/sessions", server.port))
    .bearer_auth(token)
    .json(&json!({
      "scope": "role", "role": "producer", "agentName": "producer-01", "cwd": "/checkouts/seated"
    }))
    .send()
    .await
    .unwrap();
  let status = answer.status().as_u16();
  let started = answer.json().await.unwrap_or(serde_json::Value::Null);

  assert_eq!(status, 201, "{started}");
  assert_eq!(started["agentName"], json!("producer"), "the session goes by its role: {started}");
  assert_eq!(
    (started["provider"].as_str(), started["model"].as_str()),
    (Some("deepseek"), Some("deepseek-flash")),
    "the run goes out on the seat's road: {started}"
  );

  let client = reqwest::Client::new();
  let base = format!("http://127.0.0.1:{}", server.port);
  let read = async |path: &str| -> Value {
    let request = client.get(format!("{base}{path}")).bearer_auth(token);

    request.send().await.unwrap().json().await.unwrap()
  };
  let role = read("/roles/producer").await;

  assert_eq!(
    (
      role["agents"][0]["name"].as_str(),
      role["agents"][0]["carries"].as_bool(),
      role["running"].as_i64()
    ),
    (Some("producer-01"), Some(true), Some(1)),
    "{role}"
  );

  let listed = read("/role-agents?role=producer").await;

  assert_eq!(listed["items"][0]["carries"], json!(true), "{listed}");

  let slots = read("/slots").await;
  let producer = slots["items"]
    .as_array()
    .unwrap()
    .iter()
    .find(|item| item["role"] == "producer")
    .unwrap();
  let run = &producer["runs"][0];

  assert_eq!(producer["active"], json!(0), "it holds no slot: {producer}");
  assert_eq!(
    (&run["agent"], &run["session"], &run["token"]),
    (&json!("producer-01"), &started["id"], &Value::Null),
    "{producer}"
  );

  let id = started["id"].as_str().unwrap();
  let ended = client.delete(format!("{base}/sessions/{id}")).bearer_auth(token).send().await.unwrap();

  assert!(ended.status().is_success(), "{}", ended.status());

  let role = read("/roles/producer").await;

  assert_eq!(
    (role["agents"][0]["carries"].as_bool(), role["running"].as_i64()),
    (Some(false), Some(0)),
    "{role}"
  );
}

// The session of a room with a program of its own says, as any session of a supervisor does, that it will open
// without its handoff and what replacement it owes.
#[tokio::test(flavor = "multi_thread")]
async fn a_room_s_own_session_says_it_opens_without_a_handoff_and_what_it_owes() {
  use agency_server::supervisor_run::own_rooms::session_id;
  use agency_server::supervisor_run::replacement::{owe, skip};

  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let places =
    Places::new(crate::support::grounds::seeded(scratch.db(), home.path()).await, Arc::default());
  let front = Arc::new(
    Front::new("secret".to_owned(), places.ground.clone())
      .unwrap()
      .with_places(places, None),
  );

  crate::support::rows::supervisor(scratch.db(), "supervisor-a", &[]).await;

  let id = session_id("supervisor-a", "7");

  skip(scratch.db(), &id, agency_server::now_ms()).await.unwrap();
  owe(scratch.db(), &id, "the documents moved").await.unwrap();

  let body = json!({ "scope": "own-room", "agentName": "supervisor-a", "roomId": 7 });
  let state = front.posted("/sessions", &body).await.unwrap();

  assert_eq!(state["id"], json!(id));
  assert_eq!(state["handoffLost"], json!(true), "{state}");
  assert_eq!(state["handoffSkipped"], json!(true), "{state}");
  assert_eq!(state["replacementOwed"], json!("the documents moved"));
  assert_eq!(state["foldsItself"], json!(false));
}

// A composed start stands as its body says, under the agent it names, at its effort and on no seat, and only the
// control token's holder makes one.
#[tokio::test(flavor = "multi_thread")]
async fn a_composed_start_stands_as_its_body_says_and_is_the_control_token_holders_alone() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let places =
    Places::new(crate::support::grounds::seeded(scratch.db(), home.path()).await, Arc::default());
  let front = Arc::new(
    Front::new("secret".to_owned(), places.ground.clone())
      .unwrap()
      .with_places(places, None),
  );
  let body = json!({
    "scope": "role", "composed": true, "agent": "a-checkout", "role": "worker", "provider": "deepseek",
    "model": "deepseek-flash", "effort": "high", "cwd": "/checkouts/composed", "fresh": true
  });
  let started = front.posted("/sessions", &body).await.unwrap();
  let expected = json!({
    "id": started["id"], "agentName": "a-checkout", "scope": "role", "roomId": null, "provider": "deepseek",
    "model": "deepseek-flash", "place": "/checkouts/composed", "generation": 1, "holder": null,
    "prefixChangeReason": null, "options": {}, "context": null, "runGoing": null, "foldRatio": null,
    "supervisor": null, "role": null, "foldsItself": false, "handoffLost": false, "handoffSkipped": false,
    "replacementOwed": null, "unopened": false,
  });

  assert_eq!(started, expected);

  let id = SessionId(started["id"].as_str().unwrap().to_owned());
  let (agent, scope) = front.sessions().unwrap().held_scope(&id).await.unwrap();
  let Scope::Apart(apart) = scope else { panic!("a role's session") };

  assert_eq!(agent, "a-checkout");
  assert_eq!(
    (
      apart.provider.as_str(),
      apart.model.as_str(),
      apart.effort.as_deref(),
      apart.cwd.as_str()
    ),
    ("deepseek", "deepseek-flash", Some("high"), "/checkouts/composed")
  );
  assert_eq!((apart.seat, apart.role.as_deref(), apart.fresh), (None, Some("worker"), true));

  let stub = Stub::on(scratch.db(), &home.path().join("data")).await;

  stub.key("key-a", "agent-a").allow("agent-a", "editor", "agency/route:sessions");

  let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
  let address = format!("http://{}", listener.local_addr().unwrap());
  let app = router(front.clone());

  tokio::spawn(async move { axum::serve(listener, app).await });

  let read = reqwest::Client::new()
    .get(format!("{address}/sessions/{}", id.0))
    .bearer_auth("secret")
    .send()
    .await
    .unwrap();

  assert_eq!(read.json::<Value>().await.unwrap(), expected);

  let refused = reqwest::Client::new()
    .post(format!("{address}/sessions"))
    .bearer_auth("key-a")
    .json(&body)
    .send()
    .await
    .unwrap();
  let status = refused.status().as_u16();
  let answer: Value = refused.json().await.unwrap();

  assert_eq!(
    (status, &answer["error"]),
    (403, &json!("a composed start is made by the control token's holder alone"))
  );
}

// "the interrupt answers stopped only of a send that ended, and a send still going as running with its wait"
#[test]
fn the_interrupt_answers_stopped_only_of_a_send_that_ended_and_a_send_still_going_as_running_with_its_wait()
{
  let session = SessionId("actor@run:3".to_owned());
  let waiting = agent_session::Waiting {
    kind: agent_session::WaitKind::NodeLink,
    service: "pc-7".to_owned(),
    reason: "the link of pc-7 is not heard".to_owned(),
    since: 1,
  };
  let (status, ended) = interrupted(&session, "run-9", true, None);

  assert_eq!(status, 200);
  assert_eq!(
    (ended["state"].as_str(), ended["outcome"].as_str()),
    (Some("interrupted"), Some("stopped"))
  );

  let (status, going) = interrupted(&session, "run-9", false, Some(&waiting));

  assert_eq!(status, 202);
  assert_eq!(going["state"], "running");
  assert!(going["outcome"].is_null());
  assert_eq!(going["waiting"]["for"], "node-link");
  assert_eq!(going["waiting"]["service"], "pc-7");
}

// "the interrupt waits for the send's end up to its bound, and no longer"
#[tokio::test(start_paused = true)]
async fn the_interrupt_waits_for_the_send_s_end_up_to_its_bound_and_no_longer() {
  let look = std::time::Duration::from_millis(200);
  let bound = std::time::Duration::from_secs(10);
  let began = tokio::time::Instant::now();
  let looks = std::sync::atomic::AtomicU32::new(0);
  let ends_at_third = || async { looks.fetch_add(1, std::sync::atomic::Ordering::SeqCst) >= 2 };

  assert!(ended_within(ends_at_third, bound, look).await);
  assert_eq!(began.elapsed(), look * 2);

  let began = tokio::time::Instant::now();

  assert!(!ended_within(|| async { false }, bound, look).await);
  assert_eq!(began.elapsed(), bound);
}

// A role's run that names no slot and names the supervisor that asked it as `askedBy` goes out on that
// supervisor's road where its seat follows its asker or names no road, keeps the supervisor on its apart, and
// is refused a supervisor the store does not hold; a seat that follows no asker keeps its own road.
#[tokio::test(flavor = "multi_thread")]
async fn a_roles_run_a_supervisor_asks_with_no_slot_goes_out_on_that_supervisors_road() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let ground = crate::support::grounds::seeded(scratch.db(), home.path()).await;

  crate::support::grounds::deepseek_balance(&ground, 5.0).await;
  provider_switch(scratch.db(), "codex", false).await;
  crate::support::rows::seats(
    scratch.db(),
    "worker",
    &[("deepseek", "deepseek-flash"), ("deepseek", "deepseek-flash")],
  )
  .await;
  crate::support::rows::supervisor(
    scratch.db(),
    "a-supervisor",
    &[("provider", "deepseek".into()), ("model", "deepseek-reasoner".into())],
  )
  .await;
  scratch
    .run(
      r#"UPDATE "role_agents" SET "owner_account" = (SELECT "owner_account" FROM "supervisors" WHERE "name" = 'a-supervisor') WHERE "role" = 'worker'"#,
      vec![],
    )
    .await;
  scratch
    .run(r#"UPDATE "role_agents" SET "follows_asker" = 1 WHERE "name" = 'worker-01'"#, vec![])
    .await;
  scratch
    .run(
      r#"UPDATE "role_agents" SET "provider" = NULL, "model" = NULL WHERE "name" = 'worker-02'"#,
      vec![],
    )
    .await;

  for seat in ["worker-01", "worker-02"] {
    let body = start(json!({
      "agentName": seat,
      "provider": "deepseek",
      "model": "deepseek-reasoner",
      "askedBy": "a-supervisor",
    }));
    let asked = started_without_a_slot(&ground, body).await.unwrap();

    assert_eq!(
      (asked.model.as_str(), asked.seat.as_deref(), asked.asked_by.as_deref()),
      ("deepseek-reasoner", Some(seat), Some("a-supervisor")),
      "{seat} goes out on the road of the supervisor that asks it"
    );
  }

  let no_road_named = start(json!({ "agentName": "worker-02", "askedBy": "a-supervisor" }));
  let follows = started_without_a_slot(&ground, no_road_named).await.unwrap();

  assert_eq!(
    (follows.model.as_str(), follows.seat.as_deref()),
    ("deepseek-reasoner", Some("worker-02")),
    "a seat naming no road walks its asker's roads"
  );

  scratch
    .run(r#"UPDATE "role_agents" SET "follows_asker" = 0 WHERE "name" = 'worker-01'"#, vec![])
    .await;
  let own_road = start(json!({
    "agentName": "worker-01",
    "provider": "deepseek",
    "model": "deepseek-reasoner",
    "askedBy": "a-supervisor",
  }));
  let refused = started_without_a_slot(&ground, own_road).await.unwrap_err();

  assert_eq!(
    refused.code.as_deref(),
    Some("contradicts-seat"),
    "a seat that follows no asker goes out on its own road alone: {}",
    refused.error
  );

  // A start naming no seat on the road the supervisor's research setting names goes out on it as the setting
  // holds it, its effort with it.
  scratch
    .run(
      r#"UPDATE "supervisors" SET "research_road" = '{"kind":"chosen","provider":"deepseek","model":"deepseek-flash","effort":"high"}' WHERE "name" = 'a-supervisor'"#,
      vec![],
    )
    .await;
  let researched =
    start(json!({ "provider": "deepseek", "model": "deepseek-flash", "askedBy": "a-supervisor" }));
  let research = started_without_a_slot(&ground, researched).await.unwrap();

  assert_eq!(
    (research.model.as_str(), research.effort.as_deref(), research.asked_by.as_deref()),
    ("deepseek-flash", Some("high"), Some("a-supervisor")),
  );

  let stranger = start(json!({ "agentName": "worker-01", "askedBy": "nobody" }));
  let unknown = started_without_a_slot(&ground, stranger).await.unwrap_err();

  assert_eq!(
    (unknown.status.as_u16(), unknown.code.as_deref()),
    (422, Some("unknown-supervisor")),
    "{}",
    unknown.error
  );
}

async fn ask(port: u16, method: reqwest::Method, path: &str, body: Option<Value>) -> (u16, Value) {
  call(method, port, "secret", path, body).await
}

// The job pipeline standing in a process of its own: it fails each ask until `answers` is set, then takes it.
async fn pipeline(answers: std::sync::Arc<std::sync::atomic::AtomicBool>) -> String {
  let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
  let address = format!("http://{}/hook", listener.local_addr().unwrap());
  let app = axum::Router::new().fallback(move || async move {
    let status = if answers.load(std::sync::atomic::Ordering::SeqCst) {
      axum::http::StatusCode::OK
    } else {
      axum::http::StatusCode::INTERNAL_SERVER_ERROR
    };

    (status, Json(json!({ "answer": true })))
  });

  tokio::spawn(async move { axum::serve(listener, app).await });

  address
}

#[tokio::test(flavor = "multi_thread")]
async fn a_hand_over_the_job_pipeline_did_not_take_is_refused_and_the_session_stays_kept() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let data = home.path().join("data");

  std::fs::create_dir_all(&data).unwrap();
  crate::support::grounds::deepseek_road(home.path());

  crate::support::grounds::settled(scratch.db(), home.path()).await;

  let server = standing::stand_server(home.path(), &data, &scratch.address(), "secret");
  let port = server.port;
  let (status, started) = ask(
    port,
    reqwest::Method::POST,
    "/sessions",
    Some(json!({ "scope": "apart", "role": "worker", "agentName": "worker-01", "cwd": "/tmp/run-a" })),
  )
  .await;

  assert_eq!(status, 201, "{started}");

  let path = format!("/sessions/{}", started["id"].as_str().unwrap());
  let key = SessionKey {
    agent: None,
    role: "worker".into(),
    path: "/tmp/run-a".into(),
    provider: started["provider"].as_str().unwrap().into(),
    model: started["model"].as_str().unwrap().into(),
    effort: "high".into(),
    account: None,
    command: "the command".into(),
  };
  let answered = Answered {
    at: agency_server::now_ms(),
    opened_at: agency_server::now_ms(),
    ..Answered::default()
  };

  keep(scratch.db(), &key, "kept-1", answered).await.unwrap();

  let answers = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
  let url = pipeline(answers.clone()).await;
  let (status, registered) = ask(
    port,
    reqwest::Method::PUT,
    "/hooks/job-session-handed-over",
    Some(json!({ "url": url })),
  )
  .await;

  assert_eq!(status, 200, "{registered}");

  let hand_over = json!({ "holder": "runner" });
  let (status, refused) = ask(port, reqwest::Method::PATCH, &path, Some(hand_over.clone())).await;

  assert_eq!((status, refused["code"].as_str()), (503, Some("job-pipeline-unanswered")), "{refused}");
  assert!(!kept(scratch.db(), "kept-1").await.unwrap().unwrap().dropped);

  let (status, standing) = ask(port, reqwest::Method::GET, &path, None).await;

  assert_eq!((status, standing["holder"].as_str()), (200, None), "{standing}");

  // Asked again once the pipeline answers, the session is handed over.
  answers.store(true, std::sync::atomic::Ordering::SeqCst);

  let (status, handed) = ask(port, reqwest::Method::PATCH, &path, Some(hand_over)).await;

  assert_eq!((status, handed["holder"].as_str()), (200, Some("runner")), "{handed}");
  assert!(kept(scratch.db(), "kept-1").await.unwrap().unwrap().dropped);
}

// A Claude login of `owner`'s beside the seeded one, signed in under the home.
async fn claude_login(scratch: &Scratch, home: &std::path::Path, place: i64, id: &str, owner: i64) {
  let folder = home.join(id);

  crate::support::grounds::signed_in(&folder);
  scratch
    .run(
      r#"INSERT INTO "claude_accounts"
           ("id", "name", "place", "enabled", "credential_kind", "credential_path", "added_at", "owner_account")
         VALUES ($1, $1, $2, 1, 'directory', $3, 0, $4)"#,
      vec![id.into(), place.into(), folder.to_string_lossy().into_owned().into(), owner.into()],
    )
    .await;
}

// The login's weekly window used up, reopening in an hour.
async fn weekly_full(ground: &agency_server::places::Ground, account: &str) {
  let now = agency_server::now_ms() / 1000;

  ground
    .windows
    .replace(
      usage_windows::Slot {
        mode: "claude-code",
        account,
      },
      &[usage_windows::Window {
        name: "seven_day".into(),
        utilization: 1.0,
        resets_at: Some(now + 3_600),
        duration_minutes: Some(10_080),
        limit_name: None,
      }],
      now,
    )
    .await
    .unwrap();
}

// A role's run naming no seat that its asker's roads lead walks, after the asker's road, the roads of the seats the
// asker's account may take: another login of the asker's model among them, never another owner's seat and its open
// login, so it waits once its own logins are at their weekly limit (docs/role-agents.md, 「An agent that follows its
// asker」, 「Which agent a run takes」).
#[tokio::test(flavor = "multi_thread")]
async fn a_roles_run_naming_no_seat_goes_on_to_its_owners_next_login_and_never_to_another_owners() {
  const OPUS: &str = "claude-opus-5-5";
  const OWNER: i64 = crate::support::grounds::SEED_OWNER;
  const OTHER: i64 = OWNER + 1;

  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let ground = crate::support::grounds::seeded(scratch.db(), home.path()).await;

  for (place, id, owner) in [(2i64, "second", OWNER), (3, "theirs", OTHER)] {
    claude_login(&scratch, home.path(), place, id, owner).await;
  }

  crate::support::rows::seats(scratch.db(), "worker", &[("claude-code", OPUS), ("claude-code", OPUS)])
    .await;
  scratch
    .run(
      r#"UPDATE "role_agents" SET "owner_account" = $1, "account" = 'theirs', "follows_asker" = 1
         WHERE "name" = 'worker-01'"#,
      vec![OTHER.into()],
    )
    .await;
  scratch
    .run(
      r#"UPDATE "role_agents" SET "account" = 'second', "follows_asker" = 1 WHERE "name" = 'worker-02'"#,
      vec![],
    )
    .await;
  crate::support::rows::supervisor(
    scratch.db(),
    "a-supervisor",
    &[
      ("provider", "claude-code".into()),
      ("model", OPUS.into()),
      ("account", "default".into()),
    ],
  )
  .await;

  weekly_full(&ground, "default").await;

  let next = started_without_a_slot(&ground, start(json!({ "askedBy": "a-supervisor" })))
    .await
    .unwrap();

  assert_eq!(
    (next.model.as_str(), next.seat.as_deref()),
    (OPUS, Some("worker-02")),
    "the run goes on to its owner's next login, as the seat that holds it"
  );

  weekly_full(&ground, "second").await;

  let refused = started_without_a_slot(&ground, start(json!({ "askedBy": "a-supervisor" })))
    .await
    .unwrap_err();

  assert_eq!(refused.code.as_deref(), Some("road-closed"), "{}", refused.error);
  assert!(
    !refused.error.contains("theirs"),
    "another owner's login is no road of it: {}",
    refused.error
  );
}

// A role's run naming its seat walks that seat's roads in their order, from the one its start names: the next login
// of the first road's model, then another provider, each at its own road's effort, and it waits only once none of
// them can carry it (docs/role-agents.md, 「An agent's roads」).
#[tokio::test(flavor = "multi_thread")]
async fn a_roles_run_naming_its_seat_goes_on_down_that_seats_roads_past_the_ones_that_cannot_carry_it() {
  const OPUS: &str = "claude-opus-5-5";

  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let ground = crate::support::grounds::seeded(scratch.db(), home.path()).await;

  crate::support::grounds::deepseek_balance(&ground, 5.0).await;
  claude_login(&scratch, home.path(), 2, "second", crate::support::grounds::SEED_OWNER).await;
  crate::support::rows::seats(scratch.db(), "worker", &[("claude-code", OPUS)]).await;
  scratch
    .run(
      r#"UPDATE "role_agents" SET "account" = 'default', "effort" = 'max', "follows_asker" = 0,
           "fallbacks" = '[{"provider":"claude-code","account":"second","model":"claude-opus-5-5","effort":"low"},
                           {"provider":"deepseek","model":"deepseek-flash","effort":"high"}]'
         WHERE "name" = 'worker-01'"#,
      vec![],
    )
    .await;
  crate::support::rows::supervisor(scratch.db(), "a-supervisor", &[]).await;

  let asks = |provider: &str, model: &str| {
    start(json!({
      "agentName": "worker-01",
      "askedBy": "a-supervisor",
      "provider": provider,
      "model": model,
    }))
  };
  let goes_out = async |provider: &str, model: &str| {
    let apart = started_without_a_slot(&ground, asks(provider, model)).await.unwrap();

    (
      apart.provider,
      apart.model,
      apart.effort.unwrap_or_default(),
      apart.seat.unwrap_or_default(),
    )
  };
  let on = |provider: &str, model: &str, effort: &str| {
    (provider.to_owned(), model.to_owned(), effort.to_owned(), "worker-01".to_owned())
  };

  assert_eq!(goes_out("claude-code", OPUS).await, on("claude-code", OPUS, "max"));
  assert_eq!(
    goes_out("deepseek", "deepseek-flash").await,
    on("deepseek", "deepseek-flash", "high"),
    "a start naming a later road of its seat goes out from that road"
  );

  weekly_full(&ground, "default").await;
  assert_eq!(
    goes_out("claude-code", OPUS).await,
    on("claude-code", OPUS, "low"),
    "the next login of the same model, at that road's effort"
  );

  weekly_full(&ground, "second").await;
  assert_eq!(goes_out("claude-code", OPUS).await, on("deepseek", "deepseek-flash", "high"));

  provider_switch(scratch.db(), "deepseek", false).await;

  let refused = started_without_a_slot(&ground, asks("claude-code", OPUS)).await.unwrap_err();

  assert_eq!(
    (refused.status.as_u16(), refused.code.as_deref()),
    (409, Some("road-closed")),
    "{}",
    refused.error
  );
  assert_eq!(
    (refused.error.matches("claude-code").count(), refused.error.contains("deepseek")),
    (2, true),
    "each road it walked is named: {}",
    refused.error
  );
}

// A start holding no slot is new work, which its seat's peak hours hold off; one continuing a named session is
// work under way (docs/peak-hours.md, 「An agent that rests at peak」).
#[tokio::test(flavor = "multi_thread")]
async fn a_start_holding_no_slot_passes_a_road_at_its_peak_unless_it_continues_a_session() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let ground = crate::support::grounds::seeded(scratch.db(), home.path()).await;

  crate::support::grounds::deepseek_balance(&ground, 5.0).await;
  crate::support::rows::seats_of_no_owner(scratch.db(), "worker", &[("deepseek", "deepseek-flash")]).await;
  scratch
    .run(r#"UPDATE "role_agents" SET "peak_rest" = 1 WHERE "name" = 'worker-01'"#, vec![])
    .await;
  crate::support::rows::no_rest_windows(&scratch).await;
  crate::support::rows::rest_window(&scratch, None, Some(&["deepseek"]), "00:00", "00:00").await;

  let refused = started_without_a_slot(&ground, start(json!({ "agentName": "worker-01" })))
    .await
    .err()
    .unwrap();

  assert!(refused.error.contains("peak hours"), "{}", refused.error);

  // A start naming no seat is held off where every seat it may take rests.
  let every_seat = started_without_a_slot(&ground, start(json!({}))).await.err().unwrap();

  assert!(every_seat.error.contains("peak hours"), "{}", every_seat.error);

  let continued = start(json!({ "agentName": "worker-01", "continues": "an-earlier-session" }));

  assert_eq!(started_without_a_slot(&ground, continued).await.unwrap().provider, "deepseek");
}
