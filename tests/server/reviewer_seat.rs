//! The reviewer's first road (docs/agent-roles.md, 「The reviewer role」): a light model of the first registered
//! provider that can answer, given once.

use agency_server::reviewer_seat::give;
use agency_server::role_agents::{self, RoleAgent};
use agency_server::seeds::deployment;
use serde_json::json;

use crate::support::grounds::{SEED_OWNER, ground_on, seeded, standalone};
use crate::support::scratch::Scratch;

async fn reviewer(scratch: &Scratch) -> RoleAgent {
  role_agents::of_role(scratch.db(), "reviewer").await.unwrap().remove(0)
}

fn catalogue(home: &std::path::Path) {
  let dir = home.join(".claude/cache/model-catalog");

  std::fs::create_dir_all(&dir).unwrap();
  std::fs::write(
    dir.join("main-cc.json"),
    json!({
      "version": 2,
      "fetchedAt": 1_000,
      "staleAt": 3_601_000,
      "catalog": { "surface": "cc", "config": { "id": "cc", "models": [
        { "id": "claude-sonnet-5", "section": "main" },
        { "id": "claude-haiku-4-5", "section": "main" },
        { "id": "claude-haiku-5-5", "section": "main" },
        { "id": "claude-haiku-9", "section": "overflow" },
      ] } },
    })
    .to_string(),
  )
  .unwrap();
}

#[tokio::test]
async fn the_first_registered_provider_s_newest_light_model_is_given_once() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();

  standalone(&home.path().join("data"));
  let ground = seeded(scratch.db(), home.path()).await;

  catalogue(home.path());
  give(&ground).await.unwrap();

  let seat = reviewer(&scratch).await;

  assert_eq!(seat.provider.as_deref(), Some("claude-code"));
  assert_eq!(seat.model.as_deref(), Some("claude-haiku-5-5"));
  assert_eq!(seat.owner_account, Some(SEED_OWNER));

  scratch
    .run(
      r#"UPDATE "role_agents" SET "provider" = NULL, "model" = NULL WHERE "role" = 'reviewer'"#,
      vec![],
    )
    .await;
  give(&ground).await.unwrap();

  assert_eq!(reviewer(&scratch).await.model, None);
}

#[tokio::test]
async fn a_road_the_person_set_is_left_as_it_is() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();

  standalone(&home.path().join("data"));
  let ground = seeded(scratch.db(), home.path()).await;

  catalogue(home.path());
  scratch
    .run(
      r#"UPDATE "role_agents" SET "provider" = 'deepseek', "model" = 'deepseek-flash' WHERE "role" = 'reviewer'"#,
      vec![],
    )
    .await;
  give(&ground).await.unwrap();

  assert_eq!(reviewer(&scratch).await.model.as_deref(), Some("deepseek-flash"));
}

#[tokio::test]
async fn with_no_provider_the_seat_stays_without_a_road() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();

  standalone(&home.path().join("data"));
  let ground = ground_on(scratch.db().clone(), home.path());

  store::seed::settle(scratch.db(), &deployment(&ground.machine())).await.unwrap();
  give(&ground).await.unwrap();

  assert_eq!(reviewer(&scratch).await.provider, None);
}
