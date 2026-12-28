//! The pieces a long text of a tool brief is cut into (`agency_server::verbs::brief_pieces`).

use agency_server::verbs::brief_pieces::{PIECE_UNITS, pieces};
use agency_server::verbs::hook_text::units;

#[test]
fn the_pieces_of_a_text_are_the_text_and_each_is_within_the_bound() {
  let code = format!("```\n## not a section\n{}```\n", "let value = 1;\n".repeat(400));
  let line = "\u{1F600}".repeat(4_000);
  let text = format!("# Title\nintro\n\n## One\n\n{code}\n## Two\n\n{line}\n\n## Three\n\nshort\n");
  let cut = pieces("How the mail tools are used", &text, "read");
  let joined: String = cut.iter().map(|piece| piece.body.as_str()).collect();

  assert_eq!(joined, text);

  for piece in &cut {
    assert!(units(&piece.text()) <= PIECE_UNITS, "{} {}", piece.head, units(&piece.text()));
  }

  let mut sections: Vec<usize> = cut.iter().map(|piece| piece.section).collect();

  sections.dedup();
  assert_eq!(sections, [0, 1, 2, 3]);
  assert!(cut.iter().all(|piece| piece.preamble == (piece.section == 0)));
}

#[test]
fn a_section_counts_the_tool_s_name_as_a_word_of_its_own() {
  let text =
    "## A\n\nbrain_list, `bmo/brain_list` and brain_list\u{B97C}.\n\n## B\n\nbrain_listed my_brain_list\n";
  let cut = pieces("How brain is used", text, "brain_list");
  let named: Vec<usize> = cut.iter().map(|piece| piece.named).collect();

  assert_eq!(named, [3, 0]);
}
