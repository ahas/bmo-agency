//! The provider order (docs/provider-order.md): a row's run goes out on the first provider of its own order
//! that has any quota left and can answer now, every provider it passes named with why, the quota read
//! against the window with the least left and none only where that window is full, a Claude login short of
//! full offered and a full one passed over, a balance at or below zero closing its provider to every model
//! that costs and to none its provider says costs nothing, and a road its caller fixed or the owner forced
//! walked alone — waited for, never left; a job's road chosen by the first that stands of its item's model,
//! its role's forced provider, its repository's pin and its role's order; and a road a walk left for its
//! provider's failure blocked for its kind's span and passed over by the next run while a later road can
//! answer, the work's own failure blocking nothing.

use agency_server::order::{Entry, Order, least_left, quota, window_left};
use agency_server::places::Ground;
use agency_server::repositories::Pin;
use agency_server::road::*;
use agent_session::{EngineError, Failure, Outcome, SendEnd};
use usage_windows::{KeptWindow, Reading, Slot, Window};

use crate::support::grounds::{
  SEED_OWNER, deepseek_balance, openrouter_road, provider_balance, seeded, signed_in,
};
use crate::support::scratch::Scratch;
use agency_server::control::claude_accounts::Carrying;

// Whom a test's job is taken for: the seeded owner, whose seats the tests lay down.
fn owner() -> agency_server::role_agents::Taker {
  agency_server::role_agents::Taker::of_account(Some(SEED_OWNER.to_string()))
}

// A job of the platform's own, of no account, which the seeded seats of no owner take.
fn platform() -> agency_server::role_agents::Taker {
  agency_server::role_agents::Taker::of_account(None)
}

fn entry(provider: &str, model: &str) -> Entry {
  Entry {
    account: None,
    provider: provider.into(),
    model: model.into(),
    effort: None,
    thinking: None,
    thinking_budget: None,
    answer_tokens: None,
    advisor: None,
    subagent_model: None,
  }
}

fn order(entries: &[(&str, &str)]) -> Order {
  Order {
    entries: entries.iter().map(|(provider, model)| entry(provider, model)).collect(),
    forced: None,
  }
}

// A thinking budget belongs to a provider whose program reads a cap on it, and a road that turns thinking
// off keeps its budget while the switch stands over it (docs/provider-order.md, 「Effort and thinking」).
#[test]
fn a_thinking_budget_is_named_only_on_a_program_that_reads_one() {
  let claude = harness_providers::provider("claude-code").expect("Claude Code stands");
  let mut budgeted = entry("claude-code", "claude-opus-5");
  budgeted.thinking_budget = Some(32_000);

  assert_eq!(agency_server::order::thinking_budget_refusal(claude, &budgeted), None);
  assert_eq!(budgeted.thinks(), Some(true), "a run whose thinking is capped thinks");

  // A registered model's run is Claude Code on the gateway, whose hook writes the budget into the model request.
  let mut registered = entry("registered", "example-q4");
  registered.thinking_budget = Some(32_000);

  assert_eq!(
    agency_server::order::thinking_budget_refusal(
      harness_providers::provider("registered").expect("the registry stands"),
      &registered
    ),
    None,
    "the gateway carries a registered run's thinking budget"
  );
  assert_eq!(registered.thinks(), Some(true));

  let mut codex = entry("codex", "gpt-5.6-sol");
  codex.thinking_budget = Some(32_000);

  assert!(
    agency_server::order::thinking_budget_refusal(
      harness_providers::provider("codex").expect("Codex stands"),
      &codex
    )
    .is_some_and(|why| why.contains("takes no thinking budget"))
  );

  let off = Entry {
    thinking: Some("off".into()),
    ..budgeted.clone()
  };

  assert_eq!(agency_server::order::thinking_budget_refusal(claude, &off), None);
  assert_eq!(off.thinks(), Some(false), "the switch stands over the budget");

  let zero = Entry {
    thinking_budget: Some(0),
    ..budgeted
  };

  assert!(
    agency_server::order::thinking_budget_refusal(claude, &zero)
      .is_some_and(|why| why.contains("above zero"))
  );
}

fn step(provider: &str, answer: Answer) -> Step {
  Step {
    provider: provider.into(),
    entry: entry(provider, &format!("{provider}-model")),
    answer,
  }
}

fn road(provider: &str) -> Road {
  Road {
    provider: provider.into(),
    model: format!("{provider}-model"),
    account: None,
  }
}

fn resolution(steps: Vec<Step>) -> Resolution {
  Resolution {
    row: "worker".into(),
    supervisor: false,
    steps,
    fixed: false,
    chosen_by: None,
    no_road: None,
  }
}

#[test]
fn the_first_provider_that_can_answer_carries_the_run_and_every_one_passed_says_why() {
  let walked = resolution(vec![
    step("deepseek", Answer::Cannot(Closed::plain("deepseek", "its balance is spent"))),
    step("claude-code", Answer::Can(road("claude-code"))),
    step("openrouter", Answer::Can(road("openrouter"))),
  ]);

  assert_eq!(walked.road(), Some(&road("claude-code")));
  assert_eq!(walked.taken().map(|step| step.entry.model.as_str()), Some("claude-code-model"));
  assert_eq!(
    walked.passed().iter().map(|closed| closed.reason.as_str()).collect::<Vec<_>>(),
    vec!["its balance is spent"]
  );
  assert_eq!(
    walked.head().map(|head| head.provider),
    Some("deepseek".to_owned()),
    "the order's top heads it"
  );
}

#[test]
fn an_order_none_of_whose_providers_can_answer_is_closed_with_every_reason() {
  let closed = resolution(vec![
    step("deepseek", Answer::Cannot(Closed::plain("deepseek", "its balance is spent"))),
    step(
      "claude-code",
      Answer::Cannot(Closed {
        reopens_at: Some(1_900_000_000),
        ..Closed::plain("claude-code", "its five_hour window is full")
      }),
    ),
  ]);

  assert!(closed.road().is_none());
  assert_eq!(closed.reopens_at(), Some(1_900_000_000));
  assert!(closed.sentence().contains("deepseek: its balance is spent"));
  assert!(closed.sentence().contains("claude-code: its five_hour window is full"));
}

fn kept(name: &str, used: f64, resets_at: Option<i64>) -> KeptWindow {
  KeptWindow {
    window: Window {
      name: name.into(),
      utilization: used,
      resets_at,
      duration_minutes: None,
      limit_name: None,
    },
    seen_at: 1_000,
  }
}

#[test]
fn a_provider_has_left_what_its_window_with_the_least_left_has_left() {
  let reading = Reading {
    windows: vec![kept("five_hour", 0.25, Some(5_000)), kept("seven_day", 0.9, Some(9_000))],
    fresh: std::time::Duration::from_secs(10_000),
    unread_at: None,
    credits_seen_at: None,
  };
  let (left, window, resets_at) = least_left(&reading, 1_000).unwrap();

  assert!((left - 0.1).abs() < 1e-9);
  assert_eq!(window, "seven_day");
  assert_eq!(resets_at, Some(9_000));
}

#[test]
fn a_full_window_has_nothing_left_and_one_reset_counts_for_nothing() {
  assert_eq!(window_left(1.0, Some(5_000), 1_000), Some(0.0), "full: nothing left");
  assert_eq!(window_left(1.0, Some(500), 1_000), None, "reset by now: it counts for nothing");
  assert_eq!(window_left(0.4, None, 1_000), Some(0.6));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_window_provider_has_quota_while_anything_is_left_and_none_once_its_window_is_full() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let ground = seeded(scratch.db(), home.path()).await;
  let codex = harness_providers::provider("codex").unwrap();
  let now = agency_server::now_ms() / 1000;
  // The test's machine runs no Codex reader, so a Codex reading stands for no span past the second it was
  // seen at: it is seen a minute ahead, so it still stands at whichever second the quota is read.
  let seen_at = now + 60;
  let used = |utilization: f64| {
    let ground = &ground;

    async move {
      ground
        .windows
        .replace(
          Slot {
            mode: "codex",
            account: "",
          },
          &[Window {
            name: "codex:primary".into(),
            utilization,
            resets_at: Some(now + 3_600),
            duration_minutes: None,
            limit_name: None,
          }],
          seen_at,
        )
        .await
        .unwrap();

      quota(ground, codex, None, None).await
    }
  };

  let enough = used(0.995).await;

  assert!(enough.has, "half a percent left is quota, with no share held back: {enough:?}");

  let spent = used(1.0).await;

  assert!(!spent.has, "a full window leaves no quota: {spent:?}");
  assert_eq!(spent.window.as_deref(), Some("codex:primary"));
  assert_eq!(spent.resets_at, Some(now + 3_600));
}

