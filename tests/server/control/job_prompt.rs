//! A job's prompt carries two words of its item — what its work is to reach and the step of its plan the work
//! stands on — and nothing else of what the item says of itself (docs/api.md, 「assignments and jobs」).

use agency_server::control::work::prompt_of;
use serde_json::json;

#[test]
fn the_goal_and_the_step_under_way_stand_under_their_headings() {
  let prompt = prompt_of(
    &json!({
      "id": 12,
      "title": "Mend the guard",
      "goal": "The guard refuses a good command once.",
      "stage": "Write the refusal and the test that proves it.",
    }),
    None,
  );

  assert!(prompt.starts_with("# Mend the guard"), "{prompt}");
  assert!(prompt.contains("item #12"), "the item's number is named: {prompt}");
  assert!(prompt.contains("## Goal\n\nThe guard refuses a good command once.\n"), "{prompt}");
  assert!(
    prompt.contains("## Stage\n\nWrite the refusal and the test that proves it.\n"),
    "{prompt}"
  );
}

/// An item raised before a goal was one of its fields is answered as it was written, so its job opens on the one
/// text it holds.
#[test]
fn an_item_with_no_goal_is_carried_with_the_one_text_it_has() {
  let prompt =
    prompt_of(&json!({ "title": "An older row", "brief": "The text it was raised with." }), None);

  assert!(prompt.contains("The text it was raised with."), "{prompt}");
}

#[test]
fn an_item_holding_no_plan_leaves_its_job_on_its_goal_alone() {
  let prompt = prompt_of(&json!({ "title": "One stage", "goal": "Reach it whole.", "stage": "   " }), None);

  assert!(prompt.contains("## Goal"), "{prompt}");
  assert!(!prompt.contains("## Stage"), "an empty step is no section: {prompt}");
}

/// The words the item was asked in, what stands around its work, its notes and the plan whole reach no work: the
/// step under way is the one line of it a job is given (docs/job-review.md, 「Stages」).
#[test]
fn nothing_else_the_item_says_of_itself_reaches_a_prompt() {
  let prompt = prompt_of(
    &json!({
      "title": "Quiet",
      "goal": "Nothing beside it reaches the work.",
      "stage": "The one step under way.",
      "notes": ["a note told beside the item"],
      "workOrder": { "steps": ["a step already worked"] },
      "conversation": [{ "speakerName": "tester", "text": "the words it was asked in" }],
      "background": "what stands around the work",
    }),
    None,
  );

  for said in [
    "a note told beside the item",
    "a step already worked",
    "the words it was asked in",
    "what stands around the work",
    "Work order",
    "Notes",
  ] {
    assert!(!prompt.contains(said), "{said} stands in the prompt: {prompt}");
  }

  assert!(prompt.contains("The one step under way."), "{prompt}");
}
