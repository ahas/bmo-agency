//! The provider road a run goes out on, its supervisor followed and its fallbacks.
//!
//! A role whose agents name no road follows the supervisor asking it: a slot of that role on the supervisor's own
//! provider and model.

use super::*;

// The coder role is seeded with an empty order, so a run of it follows the supervisor asking it; an order the
// owner sets on the role stands over the supervisor's road, and a slot of a role with an empty order that
// no supervisor asks has no road and is refused (docs/role-slots.md, 「A role that follows its supervisor」).
#[tokio::test(flavor = "multi_thread")]
async fn a_run_follows_its_supervisor_until_the_owner_sets_the_role_an_order() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let ground = seeded(scratch.db(), home.path()).await;

  scratch
    .run(
      r#"INSERT INTO "supervisors" ("name", "session_scope", "prompt_shape", "provider", "model", "effort",
           "created_at", "updated_at")
         VALUES ('chat', 'agent', 'window', 'deepseek', 'deepseek-flash', 'max', 0, 0)"#,
      vec![],
    )
    .await;

  let seeded_role = agency_server::agent_roles::named(&ground.db, "coder").await.unwrap().unwrap();

  assert!(seeded_role.order.follows_supervisor(), "the coder's order is seeded empty");

  let followed = dispatch::fixed_road(&ground.db, "coder", Some("chat"))
    .await
    .unwrap()
    .expect("the supervisor's road");

  assert_eq!(
    (followed.provider.as_str(), followed.model.as_str(), followed.effort.as_deref()),
    ("deepseek", "deepseek-flash", Some("max")),
    "a supervisor with no send yet goes by its order's first"
  );

  let nobody = dispatch::fixed_road(&ground.db, "coder", None).await;

  assert!(
    nobody.is_err_and(|why| why.contains("no supervisor asked")),
    "an empty order needs its asker"
  );

  // The entry a send of a following role goes out on, on any road, is the asking supervisor's for the
  // provider; a run of a following role that names no supervisor is refused.
  let entry = agency_server::order::row_entry(&ground.db, "coder", "deepseek", Some("chat"))
    .await
    .unwrap();

  assert_eq!((entry.model.as_str(), entry.effort.as_deref()), ("deepseek-flash", Some("max")));
  assert!(
    agency_server::order::row_entry(&ground.db, "coder", "deepseek", None)
      .await
      .is_err_and(|why| why.contains("follows the supervisor")),
    "a following role's run names its supervisor"
  );

  scratch
    .run(
      r#"UPDATE "roles" SET "provider_order" = '[{"provider":"codex","model":"gpt-5.6-terra","effort":"high"}]'
         WHERE "name" = 'coder'"#,
      vec![],
    )
    .await;
  crate::support::rows::reseated(scratch.db()).await;

  assert_eq!(
    dispatch::fixed_road(&ground.db, "coder", Some("chat")).await.unwrap(),
    None,
    "the owner's order stands over the supervisor's road: the slot walks the role's order"
  );
}

