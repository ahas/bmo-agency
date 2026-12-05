//! The digests an earlier pass took out of the sessions' own records, mended (docs/agent-control.md, 「A session
//! record's digests are mended」): where the login homes are found, that a pass counts alone unless it is told
//! to write, and that a written pass sets back each digest its line gives back and changes no other byte.

use std::path::Path;
use std::time::{Duration, SystemTime};

use agency_server::door::login_homes::login_homes;
use agency_server::door::session_digests::mend_digests;
use harness_providers::Machine;

// Each digest as the program computes it, of the compact JSON with every object's keys in order, though the
// lines below write them in another; a message's words standing alone are hashed as its one text block.
const SHAPE: &str = "d6a3087c7e3604d25cf06dcd95436d6f27a38630890b701bef883cff3d22e3b9";
const BLOB: &str = "da3ac0b4d79dbe28c3c6684e1e4d037992df0e519e410c56436a23ecadf5c3c1";
// The digest an earlier pass wrote for the words standing alone, hashed as they stand.
const MISTAKEN: &str = "9017285104d1b249960a30732b8e92f6e2fb3acf8d8e4b2a16c116ad0c1ed211";

// A machine whose home and data root stand under `root`.
fn machine(root: &Path) -> Machine {
  Machine::with_env([("HOME".to_owned(), root.to_string_lossy().into_owned())], root.join("data"))
}

// A login home at `home`, marked as Claude Code's.
fn login_home(home: &Path) {
  std::fs::create_dir_all(home).unwrap();
  std::fs::write(home.join(".claude.json"), "{}").unwrap();
}

// A record at `path` holding `words`, last changed at `at`.
fn record(path: &Path, words: &str, at: SystemTime) {
  std::fs::create_dir_all(path.parent().unwrap()).unwrap();
  std::fs::write(path, words).unwrap();
  std::fs::File::options().write(true).open(path).unwrap().set_modified(at).unwrap();
}

fn modified(path: &Path) -> SystemTime {
  std::fs::metadata(path).unwrap().modified().unwrap()
}

