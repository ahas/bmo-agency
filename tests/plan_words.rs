//! No text of this repository lays a shape over a job's plan or turns `open` the wrong way round.
//!
//! The plan is cut to the work: no number of stages is written down anywhere, no stage kind is named as a step of
//! every plan, and no example sentence is given to copy. `open` says that steps are still to be written behind the
//! plan's last one; a text saying whether the plan "is finished with" states the opposite of what the field holds.
//! The words are checked over every file git tracks, prompts included, since the shape used to be taught in the
//! filing check, the skill, the manual and the field descriptions alike
//! (`docs/job-review.md`, 「Stages」).

use std::process::{Command, Stdio};

/// What no written text may say: the fixed shape of a plan, and `open` read the wrong way round.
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

/// The shape and the field are said where they belong: the document that states them, the filing check a
/// supervisor is answered with, the skill, the manual and the client's field descriptions.
#[test]
fn the_plan_is_cut_to_the_work_where_the_words_live() {
  let places = [
    "docs/job-review.md",
    "policy/job-review.toml",
    "skills/bmo-agency/SKILL.md",
    "tools/jobs/manual.md",
    "crates/client/src/types.rs",
  ];

  for path in places {
    let said = std::fs::read_to_string(path).unwrap_or_else(|why| panic!("{path}: {why}"));
    let said = said.split_whitespace().collect::<Vec<_>>().join(" ");

    assert!(said.contains("still to be written behind"), "{path} does not say what `open` holds");

    if path == "crates/client/src/types.rs" {
      continue;
    }

    assert!(
      said.contains("one requirement in one repository"),
      "{path} does not say what one step is"
    );
  }
}
