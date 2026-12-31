//! The owner relations agency writes to the account service (docs/account-isolation.md, 「Relations」): each row filed
//! under an account or a unit has its owner written, a row moved or gone has the one agency wrote removed, a tuple
//! agency did not write is left alone, and what the service did not take is written on the next pass. A
//! standalone deployment (「The platform mode」) writes none, and the delegation chain unnamed says nothing there,
//! while in console mode it answers nothing at all.

use agency_server::relations::{Kind, Reconciled, Relation, Subject, Tuple, reconcile};

use crate::support::grounds::ground_on;
use crate::support::relations::Stub;
use crate::support::rows;
use crate::support::scratch::Scratch;

#[tokio::test(flavor = "multi_thread")]
async fn each_owned_row_s_owner_is_written_once_and_taken_back_when_it_moves() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let db = scratch.db();
  let stub = Stub::new().await;

  stub.name_to(&home.path().join("data"));
  stub.admin(3);

  let ground = ground_on(db.clone(), home.path());
  let supervisor = Kind::Supervisor.object("tester");
  let repository = Kind::Repository.object("tools");

  rows::supervisor(db, "tester", &[("owner_account", 8i64.into())]).await;
  rows::repository(db, "tools", "/repos/tools", &[("owner_unit", 4i64.into())]).await;

  let first = reconcile(&ground).await.unwrap();

  assert!(first.written >= 2, "{first:?}");
  // The relation written for a row is `owner`, which the account service's rules read to give the heads above
  // the owner and the platform administrators `admin` on it; none other is written for a row.
  assert!(
    stub
      .written()
      .iter()
      .filter(|tuple| tuple.object != agency_server::relations::PLATFORM)
      .all(|tuple| tuple.relation == Relation::Owner),
    "{:?}",
    stub.written()
  );
  assert!(
    stub
      .written()
      .contains(&Tuple::new(Subject::User(8), Relation::Owner, supervisor.clone()))
  );
  assert!(
    stub
      .written()
      .contains(&Tuple::new(Subject::Unit(4), Relation::Owner, repository.clone()))
  );
  assert_eq!(reconcile(&ground).await.unwrap(), Reconciled::default());

  scratch
    .run(r#"UPDATE "supervisors" SET "owner_account" = 9 WHERE "name" = 'tester'"#, vec![])
    .await;
  scratch.run(r#"DELETE FROM "repositories" WHERE "name" = 'tools'"#, vec![]).await;

  assert_eq!(
    reconcile(&ground).await.unwrap(),
    Reconciled {
      written: 1,
      removed: 2
    }
  );
  assert!(
    stub
      .written()
      .contains(&Tuple::new(Subject::User(9), Relation::Owner, supervisor.clone()))
  );
  assert!(!stub.written().contains(&Tuple::new(Subject::User(8), Relation::Owner, supervisor)));
  assert!(!stub.written().iter().any(|tuple| tuple.object == repository));
  assert!(stub.written().contains(&Tuple::admin(3)));
}

#[tokio::test(flavor = "multi_thread")]
async fn an_owner_the_service_did_not_take_is_written_on_the_next_pass() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let db = scratch.db();
  let stub = Stub::new().await;

  stub.name_to(&home.path().join("data"));

  let ground = ground_on(db.clone(), home.path());
  let owner = Tuple::new(Subject::User(8), Relation::Owner, Kind::Supervisor.object("tester"));

  rows::supervisor(db, "tester", &[("owner_account", 8i64.into())]).await;
  stub.answering(false);

  assert_eq!(reconcile(&ground).await.unwrap().written, 0);

  stub.answering(true);

  assert!(reconcile(&ground).await.unwrap().written >= 1);
  assert!(stub.written().contains(&owner));
}

