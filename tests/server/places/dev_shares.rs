//! Whose dev server a checkout's jobs stand on (docs/worker-slots.md, 「Dev servers」): an umbrella's support
//! checkouts share the umbrella's one server, which stands while any of their jobs at work asks for it, each
//! job's request in its own workbench; every other checkout's server is its own.

use agency_server::places::Ground;
use agency_server::places::dev::{DevUse, asked, dev_use, drop_requests, server_of, workbench};

use crate::support::grounds::seeded;
use crate::support::scratch::Scratch;

async fn repository(scratch: &Scratch, name: &str, umbrella: bool) {
  scratch
    .run(
      r#"INSERT INTO "repositories" ("name", "label", "path", "umbrella", "created_at", "updated_at")
         VALUES ($1, $1, $2, $3, 0, 0)"#,
      vec![name.into(), format!("/repos/{name}").into(), i64::from(umbrella).into()],
    )
    .await;
  scratch
    .run(
      r#"INSERT INTO "support_checkouts" ("repository", "slot", "made_at") VALUES ($1, 2, 0), ($1, 3, 0)"#,
      vec![name.into()],
    )
    .await;
}

async fn job(scratch: &Scratch, id: i64, checkout: &str, state: &str) {
  scratch
    .run(
      r#"INSERT INTO "jobs" ("id", "item_id", "lease_id", "holder_name", "assignment_id", "worker_name",
           "item_agent", "run_name", "session_id", "room_id", "state", "started_at", "prompt")
         VALUES ($1, $1, 9, 'harness', $1, $2, 'coder-01', $3, 'session', 5, $4, 0, 'work')"#,
      vec![id.into(), checkout.into(), format!("job-{id}").into(), state.into()],
    )
    .await;
}

fn ask(ground: &Ground, checkout: &str) {
  let bench = workbench(ground, checkout);

  std::fs::create_dir_all(&bench).unwrap();
  std::fs::write(bench.join("dev-server.wanted"), "").unwrap();
}

fn withdraw(ground: &Ground, checkout: &str) {
  std::fs::remove_file(workbench(ground, checkout).join("dev-server.wanted")).unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn an_umbrella_s_jobs_share_its_one_dev_server_while_any_of_them_asks_for_it() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let ground = seeded(scratch.db(), home.path()).await;

  repository(&scratch, "hub", true).await;
  repository(&scratch, "shop", false).await;
  job(&scratch, 1, "hub-w2", "running").await;
  job(&scratch, 2, "hub-w3", "running").await;

  assert_eq!(server_of(&ground, "hub-w2").await.unwrap(), "hub");
  assert_eq!(server_of(&ground, "hub-w3").await.unwrap(), "hub");
  assert_eq!(
    server_of(&ground, "shop-w2").await.unwrap(),
    "shop-w2",
    "a worktree's server is its own"
  );
  assert_eq!(
    dev_use(&ground, "hub").await.unwrap(),
    DevUse {
      at_work: true,
      asked: false
    }
  );

  ask(&ground, "hub-w2");
  ask(&ground, "hub-w3");
  withdraw(&ground, "hub-w2");

  assert_eq!(
    dev_use(&ground, "hub").await.unwrap(),
    DevUse {
      at_work: true,
      asked: true
    },
    "one job's stop leaves the server to the other that still asks"
  );

  scratch.run(r#"UPDATE "jobs" SET "state" = 'stopped' WHERE "id" = 2"#, vec![]).await;

  assert_eq!(
    dev_use(&ground, "hub").await.unwrap(),
    DevUse {
      at_work: true,
      asked: false
    },
    "a request left by an ended job holds nothing"
  );

  ask(&ground, "hub-w2");
  drop_requests(&ground, "hub").await.unwrap();

  assert!(
    !asked(&ground, "hub-w2") && !asked(&ground, "hub-w3"),
    "the pane's close takes back every request"
  );
}
