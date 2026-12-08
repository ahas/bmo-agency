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
