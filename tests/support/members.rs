//! The gateway's members file a test lays under a data root.

use std::path::Path;

use serde_json::{Value, json};

/// Members written as `(name, road, account)`, the road also the LiteLLM provider.
pub fn write(data_root: &Path, members: &[(&str, &str, Option<i64>)]) {
  let members: Vec<Value> = members
    .iter()
    .map(|(name, road, account)| {
      json!({ "name": name, "road": road, "provider": road, "model": name, "key_file": "llm.key", "account": account })
    })
    .collect();

  std::fs::create_dir_all(data_root.join("llm-gateway")).unwrap();
  std::fs::write(data_root.join("llm-gateway").join("members.json"), Value::Array(members).to_string())
    .unwrap();
}