// A session started on a following role's slot carries the supervisor the slot names as asked by, and the step
// each of its sends takes on a provider's road other than Claude Code is read from that supervisor's entry
// (docs/role-slots.md, 「A role that follows its supervisor」).
#[tokio::test(flavor = "multi_thread")]
async fn a_following_roles_session_goes_out_on_its_asking_supervisors_step_on_a_providers_road() {
  use agency_server::chat_stand_in::road_step;
  use agency_server::control::session_ops::on_slot;
  use agency_server::lines::worker::Reasoning;
  use agency_server::road::Road;

  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let ground = seeded(scratch.db(), home.path()).await;

  deepseek_balance(&ground, 5.0).await;
  scratch
    .run(
      r#"INSERT INTO "supervisors" ("name", "session_scope", "prompt_shape", "provider", "model", "effort",
           "created_at", "updated_at")
         VALUES ('chat', 'agent', 'window', 'deepseek', 'deepseek-flash', 'high', 0, 0)"#,
      vec![],
    )
    .await;

  let fixed = dispatch::fixed_road(&ground.db, "coder", Some("chat")).await.unwrap();
  let run = Asked {
    request_key: "follows:session".to_owned(),
    owner: "follows:session".to_owned(),
    wanted: Wanted {
      role: "coder",
      path: Some("/scratch/chat"),
      fixed,
      agent: None,
    },
    asked_by: Some("chat"),
    ..Asked::default()
  };
  let held = enqueue(&ground, &run, "job", async |_, _| Ok(())).await.unwrap();
  let active = acquire(&ground, &held).await.unwrap().expect("let in on the supervisor's road");
  let mut apart = agent_session::Apart::default();

  on_slot(&ground.db, &serde_json::json!({ "slot": active.token }), &mut apart)
    .await
    .unwrap();
  assert_eq!(apart.asked_by.as_deref(), Some("chat"), "the session carries its slot's asker");
  assert_eq!(apart.provider, "deepseek");

  let taken = Road {
    provider: apart.provider.clone(),
    model: apart.model.clone(),
    account: None,
  };
  let machine = ground.machine();
  let reasoning = Reasoning::default();
  let step = road_step(&ground, &machine, "coder", &taken, &reasoning, apart.asked_by.as_deref())
    .await
    .expect("the supervisor's entry on its road");

  assert_eq!((step.provider.as_str(), step.model.as_str()), ("deepseek", "deepseek-flash"));
}

async fn the_seat_that_gave_way_says_both(ground: &Ground) {
  // The seat that gave way says both: the asker and its road with the sentence that road answered, and the own road
  // the request is let in on, in the line its admission logs.
  let run = Asked {
    request_key: "follows-asker:passed-over".into(),
    owner: "follows-asker:passed-over".into(),
    wanted: Wanted {
      role: "own-road",
      path: None,
      fixed: None,
      agent: None,
    },
    asked_by: Some("elsewhere"),
    ..Asked::default()
  };
  let held = enqueue(ground, &run, "voice", async |_, _| Ok(())).await.unwrap();
  let role = agency_server::agent_roles::named(&ground.db, "own-road").await.unwrap().unwrap();
  let seats = dispatch::seats_for(ground, &held, &role).await.unwrap();
  let seat = &seats[0];
  let why = seat.passed_over.clone().expect("the asker's road was passed over");

  assert_eq!(seat.road.as_ref().map(|road| road.model.as_str()), Ok("deepseek-flash"));
  assert!(
    why.starts_with("it follows elsewhere, whose road openrouter/paid cannot answer now: "),
    "{why}"
  );
  assert!(
    why.len() > "it follows elsewhere, whose road openrouter/paid cannot answer now: ".len(),
    "{why}"
  );
  assert!(admitted(ground, &held).await);

  let running = dispatch::request(&ground.db, &held.token).await.unwrap().unwrap();
  let line = dispatch::fallback_line(&running, &seat.agent, &why);

  assert!(
    line.starts_with(&format!(
      "own-road slot {}: let in on {}'s own road deepseek/deepseek-flash in place of its asker's; it follows \
       elsewhere, whose road openrouter/paid cannot answer now: ",
      held.token, seat.agent
    )),
    "{line}"
  );
  assert!(finish(&ground.db, &ground.events, &held.token, "done", false).await.unwrap());

  let entry = agency_server::order::row_entry(&ground.db, "own-road", "deepseek", Some("chat"))
    .await
    .unwrap();

  assert_eq!(
    (entry.model.as_str(), entry.effort.as_deref()),
    ("deepseek-other", Some("high")),
    "the asker's entry"
  );

  let entry = agency_server::order::row_entry(&ground.db, "own-road", "deepseek", Some("elsewhere"))
    .await
    .unwrap();

  assert_eq!(
    (entry.model.as_str(), entry.effort.as_deref()),
    ("deepseek-flash", Some("low")),
    "its own entry"
  );
}