// A record's lines as the program writes them, its digests as `digests` names them: a request shape's, a
// message's in blocks and a message's words standing alone. Beside them stand lines the pass leaves: a request
// line whose own digests nothing gives back, a line of another type holding a field of the same name and a
// secret already taken out, a line written with spaces, and one that is no JSON.
fn words(shape: &str, blob: &str, alone: &str) -> String {
  [
    format!(r#"{{"type":"api-request-shape","shapeHash":"{shape}","shape":{{"tools":[],"system":[]}}}}"#),
    format!(
      r#"{{"type":"api-request-blob","hash":"{blob}","message":{{"role":"user","content":[{{"type":"text","text":"hi"}}]}}}}"#
    ),
    format!(r#"{{"type":"api-request-blob","hash":"{alone}","message":{{"role":"user","content":"hi"}}}}"#),
    r#"{"type":"api-request","shapeHash":"[redacted]","requestDigest":"[redacted]","tail":["[redacted]"]}"#
      .to_owned(),
    r#"{"type":"user","hash":"[redacted]","toolUseResult":{"stdout":"token=[redacted] 0123456789abcdef"}}"#
      .to_owned(),
    r#"{"type": "api-request-blob", "hash": "[redacted]", "message": {"role": "user", "content": "hi"}}"#.to_owned(),
    "not a line of JSON".to_owned(),
  ]
  .map(|line| format!("{line}\n"))
  .concat()
}

#[test]
fn the_login_homes_are_the_machines_own_and_each_marked_one_within_the_depth() {
  let root = tempfile::tempdir().unwrap();
  let data = root.path().join("data");

  login_home(&data.join("env").join("account"));
  login_home(&data.join("roads").join("provider").join("model"));
  // A home inside a home is not looked for, and one past the depth is not reached.
  login_home(&data.join("env").join("account").join("inner"));
  login_home(&data.join("a").join("b").join("c").join("d"));

  let homes: Vec<_> = login_homes(&machine(root.path()), 3).into_iter().map(|home| home.home).collect();

  assert_eq!(
    homes,
    vec![
      root.path().join(".claude"),
      data.join("env").join("account"),
      data.join("roads").join("provider").join("model"),
    ]
  );
}

#[test]
fn a_pass_not_told_to_write_counts_the_digests_and_changes_no_record() {
  let root = tempfile::tempdir().unwrap();
  let home = root.path().join("data").join("env").join("account");
  let path = home.join("projects").join("-work").join("session.jsonl");
  let before = words("[redacted]", "[redacted]", MISTAKEN);
  let at = SystemTime::now() - Duration::from_secs(2 * 3600);

  login_home(&home);
  record(&path, &before, at);

  let mended = mend_digests(&machine(root.path()), SystemTime::now() - Duration::from_secs(3600), false);

  assert!(mended.faults.is_empty(), "{:?}", mended.faults);
  assert_eq!((mended.read, mended.records, mended.rewritten, mended.unplaced), (1, 1, 0, 1));
  assert_eq!(
    mended.lines(false)[1..],
    [
      "  hash set back from [redacted]: 1",
      "  shapeHash set back from [redacted]: 1",
      "  hash mended from a mistaken digest: 1",
      "  digests not placed in their line's words, left: 1",
      "counted only; --write rewrites the records",
    ]
  );
  assert_eq!(std::fs::read_to_string(&path).unwrap(), before);
  assert_eq!(modified(&path), at);
}

#[test]
fn a_written_pass_sets_back_each_digest_its_line_gives_back_and_changes_no_other_byte() {
  let root = tempfile::tempdir().unwrap();
  let home = root.path().join("data").join("env").join("account");
  let folder = home.join("projects").join("-work");
  let quiet = folder.join("session.jsonl");
  let subagent = folder.join("session").join("subagents").join("agent-a1.jsonl");
  let in_flight = folder.join("live.jsonl");
  let at = SystemTime::now() - Duration::from_secs(2 * 3600);
  let damaged = words("[redacted]", "[redacted]", MISTAKEN);

  login_home(&home);
  record(&quiet, &damaged, at);
  record(&subagent, &words(SHAPE, "[redacted]", BLOB), at);
  record(&in_flight, &damaged, SystemTime::now());

  let mended = mend_digests(&machine(root.path()), SystemTime::now() - Duration::from_secs(3600), true);

  assert!(mended.faults.is_empty(), "{:?}", mended.faults);
  assert_eq!((mended.read, mended.in_flight, mended.records, mended.rewritten), (3, 1, 2, 2));
  assert_eq!(std::fs::read_to_string(&quiet).unwrap(), words(SHAPE, BLOB, BLOB));
  assert_eq!(std::fs::read_to_string(&subagent).unwrap(), words(SHAPE, BLOB, BLOB));
  assert_eq!(modified(&quiet), at);
  assert_eq!(std::fs::read_to_string(&in_flight).unwrap(), damaged);
}

#[test]
fn an_unfinished_rewrite_an_ended_process_left_is_removed_by_a_written_pass_alone() {
  let root = tempfile::tempdir().unwrap();
  let home = root.path().join("data").join("env").join("account");
  let folder = home.join("projects").join("-work");
  // No process runs under an id past the kernel's ceiling.
  let ended = folder.join("session.jsonl.redact.4294967295");
  let running = folder.join(format!("session.jsonl.redact.{}", std::process::id()));

  login_home(&home);
  std::fs::create_dir_all(&folder).unwrap();
  std::fs::write(&ended, "{}\n").unwrap();
  std::fs::write(&running, "{}\n").unwrap();

  let counted = mend_digests(&machine(root.path()), SystemTime::now(), false);

  assert_eq!((counted.read, counted.leftovers), (0, 0));
  assert!(ended.exists());

  let mended = mend_digests(&machine(root.path()), SystemTime::now(), true);

  assert_eq!((mended.read, mended.leftovers), (0, 1));
  assert!(!ended.exists());
  assert!(running.exists());
}
