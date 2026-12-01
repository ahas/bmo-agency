//! The registered models: present while the gateway's key file is private and holds a key; and the road a
//! standing Claude Code program is on, read from its records home and its base URL.

use std::collections::BTreeMap;
use std::os::unix::fs::PermissionsExt;

use harness_providers::registered::*;
use harness_providers::{Machine, Provider};

// The environment a standing Claude Code program was started on, handed its records home and the endpoint
// it was pointed at.
fn program_env(home: &str, base_url: Option<&str>) -> BTreeMap<String, String> {
  let mut env = BTreeMap::from([("CLAUDE_CONFIG_DIR".to_owned(), home.to_owned())]);

  if let Some(url) = base_url {
    env.insert("ANTHROPIC_BASE_URL".to_owned(), url.to_owned());
  }

  env
}

#[test]
fn the_key_file_answers_only_while_it_is_private_and_holds_a_key() {
  let dir = tempfile::tempdir().unwrap();
  let machine = Machine::with_env([], dir.path());
  let key = Registered::key_file(&machine);

  assert!(Registered.missing(&machine).is_some());

  std::fs::create_dir_all(key.parent().unwrap()).unwrap();
  std::fs::write(&key, "secret\n").unwrap();
  std::fs::set_permissions(&key, std::fs::Permissions::from_mode(0o644)).unwrap();
  assert!(Registered.missing(&machine).is_some());

  std::fs::set_permissions(&key, std::fs::Permissions::from_mode(0o600)).unwrap();
  assert_eq!(Registered.missing(&machine), None);

  std::fs::write(&key, "").unwrap();
  assert!(Registered.missing(&machine).is_some());
}

// A program's records home names the road it stands on, whichever road that is, and a home outside the
// roads' folder names none (docs/agent-control.md, 「The registered models through Claude Code on the
// gateway」).
#[test]
fn a_program_s_records_home_names_the_road_it_stands_on() {
  let dir = tempfile::tempdir().unwrap();
  let machine = Machine::with_env([], dir.path());
  let homes = dir.path().join("claude-roads");
  let road = |home: &str| road_home(&machine, &program_env(home, None));

  assert_eq!(
    road(&homes.join("registered").join("a-registration").to_string_lossy()),
    Some("registered".into())
  );
  assert_eq!(
    road(&homes.join("deepseek").join("deepseek-flash").to_string_lossy()),
    Some("deepseek".into())
  );
  assert_eq!(
    road(&homes.join("openrouter").join("vendor-model").to_string_lossy()),
    Some("openrouter".into())
  );
  assert_eq!(road("/somewhere/else"), None);
  assert_eq!(road(&homes.to_string_lossy()), None);
}

// Whether a program stands on a registration's road: its records home is a registration's, whichever
// endpoint it is pointed at, or it has no road home and its base URL is agency's gateway. Any other
// endpoint of its own leaves it on the Claude Code road.
#[test]
fn the_gateway_program_is_the_registrys_and_a_deepseek_accounts_is_claude_codes() {
  let dir = tempfile::tempdir().unwrap();
  let gateway = "http://gateway.test:9000";
  let machine = Machine::with_env([("BMO_LLM_GATEWAY_URL".to_owned(), gateway.to_owned())], dir.path());
  let registration = Registered::homes(&machine).join("member");
  let account = dir.path().join("env").join("deepseek");
  let on_road = |home: &str, url: Option<&str>| registered_road(&machine, &program_env(home, url));

  // A registration's own home, and a program handed no such home but pointed at the gateway's address.
  assert!(on_road(&registration.to_string_lossy(), Some(gateway)));
  assert!(on_road(&account.to_string_lossy(), Some(&format!("{gateway}/"))));

  // An endpoint of a Claude account's own — a DeepSeek one — under that account's home stays Claude Code's.
  assert!(!on_road(&account.to_string_lossy(), Some("https://api.deepseek.com/anthropic")));
  assert!(!on_road(&account.to_string_lossy(), None));

  // A registration's home names its road whichever endpoint it is pointed at.
  assert!(on_road(&registration.to_string_lossy(), Some("https://api.deepseek.com/anthropic")));
}

// A registration's effort words say whether it thinks, which Claude Code says as `medium` and `low`; a word
// that is no registration's has no Claude Code word (docs/own-llm.md, 「How requests go」).
#[test]
fn a_registrations_thinking_words_are_claude_codes_medium_and_low() {
  assert_eq!(Registered.claude_effort("thinking"), Some("medium"));
  assert_eq!(Registered.claude_effort("no-thinking"), Some("low"));
  assert_eq!(Registered.claude_effort("high"), None);
}
