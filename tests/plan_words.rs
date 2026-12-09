//! No text of this repository lays a second shape over a job's plan, or turns `open` the wrong way round.
//!
//! The plan's stages are named once, in `policy/job-review.toml` (`docs/job-review.md`, 「Stages」): no other text
//! numbers them, names a stage in another place, or hands out an example sentence to copy. `open` says that steps
//! are still to be written behind the plan's last one; a text saying whether the plan "is finished with" states
//! the opposite of what the field holds. The words are checked over every file git tracks, prompts included,
//! since the shape used to be taught in the filing check, the skill, the manual and the field descriptions alike.

use std::process::{Command, Stdio};

/// What no written text may say: a shape of the plan other than the policy's, and `open` read the wrong way round.
const SAID_NO_MORE: &[&str] = &[
  "one stage however many",
  "as one stage however",
  "implementation is always one step",
  "no implement 1 and implement 2",
  "investigate, implement, verify",
  "verify stage",
  "implement stage",
  "The shape stands as three stages",
  "shape the check names is three stages",
  "one implementation stage",
  "whether the plan is finished with",
  "whether the plan is then finished with",
  "the plan is not finished with",
  "the plan says it is not finished with",
  "always done for work like",
];

/// This file itself, which must name the phrases it forbids and so is read by no sweep of its own.
const THIS: &str = "tests/plan_words.rs";

/// The repository's tracked text, NUL apart.
fn tracked() -> Vec<String> {
  let done = Command::new("git")
    .args(["ls-files", "-z"])
    .stdin(Stdio::null())
    .output()
    .expect("git runs");

  assert!(done.status.success(), "{}", String::from_utf8_lossy(&done.stderr));

  String::from_utf8_lossy(&done.stdout)
    .split('\0')
    .filter(|path| !path.is_empty() && *path != THIS)
    .map(str::to_owned)
    .collect()
}

#[test]
fn no_text_lays_a_shape_over_a_job_s_plan() {
  let files = tracked();

  assert!(files.len() > 200, "the repository's files were listed: {}", files.len());

  for path in files {
    let said = match std::fs::read(&path) {
      Ok(bytes) => String::from_utf8_lossy(&bytes).into_owned(),
      Err(why) => panic!("{path}: could not be read: {why}"),
    };

    for marker in SAID_NO_MORE {
      assert!(!said.contains(marker), "{path} still says `{marker}`");
    }
  }
}