#[tokio::test(flavor = "multi_thread")]
async fn an_owner_of_no_account_is_written_once_and_an_unknown_one_again() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let db = scratch.db();
  let stub = Stub::new().await;

  stub.name_to(&home.path().join("data"));
  stub.missing(Subject::User(8), true).missing(Subject::User(9), false);

  let ground = ground_on(db.clone(), home.path());
  let gone = Tuple::new(Subject::User(8), Relation::Owner, Kind::Supervisor.object("gone"));
  let unknown = Tuple::new(Subject::User(9), Relation::Owner, Kind::Supervisor.object("unknown"));

  rows::supervisor(db, "gone", &[("owner_account", 8i64.into())]).await;
  rows::supervisor(db, "unknown", &[("owner_account", 9i64.into())]).await;
  reconcile(&ground).await.unwrap();
  // A narrower pass between two full ones forgets nothing outside its own scope.
  agency_server::relations::reconcile_runs(&ground).await.unwrap();
  reconcile(&ground).await.unwrap();

  assert_eq!(stub.writes_asked(&gone), 1);
  assert_eq!(stub.writes_asked(&unknown), 2);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_deployment_naming_no_account_service_writes_nothing() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();

  rows::supervisor(scratch.db(), "tester", &[("owner_account", 8i64.into())]).await;

  let ground = ground_on(scratch.db().clone(), home.path());

  assert_eq!(reconcile(&ground).await.unwrap(), Reconciled::default());
  assert_eq!(scratch.count(r#"SELECT count(*) FROM "relation_writes""#, vec![]).await, 0);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_node_a_unit_holds_is_written_as_the_unit_s_own() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let stub = Stub::new().await;

  stub.name_to(&home.path().join("data"));

  let ground = ground_on(scratch.db().clone(), home.path());
  let owner = Tuple::new(Subject::Unit(4), Relation::Owner, Kind::Node.object("lab-node"));

  scratch
    .run(
      r#"INSERT INTO "unit_nodes" ("unit", "node", "set_at") VALUES (4, 'lab-node', 0)"#,
      vec![],
    )
    .await;

  assert!(reconcile(&ground).await.unwrap().written >= 1);
  assert!(stub.written().contains(&owner), "{:?}", stub.written());

  scratch.run(r#"DELETE FROM "unit_nodes""#, vec![]).await;

  assert!(reconcile(&ground).await.unwrap().removed >= 1);
  assert!(!stub.written().contains(&owner));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_standalone_deployment_writes_no_owner() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let db = scratch.db();
  let stub = Stub::new().await;
  let data = home.path().join("data");

  stub.name_to(&data);
  std::fs::write(data.join(tool_call::account_service::MODE_FILE), "standalone\n").unwrap();
  rows::supervisor(db, "tester", &[("owner_account", 8i64.into())]).await;

  let ground = ground_on(db.clone(), home.path());

  assert_eq!(reconcile(&ground).await.unwrap(), Reconciled::default());
  assert!(stub.written().is_empty());
}

#[tokio::test]
async fn an_unnamed_chain_says_nothing_in_standalone_and_answers_nothing_in_console() {
  use agency_server::chain::{Subject, resolve};
  use tool_call::account_service::{AccountService, Mode};

  let unnamed = |mode| AccountService {
    mode,
    ..AccountService::default()
  };

  assert_eq!(resolve(&unnamed(Mode::Standalone), "a.kind", Subject::Person(7)).await, Ok(None));
  assert!(resolve(&unnamed(Mode::Console), "a.kind", Subject::Person(7)).await.is_err());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_row_no_one_owns_is_owned_by_the_platform() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let db = scratch.db();
  let stub = Stub::new().await;

  stub.name_to(&home.path().join("data"));

  let ground = ground_on(db.clone(), home.path());

  rows::supervisor(db, "ownerless", &[("owner_account", Option::<i64>::None.into())]).await;
  rows::repository(db, "common", "/repos/common", &[("owner_account", Option::<i64>::None.into())]).await;
  reconcile(&ground).await.unwrap();

  for object in [Kind::Supervisor.object("ownerless"), Kind::Repository.object("common")] {
    assert!(
      stub.written().contains(&Tuple::new(Subject::System, Relation::Owner, object.clone())),
      "{object}: {:?}",
      stub.written()
    );
  }

  // Given an owner, the row is the platform's no more.
  scratch
    .run(r#"UPDATE "supervisors" SET "owner_account" = 8 WHERE "name" = 'ownerless'"#, vec![])
    .await;
  reconcile(&ground).await.unwrap();

  assert!(!stub.written().contains(&Tuple::new(
    Subject::System,
    Relation::Owner,
    Kind::Supervisor.object("ownerless")
  )));
  assert!(stub.written().contains(&Tuple::new(
    Subject::User(8),
    Relation::Owner,
    Kind::Supervisor.object("ownerless")
  )));
}

#[tokio::test(flavor = "multi_thread")]
async fn an_open_run_acts_for_its_owner_for_as_long_as_it_is_open() {
  use agency_server::run_ledger::{Closing, Opening, close, open};

  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let db = scratch.db();
  let stub = Stub::new().await;

  stub.name_to(&home.path().join("data"));

  let ground = ground_on(db.clone(), home.path());

  rows::supervisor(db, "tester", &[("owner_account", 8i64.into())]).await;
  rows::supervisor(db, "ownerless", &[("owner_account", Option::<i64>::None.into())]).await;

  let opening = |agent: &str, unit: &str| Opening {
    agent: agent.to_owned(),
    kind: agency_server::run_log::AgentKind::Supervisor,
    chat_id: None,
    work_unit: unit.to_owned(),
    depth: 0,
    cap_ms: None,
    started_at: agency_server::now_ms(),
    started_by: None,
    search_id: None,
    round: None,
    message_id: None,
    title: None,
    stage: None,
    carried: false,
  };
  let run = open(db, &opening("tester", "unit-a")).await.unwrap();
  let none = open(db, &opening("ownerless", "unit-b")).await.unwrap();
  let acts = |run: i64| Tuple::new(Subject::Run(run), Relation::ActFor, "agency/user:8");

  agency_server::relations::reconcile_runs(&ground).await.unwrap();

  assert!(stub.written().contains(&acts(run)), "{:?}", stub.written());
  // A run of no account acts for no one.
  assert!(!stub.written().iter().any(|tuple| tuple.subject == Subject::Run(none)));
  assert_eq!(agency_server::relations::reconcile_runs(&ground).await.unwrap(), Reconciled::default());

  close(
    db,
    run,
    &Closing {
      finished_at: agency_server::now_ms(),
      outcome: "done".to_owned(),
      context_tokens: None,
      spent: None,
    },
  )
  .await
  .unwrap();
  agency_server::relations::reconcile_runs(&ground).await.unwrap();

  assert!(!stub.written().contains(&acts(run)));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_run_acts_for_its_owner_from_the_moment_it_opens_to_the_moment_it_ends() {
  use agency_server::run_ledger::{Closing, Opening, end, start};

  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let db = scratch.db();
  let stub = Stub::new().await;

  stub.name_to(&home.path().join("data"));

  let ground = ground_on(db.clone(), home.path());

  rows::supervisor(db, "tester", &[("owner_account", 8i64.into())]).await;
  rows::supervisor(db, "ownerless", &[("owner_account", Option::<i64>::None.into())]).await;

  let opening = |agent: &str, unit: &str| Opening {
    agent: agent.to_owned(),
    kind: agency_server::run_log::AgentKind::Supervisor,
    chat_id: None,
    work_unit: unit.to_owned(),
    depth: 0,
    cap_ms: None,
    started_at: agency_server::now_ms(),
    started_by: None,
    search_id: None,
    round: None,
    message_id: None,
    title: None,
    stage: None,
    carried: false,
  };
  let acts = |run: i64| Tuple::new(Subject::Run(run), Relation::ActFor, "agency/user:8");
  let run = start(&ground, &opening("tester", "unit-a")).await.unwrap();
  let none = start(&ground, &opening("ownerless", "unit-b")).await.unwrap();

  // No beat has passed: the opening itself wrote the right, and a run of no account got none.
  assert!(stub.written().contains(&acts(run)), "{:?}", stub.written());
  assert!(!stub.written().iter().any(|tuple| tuple.subject == Subject::Run(none)));

  let closing = Closing {
    finished_at: agency_server::now_ms(),
    outcome: "done".to_owned(),
    context_tokens: None,
    spent: None,
  };

  end(&ground, run, &closing).await.unwrap();

  assert!(!stub.written().contains(&acts(run)), "{:?}", stub.written());
  assert_eq!(scratch.count(r#"SELECT count(*) FROM "relation_writes""#, vec![]).await, 0);

  // A run closed again keeps its closing and has no right left to take.
  assert!(end(&ground, run, &closing).await.is_err());
  assert!(!stub.written().contains(&acts(run)));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_shared_pair_holds_each_memory_until_it_is_taken_off() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let db = scratch.db();
  let stub = Stub::new().await;

  stub.name_to(&home.path().join("data"));

  let ground = ground_on(db.clone(), home.path());

  for name in ["one", "two"] {
    rows::supervisor(db, name, &[("owner_account", 8i64.into())]).await;
  }

  reconcile(&ground).await.unwrap();

  let owners = stub.written();
  let held = |reader: &str, read: &str| {
    Tuple::new(Subject::Supervisor(reader.to_owned()), Relation::Viewer, Kind::Memory.object(read))
  };

  scratch
    .run(
      r#"INSERT INTO "supervisor_memory_shares" ("first", "second", "set_by", "set_at")
         VALUES ('one', 'two', 'tester', 0)"#,
      vec![],
    )
    .await;

  assert_eq!(reconcile(&ground).await.unwrap().written, 2);
  assert!(stub.written().contains(&held("one", "two")));
  assert!(stub.written().contains(&held("two", "one")));

  scratch.run(r#"DELETE FROM "supervisor_memory_shares""#, vec![]).await;

  assert_eq!(reconcile(&ground).await.unwrap().removed, 2);
  assert_eq!(stub.written(), owners);
}
