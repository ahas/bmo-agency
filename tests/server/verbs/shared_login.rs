//! The one SSH connection a run of a node's commands shares (docs/work-nodes.md, 「The workplace on a node」).

use std::os::unix::fs::PermissionsExt;

use agency_server::verbs::work_node::SharedLogin;

fn login() -> Vec<String> {
  ["-o", "BatchMode=yes", "tester@node"].map(str::to_owned).to_vec()
}

#[test]
fn the_socket_folder_is_made_private_before_the_login_names_it() {
  let dir = tempfile::tempdir().unwrap();
  let runtime = dir.path().join("run").join("user");
  let shared = SharedLogin::under(&runtime, login()).login;
  let folder = runtime.join("agency");

  assert_eq!(std::fs::metadata(&folder).unwrap().permissions().mode() & 0o777, 0o700);
  assert!(shared.contains(&format!("ControlPath={}/ssh-%C", folder.display())), "{shared:?}");
  assert!(shared.iter().any(|word| word == "ControlMaster=auto"));
  assert!(shared.iter().any(|word| word == "ControlPersist=60"));
  assert_eq!(shared.last().map(String::as_str), Some("tester@node"));
}

#[test]
fn a_login_whose_socket_folder_cannot_be_made_shares_no_connection() {
  let dir = tempfile::tempdir().unwrap();
  let runtime = dir.path().join("taken");

  std::fs::write(&runtime, "").unwrap();

  assert_eq!(SharedLogin::under(&runtime, login()).login, login());
}
