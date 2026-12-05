//! A session's own record read again for secrets (docs/agent-control.md, 「A session's own record is read
//! again」): where the login homes are found, which records a reading takes by the moment each last changed,
//! and what in a record it leaves whole.

use std::path::Path;
use std::time::{Duration, SystemTime};

use agency_server::door::record_secrets::Readings;
use agency_server::door::session_records::{Window, login_homes, redact_sessions};
use harness_providers::Machine;
use serde_json::{Value, json};

const BEARER: &str = "abcdefghijklmnopqrstuvwxyz0123";

// A machine whose home and data root stand under `root`.
fn machine(root: &Path) -> Machine {
  Machine::with_env([("HOME".to_owned(), root.to_string_lossy().into_owned())], root.join("data"))
}

// A login home at `home`, marked as Claude Code's.
fn login_home(home: &Path) {
  std::fs::create_dir_all(home).unwrap();
  std::fs::write(home.join(".claude.json"), "{}").unwrap();
}

// A record at `path` holding `lines`, last changed at `at`.
fn record(path: &Path, lines: &[Value], at: SystemTime) {
  std::fs::create_dir_all(path.parent().unwrap()).unwrap();
  std::fs::write(path, lines.iter().map(|line| format!("{line}\n")).collect::<String>()).unwrap();
  std::fs::File::options().write(true).open(path).unwrap().set_modified(at).unwrap();
}

fn modified(path: &Path) -> SystemTime {
  std::fs::metadata(path).unwrap().modified().unwrap()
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

  let homes: Vec<_> = login_homes(&machine(root.path())).into_iter().map(|home| home.home).collect();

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
fn a_quiet_record_is_rewritten_its_thinking_and_moment_kept_and_one_in_flight_is_not_read() {
  let root = tempfile::tempdir().unwrap();
  let home = root.path().join("data").join("env").join("account");
  let now = SystemTime::now();
  let hours_ago = now - Duration::from_secs(2 * 3600);
  let thinking =
    json!({ "type": "thinking", "thinking": format!("Bearer {BEARER}"), "signature": "c2lnbmVk" });
  let printed = json!({
    "type": "user",
    "sessionId": "5f27643e-ae81-4401-83a3-bc4d195ba48b",
    "message": { "content": [{ "type": "tool_result", "content": format!("Authorization: Bearer {BEARER}") }] },
  });
  let quiet = home.join("projects").join("-work").join("session.jsonl");
  let subagent = home
    .join("projects")
    .join("-work")
    .join("session")
    .join("subagents")
    .join("agent-a1.jsonl");
  let in_flight = home.join("projects").join("-work").join("live.jsonl");

  login_home(&home);
  record(
    &quiet,
    &[json!({ "message": { "content": [thinking.clone()] } }), printed.clone()],
    hours_ago,
  );
  record(&subagent, std::slice::from_ref(&printed), hours_ago);
  record(&in_flight, std::slice::from_ref(&printed), now);

  let window = Window {
    changed_after: None,
    quiet_before: now - Duration::from_secs(3600),
  };
  let swept = redact_sessions(&machine(root.path()), &Readings::shapes_only(), window);

  assert!(swept.faults.is_empty(), "{:?}", swept.faults);
  assert_eq!((swept.read, swept.rewritten, swept.changed), (2, 2, 2));
  assert_eq!(swept.tally.lines().len(), 1, "{:?}", swept.tally.lines());
  assert!(!swept.lines().join("\n").contains(BEARER));

  let lines: Vec<Value> = std::fs::read_to_string(&quiet)
    .unwrap()
    .lines()
    .map(|line| serde_json::from_str(line).unwrap())
    .collect();

  assert_eq!(lines[0]["message"]["content"][0], thinking);
  assert_eq!(lines[1]["message"]["content"][0]["content"], "Authorization: Bearer [redacted]");
  assert_eq!(lines[1]["sessionId"], printed["sessionId"]);
  assert_eq!(modified(&quiet), hours_ago);
  assert!(!std::fs::read_to_string(&subagent).unwrap().contains(BEARER));
  assert!(std::fs::read_to_string(&in_flight).unwrap().contains(BEARER));
}

#[test]
fn a_record_unchanged_since_the_last_reading_is_not_read_again() {
  let root = tempfile::tempdir().unwrap();
  let home = root.path().join("data").join("env").join("account");
  let now = SystemTime::now();
  let older = home.join("projects").join("-work").join("older.jsonl");
  let line = json!({ "content": format!("Bearer {BEARER}") });

  login_home(&home);
  record(&older, std::slice::from_ref(&line), now - Duration::from_secs(3 * 3600));

  let window = Window {
    changed_after: Some(now - Duration::from_secs(2 * 3600)),
    quiet_before: now - Duration::from_secs(3600),
  };
  let swept = redact_sessions(&machine(root.path()), &Readings::shapes_only(), window);

  assert_eq!(swept.read, 0);
  assert!(std::fs::read_to_string(&older).unwrap().contains(BEARER));
}

#[test]
fn an_unfinished_rewrite_an_ended_process_left_is_removed_and_a_running_ones_is_not() {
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

  let window = Window {
    changed_after: None,
    quiet_before: SystemTime::now(),
  };
  let swept = redact_sessions(&machine(root.path()), &Readings::shapes_only(), window);

  assert_eq!((swept.read, swept.leftovers), (0, 1));
  assert!(!ended.exists());
  assert!(running.exists());
}