// A Claude login takes runs until its window is full: one with half a percent left is offered, and the same
// login read full is passed over (docs/usage-windows.md, 「What reads the windows」).
#[tokio::test(flavor = "multi_thread")]
async fn a_claude_login_short_of_full_is_offered_and_a_full_one_is_not() {
  const OPUS: &str = "claude-opus-5-5";

  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let ground = seeded(scratch.db(), home.path()).await;
  let now = agency_server::now_ms() / 1000;
  let used = |utilization: f64| {
    let ground = &ground;

    async move {
      ground
        .windows
        .replace(
          Slot {
            mode: "claude-code",
            account: "default",
          },
          &[Window {
            name: "five_hour".into(),
            utilization,
            resets_at: Some(now + 3_600),
            duration_minutes: Some(300),
            limit_name: None,
          }],
          now,
        )
        .await
        .unwrap();

      for_job(
        ground,
        None,
        None,
        Some(&pin("claude-code", OPUS)),
        &[],
        None,
        Carrying::Own(SEED_OWNER),
        &owner(),
      )
      .await
      .unwrap()
    }
  };

  let short = used(0.995).await;

  assert_eq!(
    short.road(),
    Some(&Road {
      provider: "claude-code".into(),
      model: OPUS.into(),
      account: Some("default".into()),
    }),
    "{short:?}"
  );

  let full = used(1.0).await;

  assert!(full.road().is_none(), "{full:?}");
}

