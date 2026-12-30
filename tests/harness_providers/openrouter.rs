//! OpenRouter: its presence by the key.

use std::os::unix::fs::PermissionsExt;
use std::path::Path;

use harness_providers::openrouter::*;
use harness_providers::{Machine, Provider};
use serde_json::json;

#[test]
fn the_gateway_and_member_key_files_are_the_whole_of_its_presence() {
  let dir = tempfile::tempdir().unwrap();
  let machine = Machine::with_env([], dir.path());

  assert_eq!(OpenRouter.missing(&machine).unwrap().code, "openrouter-key-unusable");

  let private = |path: &Path, text: &str| {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600)).unwrap();
  };
  private(&dir.path().join("env").join("llm-gateway.key"), "gateway\n");
  private(&dir.path().join("env").join("openrouter.key"), "secret\n");
  std::fs::create_dir_all(dir.path().join("llm-gateway")).unwrap();
  std::fs::write(
    dir.path().join("llm-gateway").join("members.json"),
    json!([{
      "name": "vendor-model",
      "road": "openrouter",
      "provider": "openrouter",
      "model": "vendor/model",
      "api_base": "https://openrouter.ai/api/v1",
      "key_file": "openrouter.key",
      "context_tokens": 131072,
      "answer_tokens": 16384,
      "thinking": true
    }])
    .to_string(),
  )
  .unwrap();

  assert_eq!(OpenRouter.missing(&machine), None);

  std::fs::set_permissions(
    dir.path().join("env").join("openrouter.key"),
    std::fs::Permissions::from_mode(0o644),
  )
  .unwrap();
  assert!(OpenRouter.missing(&machine).is_some());
}
