//! The reading of a supervisor's command for an install or a stop of a process, which runs only on the owner's
//! approval (docs/live-claude-guard.md, 「A supervisor installs and kills only on the owner's approval」).

use agency_server::command_reading::machine_change::{
  RUN, SKIP, approval_of, machine_change, owner_question,
};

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

#[test]
fn the_owners_question_recommends_not_running_as_the_job_services_answer_and_why() {
  let question = owner_question("bmo", "Run this command?");

  assert_eq!(question["askerName"], "bmo");
  assert_eq!(question["addressee"], "person");
  assert_eq!(question["choices"], serde_json::json!([RUN, SKIP]));
  // The job service takes a recommendation as its pair of an answer and why, never a bare choice: a bare one is
  // refused 400 and the owner is never asked.
  assert_eq!(question["recommendation"]["answer"], SKIP);
  assert!(question["recommendation"]["why"].as_str().is_some_and(|why| !why.is_empty()));
  assert_eq!(question["recommendation"].as_object().map(|pair| pair.len()), Some(2));
}
