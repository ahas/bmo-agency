//! What a hook handed, looked for in the session record (`agency_server::verbs::handed`): arrived, cut by the
//! program or never seen, and what each leaves for the next ask and the lost file.

use std::collections::BTreeMap;
use std::io::Write as _;
use std::path::{Path, PathBuf};

use agency_server::verbs::handed::{check, note, returned, unreached};
use agency_server::verbs::hook_text::Marks;
use agency_server::verbs::step_recall::LOST_FILE;
use serde_json::{Value, json};

struct Session {
  place: tempfile::TempDir,
  data: tempfile::TempDir,
}

impl Session {
  fn new() -> Self {
    let new = Self {
      place: tempfile::tempdir().unwrap(),
      data: tempfile::tempdir().unwrap(),
    };

    std::fs::write(new.record(), "").unwrap();
    new
  }

  fn record(&self) -> PathBuf {
    self.place.path().join("session.jsonl")
  }

  fn payload(&self) -> Value {
    json!({ "session_id": "s", "transcript_path": self.record() })
  }

  fn hand(&self, text: &str, hand_key: &str) {
    self.hand_behind("", text, hand_key);
  }

  fn hand_behind(&self, printed: &str, text: &str, hand_key: &str) {
    let marks = Marks {
      hand_keys: vec![hand_key.to_owned()],
      people: false,
    };

    note(self.place.path(), &self.payload(), printed, text, &marks);
  }

  // The record's line of an added context, as the program writes it.
  fn took(&self, content: &str) {
    let line = json!({
      "type": "attachment",
      "attachment": { "type": "hook_additional_context", "content": [content] },
    });
    let mut record = std::fs::OpenOptions::new().append(true).open(self.record()).unwrap();

    writeln!(record, "{line}").unwrap();
  }

  // A check made at a prompt, no call being under way.
  fn check(&self) -> Vec<String> {
    self.checked(true)
  }

  fn checked(&self, settled: bool) -> Vec<String> {
    let env =
      BTreeMap::from([("BMO_DATA_DIR".to_owned(), self.data.path().to_string_lossy().into_owned())]);

    check(self.place.path(), &env, &self.payload(), settled);
    unreached(self.place.path(), "s")
  }

  fn lost(&self) -> Vec<String> {
    lines(&self.data.path().join(LOST_FILE))
  }
}

fn lines(file: &Path) -> Vec<String> {
  std::fs::read_to_string(file)
    .unwrap_or_default()
    .lines()
    .map(|line| line.split_once(' ').unwrap().1.to_owned())
    .collect()
}

#[test]
fn a_context_in_the_record_arrived_and_one_not_yet_followed_is_waited_for() {
  let session = Session::new();

  session.hand("- the first", "a");
  session.hand("- the second", "b");

  assert!(session.check().is_empty());

  session.took("- the first");

  assert!(session.check().is_empty());

  session.took("- the second");

  assert!(session.check().is_empty());
  assert!(session.lost().is_empty());
}

#[test]
fn a_context_the_program_cut_is_named_back_and_counted() {
  let session = Session::new();
  let text = format!("- {}", "long ".repeat(3_000));

  session.hand(&text, "a");

  let preview: String = text.chars().take(2_000).collect();

  session.took(&format!(
    "<persisted-output>\nOutput too large. Preview:\n{preview}\n</persisted-output>"
  ));

  assert_eq!(session.check(), ["a"]);
  assert_eq!(session.lost(), [format!("cut-by-program {}", text.len())]);
}

#[test]
fn a_context_a_later_one_is_seen_past_never_came() {
  let session = Session::new();

  session.hand("- the first", "a");
  session.hand("- the second", "b");
  session.took("- the second");

  assert_eq!(session.check(), ["a"]);
  assert_eq!(session.lost(), ["unseen 11"]);

  // Named until the brain records taking it back.
  assert_eq!(unreached(session.place.path(), "s"), ["a"]);
  returned(session.place.path(), "s", &["a".to_owned()]);
  assert!(unreached(session.place.path(), "s").is_empty());
}

#[test]
fn a_context_behind_the_same_words_as_another_is_told_apart_by_its_own() {
  let session = Session::new();
  let notice = "A notice. ".repeat(50);

  session.hand_behind(&notice, "- the first", "a");
  session.hand_behind(&notice, "- the second", "b");
  session.took(&format!("{notice}\n\n- the second"));

  assert_eq!(session.check(), ["a"]);
}

#[test]
fn a_context_passed_while_calls_run_is_given_up_only_at_a_prompt() {
  let session = Session::new();

  session.hand("- the first", "a");
  session.hand("- the second", "b");
  session.took("- the second");

  assert!(session.checked(false).is_empty());
  assert_eq!(session.check(), ["a"]);

  session.hand("- the third", "c");
  session.hand("- the fourth", "d");
  session.took("- the fourth");

  assert_eq!(session.checked(false), ["a"]);

  session.took("- the third");

  assert_eq!(session.check(), ["a"]);
}
