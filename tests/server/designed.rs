//! The relations agency's own design holds (`relations.toml`): the file reads, every object stands in agency's
//! namespace, every subject is of a kind the account service takes in a declaration, and the declaration is made
//! under the unit's own key as the account service answers, a refusal said once and never waited on again.

use std::time::Duration;

use agency_server::designed::{RELATIONS, declare, lines, read};
use tool_call::account_service::{AccountService, Mode};

use crate::support::relations::Stub;

#[test]
fn the_relations_read_and_every_object_stands_in_agency_s_namespace() {
  let lines = lines().expect("the relations read");

  assert!(!lines.is_empty());

  for line in &lines {
    assert!(line.object.starts_with("agency/"), "{} stands outside agency's namespace", line.object);
    assert!(!line.why.trim().is_empty(), "{} {} names no why", line.relation, line.object);
    assert!(
      ["owner", "editor", "viewer", "member", "admin", "act_for"].contains(&line.relation.as_str()),
      "{}",
      line.relation
    );

    // Only a service, everyone, every person, the platform or an object stands as a subject; never a person, a unit
    // or a link by number.
    let subject = line.subject.as_str();
    let allowed = subject == "public:anyone"
      || subject == "user:*"
      || subject == "system:root"
      || subject.strip_prefix("service:").is_some_and(|namespace| !namespace.is_empty())
      || subject.starts_with("agency/");

    assert!(allowed, "{subject} is no subject a declaration takes");

    // An object standing for a whole kind takes these relations alone.
    if line.object.ends_with(":*") {
      assert!(
        ["viewer", "editor", "member", "act_for"].contains(&line.relation.as_str()),
        "{}",
        line.object
      );
    }
  }
}

#[test]
fn every_line_the_file_holds_is_read_and_no_unknown_field_hides_in_it() {
  let text = RELATIONS.replace("why = ", "reason = ");

  assert!(read(&text).is_err());
}

fn service(stub: &Stub, mode: Mode) -> AccountService {
  AccountService {
    address: stub.address.clone(),
    token: "relations-token".to_owned(),
    key: None,
    mode,
  }
}

#[tokio::test]
async fn the_declaration_is_made_under_the_unit_s_key_and_gives_its_callers_their_doors() {
  let stub = Stub::new().await;
  let data = tempfile::tempdir().unwrap();

  std::fs::create_dir_all(data.path().join("env/identity")).unwrap();
  std::fs::write(data.path().join("env/identity/agency.token"), "agency-key\n").unwrap();
  stub.key("agency-key", "agency");

  declare(&service(&stub, Mode::Console), data.path()).await;

  let declared = stub.declared();

  assert_eq!(declared.len(), 1);
  assert_eq!(declared[0].0, "agency");
  assert_eq!(declared[0].1["relations"].as_array().unwrap().len(), lines().unwrap().len());
}

#[tokio::test]
async fn a_declaration_the_service_refuses_is_said_and_never_asked_again() {
  let stub = Stub::new().await;
  let data = tempfile::tempdir().unwrap();

  std::fs::create_dir_all(data.path().join("env/identity")).unwrap();
  std::fs::write(data.path().join("env/identity/agency.token"), "agency-key").unwrap();
  stub.key("agency-key", "agency");
  stub.refusing_declarations(true);

  tokio::time::timeout(Duration::from_secs(20), declare(&service(&stub, Mode::Console), data.path()))
    .await
    .expect("a refusal ends the declaration");

  assert!(stub.declared().is_empty());
}

#[tokio::test]
async fn nothing_is_declared_where_the_unit_holds_no_key_or_the_platform_judges_nothing() {
  let stub = Stub::new().await;
  let data = tempfile::tempdir().unwrap();

  stub.key("agency-key", "agency");
  declare(&service(&stub, Mode::Console), data.path()).await;

  std::fs::create_dir_all(data.path().join("env/identity")).unwrap();
  std::fs::write(data.path().join("env/identity/agency.token"), "agency-key").unwrap();
  declare(&service(&stub, Mode::Standalone), data.path()).await;
  declare(&AccountService::default(), data.path()).await;

  assert!(stub.declared().is_empty());
}
