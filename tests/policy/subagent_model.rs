//! Claude Code's declared family words for a subagent model (docs/provider-order.md, 「The subagent model」).

use policy::providers::claude_code::CLAUDE_CODE;

/// a family word is read without case, and a model's name is none
#[test]
fn a_family_word_is_read_without_case_and_a_models_name_is_none() {
  let subagent = &CLAUDE_CODE.subagent;

  assert!(subagent.is_alias("Haiku"));
  assert!(!subagent.is_alias("claude-haiku-5-5"));
}
