//! Codex: its member road and its presence by the key files.

use std::os::unix::fs::PermissionsExt;
use std::path::Path;

use harness_providers::codex::*;
use harness_providers::{Headline, Machine, Provider, Window};
use serde_json::{Value, json};

fn private(path: &Path, text: &str) {
  std::fs::create_dir_all(path.parent().unwrap()).unwrap();
  std::fs::write(path, text).unwrap();
  std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600)).unwrap();
}

fn member(name: &str, label: &str) -> Value {
  json!({
    "name": name,
    "road": "codex",
    "label": label,
    "provider": "openai",
    "model": name,
    "api_base": "https://api.openai.com/v1",
    "key_file": "openai.key",
    "context_tokens": 400000,
    "answer_tokens": 32768,
    "thinking": true
  })
}

fn machine_with_members(dir: &Path, members: Value) -> Machine {
  let machine = Machine::with_env([], dir);
  private(&dir.join("env").join("llm-gateway.key"), "gateway\n");
  private(&dir.join("env").join("openai.key"), "secret\n");
  std::fs::create_dir_all(dir.join("llm-gateway")).unwrap();
  std::fs::write(dir.join("llm-gateway").join("members.json"), members.to_string()).unwrap();

  machine
}

#[test]
fn a_member_road_reads_no_window() {
  let window = |name, duration_minutes| Window {
    name,
    duration_minutes,
  };

  assert_eq!(Codex.headline(&[window("codex:codex:primary", Some(300))]), Headline::default());
  assert_eq!(Codex.headline(&[]), Headline::default());
}

#[tokio::test]
async fn the_catalogue_is_the_members_its_road_holds() {
  let dir = tempfile::tempdir().unwrap();
  let machine = machine_with_members(
    dir.path(),
    json!([member("gpt-5.6-sol", "GPT-5.6 Sol"), member("gpt-5.6-terra", "GPT-5.6 Terra")]),
  );
  let offered = Codex.offered(&machine, None, 0.0).await.unwrap();
  let ids: Vec<&str> = offered.models.iter().map(|one| one.id.as_str()).collect();

  assert_eq!(ids, ["gpt-5.6-sol", "gpt-5.6-terra"]);
}

#[test]
fn the_key_files_answer_only_while_they_are_private_and_hold_keys() {
  let dir = tempfile::tempdir().unwrap();
  let machine = Machine::with_env([], dir.path());

  assert_eq!(Codex.missing(&machine).unwrap().code, "codex-key-unusable");

  private(&dir.path().join("env").join("llm-gateway.key"), "gateway\n");
  private(&dir.path().join("env").join("openai.key"), "secret\n");
  std::fs::create_dir_all(dir.path().join("llm-gateway")).unwrap();
  std::fs::write(
    dir.path().join("llm-gateway").join("members.json"),
    json!([member("gpt-5.6-sol", "GPT-5.6 Sol")]).to_string(),
  )
  .unwrap();

  assert_eq!(Codex.missing(&machine), None);

  std::fs::set_permissions(
    dir.path().join("env").join("openai.key"),
    std::fs::Permissions::from_mode(0o644),
  )
  .unwrap();
  assert!(Codex.missing(&machine).is_some());
}

// A Codex run whose road turns thinking off goes out at `low`, as its row of the effort table says; otherwise a level
// the run chose reaches it where its model takes it, and the mapping's word stands (docs/provider-order.md, 「Effort
// and thinking」).
#[test]
fn a_codex_run_that_must_not_think_goes_out_at_low() {
  let levels = vec!["low".to_owned(), "medium".to_owned(), "high".to_owned()];

  assert_eq!(Codex.run_effort(Some("high"), Some(false), Some("medium"), &levels), Some("low".into()));
  assert_eq!(
    Codex.run_effort(Some("high"), Some(true), Some("medium"), &levels),
    Some("medium".into())
  );
  assert_eq!(Codex.run_effort(Some("high"), None, Some("max"), &levels), Some("high".into()));
  assert_eq!(Codex.claude_effort("low"), Some("low"));
}
