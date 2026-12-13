//! The reading of a supervisor's command for an install or a stop of a process, which is refused outside the
//! owner's turn (docs/live-claude-guard.md, 「A supervisor installs and kills only in the owner's turn」).

use agency_server::command_reading::machine_change::{machine_change, refused};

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
fn an_environments_own_installer_is_no_machine_change() {
  for command in [
    "$S/venv/bin/pip install -q opencv-python-headless",
    "python3 -m venv venv && ./venv/bin/pip install requests",
    "/work/scratch/.venv/bin/pip3 install numpy",
    "python3 -m pip install requests",
    "uv pip install requests",
  ] {
    assert_eq!(machine_change(command), None, "{command}");
  }

  for command in [
    "/usr/bin/pip install requests",
    "/usr/local/bin/pip3 install x",
    "$HOME/.local/bin/pip install x",
  ] {
    assert!(machine_change(command).is_some(), "{command}");
  }
}

#[test]
fn a_machine_change_is_refused_naming_the_owners_step_and_asks_nobody() {
  let why = refused("sudo apt install ffmpeg").expect("refused");

  assert!(why.contains("only where the owner's own message asked for it"), "{why}");
  assert!(why.contains("virtualenv"), "{why}");
  assert_eq!(refused("cargo build"), None);
}
