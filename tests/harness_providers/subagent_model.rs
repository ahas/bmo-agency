//! Whether a road may name a subagent model (docs/provider-order.md, 「The subagent model」): each provider's own
//! answer, Claude Code's read against the catalogue of a login's directory.

use std::path::Path;

use harness_providers::claude_code::ClaudeCode;
use harness_providers::deepseek::DeepSeek;
use harness_providers::{Machine, Provider};
use serde_json::json;

async fn refusal(provider: &dyn Provider, dir: Option<&Path>, model: &str) -> Option<String> {
  let machine = Machine::with_env([], Path::new("/nonexistent"));

  provider.subagent_model_refusal(&machine, dir, model).await
}

/// Claude Code takes a family word and a model its catalogue holds, and refuses a model it does not hold
#[tokio::test]
async fn claude_code_takes_a_family_word_and_a_model_its_catalogue_holds() {
  let dir = tempfile::tempdir().unwrap();
  let place = dir.path().join("cache/model-catalog");
  let file = json!({
    "version": 2, "fetchedAt": 1000, "staleAt": 2000,
    "catalog": { "surface": "cc", "config": {
      "id": "cc", "models": [{ "id": "claude-haiku-5-5", "section": "main" }],
    } },
  });

  std::fs::create_dir_all(&place).unwrap();
  std::fs::write(place.join("a-cc.json"), file.to_string()).unwrap();

  assert_eq!(refusal(&ClaudeCode, Some(dir.path()), "haiku").await, None);
  assert_eq!(refusal(&ClaudeCode, Some(dir.path()), "claude-haiku-5-5").await, None);

  let unheld = refusal(&ClaudeCode, Some(dir.path()), "claude-haiku-9").await.unwrap();

  assert!(unheld.contains("claude-haiku-9"), "{unheld}");
  assert!(unheld.contains("haiku") && unheld.contains("claude-haiku-5-5"), "{unheld}");
  assert_eq!(
    refusal(&ClaudeCode, None, "claude-haiku-9").await,
    None,
    "an unread catalogue refuses nothing"
  );
}

/// a provider whose program reads no subagent model refuses every one
#[tokio::test]
async fn a_provider_whose_program_reads_none_refuses_every_one() {
  assert!(!DeepSeek.takes_subagent_model());
  assert!(refusal(&DeepSeek, None, "haiku").await.is_some());
}
