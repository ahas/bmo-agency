//! The account service's relations as agency asks them (docs/account-isolation.md, 「Relations」): one check, a
//! batch answered in the order asked, the idempotent write and removal of a tuple, each on the service's own token,
//! a check the service does not answer never taken as allowed, and the platform mode the data root keeps
//! (「The platform mode」): standalone judging nothing and asking nothing.

use tool_call::account_service::{AccountService, MODE_FILE, Mode};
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
    ..AccountService::default()
  });
  let wrong = Relations::new(AccountService {
    address: stub.address.clone(),
    token: "other".to_owned(),
    ..AccountService::default()
  });

  assert!(!unnamed.named());
  assert!(unnamed.check(&admin).await.is_err());
  assert!(wrong.check(&admin).await.is_err());
  assert!(wrong.write(&admin).await.is_err());

  stub.answering(false);

  assert!(stub.relations().check(&admin).await.is_err());
  assert!(stub.relations().checks(std::slice::from_ref(&admin)).await.is_err());
}

#[test]
fn the_mode_file_names_standalone_or_console_and_anything_else_is_console() {
  let root = tempfile::tempdir().unwrap();
  let keep = |text: &str| {
    std::fs::create_dir_all(root.path().join("env")).unwrap();
    std::fs::write(root.path().join(MODE_FILE), text).unwrap();
    Mode::read(root.path())
  };

  assert_eq!(Mode::read(root.path()), Mode::Console);
  assert_eq!(keep("standalone\n"), Mode::Standalone);
  assert_eq!(keep(" console "), Mode::Console);
  assert_eq!(keep("open"), Mode::Console);
  assert_eq!(keep(""), Mode::Console);
}

// "No call is made to the account service"
#[tokio::test]
async fn standalone_allows_every_check_and_writes_nothing_without_asking_the_service() {
  let stub = Stub::new().await;
  let tuple = Tuple::new(Subject::User(8), Relation::Owner, Kind::Supervisor.object("tester"));
  let standalone = |address: String| {
    Relations::new(AccountService {
      address,
      token: "token".to_owned(),
      key: None,
      mode: Mode::Standalone,
    })
  };

  stub.answering(false);

  for relations in [standalone(stub.address.clone()), standalone(String::new())] {
    assert!(!relations.judges());
    assert!(relations.check(&tuple).await.unwrap());
    assert!(relations.is_admin(9).await.unwrap());
    assert_eq!(relations.checks(&[tuple.clone(), Tuple::admin(9)]).await.unwrap(), [true, true]);
    relations.write(&tuple).await.unwrap();
    relations.remove(&tuple).await.unwrap();
  }

  assert!(stub.written().is_empty());
}

/// The `platform-mode` step this repository's deployment runs before the flip, as its declaration carries it.
fn deploy_step() -> String {
  let declaration = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/testbed.toml")).unwrap();
  let declared: toml::Value = toml::from_str(&declaration).unwrap();
  let steps = declared["deploy"]["step"].as_array().expect("the declaration's deploy steps");
  let step = steps
    .iter()
    .find(|step| step["id"].as_str() == Some("platform-mode"))
    .expect("the platform-mode step");
  assert_eq!(
    step["phase"].as_str(),
    Some("before-flip"),
    "written before any unit of the release starts"
  );
  step["command"].as_str().expect("the step's command").to_owned()
}

/// The step run over the data root `root`, as a deployment runs it.
fn deployed(root: &std::path::Path) {
  let ran = std::process::Command::new("sh")
    .arg("-c")
    .arg(deploy_step())
    .env("BMO_DATA_DIR", root)
    .stdin(std::process::Stdio::null())
    .status()
    .expect("the step runs");
  assert!(ran.success(), "the step ended {ran}");
}

/// A deployment writes the mode the install input declares by default, `console`, where the data root holds no
/// word for it, so no unit starts on a value nobody wrote; a word written there is left as it stands.
#[test]
fn a_deployment_writes_the_declared_mode_where_none_stands_and_keeps_a_written_one() {
  let scratch = tempfile::tempdir().unwrap();
  let root = scratch.path();
  let file = root.join("env/platform-mode");
  let _ = std::fs::remove_dir_all(root.join("env"));

  deployed(root);
  assert_eq!(std::fs::read_to_string(&file).unwrap(), "console\n", "a fresh data root");
  assert_eq!(Mode::read(root), Mode::Console);

  std::fs::write(&file, " \n").unwrap();
  deployed(root);
  assert_eq!(std::fs::read_to_string(&file).unwrap(), "console\n", "a file holding no word");

  std::fs::write(&file, "standalone\n").unwrap();
  deployed(root);
  assert_eq!(std::fs::read_to_string(&file).unwrap(), "standalone\n", "a written word stands");
  assert_eq!(Mode::read(root), Mode::Standalone);
  drop(scratch);
}
