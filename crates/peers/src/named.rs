//! The peers agency calls by a plain address and a token, as the deployment's settings name them.

use std::collections::BTreeMap;

use credential::Credential;

fn setting<'a>(vars: &'a BTreeMap<String, String>, name: &str) -> Option<&'a str> {
  vars.get(name).map(String::as_str).map(str::trim).filter(|value| !value.is_empty())
}

/// Whether these settings stand a test's server: a ground a test stands reaches no peer, whatever its
/// environment names, so a test never posts into a room or a queue a person holds.
pub fn test_ground(vars: &BTreeMap<String, String>) -> bool {
  setting(vars, "BMO_TEST_GROUND").is_some_and(|set| set == "1")
}

/// The token a peer is called with: a value the deployment names, or the file it names.
pub fn token(vars: &BTreeMap<String, String>, variable: &str, file: &str) -> Option<String> {
  if test_ground(vars) {
    return None;
  }

  if let Some(token) = setting(vars, variable) {
    return Some(token.to_owned());
  }

  setting(vars, file)
    .and_then(|path| std::fs::read_to_string(path).ok())
    .map(|token| token.trim().to_owned())
    .filter(|token| !token.is_empty())
}

pub fn address(vars: &BTreeMap<String, String>, variable: &str) -> Option<String> {
  if test_ground(vars) {
    eprintln!("{variable}: a test ground reaches no peer; the call is not made");

    return None;
  }

  setting(vars, variable).map(|url| url.trim_end_matches('/').to_owned())
}

/// The credential a unit of the migrated set is called with (the receiver, the job service's shared caller): agency's own
/// key, `service:agency`, where the data root holds one, with the token the deployment names for it as the old token
/// a refusal of the key is asked again under (the `credential` crate); else that token alone. A ground a test stands
/// reaches no peer.
pub fn service_credential(
  vars: &BTreeMap<String, String>,
  callee: &'static str,
  variable: &str,
  file: &str,
) -> Option<Credential> {
  if test_ground(vars) {
    return None;
  }

  let old = token(vars, variable, file);
  let key = setting(vars, "BMO_DATA_DIR")
    .and_then(|root| tool_call::account_service::identity_key(std::path::Path::new(root)));

  match key {
    Some(key) => Some(Credential::new(callee, key).or_old(old)),
    None => old.map(|old| Credential::new(callee, old)),
  }
}
