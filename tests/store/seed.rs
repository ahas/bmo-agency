//! The seeds a store is given as it is settled (docs/store.md, 「Its seeds」): each written once, and a
//! row the owner removed left removed.

use store::seed::{
  AccountSeed, BasePromptSeed, CatalogueSeed, PeakHoursSeed, RoleSeed, Seeds, WorkCheckSeed, settle,
};

use crate::support::scratch::Scratch;

fn role(name: &str, cap: i64, sessions: &str, prompt: Option<&str>) -> RoleSeed {
  RoleSeed {
    name: name.into(),
    label: name.to_uppercase(),
    bundles: vec!["room.send".into()],
    line: "worker".into(),
    order: r#"[{"provider":"deepseek","model":"deepseek-flash"}]"#.into(),
    max_concurrent: cap,
    prompt: prompt.map(str::to_owned),
    description: Some(format!("What {name} is for.")),
    sessions: sessions.into(),
    fold_ratio: 0.5,
    provider_prompts: if name == "maker" {
      vec![("claude-code".into(), "Use your subagents.".into())]
    } else {
      vec![]
    },
    follows_asker: false,
  }
}

fn check(name: &str) -> WorkCheckSeed {
  WorkCheckSeed {
    name: name.into(),
    label: name.to_uppercase(),
    command: "true".into(),
    words: "Fix {repository}.".into(),
    repositories: vec![],
    once: name == "second",
    enabled: true,
    timeout_seconds: 30,
  }
}

fn window(name: &str) -> PeakHoursSeed {
  PeakHoursSeed {
    name: name.into(),
    provider: name.into(),
    days: vec![1, 5],
    starts: "09:00".into(),
    ends: "11:00".into(),
    timezone: "UTC".into(),
  }
}

fn seeds() -> Seeds {
  Seeds {
    account: Some(AccountSeed {
      id: "default".into(),
      name: "Default account".into(),
      credential_kind: "directory".into(),
      credential_path: "$HOME/.claude".into(),
    }),
    catalogue: vec![CatalogueSeed {
      name: "entry".into(),
      label: "Entry".into(),
      file: "entry.gguf".into(),
      bytes: 1_024,
      sha256: "00".repeat(32),
      source: Some("https://example.com/entry.gguf".into()),
      engine: Some("engine".into()),
      registration: Some("engine".into()),
      thinking: Some(false),
      temperature: Some(0.7),
      top_p: None,
      presence_penalty: None,
      max_tokens: Some(512),
      note: None,
    }],
    base_prompts: vec![
      BasePromptSeed {
        name: "harness".into(),
        label: "Harness based".into(),
        text: "You are a harness.".into(),
        agents: vec!["worker".into()],
      },
      BasePromptSeed {
        name: "other".into(),
        label: "Other based".into(),
        text: "You are another harness.".into(),
        agents: vec![],
      },
    ],
    roles: vec![role("talker", 3, "keep", None), role("maker", 0, "fresh", Some("Make things."))],
    work_checks: vec![check("first"), check("second")],
    peak_hours: vec![window("first"), window("second")],
  }
}

