//! The shell habits that stall a job, each beside the way the refusal asks for it to be written, which must
//! pass, and the everyday commands that only look like one.

use agency_server::command_reading::ShellCall;
use agency_server::command_reading::habits::*;

fn plain() -> ShellCall {
  ShellCall::default()
}

fn habit(command: &str) -> Option<String> {
  habit_refusal(command, plain())
}

// The shell habits that stall a job, each beside the way the refusal asks for it to be written, which must
#[test]
fn a_reader_named_nothing_to_read_is_refused() {
  for command in [
    "ls",
    "cd /tmp && ls -la",
    "eza --icons=always",
    "ls -L 2",
    "cat",
    "cat -",
    "jq '.a'",
    "jq -r '.a[]'",
    "grep -n foo",
    "sed -n 1p",
    "python3",
    "python3 -",
    "head -n 5",
    "tr a b",
    "(cat)",
  ] {
    assert!(habit(command).is_some_and(|refused| refused.contains("standard input")), "{command}");
  }

  for command in [
    "ls -la /tmp",
    "ls .",
    "ls </dev/null",
    "ls -L 2 docs",
    "cat README.md",
    "echo a | cat",
    "git log | head -5",
    "jq '.a' file.json",
    "jq -n '1+1'",
    "jq -f prog.jq data.json",
    "grep -rn foo",
    "grep -e foo docs/a.md",
    "grep -n foo docs/a.md",
    "sed -n 1p a.md",
    "sed -e s/a/b/ a.md",
    "python3 script.py",
    "python3 -c 'print(1)'",
    "python3 -m http.server",
    "python3 - <<'EOF'\nprint(1)\nEOF",
    "cat <<'EOF' > a.txt\nhello\nEOF",
    "jq '.a' <<< '{}'",
    "while read -r line; do grep x; done < list.txt",
    "diff <(sort a) b",
    "cat <(ls /tmp)",
    "rg foo",
    "wc -l a b",
    "a || cat file",
  ] {
    assert_eq!(habit(command), None, "{command}");
  }
}

#[test]
fn a_push_onto_main_is_refused_and_one_onto_the_job_s_branch_is_not() {
  for command in [
    "git push origin main",
    "git push origin HEAD:main",
    "git push -f origin +HEAD:refs/heads/main",
    "git push origin +refs/heads/work/4531:refs/heads/main",
    "git push origin :main",
    "git push origin master",
    "git push --all origin",
    "git push --mirror origin",
    "git -C /tmp/checkout push origin main",
    "git -c push.default=current push origin main",
    "cd ../w2 && git push origin work/12:main",
  ] {
    assert!(habit(command).is_some_and(|refused| refused.contains("bmo job close")), "{command}");
  }

  for command in [
    "git push",
    "git push origin work/12-fix",
    "git push -u origin HEAD",
    "git push origin HEAD:work/12-fix",
    "git push origin :work/12-fix",
    "git push origin v1.2.3",
    "git push --dry-run -q origin HEAD:refs/heads/bmo-node-check",
    "git log --grep push",
    "git rebase origin/main",
    "git fetch origin main",
    "git log main",
    // The close pushes its own checkouts onto main inside itself: that road is the rule, not a worker's push.
    "bmo job close --item 4531 --checkout /tmp/checkout",
    "bmo-testbed deploy --commit abc --message x",
  ] {
    assert_eq!(habit(command), None, "{command}");
  }
}

#[test]
fn rg_given_r_among_short_flags_reads_it_as_replace() {
  for (command, written) in [
    ("rg -rn 'fn main' crates", "rg -n <pattern>"),
    ("rg -nr TODO src", "rg -n <pattern>"),
    ("cd crates && rg -rni needle .", "rg -ni <pattern>"),
  ] {
    assert!(habit(command).is_some_and(|refused| refused.contains(written)), "{command}");
  }

  for command in [
    "rg -n 'fn main' crates",
    "rg -r '$1' -n 'x(.)' file.rs",
    "rg --replace X needle src",
    "grep -rn needle src",
    "rg -n needle -- -rn",
  ] {
    assert_eq!(habit(command), None, "{command}");
  }
}

#[test]
fn a_full_match_that_finds_its_own_shell() {
  for command in [
    "pkill -f voice-cer.py",
    "pkill -9 -f bench",
    "pgrep -f vite && echo up",
    "kill $(pgrep -f vite)",
    "until ! pgrep -f 'voice-cer.py' > /dev/null; do sleep 10; done",
  ] {
    assert!(habit(command).is_some_and(|refused| refused.contains("-f")), "{command}");
  }

  for command in [
    "pgrep -af vite",
    "pgrep -fl vite",
    "pkill vite",
    "pgrep vite",
    "systemctl --user stop bmo-web",
  ] {
    assert_eq!(habit(command), None, "{command}");
  }
}