// A slot of a role whose agents follow their asker while naming roads of their own (docs/role-agents.md, 「An agent
// that follows its asker」): a role declared on its own roads keeps them when a supervisor asks; set
// following its asker, it goes out on its asking supervisor's road; on its agent's
// own road where no supervisor asks or the asker's road cannot answer, as OpenRouter's, whose balance is spent,
// cannot; and on its own road alone once the agent's own setting says it does not follow.
// A send's entry is the asker's on the asker's provider and the agent's own elsewhere.
#[tokio::test(flavor = "multi_thread")]
async fn an_agent_following_its_asker_takes_the_askers_road_and_falls_back_to_its_own() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let ground = seeded(scratch.db(), home.path()).await;
  declare_own_road(&scratch).await;

  openrouter_road(home.path(), &[("paid", "vendor/a-model", None)]);

  // A second model on DeepSeek's road, the asking supervisor's, beside the flash model the agents stand on.
  let members = home.path().join("data").join("llm-gateway").join("members.json");
  let mut held: Vec<serde_json::Value> =
    serde_json::from_str(&std::fs::read_to_string(&members).unwrap()).unwrap();
  let mut other = held[0].clone();

  other["name"] = "deepseek-other".into();
  other["model"] = "deepseek-other".into();
  held.push(other);
  std::fs::write(&members, serde_json::to_string(&held).unwrap()).unwrap();

  // OpenRouter's balance is spent, so the road of the supervisor standing on it cannot answer now.
  provider_balance(&ground, "openrouter", 0.0).await;
  deepseek_balance(&ground, 5.0).await;
  scratch
    .run(
      r#"INSERT INTO "supervisors" ("name", "session_scope", "prompt_shape", "provider", "model", "effort",
           "created_at", "updated_at")
         VALUES ('chat', 'agent', 'window', 'deepseek', 'deepseek-other', 'high', 0, 0),
                ('elsewhere', 'room', 'window', 'openrouter', 'paid', 'high', 0, 0)"#,
      vec![],
    )
    .await;
  scratch
    .run(
      r#"UPDATE "role_agents" SET "provider" = 'deepseek', "model" = 'deepseek-flash', "effort" = 'low',
           "enabled" = 1
         WHERE "role" = 'own-road'"#,
      vec![],
    )
    .await;

  let role = agency_server::agent_roles::named(&ground.db, "own-road").await.unwrap().unwrap();

  assert!(!role.follows_asker, "a role declared on its own roads never takes its asker's");

  let road_of = async |key: &str, asked_by: Option<&str>| {
    let run = Asked {
      request_key: format!("follows-asker:{key}"),
      owner: format!("follows-asker:{key}"),
      wanted: Wanted {
        role: "own-road",
        path: None,
        fixed: None,
        agent: None,
      },
      asked_by,
      ..Asked::default()
    };
    let held = enqueue(&ground, &run, "voice", async |_, _| Ok(())).await.unwrap();

    assert!(admitted(&ground, &held).await, "{key}: let in");

    let running = dispatch::request(&ground.db, &held.token).await.unwrap().unwrap();

    assert!(finish(&ground.db, &ground.events, &held.token, "done", false).await.unwrap());

    (running.provider, running.model)
  };
  let own = ("deepseek".to_owned(), "deepseek-flash".to_owned());

  assert_eq!(
    road_of("seeded", Some("chat")).await,
    own,
    "a role declared on its own roads keeps them"
  );

  // A role the owner sets following its asker takes the asker's road.
  scratch
    .run(r#"UPDATE "roles" SET "follows_asker" = 1 WHERE "name" = 'own-road'"#, vec![])
    .await;

  assert_eq!(
    road_of("asked", Some("chat")).await,
    ("deepseek".to_owned(), "deepseek-other".to_owned()),
    "a supervisor's ask goes out on that supervisor's road"
  );
  assert_eq!(
    road_of("unasked", None).await,
    own,
    "an ask no supervisor makes goes out on the agent's own road"
  );
  assert_eq!(
    road_of("elsewhere", Some("elsewhere")).await,
    own,
    "an asker's road that cannot answer gives way to the agent's own"
  );

  the_seat_that_gave_way_says_both(&ground).await;

  scratch
    .run(r#"UPDATE "role_agents" SET "follows_asker" = 0 WHERE "role" = 'own-road'"#, vec![])
    .await;

  assert_eq!(road_of("own", Some("chat")).await, own, "an agent's own setting stands over its role's");
}

// An agent's fallback road stands in for its own only where its own cannot answer for a clear reason: a spent
// balance and a block for a refused access give way to the fallback, while an outage block gives way to nothing, the
// run staying on the agent's own road (docs/role-agents.md, 「An agent's fallback roads」).
#[tokio::test]
async fn an_agent_s_fallback_road_stands_in_only_for_a_clear_reason() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let ground = seeded(scratch.db(), home.path()).await;
  declare_own_road(&scratch).await;

  openrouter_road(home.path(), &[("paid", "vendor/a-model", None)]);
  deepseek_balance(&ground, 5.0).await;
  scratch
    .run(
      r#"UPDATE "role_agents" SET "provider" = 'openrouter', "model" = 'paid', "effort" = 'low', "enabled" = 1,
           "follows_asker" = 0,
           "fallbacks" = '[{"provider":"deepseek","model":"deepseek-flash","effort":"high"}]'
         WHERE "role" = 'own-road'"#,
      vec![],
    )
    .await;

  let road_of = async |key: &str| {
    let run = Asked {
      request_key: format!("fallback:{key}"),
      owner: format!("fallback:{key}"),
      wanted: Wanted {
        role: "own-road",
        path: None,
        fixed: None,
        agent: None,
      },
      ..Asked::default()
    };
    let held = enqueue(&ground, &run, "voice", async |_, _| Ok(())).await.unwrap();
    let role = agency_server::agent_roles::named(&ground.db, "own-road").await.unwrap().unwrap();
    let seats = dispatch::seats_for(&ground, &held, &role).await.unwrap();
    let fell_back = seats[0].fell_back.clone();

    assert!(admitted(&ground, &held).await, "{key}: let in");

    let running = dispatch::request(&ground.db, &held.token).await.unwrap().unwrap();

    assert!(finish(&ground.db, &ground.events, &held.token, "done", false).await.unwrap());

    ((running.provider, running.model, running.effort), fell_back)
  };
  let own = ("openrouter".to_owned(), "paid".to_owned(), Some("low".to_owned()));
  let fallback = ("deepseek".to_owned(), "deepseek-flash".to_owned(), Some("high".to_owned()));

  provider_balance(&ground, "openrouter", 5.0).await;
  assert_eq!(road_of("answers").await, (own.clone(), None), "its own road answers, so it takes it");

  // A spent balance is a clear reason, read before anything goes out.
  provider_balance(&ground, "openrouter", 0.0).await;

  let (road, fell_back) = road_of("spent").await;

  assert_eq!(
    road, fallback,
    "a spent balance gives way to its fallback, the fallback's own effort with it"
  );
  assert!(
    fell_back
      .as_deref()
      .is_some_and(|why| why.contains("fallback road deepseek/deepseek-flash (fallback 1)")
        && why.contains("its road openrouter/paid cannot answer now")),
    "{fell_back:?}"
  );

  // A block an outage left is no clear reason: the run stays on its own road and waits there as it always does.
  provider_balance(&ground, "openrouter", 5.0).await;
  scratch
    .run(r#"UPDATE "role_agents" SET "road_in_use" = NULL WHERE "role" = 'own-road'"#, vec![])
    .await;
  agency_server::queue::routes::block_route(
    &ground.db,
    "openrouter::paid",
    agency_server::now_ms() + 600_000,
    "outage: a server error",
    Some("outage"),
  )
  .await
  .unwrap();
  assert_eq!(road_of("outage").await, (own.clone(), None), "an outage block gives way to no fallback");

  // A block for a refused access is a clear reason.
  agency_server::queue::routes::block_route(
    &ground.db,
    "openrouter::paid",
    agency_server::now_ms() + 600_000,
    "access: the key was refused",
    Some("access"),
  )
  .await
  .unwrap();
  assert_eq!(road_of("access").await.0, fallback, "an access block gives way to its fallback");
}

// An agent's road in use moves on only where it is spent: the next run goes out on the road it moved to though the
// first opens again, and it comes round to the first where that one is spent in turn (docs/role-agents.md, 「An
// agent's roads」).
#[tokio::test]
async fn an_agent_s_road_in_use_moves_on_only_when_it_is_spent() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let ground = seeded(scratch.db(), home.path()).await;
  declare_own_road(&scratch).await;

  openrouter_road(home.path(), &[("paid", "vendor/a-model", None)]);
  deepseek_balance(&ground, 5.0).await;
  scratch
    .run(
      r#"UPDATE "role_agents" SET "provider" = 'openrouter', "model" = 'paid', "effort" = 'low', "enabled" = 1,
           "follows_asker" = 0, "road_in_use" = NULL,
           "fallbacks" = '[{"provider":"deepseek","model":"deepseek-flash","effort":"high"}]'
         WHERE "role" = 'own-road'"#,
      vec![],
    )
    .await;

  let run = async |key: &str| {
    let asked = Asked {
      request_key: format!("in-use:{key}"),
      owner: format!("in-use:{key}"),
      wanted: Wanted {
        role: "own-road",
        path: None,
        fixed: None,
        agent: None,
      },
      ..Asked::default()
    };
    let held = enqueue(&ground, &asked, "voice", async |_, _| Ok(())).await.unwrap();

    assert!(admitted(&ground, &held).await, "{key}: let in");

    let running = dispatch::request(&ground.db, &held.token).await.unwrap().unwrap();

    assert!(finish(&ground.db, &ground.events, &held.token, "done", false).await.unwrap());

    let role = agency_server::agent_roles::named(&ground.db, "own-road").await.unwrap().unwrap();
    let in_use = role
      .agents
      .iter()
      .find_map(|agent| agent.road().map(|road| (road.provider, road.model)));

    ((running.provider, running.model), in_use)
  };
  let own = ("openrouter".to_owned(), "paid".to_owned());
  let fallback = ("deepseek".to_owned(), "deepseek-flash".to_owned());

  provider_balance(&ground, "openrouter", 5.0).await;
  assert_eq!(
    run("first").await,
    (own.clone(), Some(own.clone())),
    "its first road answers and stays in use"
  );

  provider_balance(&ground, "openrouter", 0.0).await;
  assert_eq!(
    run("spent").await,
    (fallback.clone(), Some(fallback.clone())),
    "a spent road moves the road in use to the next"
  );

  provider_balance(&ground, "openrouter", 5.0).await;
  assert_eq!(
    run("reopened").await,
    (fallback.clone(), Some(fallback.clone())),
    "the first road opening again does not take the road in use back"
  );

  deepseek_balance(&ground, 0.0).await;
  assert_eq!(
    run("round").await,
    (own.clone(), Some(own.clone())),
    "the road in use spent in turn comes round to the first"
  );
}

