//! The kinds of time that may be overrun (docs/api.md, 「settings」): every check and merge word the stage clock
//! knows belongs to a kind, and every mark of each sentence is filled.

use agency_server::overrun_settings::Limits;
use policy::job_checks::JOB_CHECKS;
use policy::overruns::{OVERRUNS, Source};
use policy::stage_time::STAGE_TIME;

#[test]
fn every_check_and_merge_command_is_of_a_kind() {
  let kind = |line: &str| OVERRUNS.command_kind(line).map(|kind| kind.name.as_str());

  for word in JOB_CHECKS.check_words.iter().chain(&STAGE_TIME.more_check_words) {
    assert!(matches!(kind(word), Some("build" | "test")), "{word}: {:?}", kind(word));
  }
  for word in &STAGE_TIME.merge_words {
    assert_eq!(kind(word), Some("merge-check"), "{word}");
  }
  assert_eq!(kind("bmo-testbed cargo clippy --workspace"), Some("build"));
  assert_eq!(kind("bmo-testbed cargo test -p one"), Some("test"));
  assert_eq!(kind("git status"), None);
}

#[test]
fn every_kind_has_a_limit_and_only_a_command_kind_has_words() {
  assert!(!OVERRUNS.watch);
  assert!(OVERRUNS.retell_minutes > 0 && OVERRUNS.most_tests > 0 && OVERRUNS.most_commands > 0);

  for kind in &OVERRUNS.kinds {
    assert!(kind.minutes > 0, "{}", kind.name);
    assert_eq!(kind.source == Source::Command, !kind.words.is_empty(), "{}", kind.name);
  }
}

#[test]
fn a_stage_s_target_stands_by_the_policy_until_the_owner_sets_one() {
  let held = |name: &str| OVERRUNS.kind(name).map(|kind| (kind.source, kind.minutes));

  assert_eq!(held("investigation"), Some((Source::Target, 3)));
  assert_eq!(held("implementation"), Some((Source::Target, 10)));
  assert_eq!(held("verification"), Some((Source::Target, 3)));
  assert_eq!(
    Limits::stored(r#"[{"kind":"verification","minutes":5}]"#).minutes("verification", None),
    Some(5)
  );
}

#[test]
fn every_sentence_names_the_marks_it_is_filled_with() {
  let words = &OVERRUNS.words;
  let notice = [
    "overrun", "subject", "over", "running", "spent", "tests", "failures", "ahead", "filed", "records",
  ];

  for (sentence, marks) in [
    (&words.notice, &notice[..]),
    (&words.over, &["kind", "minutes", "limit"][..]),
    (&words.command, &["command", "ran", "waited"][..]),
    (&words.test, &["test", "seconds"][..]),
    (&words.summary, &["subject"][..]),
    (&words.job, &["job", "item"][..]),
    (&words.unit, &["unit", "repository"][..]),
    (&words.spent, &["model", "checks", "queue", "other"][..]),
    (&words.failure, &["command", "runs"][..]),
    (&words.returned, &["round", "rejections"][..]),
    (&words.deploys, &["count", "repository", "hours"][..]),
    (&words.ahead, &["command", "checkout", "minutes", "log", "tests"][..]),
    (&words.filed, &["item"][..]),
    (&words.journal, &["unit"][..]),
  ] {
    for mark in marks {
      assert!(sentence.contains(&format!("{{{mark}}}")), "{{{mark}}} in {sentence}");
    }
  }
}
