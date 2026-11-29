//! The reading of a supervisor's command for an install or a stop of a process, which runs only on the owner's
//! approval (docs/live-claude-guard.md, 「A supervisor installs and kills only on the owner's approval」).

use agency_server::command_reading::machine_change::{approval_of, machine_change};

#[test]
fn an_install_or_a_kill_is_read_wherever_it_stands_in_the_line() {
  for command in [
    "kill -9 4242",
    "sudo pkill -f node",
    "cd /tmp && killall chrome",
    "systemctl --user stop bmo-web",
    "fuser -k 3000/tcp",
    "sudo apt install ffmpeg",
    "pip install requests",
    "npm install -g typescript",
    "cargo install ripgrep",
    "sudo dpkg -i pkg.deb",
    "bash -c 'pkill x'",
    "echo $(kill 1)",
  ] {
    assert!(machine_change(command).is_some(), "{command}");
  }

  for command in [
    "ps -ef | grep kill",
    "echo 'kill the noise'",
    "npm install",
    "cargo build",
    "systemctl --user status bmo-web",
    "apt list --installed",
    "bmo job stop 7",
  ] {
    assert_eq!(machine_change(command), None, "{command}");
  }
}

#[test]
fn an_approval_stands_in_front_of_the_command_it_approves() {
  assert_eq!(approval_of("BMO_APPROVAL=12 kill 9"), ("kill 9", Some(12)));
  assert_eq!(approval_of("kill 9"), ("kill 9", None));
  assert_eq!(approval_of("BMO_APPROVAL=x kill 9"), ("BMO_APPROVAL=x kill 9", None));
}