// A request that names its road still moves the road in use of an agent whose list holds that road on another
// login: the login in use spent, the run goes out on the next login and the mark follows it (docs/role-agents.md,
// 「An agent's roads」).
#[tokio::test(flavor = "multi_thread")]
async fn an_agent_s_road_in_use_moves_on_a_request_that_names_its_road() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let ground = seeded(scratch.db(), home.path()).await;
  declare_own_road(&scratch).await;

  let now = agency_server::now_ms() / 1000;
  let slot = |account| usage_windows::Slot {
    mode: "claude-code",
    account,
  };
  let full = usage_windows::Window {
    name: "seven_day".into(),
    utilization: 1.0,
    resets_at: Some(now + 3_600),
    duration_minutes: None,
    limit_name: None,
  };

  scratch.run(r#"DELETE FROM "claude_accounts""#, vec![]).await;

  for id in ["main", "sub"] {
    let login = home.path().join(id);

    crate::support::grounds::signed_in(&login);
    scratch
      .run(
        r#"INSERT INTO "claude_accounts"
             ("id", "name", "place", "enabled", "credential_kind", "credential_path", "added_at", "owner_account")
           VALUES ($1, $1, 1, 1, 'directory', $2, 0, $3)"#,
        vec![
          id.into(),
          login.to_string_lossy().into_owned().into(),
          crate::support::grounds::SEED_OWNER.into(),
        ],
      )
      .await;
  }

  ground.windows.replace(slot("main"), &[full], now).await.unwrap();
  scratch
    .run(
      r#"UPDATE "role_agents" SET "provider" = 'claude-code', "model" = 'claude-haiku-4-5-20251001',
           "account" = 'main', "effort" = NULL, "enabled" = 1, "owner_account" = 1, "follows_asker" = 0, "road_in_use" = NULL,
           "fallbacks" = '[{"provider":"claude-code","model":"claude-haiku-4-5-20251001","account":"sub"}]'
         WHERE "role" = 'own-road'"#,
      vec![],
    )
    .await;

  let asked = Asked {
    request_key: "named:spent".into(),
    owner: "named:spent".into(),
    account: Some("1"),
    wanted: Wanted {
      role: "own-road",
      path: None,
      fixed: Some(agency_server::order::Entry {
        account: None,
        provider: "claude-code".into(),
        model: "claude-haiku-4-5-20251001".into(),
        effort: None,
        thinking: None,
        thinking_budget: None,
        answer_tokens: None,
        advisor: None,
        subagent_model: None,
      }),
      agent: None,
    },
    ..Asked::default()
  };
  let held = enqueue(&ground, &asked, "voice", async |_, _| Ok(())).await.unwrap();

  assert!(admitted(&ground, &held).await, "let in on the next login");

  let role = agency_server::agent_roles::named(&ground.db, "own-road").await.unwrap().unwrap();
  let on = role.agents.iter().find_map(|agent| agent.road()).unwrap();

  assert_eq!(on.account.as_deref(), Some("sub"), "the road in use moved to the login that answered");
}

