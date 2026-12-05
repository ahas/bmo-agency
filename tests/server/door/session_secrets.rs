//! A session's own record read again for secrets (docs/agent-control.md, 「A session's own record is read
//! again」): over a record shaped as the program writes one, a reading counts alone and changes nothing, a
//! rewriting one takes out only the saved values and the fixed-beginning shapes in the fields a secret may stand
//! in, and the program's digests, ids, signed thinking and pictures stand byte for byte. Each secret-shaped value
//! is assembled at run time, so no tracked file holds one (docs/PERSONAL-DATA.md).

use std::path::Path;
use std::time::{Duration, SystemTime};

use agency_server::door::record_secrets::{Readings, Saved, Source};
use agency_server::door::session_secrets::{Window, read_sessions};
use harness_providers::Machine;
use policy::record_secrets::RECORD_SECRETS;

// A record as the program writes it, a line to each kind it writes, with places for the values: `{saved}`,
// `{github}` and `{aws}` stand where a reading takes the value out, `{saved-kept}` and `{github-kept}` where it
// must stand, and `{loose}` where an unsaved token of sixty-four hexadecimal digits stands, which no shape of the
// reading takes for a secret. The request lines carry the program's digests; the request blob's message holds a
// saved value, but its digest is of that message, so it stands; the assistant's thinking is signed; the picture
// in base64 holds a saved value it never reads.
const RECORD: &str = r#"{"type":"api-request-shape","shapeHash":"d6a3087c7e3604d25cf06dcd95436d6f27a38630890b701bef883cff3d22e3b9","shape":{"system":[{"text":"You are a helper.","type":"text"}],"tools":[]},"sessionId":"5f0c2a8e-1b7d-4c39-9e21-7a4b6c3d2e10"}
{"type":"api-request","id":"req_01","shapeHash":"d6a3087c7e3604d25cf06dcd95436d6f27a38630890b701bef883cff3d22e3b9","requestDigest":"4b227777d4dd1fc61c6f884f48641d02b4d121d3fd328cb08b5531fcacdabf8a","tail":["da3ac0b4d79dbe28c3c6684e1e4d037992df0e519e410c56436a23ecadf5c3c1","9017285104d1b249960a30732b8e92f6e2fb3acf8d8e4b2a16c116ad0c1ed211"],"timestamp":"2026-12-05T01:02:03.000Z"}
{"type":"api-request-blob","hash":"da3ac0b4d79dbe28c3c6684e1e4d037992df0e519e410c56436a23ecadf5c3c1","message":{"content":[{"content":"TOKEN={saved-kept}","tool_use_id":"toolu_01","type":"tool_result"}],"role":"user"},"sessionId":"5f0c2a8e-1b7d-4c39-9e21-7a4b6c3d2e10"}
{"parentUuid":"0b6e9d1c-2f3a-4b5c-8d7e-6f5a4b3c2d1e","type":"assistant","message":{"id":"msg_01","role":"assistant","content":[{"type":"thinking","thinking":"The key {github-kept} must not be printed.","signature":"EqQBCkYIBxgCKkCm0Nl3dGhpbmtpbmdzaWduYXR1cmU="},{"type":"tool_use","id":"toolu_01","name":"Bash","input":{"command":"curl -H 'Authorization: token {github}' https://api.example.com","description":"Read the repository"}}]},"wireToolInputs":{"toolu_01":{"command":"curl -H 'Authorization: token {github}' https://api.example.com"}},"requestId":"req_01","uuid":"1a2b3c4d-5e6f-4a7b-8c9d-0e1f2a3b4c5d","timestamp":"2026-12-05T01:02:04.000Z"}
{"parentUuid":"1a2b3c4d-5e6f-4a7b-8c9d-0e1f2a3b4c5d","type":"user","message":{"role":"user","content":[{"tool_use_id":"toolu_01","type":"tool_result","content":"TOKEN={saved}\nBUILD={loose}"}]},"toolUseResult":{"stdout":"TOKEN={saved}\nBUILD={loose}","stderr":"","interrupted":false,"isImage":false},"sourceToolAssistantUUID":"1a2b3c4d-5e6f-4a7b-8c9d-0e1f2a3b4c5d","uuid":"2b3c4d5e-6f7a-4b8c-9d0e-1f2a3b4c5d6e"}
{"parentUuid":"2b3c4d5e-6f7a-4b8c-9d0e-1f2a3b4c5d6e","type":"user","message":{"role":"user","content":[{"tool_use_id":"toolu_02","type":"tool_result","content":[{"type":"image","source":{"type":"base64","media_type":"image/png","data":"iVBORw0KGgoAAAANSUhEUgAAAAEAAAAB{saved-kept}CAYAAAAfFcSJAAAADUlEQVR42mNk"}}]}]},"toolUseResult":{"type":"image","file":{"base64":"iVBORw0KGgoAAAANSUhEUgAAAAEAAAAB{saved-kept}CAYAAAAfFcSJAAAADUlEQVR42mNk","type":"image/png"}},"uuid":"3c4d5e6f-7a8b-4c9d-8e1f-2a3b4c5d6e7f"}
{"parentUuid":"3c4d5e6f-7a8b-4c9d-8e1f-2a3b4c5d6e7f","type":"attachment","attachment":{"type":"hook_success","content":"hook printed {saved}","blockHashes":["0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef"]},"uuid":"4d5e6f7a-8b9c-4d0e-9f2a-3b4c5d6e7f8a"}
{"parentUuid":"4d5e6f7a-8b9c-4d0e-9f2a-3b4c5d6e7f8a","type":"user","message":{"role":"user","content":"my access key is {aws}"},"uuid":"5e6f7a8b-9c0d-4e1f-8a3b-4c5d6e7f8a9b"}
{"type":"last-prompt","lastPrompt":"what does the build print","leafUuid":"5e6f7a8b-9c0d-4e1f-8a3b-4c5d6e7f8a9b","sessionId":"5f0c2a8e-1b7d-4c39-9e21-7a4b6c3d2e10"}
not a line of JSON {saved-kept}
"#;

