//! The folders of an organisation unit's own ground that agency keeps, read over the control route of a running
//! server (docs/api.md, 「unit-ground」): the work folder of every agent filed under the unit, with nothing of
//! another unit's or an account's agent among them.

use bmo_agency_client::UnitGround;

use crate::support::rows::seats;
use crate::support::scratch::Scratch;
use crate::support::standing;

/// Asks the route of a standing server for one unit.
async fn ground(server: &standing::Standing, unit: i64) -> (u16, UnitGround) {
  let answer = reqwest::Client::new()
    .get(format!("http://127.0.0.1:{}/unit-ground/{unit}", server.port))
    .bearer_auth("secret")
    .send()
    .await
    .unwrap();

  (answer.status().as_u16(), answer.json::<UnitGround>().await.unwrap())
}

#[tokio::test(flavor = "multi_thread")]
async fn a_unit_s_ground_is_the_work_folder_of_every_agent_filed_under_it() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let data = home.path().join("data");
  std::fs::create_dir_all(&data).unwrap();

  seats(
    scratch.db(),
    "worker",
    &[
      ("claude-code", "claude-opus-5"),
      ("claude-code", "claude-opus-5"),
      ("claude-code", "claude-opus-5"),
    ],
  )
  .await;
  scratch
    .run(
      r#"UPDATE "role_agents" SET "owner_unit" = 4, "owner_account" = NULL WHERE "name" IN ('worker-01', 'worker-03')"#,
      vec![],
    )
    .await;
  scratch
    .run(
      r#"UPDATE "role_agents" SET "owner_unit" = 5, "owner_account" = NULL WHERE "name" = 'worker-02'"#,
      vec![],
    )
    .await;

  let server = standing::stand_server(home.path(), &data, &scratch.address(), "secret");
  let workspace = |agent: &str| format!("{}/agent-workspaces/{agent}/scratch", data.display());

  let (status, answered) = ground(&server, 4).await;

  assert_eq!(status, 200);
  assert_eq!(answered.unit, 4);
  assert_eq!(answered.folders, vec![workspace("worker-01"), workspace("worker-03")]);

  let (status, answered) = ground(&server, 99).await;

  assert_eq!(
    (status, answered.folders),
    (200, Vec::<String>::new()),
    "a unit holding no agent has none"
  );
}