// A seat's own fallback road on a provider the role's order holds no entry for carries the run its slot was let in on:
// the run's road is that seat's road there, never refused for the order's want of an entry (docs/role-agents.md, 「An
// agent's roads」).
#[tokio::test]
async fn a_run_let_in_on_a_seat_s_own_fallback_road_goes_out_on_it_though_the_order_holds_none() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let ground = seeded(scratch.db(), home.path()).await;
  declare_own_road(&scratch).await;

  scratch
    .run(
      r#"UPDATE "role_agents" SET "fallbacks" = '[{"provider":"anthropic","model":"claude-sonnet-5","effort":"low"}]'
         WHERE "role" = 'own-road'"#,
      vec![],
    )
    .await;

  assert!(
    agency_server::order::row_entry(&ground.db, "own-road", "anthropic", None)
      .await
      .is_err(),
    "the role's order holds no entry there"
  );

  let entry =
    agency_server::order::road_entry(&ground.db, "own-road", "anthropic", "claude-sonnet-5", None)
      .await
      .expect("the seat's own fallback road carries the run");

  assert_eq!(
    (entry.provider.as_str(), entry.model.as_str(), entry.effort.as_deref()),
    ("anthropic", "claude-sonnet-5", Some("low"))
  );
  assert!(
    agency_server::order::road_entry(&ground.db, "own-road", "anthropic", "claude-opus-5", None)
      .await
      .is_err(),
    "a model no seat holds there is still refused"
  );
}