// A role's list carries every road of its agents, so a job naming nothing and a run that is no job go on to a seat's
// second login while its first is at its weekly limit (docs/role-agents.md, 「An agent's roads」).
#[tokio::test(flavor = "multi_thread")]
async fn a_role_goes_on_to_its_seats_second_login_while_the_first_is_at_its_weekly_limit() {
  const OPUS: &str = "claude-opus-5-5";

  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let ground = seeded(scratch.db(), home.path()).await;
  let now = agency_server::now_ms() / 1000;
  let second = home.path().join("second-login");

  signed_in(&second);
  scratch
    .run(
      r#"INSERT INTO "claude_accounts"
           ("id", "name", "place", "enabled", "credential_kind", "credential_path", "added_at", "owner_account")
         VALUES ('second', 'claude-02', 2, 1, 'directory', $1, 0, $2)"#,
      vec![second.to_string_lossy().into_owned().into(), SEED_OWNER.into()],
    )
    .await;
  crate::support::rows::seats(scratch.db(), "worker", &[("claude-code", OPUS)]).await;

  let fallback = Entry {
    account: Some("second".into()),
    ..entry("claude-code", OPUS)
  };

  scratch
    .run(
      r#"UPDATE "role_agents" SET "account" = 'default', "fallbacks" = $1 WHERE "role" = 'worker'"#,
      vec![serde_json::to_string(&[fallback]).unwrap().into()],
    )
    .await;
  ground
    .windows
    .replace(
      Slot {
        mode: "claude-code",
        account: "default",
      },
      &[Window {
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

  let role = agency_server::agent_roles::named(scratch.db(), "worker").await.unwrap().unwrap();
  let ask = Ask::of(Row::Role("worker"), &role.line, &role.order).carrying(Carrying::Own(SEED_OWNER));
  let job = for_job(&ground, None, None, None, &[], None, Carrying::Own(SEED_OWNER), &owner())
    .await
    .unwrap();
  let own = resolve(&ground, &ask).await.unwrap();

  for walked in [job, own] {
    assert_eq!(walked.road().and_then(|road| road.account.as_deref()), Some("second"), "{walked:?}");
    assert_eq!(
      walked.closed().iter().map(|closed| closed.account.as_deref()).collect::<Vec<_>>(),
      [Some("default")],
      "{walked:?}"
    );
  }

  assert_eq!(
    agency_server::queue::routes::worker_selections(scratch.db(), None).await.unwrap(),
    [format!("claude-code::{OPUS}")],
    "a model on two logins is one selection"
  );
}

// A login's seven-day window read full until an hour from now.
async fn weekly_full(ground: &Ground, account: &str) {
  let now = agency_server::now_ms() / 1000;

  ground
    .windows
    .replace(
      Slot {
        mode: "claude-code",
        account,
      },
      &[Window {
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

// A signed-in Claude login registered under `owner`.
async fn login_of(scratch: &Scratch, home: &std::path::Path, id: &str, owner: i64) {
  let folder = home.join(format!("{id}-login"));

  signed_in(&folder);
  scratch
    .run(
      r#"INSERT INTO "claude_accounts"
           ("id", "name", "place", "enabled", "credential_kind", "credential_path", "added_at", "owner_account")
         VALUES ($1, $1, 2, 1, 'directory', $2, 0, $3)"#,
      vec![id.into(), folder.to_string_lossy().into_owned().into(), owner.into()],
    )
    .await;
}

// A role whose runs follow their asker keeps a seat's road on another login of the asker's model after the asker's
// road: only the asker's very road, its login with it, is passed over, so a job goes on to that login while the
// asker's is at its weekly limit (docs/role-agents.md, 「An agent that follows its asker」).
#[tokio::test(flavor = "multi_thread")]
async fn a_role_that_follows_its_asker_keeps_another_login_of_the_askers_model() {
  const OPUS: &str = "claude-opus-5-5";

  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let ground = seeded(scratch.db(), home.path()).await;

  login_of(&scratch, home.path(), "second", SEED_OWNER).await;
  crate::support::rows::seats(scratch.db(), "worker", &[("claude-code", OPUS)]).await;
  scratch
    .run(
      r#"UPDATE "role_agents" SET "account" = 'second', "follows_asker" = 1 WHERE "role" = 'worker'"#,
      vec![],
    )
    .await;
  crate::support::rows::supervisor(
    scratch.db(),
    "asking",
    &[
      ("provider", "claude-code".into()),
      ("model", OPUS.into()),
      ("account", "default".into()),
    ],
  )
  .await;
  weekly_full(&ground, "default").await;

  let job = for_job(&ground, None, None, None, &[], Some("asking"), Carrying::Own(SEED_OWNER), &owner())
    .await
    .unwrap();

  assert_eq!(job.road().and_then(|road| road.account.as_deref()), Some("second"), "{job:?}");
  assert_eq!(
    job.closed().iter().map(|closed| closed.account.as_deref()).collect::<Vec<_>>(),
    [Some("default")],
    "{job:?}"
  );
}

// Another owner's seat, and its open login, is no road of a job: a job naming no model, and one whose item names the
// model, walk the roads of the seats its account may take alone and wait while those are at their limit; a walk of
// the role's whole list finds that login closed to the run, as its start would refuse it (docs/role-agents.md,
// 「Which agent a run takes」; docs/supply.md, 「Who owns a login」).
#[tokio::test(flavor = "multi_thread")]
async fn a_job_walks_no_other_owners_open_login() {
  const OPUS: &str = "claude-opus-5-5";
  const OTHER: i64 = SEED_OWNER + 1;

  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let ground = seeded(scratch.db(), home.path()).await;

  login_of(&scratch, home.path(), "theirs", OTHER).await;
  crate::support::rows::seats(scratch.db(), "worker", &[("claude-code", OPUS), ("claude-code", OPUS)])
    .await;
  // The other owner's seat stands first in the role's list.
  scratch
    .run(
      r#"UPDATE "role_agents" SET "owner_account" = $1, "account" = 'theirs' WHERE "name" = 'worker-01'"#,
      vec![OTHER.into()],
    )
    .await;
  scratch
    .run(r#"UPDATE "role_agents" SET "account" = 'default' WHERE "name" = 'worker-02'"#, vec![])
    .await;
  weekly_full(&ground, "default").await;

  let role = agency_server::agent_roles::named(scratch.db(), "worker").await.unwrap().unwrap();

  assert_eq!(
    role.order.entries.iter().map(|entry| entry.account.as_deref()).collect::<Vec<_>>(),
    [Some("theirs"), Some("default")],
    "the role's list holds both owners' roads"
  );
  assert_eq!(
    role
      .order_for(&owner())
      .entries
      .iter()
      .map(|entry| entry.account.as_deref())
      .collect::<Vec<_>>(),
    [Some("default")]
  );

  let unnamed = for_job(&ground, None, None, None, &[], None, Carrying::Own(SEED_OWNER), &owner())
    .await
    .unwrap();
  let item = pin("claude-code", OPUS);
  let named = for_job(&ground, None, None, Some(&item), &[], None, Carrying::Own(SEED_OWNER), &owner())
    .await
    .unwrap();

  for job in [&unnamed, &named] {
    assert!(job.road().is_none(), "the job waits for its own login: {job:?}");
    assert_eq!(
      job.steps.iter().map(|step| step.entry.account.as_deref()).collect::<Vec<_>>(),
      [Some("default")],
      "{job:?}"
    );
  }

  let whole = resolve(
    &ground,
    &Ask::of(Row::Role("worker"), &role.line, &role.order).carrying(Carrying::Own(SEED_OWNER)),
  )
  .await
  .unwrap();

  assert!(whole.road().is_none(), "{whole:?}");
  assert!(
    whole.closed().iter().any(|closed| closed.account.as_deref() == Some("theirs")
      && closed.reason.contains("belongs to neither whom the run is for")),
    "{whole:?}"
  );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_balance_at_zero_closes_its_provider_and_a_balance_topped_up_reopens_it() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let ground = seeded(scratch.db(), home.path()).await;
  let walked = order(&[("deepseek", "deepseek-flash")]);
  let ask = Ask::of(Row::Role("worker"), "worker", &walked);

  deepseek_balance(&ground, 0.0).await;

  let spent = resolve(&ground, &ask).await.unwrap();

  assert!(spent.road().is_none(), "{spent:?}");
  assert!(spent.closed()[0].reason.contains("balance is spent"), "{spent:?}");

  deepseek_balance(&ground, 5.0).await;

  let topped = resolve(&ground, &ask).await.unwrap();

  assert_eq!(topped.road().map(|road| road.provider.as_str()), Some("deepseek"), "{topped:?}");
  assert_eq!(topped.road().map(|road| road.model.as_str()), Some("deepseek-flash"));
}

// Where a worker's run on one OpenRouter member goes out now.
async fn on_openrouter(ground: &Ground, model: &str) -> Resolution {
  let walked = order(&[("openrouter", model)]);

  resolve(ground, &Ask::of(Row::Role("worker"), "worker", &walked)).await.unwrap()
}

#[tokio::test(flavor = "multi_thread")]
async fn a_spent_balance_closes_only_the_members_that_cost_and_a_balance_left_closes_none() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let ground = seeded(scratch.db(), home.path()).await;
  let openrouter = harness_providers::provider("openrouter").unwrap();
  let costing = ["paid", "paid-though-named-free"];
  let free = ["free-by-field", "free-by-suffix"];

  openrouter_road(
    home.path(),
    &[
      ("paid", "vendor/a-model", None),
      ("paid-though-named-free", "vendor/a-model:free", Some(false)),
      ("free-by-field", "vendor/a-model", Some(true)),
      ("free-by-suffix", "vendor/a-model:free", None),
    ],
  );
  provider_balance(&ground, "openrouter", -0.5).await;

  for model in costing {
    let spent = on_openrouter(&ground, model).await;

    assert!(spent.road().is_none(), "{model}: {spent:?}");
    assert_eq!(spent.closed()[0].reason, "its balance is spent (-0.5 USD left)", "{model}");
    assert_eq!(
      spent.command(),
      Some(("openrouter", "buy OpenRouter credits at https://openrouter.ai/settings/credits"))
    );
  }

  for model in free {
    let going = on_openrouter(&ground, model).await;

    assert_eq!(going.road().map(|road| road.model.as_str()), Some(model), "{going:?}");
  }

  // The provider as a whole, naming no model, has no quota on a spent balance; a free member has.
  assert!(!quota(&ground, openrouter, None, None).await.has);
  assert!(quota(&ground, openrouter, None, Some("free-by-suffix")).await.has);
  assert!(!quota(&ground, openrouter, None, Some("paid")).await.has);

  provider_balance(&ground, "openrouter", 5.0).await;

  for model in costing.into_iter().chain(free) {
    let going = on_openrouter(&ground, model).await;

    assert_eq!(going.road().map(|road| road.model.as_str()), Some(model), "{going:?}");
  }
}

#[tokio::test(flavor = "multi_thread")]
async fn the_seeded_worker_role_goes_out_on_deepseeks_flash_model_first() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let ground = seeded(scratch.db(), home.path()).await;

  deepseek_balance(&ground, 5.0).await;

  let resolution = for_job(&ground, None, None, None, &[], None, Carrying::Own(SEED_OWNER), &platform())
    .await
    .unwrap();

  assert_eq!(resolution.row, "worker");
  assert_eq!(
    resolution.road().map(|road| road.model.as_str()),
    Some("deepseek-flash"),
    "{resolution:?}"
  );
}

// A job of a role whose switched-on agents all name no road follows the supervisor that asks it, and one no
// supervisor asks has no road, which its start refuses. A role with no agent switched on is closed and waits
// (docs/role-agents.md, 「Which agent a run takes」; docs/repositories.md, 「A job」).
#[tokio::test(flavor = "multi_thread")]
async fn a_job_of_a_role_whose_agents_name_no_road_follows_the_supervisor_that_asks_it_or_is_refused() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let ground = seeded(scratch.db(), home.path()).await;

  deepseek_balance(&ground, 5.0).await;
  crate::support::rows::seats(scratch.db(), "worker", &[("deepseek", "deepseek-flash")]).await;
  scratch
    .run(
      r#"UPDATE "role_agents" SET "provider" = NULL, "model" = NULL WHERE "role" = 'worker'"#,
      vec![],
    )
    .await;
  crate::support::rows::supervisor(
    scratch.db(),
    "asking",
    &[
      ("provider", "deepseek".into()),
      ("model", "deepseek-flash".into()),
      ("effort", "high".into()),
    ],
  )
  .await;

  let asked = for_job(&ground, None, None, None, &[], Some("asking"), Carrying::Own(SEED_OWNER), &owner())
    .await
    .unwrap();

  assert_eq!(taken(&asked), Some(("deepseek".to_owned(), "deepseek-flash".to_owned())), "{asked:?}");
  assert_eq!(asked.chosen_by, Some(ChosenBy::Order));
  assert_eq!(asked.no_road, None);

  // The asking supervisor's provider cannot answer now: the job walks that road and waits for it, and its
  // start refuses it for nothing, the sentence kept for what it describes.
  deepseek_balance(&ground, 0.0).await;

  let waiting =
    for_job(&ground, None, None, None, &[], Some("asking"), Carrying::Own(SEED_OWNER), &owner())
      .await
      .unwrap();

  assert!(waiting.road().is_none(), "{waiting:?}");
  assert_eq!(waiting.no_road, None, "a provider that cannot answer now is waited for, not refused");
  assert_eq!(waiting.steps.len(), 1, "the asking supervisor's road alone is walked: {waiting:?}");
  assert!(
    waiting
      .closed()
      .iter()
      .any(|closed| closed.provider == "deepseek" && closed.reason.contains("balance is spent")),
    "{waiting:?}"
  );

  deepseek_balance(&ground, 5.0).await;

  let unasked = for_job(&ground, None, None, None, &[], None, Carrying::Own(SEED_OWNER), &owner())
    .await
    .unwrap();

  assert!(unasked.road().is_none(), "{unasked:?}");

  let why = unasked.no_road.clone().expect("the sentence its start refuses it with");

  assert!(why.contains("switched-on agents are on no road"), "{why}");
  assert!(why.contains("no supervisor asked this job"), "{why}");

  // A supervisor the store does not hold asked it: it has no road to follow either.
  let stranger =
    for_job(&ground, None, None, None, &[], Some("nobody"), Carrying::Own(SEED_OWNER), &owner())
      .await
      .unwrap();

  assert!(stranger.road().is_none(), "{stranger:?}");
  assert!(stranger.no_road.is_some());

  // A role with no agent switched on is closed: it waits for one, and its start refuses it for nothing.
  crate::support::rows::seats(scratch.db(), "worker", &[]).await;

  let closed = for_job(&ground, None, None, None, &[], Some("asking"), Carrying::Own(SEED_OWNER), &owner())
    .await
    .unwrap();

  assert!(closed.road().is_none(), "{closed:?}");
  assert_eq!(closed.no_road, None, "a closed role waits for an agent");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_repositorys_pinned_model_is_walked_alone_and_its_work_waits_rather_than_falling_back() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let ground = seeded(scratch.db(), home.path()).await;

  deepseek_balance(&ground, 5.0).await;
  scratch
    .run(
      r#"INSERT INTO "repositories" ("name", "path", "pinned_provider", "pinned_model", "created_at", "updated_at")
         VALUES ('pinned', '/checkouts/pinned', 'registered', 'no-such-registration', 0, 0)"#,
      vec![],
    )
    .await;

  let pinned =
    for_job(&ground, None, Some("pinned"), None, &[], None, Carrying::Own(SEED_OWNER), &platform())
      .await
      .unwrap();

  assert!(pinned.fixed);
  assert_eq!(pinned.steps.len(), 1, "the pin alone is walked: {pinned:?}");
  assert!(
    pinned.road().is_none(),
    "the role's order could answer, and the pin's work waits all the same"
  );

  let unpinned = for_job(&ground, None, None, None, &[], None, Carrying::Own(SEED_OWNER), &platform())
    .await
    .unwrap();

  assert_eq!(unpinned.road().map(|road| road.provider.as_str()), Some("deepseek"));
}

fn pin(provider: &str, model: &str) -> Pin {
  Pin {
    provider: provider.into(),
    model: model.into(),
  }
}

// The worker role's forced provider set, or cleared where none is given.
// The worker's agents laid down on one road, the only road its runs then go out on.
async fn seat_worker(scratch: &Scratch, road: (&str, &str)) {
  crate::support::rows::seats(scratch.db(), "worker", &[road, road, road]).await;
}

fn taken(resolution: &Resolution) -> Option<(String, String)> {
  resolution.road().map(|road| (road.provider.clone(), road.model.clone()))
}

#[tokio::test(flavor = "multi_thread")]
async fn a_job_goes_out_on_its_item_s_model_then_the_pin_then_its_role_s_agents_road() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let ground = seeded(scratch.db(), home.path()).await;
  let deepseek = |model: &str| Some(("deepseek".to_owned(), model.to_owned()));

  deepseek_balance(&ground, 5.0).await;
  scratch
    .run(
      r#"INSERT INTO "repositories" ("name", "path", "pinned_provider", "pinned_model", "created_at", "updated_at")
         VALUES ('pinned', '/checkouts/pinned', 'deepseek', 'pinned-model', 0, 0)"#,
      vec![],
    )
    .await;

  let order = for_job(&ground, None, None, None, &[], None, Carrying::Own(SEED_OWNER), &platform())
    .await
    .unwrap();

  assert_eq!((taken(&order), order.chosen_by), (deepseek("deepseek-flash"), Some(ChosenBy::Order)));

  let pinned =
    for_job(&ground, None, Some("pinned"), None, &[], None, Carrying::Own(SEED_OWNER), &platform())
      .await
      .unwrap();

  assert_eq!((taken(&pinned), pinned.chosen_by), (deepseek("pinned-model"), Some(ChosenBy::Pin)));

  // The role's agents moved to another road: a job that names nothing goes out on it, and the pin still
  // stands over it.
  seat_worker(&scratch, ("deepseek", "seated-model")).await;

  let seated = for_job(&ground, None, None, None, &[], None, Carrying::Own(SEED_OWNER), &owner())
    .await
    .unwrap();

  assert_eq!((taken(&seated), seated.chosen_by), (deepseek("seated-model"), Some(ChosenBy::Order)));
  assert_eq!(seated.steps.len(), 1, "the agents' one road alone is walked: {seated:?}");

  let pinned = for_job(&ground, None, Some("pinned"), None, &[], None, Carrying::Own(SEED_OWNER), &owner())
    .await
    .unwrap();

  assert_eq!((taken(&pinned), pinned.chosen_by), (deepseek("pinned-model"), Some(ChosenBy::Pin)));

  // The item's model stands over the pin.
  let item = pin("deepseek", "item-model");
  let named = for_job(
    &ground,
    None,
    Some("pinned"),
    Some(&item),
    &[],
    None,
    Carrying::Own(SEED_OWNER),
    &owner(),
  )
  .await
  .unwrap();

  assert_eq!((taken(&named), named.chosen_by), (deepseek("item-model"), Some(ChosenBy::Item)));
}

#[tokio::test(flavor = "multi_thread")]
async fn an_agents_road_or_an_item_s_model_that_cannot_answer_waits_and_never_falls_back() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let ground = seeded(scratch.db(), home.path()).await;

  deepseek_balance(&ground, 5.0).await;

  // The item names a registration whose engine is not there: the order could answer, and the job waits.
  let item = pin("registered", "no-such-registration");
  let named = for_job(&ground, None, None, Some(&item), &[], None, Carrying::Own(SEED_OWNER), &owner())
    .await
    .unwrap();

  assert!(named.road().is_none(), "{named:?}");
  assert_eq!(named.steps.len(), 1, "the item's model alone is walked: {named:?}");
  assert_eq!(named.chosen_by, Some(ChosenBy::Item));
  assert!(!named.sentence().is_empty());

  // The role's agents stand on a provider whose balance is spent: the role's runs wait for it.
  seat_worker(&scratch, ("deepseek", "seated-model")).await;
  deepseek_balance(&ground, 0.0).await;

  let spent = for_job(&ground, None, None, None, &[], None, Carrying::Own(SEED_OWNER), &owner())
    .await
    .unwrap();

  assert!(spent.road().is_none(), "{spent:?}");
  assert_eq!(spent.steps.len(), 1, "the agents' one road alone is walked: {spent:?}");
  assert!(spent.sentence().contains("balance is spent"), "{}", spent.sentence());

  // A run of the role that is no job waits for it alike.
  let role = agency_server::agent_roles::named(scratch.db(), "worker").await.unwrap().unwrap();
  let own = resolve(&ground, &Ask::of(Row::Role("worker"), &role.line, &role.order)).await.unwrap();

  assert!(own.road().is_none(), "{own:?}");
  assert_eq!(own.steps.len(), 1);
}

// A supervisor's send goes out on its one road while that road can answer, and on nothing at all once it
// cannot: no other provider of the deployment is tried in its place (docs/provider-order.md, 「Whether a road can
// answer」).
#[tokio::test(flavor = "multi_thread")]
async fn a_supervisor_s_send_goes_out_on_its_one_road_and_on_no_other_once_it_cannot_answer() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let ground = seeded(scratch.db(), home.path()).await;

  deepseek_balance(&ground, 5.0).await;
  crate::support::rows::supervisor(
    scratch.db(),
    "one-road",
    &[("provider", "deepseek".into()), ("model", "deepseek-flash".into())],
  )
  .await;

  let supervisor = agency_server::supervisors::named(scratch.db(), "one-road").await.unwrap().unwrap();
  let order = supervisor.order();

  assert_eq!(order.entries.len(), 1, "{order:?}");
  assert_eq!(order.forced, None);

  let ask = Ask::of(Row::Supervisor("one-road"), "chat", &order);
  let send = resolve(&ground, &ask).await.unwrap();

  assert_eq!(taken(&send), Some(("deepseek".to_owned(), "deepseek-flash".to_owned())), "{send:?}");

  // Its balance spent, the road cannot answer, and nothing stands in: the send has no road, only the reason.
  deepseek_balance(&ground, 0.0).await;

  let closed = resolve(&ground, &ask).await.unwrap();

  assert!(closed.road().is_none(), "{closed:?}");
  assert_eq!(closed.open().count(), 0, "{closed:?}");
  assert_eq!(closed.steps.len(), 1, "only its own road was judged: {closed:?}");
  assert!(closed.sentence().contains("balance is spent"), "{}", closed.sentence());
}

const BUSY: &str =
  "API Error: 503 litellm.ServiceUnavailableError: DeepseekException - Service is too busy.";

#[test]
fn a_failure_s_kind_says_how_long_the_road_it_left_is_blocked_and_the_work_s_own_blocks_nothing() {
  assert_eq!(BlockKind::of_words(BUSY), Some(BlockKind::Outage));
  assert_eq!(BlockKind::of_words("connect ECONNREFUSED 127.0.0.1:18030"), Some(BlockKind::Outage));
  assert_eq!(BlockKind::of_words("API Error: 401 invalid api key"), Some(BlockKind::Access));
  assert_eq!(
    BlockKind::of_words("API Error: Request rejected (429) · too many requests"),
    Some(BlockKind::Limit { resets_at: None })
  );
  assert_eq!(BlockKind::of_words("API Error: 400 the prompt is too long"), None);

  let now = 1_000_000_000;

  assert_eq!(BlockKind::Outage.until(now), now + 60_000);
  assert_eq!(BlockKind::Access.until(now), now + 300_000);
  // A balance refused as spent stands until its owner can have topped it up.
  assert_eq!(BlockKind::of_words("Credit balance is too low"), Some(BlockKind::Access));
  assert_eq!(BlockKind::Access.until_for("Credit balance is too low", now), now + 21_600_000);
  assert_eq!(BlockKind::Access.until_for("API Error: 401 invalid api key", now), now + 300_000);
  assert_eq!(BlockKind::Limit { resets_at: None }.until(now), now + 900_000);
  assert_eq!(
    BlockKind::Limit {
      resets_at: Some(2_000_000)
    }
    .until(now),
    2_000_000_000,
    "until its reset"
  );
}

// A card service refusing a run while another model's pin holds its card, as the CLI reports the gateway's 503:
// the body in the gateway's printed form, naming the seconds before it can answer again.
const REFUSED_FOR_AN_HOUR: &str = "API Error: 503 litellm.ServiceUnavailableError: ServiceUnavailableError: \
  OpenAIException - Error code: 503 - {'error': 'node_exclusive_infeasible', 'why': 'the card is held by a pin', \
  'retry_after_s': 3600, 'pins': [{'model': 'other', 'until': '21:57'}]}. Received Model Group=a-registration";

#[test]
fn a_server_error_naming_when_it_can_answer_again_blocks_its_road_until_then() {
  let now = 1_000_000_000;

  assert_eq!(BlockKind::of_words(REFUSED_FOR_AN_HOUR), Some(BlockKind::RetryAfter { seconds: 3600 }));
  assert_eq!(BlockKind::RetryAfter { seconds: 3600 }.until(now), now + 3_600_000);
  assert_eq!(
    BlockKind::of_words(r#"API Error: 503 {"error":"busy","retry_after_s":120}"#),
    Some(BlockKind::RetryAfter { seconds: 120 }),
    "in JSON's quoting too"
  );
  assert_eq!(
    BlockKind::RetryAfter {
      seconds: 10_000_000
    }
    .until(now),
    now + 21_600_000,
    "held to the policy's most"
  );
  assert_eq!(BlockKind::RetryAfter { seconds: 60 }.word(), "retry-after");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_road_refused_until_a_named_moment_cannot_answer_any_walk_until_then() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let ground = seeded(scratch.db(), home.path()).await;
  let order = walking(&scratch, &home.path().join("data")).await;
  let ask = Ask::of(Row::Role("walker"), "chat", &order);

  deepseek_balance(&ground, 5.0).await;

  let first = resolve(&ground, &ask).await.unwrap();
  let head = first.road().cloned().unwrap();
  let registration = first.open().nth(1).cloned().unwrap();

  assert_eq!(
    leave(&ground, &head, REFUSED_FOR_AN_HOUR).await,
    Some(BlockKind::RetryAfter { seconds: 3600 })
  );

  let blocks = agency_server::queue::routes::kept_blocks(scratch.db()).await.unwrap();
  let block = blocks.iter().find(|block| block.selection == "deepseek::deepseek-flash").unwrap();
  let now = agency_server::now_ms();

  assert!(block.until > now + 3_590_000 && block.until <= now + 3_600_000, "{block:?}");

  // The head cannot answer until the moment its provider named, said with that moment.
  let next = resolve(&ground, &ask).await.unwrap();
  let closed = next.closed();

  assert_eq!(taken(&next), Some(("registered".to_owned(), "a-registration".to_owned())), "{next:?}");
  assert_eq!(closed.len(), 1, "{closed:?}");
  assert!(closed[0].reason.contains("cannot serve until"), "{}", closed[0].reason);
  assert_eq!(closed[0].reopens_at, Some(block.until.div_euclid(1000)));
  assert!(!next.clear(), "nothing stands in for it: {next:?}");

  // Walked alone it cannot answer either.
  let forced = Order {
    forced: Some(Pin {
      provider: "deepseek".into(),
      model: "deepseek-flash".into(),
    }),
    ..order.clone()
  };

  assert_eq!(
    taken(&resolve(&ground, &Ask::of(Row::Role("walker"), "chat", &forced)).await.unwrap()),
    None
  );

  // Every road refused so, nothing goes out: unlike an outage's block, the walk waits.
  leave(&ground, &registration, REFUSED_FOR_AN_HOUR).await;

  let closed_all = resolve(&ground, &ask).await.unwrap();

  assert_eq!(taken(&closed_all), None, "{closed_all:?}");
  assert_eq!(closed_all.reopens_at(), Some(block.until.div_euclid(1000)));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_run_answering_on_one_walk_of_a_role_never_tells_another_walk_of_it_back() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let ground = seeded(scratch.db(), home.path()).await;
  let mut told = ground.events.subscribe_wire(Some(vec!["road.changed".into()]));
  let mut facts = move || std::iter::from_fn(|| told.ready()).map(|named| named.body).collect::<Vec<_>>();
  // One job of the role walks the one road its item names, whose model fails; another walks the role's order.
  let pinned_closed =
    resolution(vec![step("registered", Answer::Cannot(Closed::plain("registered", "it answered 502")))]);
  let pinned_open = resolution(vec![step("registered", Answer::Can(road("registered")))]);
  let ordered = resolution(vec![step("claude-code", Answer::Can(road("claude-code")))]);

  assert_ne!(pinned_closed.kept_key(), ordered.kept_key(), "each walk keeps its own road");

  went(&ground, &pinned_closed, None, &[]).await;

  let closed = facts();

  assert_eq!(closed.len(), 1, "{closed:?}");
  assert_eq!(closed[0]["fact"], "road-closed");
  assert_eq!(closed[0]["role"], "worker");
  assert_eq!(closed[0]["head"]["model"], "registered-model", "the closing names the walk it is of");

  // The other walk's runs go out and answer, again and again, while the failing model stays closed.
  for _ in 0..3 {
    went(&ground, &ordered, Some(&road("claude-code")), &[]).await;
    answered(&ground, &ordered, &road("claude-code")).await;
    went(&ground, &pinned_closed, None, &[]).await;
  }

  assert_eq!(facts(), Vec::<serde_json::Value>::new(), "nothing changed, so nothing is told");

  // The failing model's own run answers: that walk is back, told once.
  went(&ground, &pinned_open, Some(&road("registered")), &[]).await;
  answered(&ground, &pinned_open, &road("registered")).await;
  answered(&ground, &pinned_open, &road("registered")).await;

  let back = facts();

  assert_eq!(back.len(), 1, "{back:?}");
  assert_eq!(back[0]["fact"], "road-returned");
  assert_eq!(back[0]["to"]["model"], "registered-model");
}

#[test]
fn a_road_back_on_the_head_of_its_walk_is_told_once_a_run_there_answered_and_not_as_it_goes_out() {
  let head = road("deepseek");
  let back = resolution(vec![
    step("deepseek", Answer::Can(head.clone())),
    step("openrouter", Answer::Can(road("openrouter"))),
  ]);
  let moved = Kept::Moved {
    road: road("openrouter"),
  };

  assert_eq!(
    fact(Some(&Kept::Closed), &back, Some(&head), &[], false),
    (None, Some(Kept::Closed)),
    "going out tells nothing and keeps the road closed"
  );
  assert_eq!(fact(Some(&moved), &back, Some(&head), &[], false), (None, Some(moved.clone())));
  assert_eq!(
    fact(Some(&Kept::Closed), &back, Some(&head), &[], true),
    (
      Some(Fact::Returned {
        from: None,
        to: head.clone()
      }),
      None
    )
  );
  assert_eq!(
    fact(Some(&moved), &back, Some(&head), &[], true),
    (
      Some(Fact::Returned {
        from: Some(road("openrouter")),
        to: head.clone()
      }),
      None
    )
  );
  assert_eq!(fact(None, &back, Some(&head), &[], true), (None, None), "a road never left is no fact");
}

// The roads a role's run may take among its agents, DeepSeek's first and the registry's after it, on a
// registration with an address.
async fn walking(scratch: &Scratch, data: &std::path::Path) -> Order {
  use agency_server::control::registry::change;

  let save = serde_json::json!({
    "action": "save", "name": "a-registration", "model": "m", "contextTokens": 32_768, "answerTokens": 4_096,
  });
  let address = serde_json::json!({
    "action": "set-address", "name": "a-registration", "node": "alpha",
    "url": "http://[::1]:9/v1/chat/completions", "key": null,
  });

  change(scratch.db(), data, &save).await.unwrap().unwrap();
  change(scratch.db(), data, &address).await.unwrap().unwrap();

  Order::of_row(
    r#"[{"provider":"deepseek","model":"deepseek-flash"},{"provider":"registered","model":"a-registration"}]"#,
  )
}

#[tokio::test(flavor = "multi_thread")]
async fn a_road_a_walk_left_on_a_503_is_passed_over_by_the_next_run_and_the_work_s_own_error_blocks_nothing()
 {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let ground = seeded(scratch.db(), home.path()).await;
  let order = walking(&scratch, &home.path().join("data")).await;
  let ask = Ask::of(Row::Role("walker"), "chat", &order);
  let deepseek = || Some(("deepseek".to_owned(), "deepseek-flash".to_owned()));
  let registered = || Some(("registered".to_owned(), "a-registration".to_owned()));

  deepseek_balance(&ground, 5.0).await;

  let first = resolve(&ground, &ask).await.unwrap();
  let left = first.road().cloned().unwrap();

  assert_eq!(taken(&first), deepseek(), "{first:?}");
  assert_eq!(first.open().count(), 2, "both roads answer now: {first:?}");

  // A request refused for its shape is the work's own: no block, and the next run takes the same road.
  assert_eq!(leave(&ground, &left, "API Error: 400 the prompt is too long").await, None);
  assert_eq!(taken(&resolve(&ground, &ask).await.unwrap()), deepseek());

  // The walk leaves DeepSeek on a 503: its road is blocked for an outage's minute, and the next run passes it
  // over with the block's reason.
  assert_eq!(leave(&ground, &left, BUSY).await, Some(BlockKind::Outage));

  let next = resolve(&ground, &ask).await.unwrap();

  assert_eq!(taken(&next), registered(), "{next:?}");

  let passed = next.passed();

  assert_eq!(passed.len(), 1, "{passed:?}");
  assert_eq!(passed[0].provider, "deepseek");
  assert!(passed[0].reason.contains("passed over until"), "{}", passed[0].reason);
  assert!(passed[0].reason.contains("outage: API Error: 503"), "{}", passed[0].reason);

  let blocks = agency_server::queue::routes::kept_blocks(scratch.db()).await.unwrap();
  let block = blocks.iter().find(|block| block.selection == "deepseek::deepseek-flash").unwrap();
  let now = agency_server::now_ms();

  assert!(block.until > now + 50_000 && block.until <= now + 60_000, "{block:?}");

  // A forced provider is walked alone and never passed over for a block.
  let forced = Order {
    forced: Some(Pin {
      provider: "deepseek".into(),
      model: "deepseek-flash".into(),
    }),
    ..order.clone()
  };
  let alone = resolve(&ground, &Ask::of(Row::Role("walker"), "chat", &forced)).await.unwrap();

  assert_eq!(taken(&alone), deepseek(), "{alone:?}");

  // Every road that can answer blocked: a block is no reason a provider cannot answer, so the run goes out on
  // the first of them rather than waiting.
  leave(&ground, next.road().unwrap(), BUSY).await;

  let all_blocked = resolve(&ground, &ask).await.unwrap();

  assert_eq!(taken(&all_blocked), deepseek(), "{all_blocked:?}");
  assert!(all_blocked.passed().is_empty(), "{all_blocked:?}");

  // The block opened, the order's head carries the next run again.
  agency_server::queue::routes::clear_block_by_id(scratch.db(), block.id).await.unwrap();
  assert_eq!(taken(&resolve(&ground, &ask).await.unwrap()), deepseek());
}

// A run that meets the CLI's own words for one model's limit on every login it is handed.
struct ModelLimited;

impl agency_server::job_run::claude::renewal::Renewing for ModelLimited {}

impl agency_server::job_run::claude::walk::Attempt<()> for ModelLimited {
  async fn attempt(
    &mut self,
    _account: Option<agency_server::control::claude_accounts::Account>,
  ) -> Result<(), agency_server::job_run::claude::failure::Failure> {
    Err(agency_server::job_run::claude::failure::of_errored(
      "You've reached your Fable limit. Run /usage-credits to continue or switch models with /model.",
      None,
      "job-worker",
    ))
  }
}

// One model's limit met on the deployment's one login rests that model there and nothing else: a job on
// another model of the same login still goes out on it, while a job on the model that rests waits, its
// reason naming the login, the model and until when. The login's own window has room, so the login never
// rests.
#[tokio::test(flavor = "multi_thread")]
async fn one_model_s_limit_leaves_the_login_s_other_models_running() {
  use agency_server::job_run::claude::failure::Failure;
  use agency_server::job_run::claude::walk::{Walking, on_accounts};

  const FABLE: &str = "claude-fable-5-2";
  const OPUS: &str = "claude-opus-5-5";

  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let ground = seeded(scratch.db(), home.path()).await;
  let now = agency_server::now_ms() / 1000;
  let resets = now + 2 * 3_600;

  // The login has about 15% of its own window left.
  ground
    .windows
    .replace(
      Slot {
        mode: "claude-code",
        account: "default",
      },
      &[Window {
        name: "five_hour".into(),
        utilization: 0.85,
        resets_at: Some(resets),
        duration_minutes: Some(300),
        limit_name: None,
      }],
      now,
    )
    .await
    .unwrap();

  let walking = Walking {
    accounts: Default::default(),
    ground: &ground,
    model: FABLE,
  };
  let walked = on_accounts(&walking, "job-worker", Some(SEED_OWNER), &mut ModelLimited).await;

  assert!(
    matches!(&walked, Err(Failure::Limit { model: Some(model), account: Some(on), resets_at: Some(at), .. })
      if model == FABLE && on == "default" && *at == resets),
    "{walked:?}"
  );

  let rests: i64 = scratch
    .count(r#"SELECT COUNT(*) FROM "settings" WHERE "key" LIKE 'rest_until%'"#, vec![])
    .await;

  assert_eq!(rests, 0, "the login itself never rests for one model's limit");

  let opus = for_job(
    &ground,
    None,
    None,
    Some(&pin("claude-code", OPUS)),
    &[],
    None,
    Carrying::Own(SEED_OWNER),
    &owner(),
  )
  .await
  .unwrap();

  assert_eq!(
    opus.road(),
    Some(&Road {
      provider: "claude-code".into(),
      model: OPUS.into(),
      account: Some("default".into()),
    }),
    "{opus:?}"
  );

  let fable = for_job(
    &ground,
    None,
    None,
    Some(&pin("claude-code", FABLE)),
    &[],
    None,
    Carrying::Own(SEED_OWNER),
    &owner(),
  )
  .await
  .unwrap();

  assert!(fable.road().is_none(), "{fable:?}");
  assert!(
    fable.sentence().contains(&format!("is at its {FABLE} limit until")),
    "{}",
    fable.sentence()
  );
}

/// a road that moved only its advisor has not moved, and one that moved its effort has
#[test]
fn a_road_that_moved_only_its_advisor_has_not_moved() {
  let held = entry("claude-code", "claude-sonnet-5");
  let advised = Entry {
    advisor: Some("opus".to_owned()),
    ..held.clone()
  };
  let harder = Entry {
    effort: Some("high".to_owned()),
    ..held.clone()
  };

  let delegating = Entry {
    subagent_model: Some("haiku".to_owned()),
    ..held.clone()
  };

  assert!(!advised.moved_from(&held));
  assert!(!delegating.moved_from(&held), "nor has one that moved only its subagent model");
  assert!(harder.moved_from(&held));
  assert_eq!(advised.advisor_taken().as_deref(), Some("opus"));
  assert_eq!(
    Entry {
      advisor: Some("claude-opus-5-5".to_owned()),
      ..entry("anthropic", "claude-sonnet-5-5")
    }
    .advisor_taken()
    .as_deref(),
    Some("claude-opus-5-5")
  );
  assert_eq!(
    Entry {
      advisor: Some("opus".to_owned()),
      ..entry("deepseek", "deepseek-flash")
    }
    .advisor_taken(),
    None,
    "a provider that takes no advisor carries none"
  );
}

// A road on Claude Code named on one account (docs/provider-order.md, 「A row's roads, in their order」).
fn on_account(account: &str) -> Entry {
  Entry {
    account: Some(account.to_owned()),
    ..entry("claude-code", "claude-opus-5-5")
  }
}

#[test]
fn a_list_of_logins_and_keys_of_one_provider_and_model_is_walked_in_its_own_order() {
  use agency_server::order::walked_on;

  // A subscription, a key, another subscription, another key: one run walks them in the list's order.
  let roads = [on_account("login-1"), on_account("key-1"), on_account("login-2"), on_account("key-2")];

  assert_eq!(
    walked_on(&roads, "claude-code", "claude-opus-5-5"),
    ["login-1", "key-1", "login-2", "key-2"]
  );

  // A road of another provider between them ends the walk there; what follows it is the next run's.
  let parted = [on_account("login-1"), entry("deepseek", "deepseek-flash"), on_account("key-1")];

  assert_eq!(walked_on(&parted, "claude-code", "claude-opus-5-5"), ["login-1"]);

  // A road on another effort is no road of the same walk.
  let harder = Entry {
    effort: Some("high".to_owned()),
    ..on_account("key-1")
  };

  assert_eq!(
    walked_on(&[on_account("login-1"), harder], "claude-code", "claude-opus-5-5"),
    ["login-1"]
  );

  // A road naming no account leaves the accounts to its supply.
  assert!(
    walked_on(&[entry("claude-code", "claude-opus-5-5")], "claude-code", "claude-opus-5-5").is_empty()
  );
}

#[test]
fn a_run_walks_the_open_accounts_of_the_roads_from_the_one_it_goes_out_on() {
  let can = |account: &str| Step {
    provider: "claude-code".to_owned(),
    entry: on_account(account),
    answer: Answer::Can(Road {
      provider: "claude-code".to_owned(),
      model: "claude-opus-5-5".to_owned(),
      account: Some(account.to_owned()),
    }),
  };
  let closed = |account: &str| Step {
    provider: "claude-code".to_owned(),
    entry: on_account(account),
    answer: Answer::Cannot(Closed {
      account: Some(account.to_owned()),
      ..Closed::plain("claude-code", "no login of it is open")
    }),
  };
  let resolution = |steps: Vec<Step>| Resolution {
    row: "coder-01".to_owned(),
    supervisor: false,
    steps,
    fixed: false,
    chosen_by: None,
    no_road: None,
  };

  // The first login is spent: the run goes out on the first key, then walks the second login and the second key.
  let walked = resolution(vec![closed("login-1"), can("key-1"), can("login-2"), can("key-2")]);

  assert_eq!(walked.going().and_then(|(road, _)| road.account.clone()).as_deref(), Some("key-1"));
  assert_eq!(walked.walked_accounts(), ["key-1", "login-2", "key-2"]);

  // A closed account later in the list is passed over within the walk.
  let resting = resolution(vec![can("login-1"), closed("key-1"), can("login-2")]);

  assert_eq!(resting.walked_accounts(), ["login-1", "login-2"]);
}

// The one reading of a send's end that says its road stopped answering rather than the work failing, which
// every send asks before it leaves a road blocked (docs/provider-order.md, 「A road that fails」).
fn window_full() -> SendEnd {
  SendEnd {
    failure: Some(Failure::Limit {
      resets_at: None,
      account: None,
      silenced: false,
      model: None,
    }),
    ..SendEnd::failed("run-1", "the login's window is full", None)
  }
}

#[test]
fn a_road_stops_answering_on_its_quota_window_balance_or_credential_and_never_on_the_work() {
  assert!(stopped_answering(&window_full(), "run-1").is_some());
  assert!(
    stopped_answering(&SendEnd::failed("r", "API Error: 402 insufficient balance", None), "r").is_some()
  );
  assert!(stopped_answering(&SendEnd::failed("r", "Please run /login", None), "r").is_some());
  assert!(
    stopped_answering(
      &SendEnd::failed(
        "r",
        "the engine refused",
        Some(EngineError {
          kind: Some("rate_limit".into())
        })
      ),
      "r"
    )
    .is_some()
  );
  assert!(stopped_answering(&SendEnd::failed("r", "the tests failed", None), "r").is_none());
  assert!(
    stopped_answering(&SendEnd::of("r", Outcome::Stopped), "r").is_none(),
    "a stop from outside is the stop"
  );
  assert!(stopped_answering(&SendEnd::answered("r", "claude usage limit reached"), "r").is_none());
}

// A failed request the program reported is the provider's where the provider could not answer — a server
// error, its connection refused, as the model gateway refuses it while it restarts — and the work's own where
// the request was refused for its shape (docs/provider-order.md, 「A road that fails」).
#[test]
fn a_reported_api_failure_says_the_road_stopped_on_a_server_error_and_never_on_the_request_s_shape() {
  let reported = |said: &str, kind: &str| {
    SendEnd::failed(
      "r",
      said,
      Some(EngineError {
        kind: Some(kind.into()),
      }),
    )
  };
  let busy = "API Error: 503 litellm.ServiceUnavailableError: DeepseekException - Service is too busy.";
  let refused = "API Error: Connection refused — a firewall or proxy may be blocking it (ECONNREFUSED)";

  assert!(stopped_answering(&reported(busy, "server_error"), "r").is_some());
  assert!(
    stopped_answering(&SendEnd::failed("r", busy, None), "r").is_some(),
    "the status alone says it"
  );
  assert!(stopped_answering(&reported(refused, "server_error"), "r").is_some());
  assert!(
    stopped_answering(&SendEnd::failed("r", refused, None), "r").is_some(),
    "the refusal alone says it"
  );
  assert!(stopped_answering(&reported("API Error: 529 Overloaded", "overloaded"), "r").is_some());

  assert!(
    stopped_answering(
      &reported("API Error: 400 messages: text content blocks must be non-empty", "invalid_request"),
      "r"
    )
    .is_none()
  );
  assert!(
    stopped_answering(&SendEnd::failed("r", "API Error: 400 the request is malformed", None), "r")
      .is_none()
  );
  assert!(stopped_answering(&reported("API Error: 413 request too large", "server_error"), "r").is_none());
  assert!(
    stopped_answering(&reported("the answer ran past its ceiling", "max_output_tokens"), "r").is_none()
  );
}

// A send its model's side refused after it went out ends as a closing of its road, on a provider that is not
// Claude Code as on any; the work's own failure stays as it is, and so does a send that never went out.
#[test]
fn a_send_the_model_s_side_refused_ends_closed_and_the_work_s_failure_does_not() {
  let closing = |mut end: SendEnd| {
    end_closed(&mut end, "r");

    match end.failure {
      Some(Failure::Closed {
        why, until, sent, ..
      }) => Some((why, until, sent)),
      _ => None,
    }
  };
  let went = |why: &str, until: Option<i64>| Some((why.to_owned(), until, true));

  for (said, expected) in [
    ("Claude AI usage limit reached|1900000000", went("limit", Some(1_900_000_000))),
    ("API Error: Request rejected (429) · too many requests", went("limit", None)),
    ("API Error: 401 invalid api key", went("own-closed", None)),
    ("API Error: 402 insufficient balance", went("own-closed", None)),
    ("API Error: 503 the service is too busy", went("road-closed", None)),
    ("the tests failed", None),
    ("API Error: 400 the request is malformed", None),
  ] {
    let refused = SendEnd::failed("r", said, Some(EngineError { kind: None }));

    assert_eq!(closing(refused), expected, "{said}");
  }

  // Words the program never took are no refusal of the model's, whatever they name.
  assert_eq!(closing(SendEnd::failed("r", "the screen asks for /login", None)), None);

  // The engine's own word decides where the words say nothing.
  let named = |kind: &str| {
    SendEnd::failed(
      "r",
      "the request failed",
      Some(EngineError {
        kind: Some(kind.into()),
      }),
    )
  };

  assert_eq!(closing(named("rate_limit")), went("limit", None));
  assert_eq!(closing(named("authentication_error")), went("own-closed", None));

  let mut unsent = SendEnd::failed("r", "usage limit reached", Some(EngineError { kind: None }));

  unsent.failure = Some(Failure::Closed {
    why: "limit".to_owned(),
    until: None,
    sent: false,
    reason: "usage limit reached".to_owned(),
  });

  assert!(stopped_answering(&unsent, "r").is_none(), "nothing went out, so nothing blocks a road");
  assert_eq!(closing(unsent), Some(("limit".to_owned(), None, false)));
}

// A key row of a person's on `road`, switched on or off and refused or not, by its reference.
async fn key_row(scratch: &Scratch, road: &str, enabled: bool, refused: bool) -> String {
  let id: i64 = store::one(
    scratch.db(),
    r#"INSERT INTO "personal_supply" ("owner_account", "road", "secret", "place", "added_at", "enabled", "refused_at")
       VALUES (7, $1, gen_random_uuid()::text, 1, 0, $2, $3) RETURNING "id""#,
    vec![road.into(), enabled.into(), refused.then_some(1_i64).into()],
  )
  .await
  .unwrap()
  .unwrap()
  .try_get("", "id")
  .unwrap();

  agency_server::credentials::key_reference(id)
}

#[tokio::test(flavor = "multi_thread")]
async fn a_road_naming_a_key_that_is_off_refused_or_gone_is_passed_over_for_the_next_named_key() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let ground = seeded(scratch.db(), home.path()).await;
  let refused = key_row(&scratch, "deepseek", true, true).await;
  let off = key_row(&scratch, "deepseek", false, false).await;
  let elsewhere = key_row(&scratch, "openrouter", true, false).await;
  let open = key_row(&scratch, "deepseek", true, false).await;
  let named = |reference: &str| Entry {
    account: Some(reference.to_owned()),
    ..entry("deepseek", "deepseek-flash")
  };
  let walked = Order {
    entries: vec![named(&refused), named(&off), named(&elsewhere), named("key:999999"), named(&open)],
    forced: None,
  };

  deepseek_balance(&ground, 5.0).await;

  let resolution = resolve(&ground, &Ask::of(Row::Role("worker"), "worker", &walked)).await.unwrap();

  assert_eq!(
    resolution.road(),
    Some(&Road {
      provider: "deepseek".into(),
      model: "deepseek-flash".into(),
      account: Some(open.clone()),
    }),
    "{resolution:?}"
  );
  assert_eq!(
    resolution
      .passed()
      .iter()
      .map(|closed| (closed.account.clone(), closed.reason.clone()))
      .collect::<Vec<_>>(),
    vec![
      (
        Some(refused.clone()),
        format!("{refused} was refused by its provider and waits for its owner")
      ),
      (Some(off.clone()), format!("{off} is turned off")),
      (Some(elsewhere.clone()), format!("{elsewhere} is no key of it any more")),
      (Some("key:999999".to_owned()), "key:999999 is no key of it any more".to_owned()),
    ]
  );
}

// A refusal for the conversation's size is told from every other refused request, and blocks no road
// (docs/job-review.md, 「Parts」).
#[test]
fn a_refusal_for_the_context_s_size_is_told_from_any_other_refused_request() {
  for said in [
    "API Error: 400 prompt of 397005 tokens plus an output limit of 128000 tokens exceeds this server's context of 524288 tokens",
    "API Error: 400 prompt (491605 tokens) + max tokens (32768) exceeds the context (524288)",
    "Prompt is too long",
    "API Error: 400 This model's maximum context length is 524288 tokens",
  ] {
    let end = SendEnd::failed("r", said, None);

    assert!(context_refused(&end), "{said}");
    assert!(stopped_answering(&end, "r").is_none(), "{said}");
  }

  assert!(!context_refused(&SendEnd::failed("r", "API Error: 400 the request is malformed", None)));
  assert!(!context_refused(&SendEnd::failed("r", "API Error: 503 the server is busy", None)));
  assert!(!context_refused(&SendEnd::failed(
    "r",
    "prompt (1 tokens) + max tokens (2) exceeds the context (3)",
    Some(EngineError {
      kind: Some("max_output_tokens".into())
    })
  )));
  assert!(!context_refused(&SendEnd::answered("r", "Prompt is too long")));
  assert!(!context_refused(&SendEnd::of("r", Outcome::Stopped)));
}

#[test]
fn a_closure_closes_a_provider_an_account_of_it_or_one_model_on_one_account() {
  let on = |account: Option<&str>, model: &str| Entry {
    account: account.map(str::to_owned),
    ..entry("p", model)
  };
  let all = Closed::plain("p", "why");
  let account = Closed {
    account: Some("a".to_owned()),
    ..all.clone()
  };
  let model = Closed {
    model: Some("m".to_owned()),
    ..account.clone()
  };
  let closes = |closed: &Closed| {
    [
      on(Some("a"), "m"),
      on(Some("a"), "n"),
      on(Some("b"), "m"),
      on(None, "m"),
      entry("q", "m"),
    ]
    .map(|road| closed.closes(&road))
  };

  assert_eq!(closes(&all), [true, true, true, true, false]);
  assert_eq!(closes(&account), [true, true, false, false, false]);
  assert_eq!(closes(&model), [true, false, false, false, false]);
}