// The saved value, by the file it stands in.
const SAVED_FILE: &str = "service.env";

fn saved() -> String {
  format!("{}{}", "Qx7vN2pL", "9sR4tY8wZ1m")
}

fn github() -> String {
  format!("gh{}_{}", "p", "A1b2".repeat(9))
}

fn aws() -> String {
  format!("AKI{}{}", "A", "IOSFODNN7EXAMPLE")
}

fn loose() -> String {
  "fedcba9876543210".repeat(4)
}

// The record with its places filled, the values a reading takes out written as `taken` writes each.
fn record_with(taken: impl Fn(String) -> String) -> String {
  RECORD
    .replace("{saved-kept}", &saved())
    .replace("{github-kept}", &github())
    .replace("{loose}", &loose())
    .replace("{saved}", &taken(saved()))
    .replace("{github}", &taken(github()))
    .replace("{aws}", &taken(aws()))
}

fn readings() -> Readings {
  Readings::of(vec![Saved::new(saved(), SAVED_FILE)])
}

// A machine whose home and data root stand under `root`.
fn machine(root: &Path) -> Machine {
  Machine::with_env([("HOME".to_owned(), root.to_string_lossy().into_owned())], root.join("data"))
}

// A Claude Code login home under the data root holding `words` as one session's record, last changed at `at`;
// answers the record's path.
fn session_record(root: &Path, words: &str, at: SystemTime) -> std::path::PathBuf {
  let home = root.join("data").join("env").join("account");
  let path = home.join("projects").join("-work").join("session.jsonl");

  std::fs::create_dir_all(path.parent().unwrap()).unwrap();
  std::fs::write(home.join(".claude.json"), "{}").unwrap();
  std::fs::write(&path, words).unwrap();
  std::fs::File::options().write(true).open(&path).unwrap().set_modified(at).unwrap();

  path
}

fn modified(path: &Path) -> SystemTime {
  std::fs::metadata(path).unwrap().modified().unwrap()
}

fn two_hours_ago() -> SystemTime {
  SystemTime::now() - Duration::from_secs(2 * 3600)
}