async fn role_row(scratch: &Scratch, name: &str) -> Option<sea_orm::QueryResult> {
  store::one(scratch.db(), r#"SELECT * FROM "roles" WHERE "name" = $1"#, vec![name.into()])
    .await
    .unwrap()
}

#[tokio::test]
async fn a_role_is_given_once_with_its_order_cap_line_threshold_and_provider_prompts() {
  let scratch = Scratch::blank().await;

  settle(scratch.db(), &seeds()).await.unwrap();

  let talker = role_row(&scratch, "talker").await.unwrap();
  let maker = role_row(&scratch, "maker").await.unwrap();

  assert_eq!(talker.try_get::<i64>("", "max_concurrent").unwrap(), 3);
  assert_eq!(talker.try_get::<String>("", "line").unwrap(), "worker");
  assert_eq!(talker.try_get::<String>("", "sessions").unwrap(), "keep");
  assert_eq!(talker.try_get::<f64>("", "fold_ratio").unwrap(), 0.5);
  assert!(talker.try_get::<String>("", "provider_order").unwrap().contains("deepseek-flash"));
  assert_eq!(maker.try_get::<i64>("", "max_concurrent").unwrap(), 0, "a cap of zero closes a role");
  assert_eq!(maker.try_get::<Option<String>>("", "prompt").unwrap().as_deref(), Some("Make things."));
  assert_eq!(
    scratch
      .count(
        r#"SELECT count(*) FROM "role_provider_prompts" WHERE "role" = 'maker' AND "provider" = 'claude-code'"#,
        vec![]
      )
      .await,
    1
  );
  assert_eq!(talker.try_get::<i64>("", "position").unwrap(), 0);
  assert_eq!(maker.try_get::<i64>("", "position").unwrap(), 1);
}

// Every seat of a role seeded on an install stands in the global queue, so a run that names no seat finds a
// candidate; a role's declaration stands in no place and is let in only on a run that names it
// (docs/role-agents.md, 「The place a seat belongs to」).
#[tokio::test]
async fn a_seeded_seat_stands_in_the_global_place_and_its_declaration_in_none() {
  let scratch = Scratch::blank().await;

  settle(scratch.db(), &seeds()).await.unwrap();

  assert_eq!(
    scratch
      .count(
        r#"SELECT count(*) FROM "role_agents" WHERE "declared" = 0 AND "place" = 'todo'"#,
        vec![]
      )
      .await,
    3,
    "every agent of a capped role is seeded into the global place"
  );
  assert_eq!(
    scratch
      .count(
        r#"SELECT count(*) FROM "role_agents" WHERE "declared" = 0 AND "place" IS DISTINCT FROM 'todo'"#,
        vec![]
      )
      .await,
    0,
    "no seeded seat stands outside a place, where a launch naming no seat would never find it"
  );
  assert_eq!(
    scratch
      .count(r#"SELECT count(*) FROM "role_agents" WHERE "declared" = 1 AND "place" IS NULL"#, vec![])
      .await,
    1,
    "the role's declaration takes no place"
  );
}

#[tokio::test]
async fn what_the_owner_removed_stays_removed_and_what_the_owner_set_stands() {
  let scratch = Scratch::blank().await;

  settle(scratch.db(), &seeds()).await.unwrap();
  scratch
    .run(r#"UPDATE "roles" SET "max_concurrent" = 9 WHERE "name" = 'talker'"#, vec![])
    .await;
  scratch.run(r#"DELETE FROM "roles" WHERE "name" = 'maker'"#, vec![]).await;
  scratch
    .run(r#"DELETE FROM "role_provider_prompts" WHERE "role" = 'maker'"#, vec![])
    .await;
  settle(scratch.db(), &seeds()).await.unwrap();

  assert_eq!(
    scratch.count(r#"SELECT count(*) FROM "role_provider_prompts""#, vec![]).await,
    0,
    "a provider prompt the owner took away stays away"
  );

  assert_eq!(
    role_row(&scratch, "talker")
      .await
      .unwrap()
      .try_get::<i64>("", "max_concurrent")
      .unwrap(),
    9
  );
  assert!(role_row(&scratch, "maker").await.is_none(), "a role the owner removed stays removed");
}

#[tokio::test]
async fn a_store_holding_no_account_is_given_the_seed_again() {
  let scratch = Scratch::blank().await;

  settle(scratch.db(), &seeds()).await.unwrap();
  scratch.run(r#"DELETE FROM "claude_accounts""#, vec![]).await;
  settle(scratch.db(), &seeds()).await.unwrap();

  assert_eq!(
    scratch
      .count(r#"SELECT COUNT(*) FROM "claude_accounts" WHERE "id" = 'default'"#, vec![])
      .await,
    1
  );
}

// A supervisor filed under no owner stays as it is, its sends refused, and is marked as serving no platform: no account
// stands as the platform's to file it under; one of an account keeps its owner.
#[tokio::test]
async fn a_supervisor_of_no_owner_is_left_unfiled_by_the_settling() {
  let scratch = Scratch::blank().await;

  settle(scratch.db(), &seeds()).await.unwrap();

  for (name, account) in [("orphan", None), ("theirs", Some(8i64))] {
    scratch
      .run(
        r#"INSERT INTO "supervisors" ("name", "session_scope", "prompt_shape", "owner_account", "created_at",
             "updated_at") VALUES ($1, 'room', 'pieces', $2, 0, 0)"#,
        vec![name.into(), account.into()],
      )
      .await;
  }

  settle(scratch.db(), &seeds()).await.unwrap();

  assert_eq!(
    scratch
      .count(
        r#"SELECT COUNT(*) FROM "supervisors" WHERE "owner_account" IS NULL AND "name" = 'orphan'"#,
        vec![]
      )
      .await,
    1
  );
  assert_eq!(
    scratch
      .count(
        r#"SELECT COUNT(*) FROM "supervisors" WHERE "owner_account" = 8 AND "name" = 'theirs'"#,
        vec![]
      )
      .await,
    1
  );
  assert_eq!(
    scratch
      .count(r#"SELECT COUNT(*) FROM "supervisors" WHERE "serves_platform" = 1"#, vec![])
      .await,
    0
  );
}

async fn prompt_text(scratch: &Scratch, name: &str) -> Option<String> {
  store::one(
    scratch.db(),
    r#"SELECT "text" FROM "base_prompts" WHERE "name" = $1"#,
    vec![name.into()],
  )
  .await
  .unwrap()
  .map(|row| row.try_get::<String>("", "text").unwrap())
}

async fn choice(scratch: &Scratch, agent: &str) -> Option<String> {
  store::one(
    scratch.db(),
    r#"SELECT "prompt" FROM "agent_base_prompts" WHERE "agent" = $1"#,
    vec![agent.into()],
  )
  .await
  .unwrap()
  .map(|row| row.try_get::<String>("", "prompt").unwrap())
}

#[tokio::test]
async fn a_base_prompt_declared_later_reaches_a_standing_store_once() {
  let scratch = Scratch::blank().await;
  let mut before = seeds();

  before.base_prompts.clear();
  settle(scratch.db(), &before).await.unwrap();
  assert_eq!(prompt_text(&scratch, "harness").await, None);

  settle(scratch.db(), &seeds()).await.unwrap();
  assert_eq!(prompt_text(&scratch, "harness").await.as_deref(), Some("You are a harness."));
  assert_eq!(prompt_text(&scratch, "other").await.as_deref(), Some("You are another harness."));
  assert_eq!(choice(&scratch, "worker").await.as_deref(), Some("harness"));

  // What a save through the API records: the owner's text and the mark that the row is theirs.
  scratch
    .run(
      r#"UPDATE "base_prompts" SET "text" = 'The owner''s own.', "follows_release" = 0
         WHERE "name" = 'harness'"#,
      vec![],
    )
    .await;
  scratch.run(r#"DELETE FROM "base_prompts" WHERE "name" = 'other'"#, vec![]).await;
  scratch.run(r#"DELETE FROM "agent_base_prompts""#, vec![]).await;
  settle(scratch.db(), &seeds()).await.unwrap();

  assert_eq!(prompt_text(&scratch, "harness").await.as_deref(), Some("The owner's own."));
  assert_eq!(prompt_text(&scratch, "other").await, None);
  assert_eq!(choice(&scratch, "worker").await, None);
}

#[tokio::test]
async fn a_prompt_already_kept_under_a_seeds_name_is_left_and_gives_no_choice() {
  let scratch = Scratch::blank().await;
  let mut before = seeds();

  before.base_prompts.clear();
  settle(scratch.db(), &before).await.unwrap();
  scratch
    .run(
      r#"INSERT INTO "base_prompts" ("name", "label", "text") VALUES ('harness', 'Mine', 'Kept before.')"#,
      vec![],
    )
    .await;
  settle(scratch.db(), &seeds()).await.unwrap();

  assert_eq!(prompt_text(&scratch, "harness").await.as_deref(), Some("Kept before."));
  assert_eq!(choice(&scratch, "worker").await, None);
}

// Every seat is a person's and a declaration is the platform's word for a role (docs/role-agents.md, 「What an agent
// is」): the settling gives each role holding none a declaration made of its first switched-on agent of no owner, then
// files every agent of no owner under the administrator's account once the settings name one; a declaration keeps no
// owner, and an agent of an account or a unit keeps its own.
// The prompts as the next release gives them: the same slots, each with a text of its own.
fn next_release() -> Seeds {
  let mut release = seeds();
  let maker = release.roles.iter_mut().find(|role| role.name == "maker").expect("the seeded maker");
  maker.prompt = Some("Make things, they say.".into());
  maker.provider_prompts = vec![("claude-code".into(), "Use your subagents, all of them.".into())];

  for prompt in &mut release.base_prompts {
    prompt.text = format!("{} rewritten.", prompt.name);
  }

  release
}

async fn role_prompt(scratch: &Scratch, name: &str) -> Option<String> {
  store::one(scratch.db(), r#"SELECT "prompt" FROM "roles" WHERE "name" = $1"#, vec![name.into()])
    .await
    .unwrap()
    .and_then(|row| row.try_get::<Option<String>>("", "prompt").unwrap())
}

async fn provider_prompt(scratch: &Scratch, role: &str, provider: &str) -> Option<String> {
  store::one(
    scratch.db(),
    r#"SELECT "prompt" FROM "role_provider_prompts" WHERE "role" = $1 AND "provider" = $2"#,
    vec![role.into(), provider.into()],
  )
  .await
  .unwrap()
  .map(|row| row.try_get::<String>("", "prompt").unwrap())
}

// The moment a row was last written, stood back to a day no settling has seen, so a row the settling leaves
// alone is told from one it rewrote with the same text, and no test waits on the clock.
async fn changed_at(scratch: &Scratch, sql: &str) -> i64 {
  store::one(scratch.db(), sql, vec![])
    .await
    .unwrap()
    .map(|row| row.try_get::<i64>("", "changed").unwrap())
    .unwrap_or(0)
}

async fn stood_back(scratch: &Scratch) {
  scratch
    .run(
      r#"UPDATE "roles" SET "updated_at" = 7 WHERE "name" = 'talker' OR "name" = 'maker'"#,
      vec![],
    )
    .await;
  scratch.run(r#"UPDATE "role_provider_prompts" SET "updated_at" = 7"#, vec![]).await;
  scratch.run(r#"UPDATE "base_prompts" SET "updated_at" = 7"#, vec![]).await;
}

async fn moments(scratch: &Scratch) -> (i64, i64, i64) {
  (
    changed_at(scratch, r#"SELECT "updated_at" AS changed FROM "roles" WHERE "name" = 'maker'"#).await,
    changed_at(scratch, r#"SELECT "updated_at" AS changed FROM "role_provider_prompts""#).await,
    changed_at(
      scratch,
      r#"SELECT "updated_at" AS changed FROM "base_prompts" WHERE "name" = 'harness'"#,
    )
    .await,
  )
}

#[tokio::test]
async fn a_released_prompt_reaches_every_row_that_follows_the_release() {
  let scratch = Scratch::blank().await;

  settle(scratch.db(), &seeds()).await.unwrap();
  stood_back(&scratch).await;

  settle(scratch.db(), &next_release()).await.unwrap();

  assert_eq!(role_prompt(&scratch, "maker").await.as_deref(), Some("Make things, they say."));
  assert_eq!(
    provider_prompt(&scratch, "maker", "claude-code").await.as_deref(),
    Some("Use your subagents, all of them.")
  );
  assert_eq!(prompt_text(&scratch, "harness").await.as_deref(), Some("harness rewritten."));

  let moments = moments(&scratch).await;
  assert!(
    moments.0 > 7 && moments.1 > 7 && moments.2 > 7,
    "each row the release rewrote says when: {moments:?}"
  );
}

#[tokio::test]
async fn a_prompt_a_person_changed_keeps_its_own_text() {
  let scratch = Scratch::blank().await;

  settle(scratch.db(), &seeds()).await.unwrap();
  stood_back(&scratch).await;

  // What a change through the API records: the row's own text, and the mark that it is the person's.
  scratch
    .run(
      r#"UPDATE "roles" SET "prompt" = 'The owner''s word.', "follows_release" = 0 WHERE "name" = 'maker'"#,
      vec![],
    )
    .await;
  scratch
    .run(
      r#"UPDATE "role_provider_prompts" SET "prompt" = 'The owner''s providers.', "follows_release" = 0"#,
      vec![],
    )
    .await;
  scratch
    .run(
      r#"UPDATE "base_prompts" SET "text" = 'The owner''s harness.', "follows_release" = 0 WHERE "name" = 'harness'"#,
      vec![],
    )
    .await;

  settle(scratch.db(), &next_release()).await.unwrap();

  assert_eq!(role_prompt(&scratch, "maker").await.as_deref(), Some("The owner's word."));
  assert_eq!(
    provider_prompt(&scratch, "maker", "claude-code").await.as_deref(),
    Some("The owner's providers.")
  );
  assert_eq!(prompt_text(&scratch, "harness").await.as_deref(), Some("The owner's harness."));
  assert_eq!(
    moments(&scratch).await,
    (7, 7, 7),
    "a row the release is not to touch is not written at all"
  );
}

#[tokio::test]
async fn a_second_start_changes_nothing_where_the_release_gave_the_same_prompts() {
  let scratch = Scratch::blank().await;

  settle(scratch.db(), &seeds()).await.unwrap();
  stood_back(&scratch).await;

  settle(scratch.db(), &seeds()).await.unwrap();

  assert_eq!(role_prompt(&scratch, "maker").await.as_deref(), Some("Make things."));
  assert_eq!(
    provider_prompt(&scratch, "maker", "claude-code").await.as_deref(),
    Some("Use your subagents.")
  );
  assert_eq!(prompt_text(&scratch, "harness").await.as_deref(), Some("You are a harness."));
  assert_eq!(moments(&scratch).await, (7, 7, 7), "a start that changed no prompt wrote no row");
}

// An emptied prompt is a change of its own, so the row holds none and the mark says whose it is
// (docs/agent-roles.md, 「The roles the policy seeds」).
#[tokio::test]
async fn a_prompt_the_owner_emptied_stays_empty() {
  let scratch = Scratch::blank().await;

  settle(scratch.db(), &seeds()).await.unwrap();
  scratch
    .run(
      r#"UPDATE "roles" SET "prompt" = NULL, "follows_release" = 0 WHERE "name" = 'maker'"#,
      vec![],
    )
    .await;
  scratch
    .run(r#"UPDATE "role_provider_prompts" SET "prompt" = '', "follows_release" = 0"#, vec![])
    .await;
  scratch
    .run(
      r#"UPDATE "base_prompts" SET "text" = '', "follows_release" = 0 WHERE "name" = 'harness'"#,
      vec![],
    )
    .await;

  settle(scratch.db(), &next_release()).await.unwrap();

  assert_eq!(role_prompt(&scratch, "maker").await, None);
  assert_eq!(provider_prompt(&scratch, "maker", "claude-code").await.as_deref(), Some(""));
  assert_eq!(prompt_text(&scratch, "harness").await.as_deref(), Some(""));
}

// A role whose declaration names no prompt file holds none and still follows the release, so a release that
// comes to name one reaches the row: nothing of the owner's was written over.
#[tokio::test]
async fn a_role_that_held_no_prompt_takes_the_one_a_later_release_names() {
  let scratch = Scratch::blank().await;
  let mut named = next_release();
  let talker = named.roles.iter_mut().find(|role| role.name == "talker").expect("the seeded talker");
  talker.prompt = Some("Say it plainly.".into());

  settle(scratch.db(), &seeds()).await.unwrap();
  assert_eq!(role_prompt(&scratch, "talker").await, None);

  settle(scratch.db(), &named).await.unwrap();

  assert_eq!(role_prompt(&scratch, "talker").await.as_deref(), Some("Say it plainly."));
}

#[tokio::test]
async fn the_settling_declares_each_role_and_files_no_seat_of_no_owner_under_an_account() {
  let scratch = Scratch::blank().await;

  settle(scratch.db(), &seeds()).await.unwrap();
  scratch.run(r#"DELETE FROM "role_agents""#, vec![]).await;

  for (name, role, model, enabled, account, unit) in [
    ("coder-a", "coder", "model-a", 1i64, None, None),
    ("coder-b", "coder", "model-b", 1, None, None),
    ("coder-off", "coder", "model-c", 0, None, None),
    ("coder-u8", "coder", "model-d", 1, Some(8i64), None),
    ("coder-g3", "coder", "model-e", 1, None, Some(3i64)),
  ] {
    scratch
      .run(
        r#"INSERT INTO "role_agents" ("name", "role", "provider", "model", "enabled", "owner_account", "owner_unit")
           VALUES ($1, $2, 'claude-code', $3, $4, $5, $6)"#,
        vec![name.into(), role.into(), model.into(), enabled.into(), account.into(), unit.into()],
      )
      .await;
  }

  settle(scratch.db(), &seeds()).await.unwrap();

  let owner = |name: &'static str| {
    let scratch = &scratch;

    async move {
      scratch
        .count(
          r#"SELECT COALESCE("owner_account", -1) FROM "role_agents" WHERE "name" = $1"#,
          vec![name.into()],
        )
        .await
    }
  };

  // The declaration is made of the first switched-on agent of no owner, and names no owner.
  assert_eq!(
    scratch
      .count(
        r#"SELECT COUNT(*) FROM "role_agents" WHERE "name" = 'platform-coder' AND "declared" = 1
             AND "model" = 'model-a' AND "owner_account" IS NULL AND "owner_unit" IS NULL"#,
        vec![]
      )
      .await,
    1
  );
  assert_eq!(owner("coder-a").await, -1);
  assert_eq!(owner("coder-b").await, -1);
  assert_eq!(owner("coder-off").await, -1);
  assert_eq!(owner("coder-u8").await, 8);
  assert_eq!(owner("coder-g3").await, -1);

  // Settled again, it makes no second declaration and moves nothing.
  settle(scratch.db(), &seeds()).await.unwrap();
  assert_eq!(
    scratch
      .count(r#"SELECT COUNT(*) FROM "role_agents" WHERE "declared" = 1"#, vec![])
      .await,
    1
  );
}

// A check is given once by its name: settling again writes nothing over a row the owner changed and brings no
// removed row back (docs/store.md, 「Its seeds」).
#[tokio::test]
async fn a_check_is_given_once_and_a_removed_or_changed_one_stays_so() {
  let scratch = Scratch::blank().await;

  settle(scratch.db(), &seeds()).await.unwrap();
  assert_eq!(scratch.count(r#"SELECT count(*) FROM "work_checks""#, vec![]).await, 2);
  assert_eq!(scratch.count(r#"SELECT count(*) FROM "work_checks" WHERE "once""#, vec![]).await, 1);

  scratch.run(r#"DELETE FROM "work_checks" WHERE "name" = 'first'"#, vec![]).await;
  scratch
    .run(
      r#"UPDATE "work_checks" SET "command" = 'false', "enabled" = false WHERE "name" = 'second'"#,
      vec![],
    )
    .await;
  settle(scratch.db(), &seeds()).await.unwrap();

  assert_eq!(
    scratch
      .count(r#"SELECT count(*) FROM "work_checks" WHERE "name" = 'first'"#, vec![])
      .await,
    0
  );
  assert_eq!(
    scratch
      .count(r#"SELECT count(*) FROM "work_checks" WHERE "name" = 'second' AND "command" = 'false' AND NOT "enabled""#, vec![])
      .await,
    1
  );
}

// A window of peak hours is given once by its name, as a check is (docs/store.md, 「Its seeds」).
#[tokio::test]
async fn a_window_of_peak_hours_is_given_once_and_a_removed_or_changed_one_stays_so() {
  let scratch = Scratch::blank().await;

  let of = |provider: &str| {
    format!(
      r#"SELECT count(*) FROM "rest_windows" JOIN "rest_window_providers" ON "window_id" = "id"
           WHERE "provider" = '{provider}' AND "account" IS NULL AND "every_provider" = 0 AND "days" = '[1,5]'"#
    )
  };
  let all = r#"SELECT count(*) FROM "rest_windows""#;

  settle(scratch.db(), &seeds()).await.unwrap();
  assert_eq!(scratch.count(&of("first"), vec![]).await, 1);
  assert_eq!(scratch.count(&of("second"), vec![]).await, 1);

  scratch
    .run(
      r#"DELETE FROM "rest_windows" WHERE "id" IN
           (SELECT "window_id" FROM "rest_window_providers" WHERE "provider" = 'first')"#,
      vec![],
    )
    .await;
  scratch.run(r#"UPDATE "rest_windows" SET "ends" = '12:00'"#, vec![]).await;
  settle(scratch.db(), &seeds()).await.unwrap();

  assert_eq!(scratch.count(all, vec![]).await, 1);
  assert_eq!(
    scratch
      .count(r#"SELECT count(*) FROM "rest_windows" WHERE "ends" = '12:00'"#, vec![])
      .await,
    1
  );
}
