//! The folders of an account's own ground that agency keeps, read over the control route of a running
//! server (docs/api.md, 「person-ground」): the isolation home, and the work folder of every agent whose
//! owner account it is, with nothing of another account's agent among them.

use bmo_agency_client::PersonGround;

use crate::support::rows::{seats, supervisor};
use crate::support::scratch::Scratch;
use crate::support::standing;

/// The home an account's isolation node runs as, as the isolation policy puts it.
fn isolation_home(account: &str) -> String {
  agency_server::account_isolation::Isolation::of_account(account)
    .expect("a login id names an isolation node")
    .home
    .to_string_lossy()
    .into_owned()
}

/// Stands a server over a data root of its own, with two agents on account 7, one on account 8, and a
/// role's seat given to account 7 and placed in a project's queue.
async fn standing_over(account: i64) -> (Scratch, tempfile::TempDir, standing::Standing) {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let data = home.path().join("data");
  std::fs::create_dir_all(&data).unwrap();

  supervisor(scratch.db(), "seven-chat", &[("owner_account", account.into())]).await;
  supervisor(scratch.db(), "seven-second", &[("owner_account", account.into())]).await;
  supervisor(scratch.db(), "eight-chat", &[("owner_account", (account + 1).into())]).await;
  seats(scratch.db(), "worker", &[("claude-code", "claude-opus-5")]).await;
  scratch
    .run(
      r#"UPDATE "role_agents" SET "owner_account" = $1, "place" = 'project-3' WHERE "name" = 'worker-01'"#,
      vec![account.into()],
    )
    .await;

  let server = standing::stand_server(home.path(), &data, &scratch.address(), "secret");

  (scratch, home, server)
}

/// Asks the route of a standing server for one account.
async fn ground(server: &standing::Standing, account: &str) -> (u16, PersonGround) {
  let answer = reqwest::Client::new()
    .get(format!("http://127.0.0.1:{}/person-ground/{account}", server.port))
    .bearer_auth("secret")
    .send()
    .await
    .unwrap();
  let status = answer.status().as_u16();
  let body = answer.json::<PersonGround>().await.unwrap_or(PersonGround {
    account: -1,
    folders: vec![],
  });

  (status, body)
}

#[tokio::test(flavor = "multi_thread")]
async fn an_account_s_ground_is_its_home_and_the_work_folder_of_every_agent_it_owns() {
  let (_scratch, home, server) = standing_over(7).await;
  let data = home.path().join("data");
  let workspace = |agent: &str| format!("{}/agent-workspaces/{agent}/scratch", data.display());

  let (status, answered) = ground(&server, "7").await;

  assert_eq!(status, 200);
  assert_eq!(answered.account, 7);
  assert_eq!(
    answered.folders,
    vec![
      isolation_home("7"),
      workspace("seven-chat"),
      workspace("seven-second"),
      workspace("worker-01"),
    ],
    "the home first, then every agent it owns by name, a supervisor's and a seat's folder alike"
  );
  assert!(
    !answered.folders.iter().any(|folder| folder.contains("eight")),
    "another account's agent holds no folder in this answer"
  );
}

#[tokio::test(flavor = "multi_thread")]
async fn an_account_owing_nothing_is_answered_its_home_alone() {
  let (_scratch, _home, server) = standing_over(7).await;

  let (status, answered) = ground(&server, "42").await;

  assert_eq!(status, 200);
  assert_eq!(
    answered.folders,
    vec![isolation_home("42")],
    "the home of an account that owns no agent is answered whether or not its node stands yet"
  );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_path_naming_no_account_is_refused() {
  let (_scratch, _home, server) = standing_over(7).await;

  let answer = reqwest::Client::new()
    .get(format!("http://127.0.0.1:{}/person-ground/chat", server.port))
    .bearer_auth("secret")
    .send()
    .await
    .unwrap();

  assert_eq!(answer.status().as_u16(), 400);
  assert!(answer.json::<PersonGround>().await.is_err(), "a refusal is not a ground answer");
}
