//! The account service's relations as agency asks them (docs/account-isolation.md, 「Relations」): one check, a
//! batch answered in the order asked, the idempotent write and removal of a tuple, each on the service's own token,
//! and a check the service does not answer never taken as allowed.

use tool_call::account_service::AccountService;
use tool_call::relations::{Kind, Relation, Relations, Subject, Tuple};

use crate::support::relations::Stub;

#[tokio::test]
async fn a_tuple_written_holds_with_what_it_implies_and_a_batch_answers_in_order() {
  let stub = Stub::new().await;
  let relations = stub.relations();
  let supervisor = Kind::Supervisor.object("tester");
  let owner = Tuple::new(Subject::User(8), Relation::Owner, supervisor.clone());

  relations.write(&owner).await.unwrap();
  relations.write(&owner).await.unwrap();
  stub.admin(3);

  assert!(stub.written().contains(&owner));
  assert!(
    relations
      .check(&Tuple::new(Subject::User(8), Relation::Editor, supervisor.clone()))
      .await
      .unwrap()
  );
  assert!(relations.is_admin(3).await.unwrap());
  assert!(!relations.is_admin(8).await.unwrap());
  assert_eq!(
    relations
      .checks(&[
        Tuple::new(Subject::User(9), Relation::Viewer, supervisor.clone()),
        Tuple::new(Subject::User(8), Relation::Viewer, supervisor.clone()),
        Tuple::admin(3),
      ])
      .await
      .unwrap(),
    [false, true, true]
  );
  assert_eq!(relations.checks(&[]).await.unwrap(), Vec::<bool>::new());

  relations.remove(&owner).await.unwrap();
  relations.remove(&owner).await.unwrap();

  assert!(
    !relations
      .check(&Tuple::new(Subject::User(8), Relation::Editor, supervisor))
      .await
      .unwrap()
  );
}

// "nothing is allowed on an unanswered check"
#[tokio::test]
async fn a_service_unnamed_refusing_the_token_or_not_answering_answers_no_check() {
  let stub = Stub::new().await;
  let admin = Tuple::admin(3);

  stub.admin(3);

  let unnamed = Relations::new(AccountService {
    address: String::new(),
    token: String::new(),
  });
  let wrong = Relations::new(AccountService {
    address: stub.address.clone(),
    token: "other".to_owned(),
  });

  assert!(!unnamed.named());
  assert!(unnamed.check(&admin).await.is_err());
  assert!(wrong.check(&admin).await.is_err());
  assert!(wrong.write(&admin).await.is_err());

  stub.answering(false);

  assert!(stub.relations().check(&admin).await.is_err());
  assert!(stub.relations().checks(std::slice::from_ref(&admin)).await.is_err());
}
