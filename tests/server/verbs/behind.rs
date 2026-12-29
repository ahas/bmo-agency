//! What waits in a place for a later hook (`agency_server::verbs::behind`): the order and the bound it is
//! handed in, and whose it is.

use std::collections::BTreeMap;
use std::path::Path;

use agency_server::verbs::behind::{Left, collect, collect_later, leave};
use agency_server::verbs::hook_text::{Brief, HookText, Rank, limit, units};
use agency_server::verbs::session_key;
use agency_server::verbs::step_recall::after_call;
use serde_json::{Value, json};

fn piece(text: &str, rank: Rank) -> Left {
  Left {
    key: None,
    hand_key: None,
    text: text.to_owned(),
    brief: Some(Brief {
      book: "book:a".to_owned(),
      section: 0,
      rank,
    }),
    news: false,
  }
}

fn memory(place: &Path, text: &str) -> Left {
  Left {
    key: Some(session_key::current(place, "s")),
    hand_key: None,
    text: text.to_owned(),
    brief: None,
    news: false,
  }
}

fn hook(place: &Path, payload: &Value) -> String {
  let mut context = HookText::default();

  collect(place, payload, &mut context);
  collect_later(place, payload, &mut context);

  context.text().unwrap_or_default()
}

#[test]
fn memories_and_heads_go_ahead_of_what_is_needed_and_the_rest_last() {
  let place = tempfile::tempdir().unwrap();
  let whole_brief = Left {
    key: None,
    hand_key: None,
    text: "a brief of the old form".to_owned(),
    brief: None,
    news: false,
  };

  for left in [
    piece("later", Rank::Later),
    piece("needed", Rank::Needed),
    piece("head", Rank::Head),
    memory(place.path(), "memory"),
    whole_brief,
  ] {
    leave(place.path(), "s", &left).unwrap();
  }

  let payload = json!({ "session_id": "s" });

  assert_eq!(hook(place.path(), &payload), "head\n\nmemory\n\nneeded\n\nlater");
  assert_eq!(hook(place.path(), &payload), "");
}

#[test]
fn each_hook_stays_under_the_limit_and_every_piece_comes_once() {
  let place = tempfile::tempdir().unwrap();
  let texts: Vec<String> = (0..5).map(|at| format!("{at}{}", "x".repeat(2_999))).collect();

  for text in &texts {
    leave(place.path(), "s", &piece(text, Rank::Later)).unwrap();
  }

  let payload = json!({ "session_id": "s" });
  let handed = [hook(place.path(), &payload), hook(place.path(), &payload)];

  assert!(handed.iter().all(|one| units(one) <= limit()));
  assert_eq!(handed.join("\n\n"), texts.join("\n\n"));
  assert_eq!(hook(place.path(), &payload), "");
}

#[tokio::test]
async fn a_subagent_s_call_is_handed_its_own_pieces_alone() {
  let place = tempfile::tempdir().unwrap();

  leave(place.path(), "s", &piece("the session's", Rank::Needed)).unwrap();
  leave(place.path(), "s-a1", &piece("the subagent's", Rank::Later)).unwrap();

  let payload = json!({ "session_id": "s", "agent_id": "a1", "hook_event_name": "PostToolUse" });
  let answer = after_call(place.path(), &payload, &BTreeMap::new(), None, None).await.unwrap();
  let answer: Value = serde_json::from_str(&answer).unwrap();

  assert_eq!(answer["hookSpecificOutput"]["additionalContext"], "the subagent's");
  assert_eq!(hook(place.path(), &json!({ "session_id": "s" })), "the session's");
}
