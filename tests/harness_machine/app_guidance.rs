//! The places of agency's texts the apps' pieces fill (`harness_machine::app_guidance`).

use harness_machine::app_guidance::{Guidance, Piece};
use policy::chat_line::TalkDuty;

fn piece(part: &str, text: &str) -> Piece {
  Piece {
    part: part.into(),
    text: text.into(),
    ..Piece::default()
  }
}

#[test]
fn a_marked_place_takes_its_pieces_and_one_with_none_leaves_no_blank_behind() {
  let guidance = Guidance(vec![piece("tags", "[one]: first."), piece("tags", "[two]: second.")]);
  let fill = |text: &str| guidance.fill(text, &["tags", "self"], None);

  assert_eq!(fill("A\n\n{{app:tags}}\n\nB"), "A\n\n[one]: first.\n\n[two]: second.\n\nB");
  assert_eq!(fill("{{app:tags}}\n{{app:self}}"), "[one]: first.\n\n[two]: second.");
  assert_eq!(fill("A\n\n{{app:self}}\n\nB\n{{app:tags}}"), "A\n\nB\n[one]: first.\n\n[two]: second.");
  assert_eq!(Guidance::default().fill("- a\n{{app:self}}\n\n## H", &["self"], None), "- a\n\n## H");
  assert_eq!(Guidance::default().fill("{{app:self}}\n\nB", &["self"], None), "B");
  assert_eq!(Guidance::default().fill("A\n\n{{app:self}}", &["self"], None), "A");
}

#[test]
fn a_text_with_no_mark_takes_the_places_it_owns_at_its_end_and_no_other() {
  let guidance = Guidance(vec![piece("self", "- held."), piece("live", "Not this text's.")]);

  assert_eq!(guidance.fill("- kept.", &["self"], None), "- kept.\n- held.");
  assert_eq!(guidance.fill("- kept,\n  going on.", &["self"], None), "- kept,\n  going on.\n- held.");
  assert_eq!(guidance.fill("A paragraph.", &["self"], None), "A paragraph.\n\n- held.");
}

#[test]
fn a_piece_held_to_a_moment_or_a_role_stands_in_that_one_alone() {
  let mut talking = piece("talk", "Apart alone.");
  let mut roled = piece("role", "The coder's.");

  talking.when = vec!["talk-apart".into()];
  roled.roles = vec!["coder".into()];

  let guidance = Guidance(vec![talking, roled]);

  assert_eq!(guidance.block("talk", Some(TalkDuty::Apart)).as_deref(), Some("Apart alone."));
  assert_eq!(guidance.block("talk", Some(TalkDuty::Beside)), None);
  assert_eq!(guidance.block("talk", None), None);
  assert_eq!(guidance.for_role(Some("coder")).in_role_prompt(None).as_deref(), Some("The coder's."));
  assert_eq!(
    guidance.for_role(Some("scout")).in_role_prompt(Some("A scout.".into())).as_deref(),
    Some("A scout.")
  );
  assert_eq!(guidance.for_role(None).block("role", None), None);
}
