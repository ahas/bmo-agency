//! A job's shell still running as its send ends: recorded as kept and its program killed outright, the shell
//! left running (docs/run-groups.md, 「A job's background work kept past its end」).

use agency_server::door::background_keep::{Leaving, keep_shells};
use agency_server::door::liveness::Program;
use agency_server::run_groups::kept_records;
use serde_json::{Value, json};

use crate::support::shell::Shelled;

// The record of a send that put the task in its program's background and saw no end of it.
fn round(task: &str) -> Vec<Value> {
  vec![
    json!({ "type": "assistant", "message": { "id": "a", "content": [{ "type": "tool_use", "id": "t",
      "name": "Bash", "input": { "command": "make all", "run_in_background": true } }] } }),
    json!({ "type": "user", "message": { "content": [{ "type": "tool_result", "tool_use_id": "t",
      "content": format!("Command running in background with ID: {task}") }] } }),
  ]
}

const LEAVING: Leaving<'static> = Leaving {
  job: 7,
  run: "job-7",
  execution: "execution-7",
  cwd: "/checkouts/web",
};

fn program(shelled: &Shelled) -> Program {
  Program {
    pid: shelled.program.pid,
    birth: Some(shelled.program.birth.clone()),
  }
}

#[tokio::test]
async fn a_running_shell_is_recorded_and_its_program_killed() {
  let data = tempfile::tempdir().unwrap();
  let shelled = Shelled::stand(data.path(), "b1", &[]);

  keep_shells(data.path(), LEAVING, &program(&shelled), &round("b1")).await;

  assert!(!shelled.program.alive(), "the program still runs");
  assert!(shelled.shell.alive(), "the shell was ended");

  let records = kept_records(data.path());
  let [(path, shells)] = records.as_slice() else { panic!("one record: {records:?}") };
  let [shell] = shells.as_slice() else { panic!("one shell: {shells:?}") };

  assert!(path.ends_with("kept/execution-7.json"), "{path:?}");
  assert_eq!((shell.job, shell.run.as_str(), shell.task.as_str()), (7, "job-7", "b1"));
  assert_eq!((shell.command.as_str(), shell.cwd.as_str()), ("make all", "/checkouts/web"));
  assert!(shell.processes.contains(&shelled.shell), "{:?}", shell.processes);
  assert!(!shell.processes.contains(&shelled.program), "{:?}", shell.processes);
  assert_eq!(shell.output, shelled.output);
  assert_eq!(shell.log.as_deref(), Some(shelled.output.as_str()));
}

#[tokio::test]
async fn a_program_with_no_shell_of_its_round_running_is_left_alone() {
  let data = tempfile::tempdir().unwrap();
  let shelled = Shelled::stand(data.path(), "b1", &[]);

  keep_shells(data.path(), LEAVING, &program(&shelled), &round("another")).await;

  assert!(shelled.program.alive(), "the program was ended");
  assert!(kept_records(data.path()).is_empty());
}
