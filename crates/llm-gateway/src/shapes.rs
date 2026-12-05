//! What each program session's request opens with, its system prompt and its tool list, kept so a change of
//! either within one session is written to the log (docs/own-llm.md, 「A session's opening」): an engine
//! reuses only the bytes a request shares from its start with the one before, so a session whose opening
//! changes is computed again whole.

use std::collections::{BTreeMap, HashMap};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::sync::Mutex;

use serde_json::Value;

// How many sessions' openings are held; past it the store is begun again, since a session gone quiet is no loss.
const HELD_SESSIONS: usize = 512;
// How much of the system prompt around its first changed character the log line quotes.
const QUOTED: usize = 60;

#[derive(Clone)]
struct Opening {
  system: String,
  tools: BTreeMap<String, u64>,
  order: Vec<String>,
}

/// The openings of the sessions seen lately, by session.
#[derive(Default)]
pub struct Shapes {
  held: Mutex<HashMap<String, Opening>>,
}

fn hashed(value: &Value) -> u64 {
  let mut hasher = DefaultHasher::new();
  value.to_string().hash(&mut hasher);
  hasher.finish()
}

fn opening(body: &Value) -> Opening {
  let system = match body.get("system") {
    Some(Value::String(text)) => text.clone(),
    Some(Value::Array(blocks)) => blocks
      .iter()
      .filter_map(|block| block.get("text").and_then(Value::as_str))
      .collect::<Vec<_>>()
      .join("\n"),
    _ => String::new(),
  };
  let mut tools = BTreeMap::new();
  let mut order = Vec::new();

  for tool in body.get("tools").and_then(Value::as_array).into_iter().flatten() {
    let name = tool.get("name").and_then(Value::as_str).unwrap_or_default().to_owned();
    let mut definition = tool.clone();

    // A cache mark moves with the request's end and is no part of what the engine reads.
    if let Some(fields) = definition.as_object_mut() {
      fields.remove("cache_control");
    }

    order.push(name.clone());
    tools.insert(name, hashed(&definition));
  }

  Opening {
    system,
    tools,
    order,
  }
}

// The system prompt around its first character unlike the one before, both sides quoted.
fn system_change(before: &str, now: &str) -> String {
  let at = before.chars().zip(now.chars()).take_while(|(one, other)| one == other).count();
  let quote =
    |text: &str| text.chars().skip(at.saturating_sub(QUOTED / 2)).take(QUOTED).collect::<String>();

  format!(
    "its system prompt ({} -> {} characters) first differs at character {at}: {:?} -> {:?}",
    before.chars().count(),
    now.chars().count(),
    quote(before),
    quote(now)
  )
}

fn tools_change(before: &Opening, now: &Opening) -> Option<String> {
  let added: Vec<&str> = now
    .tools
    .keys()
    .filter(|name| !before.tools.contains_key(*name))
    .map(String::as_str)
    .collect();
  let removed: Vec<&str> = before
    .tools
    .keys()
    .filter(|name| !now.tools.contains_key(*name))
    .map(String::as_str)
    .collect();
  let changed: Vec<&str> = now
    .tools
    .iter()
    .filter(|(name, hash)| before.tools.get(*name).is_some_and(|held| held != *hash))
    .map(|(name, _)| name.as_str())
    .collect();
  let reordered = added.is_empty() && removed.is_empty() && before.order != now.order;

  if added.is_empty() && removed.is_empty() && changed.is_empty() && !reordered {
    return None;
  }

  Some(format!(
    "its tools changed: added {added:?}, removed {removed:?}, redefined {changed:?}{}",
    if reordered { ", reordered" } else { "" }
  ))
}

impl Shapes {
  /// The words of what changed in `session`'s opening since its last request, none where nothing did or the
  /// session is new; the body is kept as its opening from now on.
  pub fn changed(&self, session: &str, body: &[u8]) -> Option<String> {
    let body: Value = serde_json::from_slice(body).ok()?;
    let now = opening(&body);
    let mut held = self.held.lock().unwrap_or_else(std::sync::PoisonError::into_inner);

    if held.len() >= HELD_SESSIONS && !held.contains_key(session) {
      held.clear();
    }

    let before = held.insert(session.to_owned(), now.clone())?;
    let mut said = vec![];

    if before.system != now.system {
      said.push(system_change(&before.system, &now.system));
    }

    said.extend(tools_change(&before, &now));

    (!said.is_empty()).then(|| said.join("; "))
  }
}
