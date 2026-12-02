//! The commands the owner's list runs alongside the turn that started them, and the commands the list leaves
//! where the call put them.

use agency_server::command_reading::alongside::runs_alongside;

/// a command of the list runs alongside, however it is wrapped, spelled or followed by arguments
#[test]
fn a_command_of_the_list_runs_alongside() {
  for command in [
    "bmo check --since main",
    "bmo check quick",
    "~/.local/share/bmo-testbed/deploy/bin/bmo check a.ts",
    "bmo job close --then 'git push'",
    "bmo-job job close",
    "bmo job ask --question 'x'",
    "bmo test suite --since main",
    "bmo test full",
    "bmo cargo test -p x",
    "bmo testbed run -- cargo test",
    "bmo-testbed run -- bun test a.test.ts b.test.ts",
    "bmo-testbed cargo test -p x",
    "git push",
    "git push origin work/12",
    "git -C /tmp/x push origin work/1",
    "cd client && bunx nuxi typecheck",
    "cd client && bun run build",
    "bun run generate",
    "bunx vue-tsc --noEmit",
    "nuxt build && echo done",
    "timeout -k 10 900 bmo check",
    "echo start && bmo check > /tmp/check.log 2>&1",
    "zsh -c 'bmo job close'",
  ] {
    assert!(runs_alongside(command), "{command}");
  }
}

/// a command the list leaves out runs where the call put it, and the verbs beside a listed program that
/// answer at once are left out too
#[test]
fn a_command_outside_the_list_is_left_alone() {
  for command in [
    "ls -la .",
    "git status",
    "git log --oneline -5",
    "bmo testbed status",
    "bmo testbed status --json",
    "bmo-testbed status --json",
    "bmo testbed classify --json 'cargo test'",
    "bmo-testbed classify --json 'bmo check'",
    "bmo job --help",
    "bmo job borrow bmo-agency",
    "bmo use bmo/brain_list --json '{}'",
    "bun test a.test.ts",
    "bun test",
    "bunx tsc --noEmit",
    "cargo test -p x",
    "sleep 20",
    "echo 'bmo check is mentioned here'",
  ] {
    assert!(!runs_alongside(command), "{command}");
  }
}
