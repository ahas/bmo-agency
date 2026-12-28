use agency_server::door::looks::*;

#[test]
fn the_trust_question_is_accepted_by_moving_down_from_the_cursor_to_the_accepting_row() {
  let screen = "Do you trust the files in this folder?\n\n ❯ 1. Yes, I trust this folder\n   2. No, exit\n";

  assert_eq!(folder_trust_keys(screen), Some(vec!["enter"]));

  let screen = " ❯ 1. No, exit\n   2. Yes, I trust this folder\n";

  assert_eq!(folder_trust_keys(screen), Some(vec!["down", "enter"]));
  assert_eq!(folder_trust_keys("❯ a prompt box\n"), None);
  assert_eq!(folder_trust_keys("   1. No, exit\n   2. Yes, I trust this folder\n"), None);
}

// The offer as a worker's pane drew it before its send could be put in.
const PLUGIN_OFFER: &str = " LSP plugin recommendation\n   Plugin: rust-analyzer-lsp\n   Marketplace: \
                            claude-plugins-official\n   Triggered by: .rs files\n   Would you like to install \
                            this LSP plugin?\n   ❯ 1. Yes, install\n     2. No, not now\n     3. Never for this \
                            plugin\n     4. Disable all LSP recommendations\n";

#[test]
fn the_plugin_offer_is_declined_for_every_plugin_by_moving_down_from_the_cursor() {
  assert_eq!(plugin_offer_keys(PLUGIN_OFFER), Some(vec!["down", "down", "down", "enter"]));
  assert_eq!(
    plugin_offer_keys(
      &PLUGIN_OFFER.replace("❯ 1. Yes", "  1. Yes").replace("  4. Disable", "❯ 4. Disable")
    ),
    Some(vec!["enter"])
  );
  assert_eq!(
    plugin_offer_keys(&PLUGIN_OFFER.replace("LSP plugin recommendation", "A question")),
    None
  );
  assert_eq!(plugin_offer_keys(&PLUGIN_OFFER.replace('❯', " ")), None);
}

// The question as a room's pane drew it in the morning, its session of the night before resumed
// (docs/agent-control.md, 「A program resumed after hours stops at the resume question」).
const RESUME_QUESTION: &str = "  This session is 8h 44m old and 352.7k tokens.\n\n  Resuming the full session uses a \
                               lot of your usage limits. Resuming from a summary uses less.\n\n  ❯ 1. Resume from \
                               summary (instant, recommended)\n    2. Resume full session as-is\n    3. Don't ask \
                               again\n\n  enter to confirm · esc to cancel\n";

#[test]
fn the_resume_question_is_settled_for_good_by_moving_down_from_the_cursor() {
  assert_eq!(resume_keys(RESUME_QUESTION), Some(vec!["down", "down", "enter"]));
  assert_eq!(resume_keys(&RESUME_QUESTION.replace("Resuming the full session", "A question")), None);
  assert_eq!(resume_keys(&RESUME_QUESTION.replace('❯', " ")), None);
}

// A screen read with its history holds the trust question drawn several times, the first one's top cut off: the
// question answered is the last one drawn, its cursor read there (docs/agent-control.md, 「A first interactive run
// stops at the trust-this-folder check」).
#[test]
fn the_trust_question_drawn_again_is_answered_from_its_last_drawing() {
  let screen = "   Yes, I trust this folder\n\n Enter to confirm · Esc to cancel\n\n────\n Accessing workspace:\n\n \
                /work/account/folder\n\n ❯ No, exit\n   Yes, I trust this folder\n\n Enter to confirm · Esc to cancel\n";

  assert_eq!(folder_trust_keys(screen), Some(vec!["down", "enter"]));
}

// The question as a transliteration's pane drew it, on an api-key account whose configuration never approved its
// key (docs/agent-control.md, 「A run on an api-key account stops at the custom API key question」).
const API_KEY_QUESTION: &str = "────\n Detected a custom API key in your environment\n\n ANTHROPIC_API_KEY: \
                                key-...0123456789abcdefghij\n\n Do you want to use this API key?\n\n   Yes\n \
                                ❯ No (recommended)\n\n Enter to confirm · Esc to cancel\n";

#[test]
fn the_api_key_question_is_answered_by_moving_up_from_the_cursor_to_using_the_key() {
  assert_eq!(api_key_keys(API_KEY_QUESTION), Some(vec!["up", "enter"]));
  assert_eq!(
    api_key_keys(&API_KEY_QUESTION.replace("   Yes", " ❯ 1. Yes").replace("❯ No (rec", "  2. No (rec")),
    Some(vec!["enter"])
  );
  assert_eq!(api_key_keys(&API_KEY_QUESTION.replace("Detected a custom API key", "A question")), None);
  assert_eq!(api_key_keys(&API_KEY_QUESTION.replace('❯', " ")), None);
}

const RULE: &str = "────────────────────────────────";

fn boxed(row: &str) -> String {
  format!("Claude Code\n{RULE}\n{row}\n{RULE}\n  ? for shortcuts\n")
}

#[test]
fn an_input_box_is_empty_only_with_nothing_but_the_program_s_hint_in_it() {
  assert_eq!(input_box(&boxed("❯\u{a0}")), Some(InputBox::Empty));
  assert_eq!(input_box(&boxed("❯\u{a0}Try \"fix the lint errors\"")), Some(InputBox::Empty));
  assert_eq!(input_box(&boxed("❯\u{a0}a made-up word")), Some(InputBox::Held));
  assert_eq!(input_box(&boxed("❯\u{a0}\n  a second made-up line")), Some(InputBox::Held));
}

#[test]
fn a_sign_in_a_trust_question_and_a_menu_are_no_input_box() {
  let screens = [
    " Select login method:\n\n ❯ 1. Claude account with subscription\n   2. Anthropic Console account\n".to_owned(),
    " Choose the text style\n\n ❯ ✔ Auto (match terminal)\n     Dark mode\n\n ↑/↓ to navigate · enter to continue\n"
      .to_owned(),
    format!("{RULE}\n Accessing workspace:\n\n ❯ 1. Yes, I trust this folder\n   2. No, exit\n\n Enter to confirm · Esc to cancel\n"),
    format!("{RULE}\n Do you want to proceed?\n ❯ 1. Yes\n   2. No\n\n Esc to cancel · Tab to amend\n"),
    format!("{RULE}\n  Select a model\n{RULE}\n ❯ 1. Default\n"),
    format!("{}  Enter to select · Esc to cancel\n", boxed("❯\u{a0}")),
  ];

  for screen in screens {
    assert_eq!(input_box(&screen), None, "{screen}");
  }
}
