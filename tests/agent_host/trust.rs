//! A folder trusted in a login's configuration, the program's own questions settled beside it
//! (docs/agent-control.md, 「A send's end stops at a plugin recommendation」), by the module and as a work
//! node's setup runs it as `agent-host trust` (docs/work-nodes.md, 「The workplace on a node」).

use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::process::{Command, Output};

use agent_host::trust::{Trust, approve_key, config_file, mark_onboarded, ready_login, trust_folder};
use serde_json::Value;

#[test]
fn a_folder_is_written_trusted_with_every_other_entry_kept_in_its_order() {
  let dir = tempfile::tempdir().unwrap();
  let file = config_file(dir.path());

  std::fs::write(
    &file,
    "{\n  \"zeta\": 1,\n  \"projects\": {\n    \"/a\": { \"x\": 2 }\n  },\n  \"alpha\": true\n}\n",
  )
  .unwrap();

  assert_eq!(trust_folder(&file, "/a"), Trust::Written);
  assert_eq!(trust_folder(&file, "/a"), Trust::Trusted);

  let text = std::fs::read_to_string(&file).unwrap();
  let read: Value = serde_json::from_str(&text).unwrap();

  assert!(text.find("zeta").unwrap() < text.find("alpha").unwrap());
  assert_eq!(read["projects"]["/a"], serde_json::json!({ "x": 2, "hasTrustDialogAccepted": true }));
  assert!(!dir.path().join(".claude.json.lock").exists());
}

#[test]
fn trusting_a_folder_settles_the_programs_own_questions_and_a_trusted_folder_is_written_for_them_alone() {
  let dir = tempfile::tempdir().unwrap();
  let file = config_file(dir.path());

  std::fs::write(
    &file,
    "{\n  \"projects\": {\n    \"/a\": { \"hasTrustDialogAccepted\": true }\n  }\n}\n",
  )
  .unwrap();

  assert_eq!(trust_folder(&file, "/a"), Trust::Written);

  let read: Value = serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();

  assert_eq!(read["lspRecommendationDisabled"], Value::Bool(true));
  assert_eq!(read["resumeReturnDismissed"], Value::Bool(true));
  assert_eq!(read["projects"]["/a"], serde_json::json!({ "hasTrustDialogAccepted": true }));
  assert_eq!(trust_folder(&file, "/a"), Trust::Trusted);
  assert_eq!(trust_folder(&file, "/b"), Trust::Written);
}

#[test]
fn nothing_is_written_where_no_login_lives_or_the_file_is_no_configuration() {
  let dir = tempfile::tempdir().unwrap();
  let file = config_file(dir.path());

  assert_eq!(trust_folder(&config_file(&dir.path().join("none")), "/a"), Trust::NoConfigDir);
  std::fs::write(&file, "[1]").unwrap();
  assert_eq!(trust_folder(&file, "/a"), Trust::Unreadable);
}

fn trust(file: &Path, folder: &str) -> Output {
  Command::new(crate::support::binary::path("agent-host"))
    .arg("trust")
    .arg(file)
    .arg(folder)
    .output()
    .unwrap()
}

#[test]
fn a_checkout_is_trusted_once_in_the_logins_configuration_and_a_login_that_is_not_there_is_refused() {
  let root = tempfile::tempdir().unwrap();
  let config = root.path().join("login/.claude.json");

  std::fs::create_dir_all(config.parent().unwrap()).unwrap();

  let written = trust(&config, "/work/checkout");

  assert!(written.status.success());
  assert_eq!(
    String::from_utf8_lossy(&written.stdout).trim(),
    format!("/work/checkout: written in {}", config.display())
  );

  let again = trust(&config, "/work/checkout");

  assert!(again.status.success());
  assert!(String::from_utf8_lossy(&again.stdout).contains("/work/checkout: trusted in "));

  let refused = trust(&root.path().join("gone/.claude.json"), "/work/checkout");

  assert!(!refused.status.success());
  assert!(String::from_utf8_lossy(&refused.stdout).contains("no-config-dir"));
}

#[test]
fn a_configuration_directory_the_writer_may_not_write_in_is_given_up_at_once_rather_than_waited_on() {
  // SAFETY: geteuid reads the process's own user id and touches no memory.
  if unsafe { libc::geteuid() } == 0 {
    return;
  }

  let dir = tempfile::tempdir().unwrap();
  let shut = dir.path().join("home");

  std::fs::create_dir(&shut).unwrap();
  std::fs::set_permissions(&shut, std::fs::Permissions::from_mode(0o500)).unwrap();

  let file = config_file(&shut);
  let (trusted, onboarded) = (trust_folder(&file, "/a"), mark_onboarded(&file));

  std::fs::set_permissions(&shut, std::fs::Permissions::from_mode(0o700)).unwrap();

  assert_eq!(trusted, Trust::Unreadable);
  assert_eq!(onboarded, Trust::Unreadable);
  assert!(!shut.join(".claude.json.lock").exists());
}

// The CLI keeps a key it was told to use by its last twenty characters (docs/agent-control.md, 「A run on an
// api-key account stops at the custom API key question」).
#[test]
fn a_handed_key_is_approved_by_its_last_characters_and_taken_off_the_refused_keys() {
  let dir = tempfile::tempdir().unwrap();
  let file = config_file(dir.path());
  let key = "handed-key-0123456789abcdefghijKLMNOPQRST";
  let kept = "abcdefghijKLMNOPQRST";

  std::fs::write(
    &file,
    format!(
      "{{\n  \"zeta\": 1,\n  \"customApiKeyResponses\": {{ \"approved\": [\"other\"], \"rejected\": [\"{kept}\"] }}\n}}\n"
    ),
  )
  .unwrap();

  assert_eq!(approve_key(&file, key), Trust::Written);
  assert_eq!(approve_key(&file, key), Trust::Trusted);

  let read: Value = serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();

  assert_eq!(read["zeta"], 1);
  assert_eq!(
    read["customApiKeyResponses"],
    serde_json::json!({ "approved": ["other", kept], "rejected": [] })
  );
  assert_eq!(approve_key(&config_file(&dir.path().join("none")), key), Trust::NoConfigDir);
}

#[test]
fn a_login_readied_with_a_key_approves_it_and_one_without_writes_no_key() {
  let dir = tempfile::tempdir().unwrap();
  let keyed = config_file(&dir.path().join("keyed"));
  let plain = config_file(&dir.path().join("plain"));

  assert_eq!(ready_login(&keyed, Path::new("/a"), Some("short-key")), Trust::Written);
  assert_eq!(ready_login(&plain, Path::new("/a"), None), Trust::Written);

  let keyed: Value = serde_json::from_str(&std::fs::read_to_string(&keyed).unwrap()).unwrap();
  let plain: Value = serde_json::from_str(&std::fs::read_to_string(&plain).unwrap()).unwrap();

  assert_eq!(keyed["customApiKeyResponses"]["approved"], serde_json::json!(["short-key"]));
  assert_eq!(keyed["projects"]["/a"]["hasTrustDialogAccepted"], true);
  assert!(plain.get("customApiKeyResponses").is_none());
}
