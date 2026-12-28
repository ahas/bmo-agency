//! The scope of its own a shell command stands in (docs/agent-control.md, 「A command stands in a scope of
//! its own」): the scope asked for, its name and limits, and a manager that refuses or stays silent leaving
//! the command running.

use std::os::unix::fs::PermissionsExt as _;
use std::path::Path;
use std::time::{Duration, Instant};

use agency_server::command_scope::{Manager, is_line, line};

const SHELL: u32 = 4242;

// A machine of the test's own: a shell in a run's group, a runtime the manager is reached in, and a `busctl`
// running `script`.
fn manager(root: &Path, script: &str, wait: Duration) -> Manager {
  let proc = root.join("proc");
  let busctl = root.join("busctl");

  std::fs::create_dir_all(proc.join(SHELL.to_string())).unwrap();
  std::fs::write(
    proc.join(format!("{SHELL}/cgroup")),
    "0::/user.slice/herdr.service/bmo-execution-1f2e\n",
  )
  .unwrap();
  std::fs::write(root.join("bus"), "").unwrap();
  std::fs::write(&busctl, format!("#!/bin/sh\n{script}\n")).unwrap();
  std::fs::set_permissions(&busctl, std::fs::Permissions::from_mode(0o755)).unwrap();

  Manager {
    busctl,
    proc,
    runtime: root.to_owned(),
    wait,
  }
}

#[test]
fn the_shell_is_asked_into_a_scope_of_its_run_and_call_under_a_command_s_limits() {
  let root = tempfile::tempdir().unwrap();
  let asked = root.path().join("asked");
  let moved = root.path().join(format!("proc/{SHELL}/cgroup"));
  let script = format!(
    "printf '%s\\n' \"$@\" > {}\necho 0::/bmo.slice/bmo-command.slice/bmo-command-1f2e-toolu_9.scope > {}",
    asked.display(),
    moved.display()
  );
  let manager = manager(root.path(), &script, Duration::from_secs(10));
  let began = Instant::now();

  manager.enter(SHELL, "toolu_9", "a-run a-folder");

  assert!(began.elapsed() < Duration::from_secs(10), "the move was not seen");

  let asked = std::fs::read_to_string(asked).unwrap();
  let words: Vec<&str> = asked.lines().collect();
  let after = |name: &str| words[words.iter().position(|word| *word == name).unwrap() + 2];

  assert!(words.contains(&"bmo-command-1f2e-toolu_9.scope"), "{asked}");
  assert_eq!(after("MemoryMax"), (4_u64 << 30).to_string());
  assert_eq!(after("MemorySwapMax"), (2_u64 << 30).to_string());
  assert_eq!(after("OOMPolicy"), "kill");
  assert_eq!(after("Slice"), "bmo-command.slice");
  assert_eq!(after("CollectMode"), "inactive");
  assert_eq!(after("Description"), "a-run a-folder");
  assert_eq!(words[words.iter().position(|word| *word == "PIDs").unwrap() + 3], SHELL.to_string());
  assert_eq!(
    std::fs::read_to_string(root.path().join(format!("proc/{SHELL}/oom_score_adj"))).unwrap(),
    "1000"
  );
}

#[test]
fn a_manager_that_refuses_or_stays_silent_leaves_the_command_going_in_time() {
  for (script, wait) in [("exit 1", Duration::from_secs(20)), ("exec sleep 60", Duration::from_millis(100))]
  {
    let root = tempfile::tempdir().unwrap();
    let manager = manager(root.path(), script, wait);
    let began = Instant::now();

    manager.enter(SHELL, "toolu_9", "a-run");

    assert!(began.elapsed() < Duration::from_secs(10), "{script}");
  }
}

#[test]
fn only_an_id_of_one_word_gets_a_line_and_the_line_is_told_from_a_command() {
  let written = line(Path::new("/opt/a folder/bmo-agency"), "toolu_01-a").unwrap();

  assert!(is_line(&written), "{written}");
  assert!(!is_line("bmo-agency command-scope toolu_01"));
  assert!(!is_line("ls >/dev/null 2>&1 || :"));

  for id in ["", "a b", "a;rm", "../a", "$(x)"] {
    assert_eq!(line(Path::new("/opt/bmo-agency"), id), None, "{id}");
  }
}