#[test]
fn a_pattern_the_command_expands_for_itself_left_unquoted() {
  for command in [
    "grep -rn foo --include=*.ts .",
    "find . -name *.ts",
    "rg -g *.vue foo client",
    "find docs -path */lore/* -prune",
    "grep -r x --exclude-dir=node_* .",
  ] {
    assert!(habit(command).is_some_and(|refused| refused.contains("Quote it")), "{command}");
  }

  for command in [
    "grep -rn foo --include='*.ts' .",
    "find . -name '*.ts'",
    r#"rg -g "*.vue" foo client"#,
    "find . -name a.ts",
    "bun test --timeout=5000 a.test.ts",
    "echo --file=${S:?}",
  ] {
    assert_eq!(habit(command), None, "{command}");
  }

  assert!(unquoted_glob("*.ts"));
  assert!(!unquoted_glob("'*.ts'"));
  assert!(unquoted_glob(r#""a"*"#));
  assert!(!unquoted_glob("${S:?}"));
  assert!(!unquoted_glob("\\*.ts"));
}

#[test]
fn a_sleeping_wait_with_no_bound() {
  for command in [
    "until [ -f done ]; do sleep 5; done",
    "while true; do curl -s localhost:3000 && break; sleep 2; done",
    "bash -c 'while ! test -f x; do sleep 1; done'",
  ] {
    assert!(habit(command).is_some_and(|refused| refused.contains("run_in_background")), "{command}");
  }

  for command in [
    "timeout -k 10 20 zsh -c 'until [ -f done ]; do sleep 5; done'",
    "for i in {1..10}; do test -f done && break; sleep 2; done",
    "while read -r f; do echo $f; done < list.txt",
    "sleep 2 && ls /tmp",
    "wait $pid",
  ] {
    assert_eq!(habit(command), None, "{command}");
  }
}

#[test]
fn a_timeout_that_only_asks_is_refused_and_one_that_kills_after_passes() {
  for command in [
    "timeout 300 bun probe.mjs 2>&1 | tail -30",
    "timeout -s INT 30 ./server",
    "timeout --foreground 5m cargo run",
    "bash -c 'timeout 30 sleep 60'",
  ] {
    assert!(habit(command).is_some_and(|refused| refused.contains("timeout -k 10")), "{command}");
  }

  for command in [
    "timeout -k 10 300 bun probe.mjs 2>&1 | tail -30",
    "timeout -k10 30 ./server",
    "timeout --kill-after=5 30 ./server",
    "timeout --kill-after 5 -s INT 30 ./server",
    "timeout -s KILL 30 ./server",
    "timeout --signal=SIGKILL 30 ./server",
    "timeout -s 9 30 ./server",
    "timeout --help",
  ] {
    assert_eq!(habit(command), None, "{command}");
  }
}

#[test]
fn a_heredoc_body_is_text_not_commands() {
  assert_eq!(habit("cat > run.sh <<'EOF'\nls\npkill -f x\nEOF"), None);
}

#[test]
fn a_wait_past_the_limits_is_refused_and_a_short_one_passes() {
  for command in [
    "sleep 119; tail -5 run.log",
    "sleep 45",
    "sleep 8; sleep 8",
    "bash -c 'sleep 9'; bash -c 'sleep 9'",
    "for i in 1 2 3 4; do date; sleep 5; done",
    "for i in $(seq 1 90); do echo $i; sleep 1; done",
    "for i in {1..2}; do curl -s x && break; sleep 15; done",
    "for i in {1..30}; do test -f done && break; sleep 2; done",
    "timeout -k 10 300 zsh -c 'until [ -f done ]; do sleep 5; done'",
    "bmo wait log run.log --for up --timeout 110",
    "bmo wait process 4242",
    "sleep $N",
  ] {
    assert!(habit(command).is_some_and(|refused| refused.contains("run_in_background")), "{command}");
  }

  for command in [
    "sleep 3; curl -s localhost:3000",
    "for i in {1..10}; do curl -s x && break; sleep 2; done",
    "bmo wait log run.log --for up --timeout 20",
    "for f in a b c; do echo $f; done",
    "timeout -k 1 5 sleep 60",
  ] {
    assert_eq!(habit(command), None, "{command}");
  }

  // The ways a refusal offers pass as it writes them.
  let background = ShellCall {
    background: true,
    ..ShellCall::default()
  };

  for command in [
    "bmo wait log run.log --for up",
    "bmo wait process 4242",
    "sleep 300; curl -s localhost:3000",
    "for i in {1..400}; do test -f done && break; sleep 15; done",
  ] {
    assert_eq!(habit_refusal(command, background), None, "{command}");
  }
}

#[test]
fn a_background_call_that_sleeps_and_then_reads_a_task_s_output_is_refused() {
  let background = ShellCall {
    background: true,
    ..ShellCall::default()
  };

  for command in [
    "sleep 60; tail -5 /tmp/s/tasks/ab12.output",
    "F=/tmp/s/tasks/ab12.output; sleep 60; cat $F",
    "for i in {1..6}; do sleep 10; done; grep -c ok < /tmp/s/tasks/ab12.output",
  ] {
    assert!(habit_refusal(command, background).is_some(), "{command}");
  }

  for command in [
    "sleep 5; tail -5 /tmp/s/tasks/ab12.output",
    "tail -5 /tmp/s/tasks/ab12.output; sleep 60",
    "sleep 60; tail -5 server.log",
  ] {
    assert_eq!(habit_refusal(command, background), None, "{command}");
  }
}
