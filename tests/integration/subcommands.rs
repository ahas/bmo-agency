//! The verbs as a shell reaches them: each subcommand of `bmo-agency` the deployment, the hooks and the panes
//! call, hidden ones among them, read by the binary's own command line, and the status line's shell guard
//! answered through it.

use std::io::Write as _;
use std::os::unix::fs::PermissionsExt as _;
use std::process::{Command, Output, Stdio};

use crate::support::binary;
use crate::support::common::Scratch;

/// Every subcommand path the deployment, an agent's settings, a hook or a pane runs.
const SUBCOMMANDS: &[&[&str]] = &[
  &["agent"],
  &["agent", "status"],
  &["agent-status"],
  &["node", "claude-token"],
  &["node", "pane"],
  &["node", "person", "list"],
  &["node", "work"],
  &["dev-server", "start"],
  &["dev-server", "restart"],
  &["dev-server", "stop"],
  &["dev-server", "list"],
  &["dev-server", "pane"],
  &["model"],
  &["reload"],
  &["supervisor", "reset"],
  &["run", "list"],
  &["run", "stop"],
  &["machine", "memory"],
  &["claude", "batch"],
  &["live-claude"],
  &["paid-calls"],
  &["saved-keys"],
  &["dev-pane"],
  &["node-pane"],
  &["work-node"],
];

// The binary run on `args` in a home and a data root of the test's own, `input` on its standard input.
fn run(args: &[&str], input: &str) -> Output {
  let home = tempfile::tempdir().unwrap();
  let mut child = Command::new(binary::path("bmo-agency"))
    .args(args)
    .current_dir(home.path())
    .env("HOME", home.path())
    .env("BMO_DATA_DIR", home.path().join("data"))
    .env_remove("BMO_ARCHIVE_URL")
    .env_remove("CLAUDECODE")
    .stdin(Stdio::piped())
    .stdout(Stdio::piped())
    .stderr(Stdio::piped())
    .spawn()
    .unwrap();

  child.stdin.take().unwrap().write_all(input.as_bytes()).unwrap();
  child.wait_with_output().unwrap()
}

#[test]
fn every_subcommand_a_caller_runs_is_read_by_the_binary() {
  let mut unread = Vec::new();

  for path in SUBCOMMANDS {
    let mut args = path.to_vec();

    args.push("--help");

    let output = run(&args, "");
    let said = String::from_utf8_lossy(&output.stdout);

    if !output.status.success() || !said.contains("Usage:") {
      unread.push(format!("{}: {}", path.join(" "), String::from_utf8_lossy(&output.stderr)));
    }
  }

  assert!(unread.is_empty(), "subcommands the binary does not read: {unread:#?}");
}

