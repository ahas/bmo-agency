//! A further instruction put on an item filed already (docs/api.md, 「assignments and jobs」): one save writes the
//! item's own words, the words the instruction was said in and the plan behind the work; what it names alone moves,
//! what it leaves stands, and the answer carries the judgement the save cannot make.

use agency_server::control::item_rewrites::{save_of, unsaid};
use axum::http::StatusCode;
use bmo_agency_client::{ConversationPiece, ItemRewriteAsk, PlanStep};
use policy::job_review::JOB_REVIEW;

fn ask(named: &[(&str, &str)]) -> ItemRewriteAsk {
  let words = |key: &str| named.iter().find(|(at, _)| *at == key).map(|(_, said)| (*said).to_owned());

  ItemRewriteAsk {
    agent_name: "chat-agent".to_owned(),
    place: None,
    item_id: 4546,
    goal: words("goal"),
    background: words("background"),
    conversation: vec![],
    steps: None,
    open: None,
    live_stage: None,
  }
}

fn piece(number: i64, said: &str) -> ConversationPiece {
  ConversationPiece {
    message_id: Some(number),
    speaker_name: "tester".to_owned(),
    at: Some(1_700_000_000_000 + number),
    text: said.to_owned(),
  }
}

/// The instruction's own words, the pieces this turn added and the plan whole behind the work go in one body, and
/// the actor is the supervisor the turn was carried by — never a name the model wrote.
#[test]
fn its_words_its_turn_s_messages_and_the_plan_behind_the_work_are_one_save() {
  let given = ItemRewriteAsk {
    steps: Some(vec![PlanStep::Line("Mend the console's read".to_owned())]),
    open: Some(false),
    ..ask(&[
      ("goal", "The console shows the three first."),
      ("background", "It shows them at a phone's width."),
    ])
  };
  let body = save_of("chat-agent", &given, &[piece(31, "show the three first")], &given.steps);

  assert_eq!(body["actorName"], "chat-agent");
  assert_eq!(body["goal"], "The console shows the three first.");
  assert_eq!(body["background"], "It shows them at a phone's width.");
  assert_eq!(body["conversation"][0]["messageId"], 31);
  assert_eq!(body["steps"].as_array().map(Vec::len), Some(1), "the plan whole as agency built it");
  assert_eq!(body["open"], false);
  assert!(body.get("liveStage").is_none(), "a mark left out is written nowhere");
}

/// A field the instruction leaves out is written nowhere, so it stands; `liveStage` given null is written as null,
/// which is what clears the mark.
#[test]
fn a_field_left_out_stands_and_a_mark_given_null_is_cleared() {
  let bare = save_of("chat-agent", &ask(&[]), &[], &None);

  assert_eq!(bare, serde_json::json!({ "actorName": "chat-agent" }), "only the actor is said: {bare}");

  for (said, expected) in [(Some(Some(3)), serde_json::json!(3)), (Some(None), serde_json::Value::Null)] {
    let given = ItemRewriteAsk {
      live_stage: said,
      ..ask(&[("goal", "Reach it.")])
    };
    let body = save_of("chat-agent", &given, &[], &None);

    assert_eq!(body["liveStage"], expected, "{said:?}");
  }

  let cleared = ItemRewriteAsk {
    live_stage: Some(None),
    ..ask(&[])
  };

  assert!(
    save_of("chat-agent", &cleared, &[], &None).get("goal").is_none(),
    "clearing a mark rewrites no goal"
  );
}

#[test]
fn an_instruction_naming_nothing_says_what_to_name() {
  let refused = unsaid(4546);

  assert_eq!(refused.status, StatusCode::BAD_REQUEST);
  assert!(
    refused.error.contains("goal") && refused.error.contains("background"),
    "{}",
    refused.error
  );
  assert!(
    refused
      .recourse
      .as_ref()
      .and_then(|said| said.next.as_deref())
      .is_some_and(|next| next.contains("plan_steps")),
    "steps alone go by the plan's own road: {refused:?}"
  );
}

/// The rule the save leaves to its orderer is said with the goal as the save left it, and it names the three
/// judgements: the stage standing, the work behind the work, and a new item where the goal cannot hold the ask.
#[test]
fn the_answer_carries_the_judgement_the_save_cannot_make() {
  let owes =
    policy::fill_marks(&JOB_REVIEW.rewrite_owes, &[("goal", "The console shows the three first.")]);

  assert!(owes.contains("The console shows the three first."), "{owes}");
  assert!(owes.contains("stage under way stands"), "{owes}");
  assert!(owes.contains("stop_job"), "{owes}");
  assert!(owes.contains("new item"), "{owes}");
  assert!(owes.contains("widens no step"), "a note is told as well: {owes}");
  assert!(!owes.contains('{'), "every mark is filled: {owes}");
}