// A request fixed to a model no seat stands on first is let in on a seat that holds it further down its roads, as
// a job does that moved onto a fallback of another model (docs/role-agents.md, 「An agent's roads」).
#[tokio::test(flavor = "multi_thread")]
async fn a_request_on_a_model_a_seat_holds_only_as_a_fallback_is_let_in_on_that_seat() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let ground = seeded(scratch.db(), home.path()).await;

  provider_balance(&ground, "deepseek", 5.0).await;
  crate::support::rows::seats_of_no_owner(scratch.db(), "producer", &[("anthropic", "claude-sonnet-5")])
    .await;
  scratch
    .run(
      r#"UPDATE "role_agents" SET "fallbacks" = '[{"provider":"deepseek","model":"deepseek-flash"}]'
         WHERE "role" = 'producer'"#,
      vec![],
    )
    .await;

  let mut ask = asked("producer", "fallback-only");

  ask.wanted.fixed = Some(agency_server::order::Entry {
    provider: "deepseek".to_owned(),
    account: None,
    model: "deepseek-flash".to_owned(),
    effort: None,
    thinking: None,
    thinking_budget: None,
    answer_tokens: None,
    advisor: None,
    subagent_model: None,
  });

  let held = enqueue(&ground, &ask, "job", async |_, _| Ok(())).await.unwrap();

  assert!(admitted(&ground, &held).await, "the seat holds the road as a fallback");
  assert_eq!(the_seat(&ground, &held).await.as_deref(), Some("producer-01"));
}
