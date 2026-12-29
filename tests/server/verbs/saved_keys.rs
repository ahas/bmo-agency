//! `saved-keys` names what a saved file holds and never prints a value of it.

use std::fs;

use agency_server::verbs::saved_keys::saved_keys;

#[test]
fn the_key_names_of_a_saved_file_are_printed_and_no_value_of_it() {
  let root = tempfile::tempdir().unwrap();
  let env = root.path().join("env");

  fs::create_dir_all(env.join("users/7")).unwrap();
  for (name, text) in [
    ("service.env", "# a note\nexport SERVICE_TOKEN=hidden-one\nPORT=hidden-two\n"),
    ("web.toml", "[server]\ntoken = \"hidden-one\"\n[[hooks]]\nurl = \"hidden-two\"\n"),
    ("single.key", "hiddenValue=\n"),
    ("block.pem", "-----BEGIN KEY-----\nhidden=line\nmore\n-----END KEY-----\n"),
    ("broken.toml", "token = \"hidden-one\n"),
    ("users/7/own", "OWN_KEY=hidden-one\n"),
  ] {
    fs::write(env.join(name), text).unwrap();
  }
  fs::write(root.path().join("outside"), "A=hidden-one\n").unwrap();
  std::os::unix::fs::symlink(root.path().join("outside"), env.join("linked")).unwrap();

  let said = |name: &str| match saved_keys(root.path(), name) {
    Ok(answer) => answer.lines.join("\n"),
    Err(agency_server::verbs::VerbError::Refused(said)) => said,
    Err(_) => panic!("{name}"),
  };

  assert_eq!(said("service.env"), "SERVICE_TOKEN\nPORT");
  assert_eq!(said("web.toml"), "hooks.url\nserver.token");
  assert_eq!(said("users/7/own"), "OWN_KEY");
  for name in ["single.key", "block.pem"] {
    assert!(said(name).contains("holds no key names"), "{name}");
  }
  for name in ["broken.toml", "../outside", "linked", "/etc/hostname", "absent"] {
    assert!(said(name).starts_with("saved-keys:"), "{name}");
  }
  for name in ["single.key", "block.pem", "broken.toml", "linked", "../outside"] {
    assert!(!said(name).contains("hidden"), "{name}: {}", said(name));
  }
}
