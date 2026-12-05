//! What a Messages request carries back of the model's own thinking, for an engine served at an OpenAI chat address
//! (docs/own-llm.md, 「How requests go」). Claude Code sends every earlier answer back whole, its thinking blocks
//! with it; Anthropic's API sets them aside, but an engine behind the chat address reads them as prompt, so a session
//! that thinks at length carries all of it on every request. Each assistant message goes out without its thinking,
//! the same way on every request, so what an engine has cached of a session stays its prefix.

use serde_json::Value;

/// The block kinds that are thinking.
const THINKING: [&str; 2] = ["thinking", "redacted_thinking"];

/// The request's body with every assistant message's thinking blocks taken out, or none where it holds none to take
/// or is no Messages body. A message that held thinking alone keeps it, so no message is left empty.
pub fn without_thinking(body: &[u8]) -> Option<Vec<u8>> {
  let mut request: Value = serde_json::from_slice(body).ok()?;
  let messages = request.get_mut("messages")?.as_array_mut()?;
  let mut taken = false;

  for message in messages.iter_mut() {
    if message.get("role").and_then(Value::as_str) != Some("assistant") {
      continue;
    }

    let Some(blocks) = message.get_mut("content").and_then(Value::as_array_mut) else {
      continue;
    };
    let thinking = |block: &Value| {
      block.get("type").and_then(Value::as_str).is_some_and(|kind| THINKING.contains(&kind))
    };

    if blocks.iter().any(thinking) && !blocks.iter().all(thinking) {
      blocks.retain(|block| !thinking(block));
      taken = true;
    }
  }

  taken.then(|| serde_json::to_vec(&request).expect("a body read is written"))
}