// A window taking every record quiet for an hour.
fn window() -> Window {
  Window {
    changed_after: None,
    quiet_before: SystemTime::now() - Duration::from_secs(3600),
  }
}

fn count(swept: &agency_server::door::session_secrets::Swept) -> Vec<(String, String, usize)> {
  swept
    .runs
    .iter()
    .map(|((field, source), runs)| ((*field).to_owned(), source.to_string(), *runs))
    .collect()
}

#[test]
fn a_counting_reading_counts_each_field_s_runs_and_changes_no_record() {
  let root = tempfile::tempdir().unwrap();
  let before = record_with(|value| value);
  let path = session_record(root.path(), &before, two_hours_ago());
  let at = modified(&path);
  let swept = read_sessions(&machine(root.path()), &readings(), window(), false);
  let saved = Source::Saved(SAVED_FILE.to_owned()).to_string();
  let shape = |name: &str| Source::Shape(name.to_owned()).to_string();

  assert!(swept.faults.is_empty(), "{:?}", swept.faults);
  assert_eq!((swept.read, swept.records, swept.lines, swept.rewritten), (1, 1, 4, 0));
  assert_eq!(
    count(&swept),
    vec![
      ("attachment".to_owned(), saved.clone(), 1),
      ("command output".to_owned(), saved.clone(), 1),
      ("message text".to_owned(), shape("aws-access-key"), 1),
      ("tool input".to_owned(), shape("github-token"), 2),
      ("tool result".to_owned(), saved.clone(), 1),
    ]
  );
  assert_eq!(
    swept.left.into_iter().collect::<Vec<_>>(),
    vec![(("tool result", Source::Saved(SAVED_FILE.to_owned())), 1)]
  );
  assert_eq!(std::fs::read_to_string(&path).unwrap(), before);
  assert_eq!(modified(&path), at);
}

#[test]
fn a_rewriting_reading_takes_out_the_secrets_alone_and_every_digest_stands() {
  let root = tempfile::tempdir().unwrap();
  let path = session_record(root.path(), &record_with(|value| value), two_hours_ago());
  let at = modified(&path);
  let swept = read_sessions(&machine(root.path()), &readings(), window(), true);

  assert!(swept.faults.is_empty(), "{:?}", swept.faults);
  assert_eq!((swept.records, swept.lines, swept.rewritten), (1, 4, 1));

  let after = std::fs::read_to_string(&path).unwrap();

  // Byte for byte the record with each secret a reading may take written as `[redacted]`: the request lines and
  // their digests, the request blob's message, the signed thinking, the picture, the ids, the unsaved token and
  // the line that is no JSON all stand.
  assert_eq!(after, record_with(|_| "[redacted]".to_owned()));
  assert!(after.contains(&loose()) && after.contains(&github()) && after.contains(&saved()));
  assert_eq!(modified(&path), at);

  // Read again, nothing is left to take out.
  let again = read_sessions(&machine(root.path()), &readings(), window(), true);

  assert_eq!((again.records, again.rewritten), (0, 0));
}

#[test]
fn a_record_still_in_flight_is_not_read() {
  let root = tempfile::tempdir().unwrap();
  let before = record_with(|value| value);
  let path = session_record(root.path(), &before, SystemTime::now());
  let swept = read_sessions(&machine(root.path()), &readings(), window(), true);

  assert_eq!((swept.homes, swept.read, swept.rewritten), (2, 0, 0));
  assert_eq!(std::fs::read_to_string(&path).unwrap(), before);
}

#[test]
fn the_session_shapes_are_the_library_s_fixed_beginning_ones_and_rewriting_starts_off() {
  let known: Vec<&str> = bmo_secret_shapes::shapes().iter().map(bmo_secret_shapes::Shape::name).collect();

  for name in &RECORD_SECRETS.session_shapes {
    assert!(known.contains(&name.as_str()), "{name} is no secret shape");
  }

  for guessed in ["hex-64", "session-string", "named-value"] {
    assert!(
      !RECORD_SECRETS.session_shapes.iter().any(|name| name == guessed),
      "{guessed} judges by look"
    );
  }

  assert!(
    RECORD_SECRETS.session_rewrite,
    "the owner turned rewriting on once the counts were read"
  );
}
