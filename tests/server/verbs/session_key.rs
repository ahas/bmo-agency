//! The key of a resident program's session (docs/agent-control.md, 「The step recall」): its session id, renewed at
//! a compaction and kept for the session while the program carries others.

use std::path::Path;

use agency_server::verbs::session_key::{renew, stand, variables_file};
use serde_json::{Value, json};

fn session(id: &str) -> Value {
  json!({ "session_id": id })
}

fn named(place: &Path) -> Value {
  serde_json::from_str(&std::fs::read_to_string(variables_file(place)).unwrap()).unwrap()
}

#[test]
fn a_session_s_key_is_its_id_until_a_compaction_renews_it_and_is_kept_across_other_sessions() {
  let place = tempfile::tempdir().unwrap();
  let place = place.path();

  stand(place, &session("a"));
  stand(place, &session("a"));
  assert_eq!(named(place), json!({ "BMO_SESSION_KEY": "a" }));

  renew(place, &session("a"), 7);
  assert_eq!(named(place), json!({ "BMO_SESSION_KEY": "a:7" }));

  stand(place, &session("b"));
  assert_eq!(named(place), json!({ "BMO_SESSION_KEY": "b" }));

  stand(place, &session("a"));
  assert_eq!(named(place), json!({ "BMO_SESSION_KEY": "a:7" }));
}

#[test]
fn a_subagent_s_hook_and_one_naming_no_session_leave_the_key_as_it_stands() {
  let place = tempfile::tempdir().unwrap();
  let place = place.path();
  let subagent = json!({ "session_id": "b", "agent_id": "helper" });

  stand(place, &subagent);
  renew(place, &json!({}), 7);
  assert!(!variables_file(place).exists());

  stand(place, &session("a"));
  stand(place, &subagent);
  renew(place, &subagent, 7);
  stand(place, &json!({ "session_id": "" }));
  assert_eq!(named(place), json!({ "BMO_SESSION_KEY": "a" }));
}