#[test]
fn the_status_lines_shell_hook_refuses_a_launch_of_claude_code_and_closes_another_command_s_input() {
  let place = tempfile::tempdir().unwrap();
  let at = place.path().to_string_lossy().into_owned();
  let guarded = ["agent-status", "shell", "--place", at.as_str(), "--refuse-claude"];
  let refused = run(&guarded, r#"{"tool_name":"Bash","tool_input":{"command":"claude -p hello"}}"#);
  // The shell hook reads only the call, so it answers with no place named.
  let let_through = run(
    &["agent-status", "shell"],
    r#"{"tool_name":"Bash","tool_input":{"command":"ls -la ."}}"#,
  );

  assert!(refused.status.success());
  assert!(String::from_utf8_lossy(&refused.stdout).contains("deny"), "{refused:?}");
  assert!(let_through.status.success());

  let answer: serde_json::Value = serde_json::from_slice(&let_through.stdout).unwrap();

  assert_eq!(answer["hookSpecificOutput"]["updatedInput"]["command"], "exec </dev/null\nls -la .");
}

/// The command the hook hands back keeps what the command comes to: its exit code, its output, its working
/// folder and its background process, with the manager refusing the scope and with the binary gone.
#[test]
fn a_command_behind_the_scope_line_comes_to_what_it_would_alone() {
  let root = tempfile::tempdir().unwrap();
  let asked = root.path().join("asked");
  let busctl = root.path().join("busctl");

  std::fs::write(root.path().join("bus"), "").unwrap();
  std::fs::write(&busctl, format!("#!/bin/sh\necho \"$@\" >> {}\nexit 1\n", asked.display())).unwrap();
  std::fs::set_permissions(&busctl, std::fs::Permissions::from_mode(0o755)).unwrap();

  let rewritten = |command: &str| {
    let call = serde_json::json!({
      "tool_name": "Bash", "tool_use_id": "toolu_9", "tool_input": { "command": command },
    });
    let answered = run(&["agent-status", "shell"], &call.to_string());
    let answer: serde_json::Value = serde_json::from_slice(&answered.stdout).unwrap();

    answer["hookSpecificOutput"]["updatedInput"]["command"].as_str().unwrap().to_owned()
  };
  let path = format!("{}:{}", root.path().display(), std::env::var("PATH").unwrap());
  let shell = |command: &str| {
    Command::new("bash")
      .args(["-c", command])
      .current_dir(root.path())
      .env("PATH", &path)
      .env("XDG_RUNTIME_DIR", root.path())
      .output()
      .unwrap()
  };
  // The binary the hook ran from removed, as a deployment removes a release.
  let gone =
    |command: &str| command.replace(binary::path("bmo-agency").to_str().unwrap(), "/nowhere/bmo-agency");
  let failing = rewritten("echo status=$?; pwd; exit 7");
  let silent = rewritten("true");
  let background = rewritten("sleep 30 >/dev/null 2>&1 & kill -0 $! && echo started; kill $!");

  for (case, command) in [("refused", failing.clone()), ("gone", gone(&failing))] {
    let ran = shell(&command);
    let folder = root.path().canonicalize().unwrap();

    assert_eq!(ran.status.code(), Some(7), "{case}: {ran:?}");
    assert_eq!(
      String::from_utf8_lossy(&ran.stdout),
      format!("status=0\n{}\n", folder.display()),
      "{case}"
    );
    assert!(ran.stderr.is_empty(), "{case}: {ran:?}");
  }

  for command in [silent.clone(), gone(&silent)] {
    let ran = shell(&command);

    assert!(ran.status.success() && ran.stdout.is_empty() && ran.stderr.is_empty(), "{ran:?}");
  }

  for command in [background.clone(), gone(&background)] {
    assert_eq!(String::from_utf8_lossy(&shell(&command).stdout), "started\n");
  }

  assert!(std::fs::read_to_string(asked).unwrap().contains("bmo-command-"), "the verb was not run");
}

#[tokio::test]
async fn a_shell_hook_run_without_a_home_still_refuses_what_the_home_decides() {
  let scratch = Scratch::new().await;
  let place = tempfile::tempdir().unwrap();
  let checkout = place.path().join("web");

  std::fs::create_dir(&checkout).unwrap();
  std::fs::write(
    checkout.join("testbed.toml"),
    "name = \"web\"\n[deploy]\nroot = \"~/.local/share/bmo-web\"\n",
  )
  .unwrap();
  scratch
    .run(
      r#"INSERT INTO "repositories" ("name", "path", "created_at", "updated_at") VALUES ('web', $1, 0, 0)"#,
      vec![checkout.to_string_lossy().into_owned().into()],
    )
    .await;

  // The home is the test runner's own, so each command is only handed to the hook as text and never run.
  let asked = |command: &str| {
    let mut child = Command::new(binary::path("bmo-agency"))
      .args(["agent-status", "shell", "--refuse-claude", "--place"])
      .arg(place.path())
      .env_remove("HOME")
      .env_remove("CLAUDECODE")
      .env("BMO_DATA_DIR", place.path().join("data"))
      .env("BMO_ARCHIVE_URL", scratch.address())
      .stdin(Stdio::piped())
      .stdout(Stdio::piped())
      .stderr(Stdio::piped())
      .spawn()
      .unwrap();
    let call = serde_json::json!({ "tool_name": "Bash", "tool_input": { "command": command } });

    child.stdin.take().unwrap().write_all(call.to_string().as_bytes()).unwrap();

    let done = child.wait_with_output().unwrap();
    let answer: serde_json::Value = serde_json::from_slice(&done.stdout).unwrap();

    answer["hookSpecificOutput"].clone()
  };

  for (command, rule) in [
    ("grep -rn x ~/", "takes in the whole home"),
    (
      "cp a ~/.local/share/bmo-web/deploy/bin/web",
      "a supervisor never writes into a deploy tree",
    ),
  ] {
    let answer = asked(command);

    assert_eq!(answer["permissionDecision"], "deny", "{command}: {answer}");
    assert!(
      answer["permissionDecisionReason"].as_str().unwrap().contains(rule),
      "{command}: {answer}"
    );
  }

  let answer = asked("grep -rn x ~/some-folder");

  assert_ne!(answer["permissionDecision"], "deny", "{answer}");
}

#[test]
fn a_subcommand_nobody_runs_is_refused() {
  let output = run(&["no-such-verb"], "");

  assert!(!output.status.success());
}
