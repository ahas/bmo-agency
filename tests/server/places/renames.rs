//! A repository renamed as the policy's renames declare (docs/policy.md, 「The renames」; docs/worker-slots.md, 「A
//! renamed repository」): its row, every record naming one of its checkouts and its workbench move to the new
//! name, a checkout of another repository whose name only begins alike stays, a name another repository holds is
//! refused while one only a supervisor holds is no clash, and a checkout a job holds puts the rename off.

use agency_server::places::dev::workbench;
use agency_server::places::renames::{Renamed, rename_repository};
use agency_server::repositories::{exactly_named, renamed};

use crate::support::grounds::ground_on;
use crate::support::rows::{repository, supervisor, supports};
use crate::support::scratch::Scratch;

#[test]
fn a_checkout_name_follows_its_repository_and_no_other() {
  assert_eq!(renamed("infra", "core", "infra").as_deref(), Some("core"));
  assert_eq!(renamed("infra", "core", "infra-w3").as_deref(), Some("core-w3"));
  assert_eq!(renamed("infra", "core", "infra@n1").as_deref(), Some("core@n1"));

  for other in ["infra2", "infra-web", "infra-w", "infra@"] {
    assert_eq!(renamed("infra", "core", other), None, "{other} is no checkout of infra");
  }
}

// A job of a checkout, in a state, lent the repositories listed.
async fn job(scratch: &Scratch, worker: &str, state: &str, lent: Option<&str>) {
  scratch
    .run(
      r#"INSERT INTO "jobs" ("item_id", "lease_id", "holder_name", "assignment_id", "worker_name", "state",
           "started_at", "prompt", "named_repositories")
         VALUES (1, 1, 'tester', 1, $1, $2, 1, 'the item', $3)"#,
      vec![worker.into(), state.into(), lent.into()],
    )
    .await;
}

#[tokio::test]
async fn a_rename_moves_the_row_every_record_of_its_checkouts_and_its_workbench() {
  let scratch = Scratch::new().await;
  let db = scratch.db();
  let home = tempfile::tempdir().unwrap();
  let ground = ground_on(db.clone(), home.path());

  repository(db, "infra", "/repos/infra", &[("host", 1i64.into())]).await;
  supports(db, "infra", 2).await;
  repository(db, "infra2", "/repos/infra2", &[]).await;
  job(&scratch, "infra-w2", "ended", Some("infra2,infra")).await;
  job(&scratch, "infra2", "ended", None).await;
  scratch
    .run(
      r#"INSERT INTO "agent_log" ("agent", "run", "at", "kind", "text") VALUES ('infra', 'r', 1, 'text', 'said')"#,
      vec![],
    )
    .await;
  // The repository's base prompt choice stands under its checkout key; a supervisor's choice of the old
  // name and another repository's choice stand under their own keys and stay.
  scratch
    .run(
      r#"INSERT INTO "agent_base_prompts" ("agent", "prompt")
         VALUES ('checkout_infra', 'p'), ('infra', 'p'), ('infra2', 'p')"#,
      vec![],
    )
    .await;
  std::fs::create_dir_all(workbench(&ground, "infra")).unwrap();
  std::fs::write(workbench(&ground, "infra").join("kept"), "kept").unwrap();

  assert_eq!(rename_repository(&ground, "infra", "core").await.unwrap(), Renamed::Now);

  assert!(exactly_named(db, "infra").await.unwrap().is_none());
  assert!(
    exactly_named(db, "core").await.unwrap().unwrap().host,
    "the host mark moves with its row"
  );

  let jobs =
    store::all(db, r#"SELECT "worker_name", "named_repositories" FROM "jobs" ORDER BY "id""#, vec![])
      .await
      .unwrap();
  let read = |at: usize, column: &str| jobs[at].try_get::<Option<String>>("", column).unwrap();

  assert_eq!(read(0, "worker_name").as_deref(), Some("core-w2"));
  assert_eq!(read(0, "named_repositories").as_deref(), Some("infra2,core"));
  assert_eq!(read(1, "worker_name").as_deref(), Some("infra2"), "another repository's checkout stays");

  let logged = store::one(db, r#"SELECT "agent" FROM "agent_log""#, vec![]).await.unwrap().unwrap();

  assert_eq!(logged.try_get::<String>("", "agent").unwrap(), "core");

  let choices: Vec<String> =
    store::all(db, r#"SELECT "agent" FROM "agent_base_prompts" ORDER BY "agent""#, vec![])
      .await
      .unwrap()
      .iter()
      .map(|row| row.try_get::<String>("", "agent").unwrap())
      .collect();

  assert_eq!(
    choices,
    ["checkout_core", "infra", "infra2"],
    "the choice follows its repository, the rest stay"
  );
  assert_eq!(std::fs::read_to_string(workbench(&ground, "core").join("kept")).unwrap(), "kept");
  assert!(!workbench(&ground, "infra").exists());

  assert_eq!(rename_repository(&ground, "infra", "core").await.unwrap(), Renamed::Nothing);
}

#[tokio::test]
async fn a_rename_to_another_repositorys_name_is_refused_and_to_a_supervisors_is_no_clash() {
  let scratch = Scratch::new().await;
  let db = scratch.db();
  let home = tempfile::tempdir().unwrap();
  let ground = ground_on(db.clone(), home.path());

  repository(db, "infra", "/repos/infra", &[]).await;
  repository(db, "taken", "/repos/taken", &[]).await;
  supervisor(db, "core", &[]).await;

  assert!(rename_repository(&ground, "infra", "taken").await.is_err());
  assert!(exactly_named(db, "infra").await.unwrap().is_some());

  // A supervisor's name and a repository's are two name spaces (docs/agents.md, 「Two axes」).
  assert_eq!(rename_repository(&ground, "infra", "core").await.unwrap(), Renamed::Now);
  assert!(exactly_named(db, "core").await.unwrap().is_some());
}

#[tokio::test]
async fn a_rename_waits_while_a_job_is_at_work_in_one_of_its_checkouts() {
  let scratch = Scratch::new().await;
  let db = scratch.db();
  let home = tempfile::tempdir().unwrap();
  let ground = ground_on(db.clone(), home.path());

  repository(db, "infra", "/repos/infra", &[]).await;
  job(&scratch, "infra", "running", None).await;

  assert_eq!(rename_repository(&ground, "infra", "core").await.unwrap(), Renamed::PutOff);
  assert!(exactly_named(db, "infra").await.unwrap().is_some());
}
