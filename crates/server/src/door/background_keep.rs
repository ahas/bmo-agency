//! A job's shells still running as its send ends, kept past it (docs/run-groups.md, 「A job's background work
//! kept past its end」): each written to the execution's kept record, and the program that started them killed
//! outright, so nothing it does as it ends reaches them.

use std::path::Path;
use std::time::Duration;

use agent_host::identity::ProcessIdentity;
use policy::background_work::BACKGROUND_WORK;
use policy::resident_run::RESIDENT_RUN;
use serde_json::Value;

use super::liveness::Program;
use super::record::{ShellLeft, shells_left};
use super::tool_clock::{LogWatch, task_output, task_processes};
use crate::now_ms;
use crate::run_groups::{KeptShell, Record, keep, record_path};

/// The send the shells are kept from: its job, its run and execution, and the folder it works in.
#[derive(Clone, Copy, Debug)]
pub struct Leaving<'a> {
  pub job: i64,
  pub run: &'a str,
  pub execution: &'a str,
  pub cwd: &'a str,
}

/// The shells `round` left running under `program` recorded and the program killed; nothing is done where none
/// of them runs or the record cannot be written.
pub async fn keep_shells(data: &Path, leaving: Leaving<'_>, program: &Program, round: &[Value]) {
  let identity = match &program.birth {
    Some(birth) => Some(ProcessIdentity {
      pid: program.pid,
      birth: birth.clone(),
    }),
    None => ProcessIdentity::of(program.pid),
  };
  let Some(identity) = identity.filter(ProcessIdentity::alive) else { return };
  let group = Record::read(&record_path(data, leaving.execution)).and_then(|record| record.group);
  let kept_at = now_ms();
  let shells: Vec<KeptShell> = shells_left(round)
    .into_iter()
    .filter_map(|shell| {
      let ShellLeft {
        task,
        command,
        description,
        at,
      } = shell;
      let pids = task_processes(identity.pid, std::slice::from_ref(&task));
      let output = task_output(&pids, &task)?;
      let log = LogWatch::default().read(&pids, Some(&output), kept_at, 0, 0).map(|read| read.path);

      Some(KeptShell {
        job: leaving.job,
        run: leaving.run.to_owned(),
        task,
        command,
        description,
        backgrounded_at: at.unwrap_or(kept_at),
        kept_at,
        processes: pids.iter().filter_map(|pid| ProcessIdentity::of(*pid)).collect(),
        output,
        log,
        cwd: leaving.cwd.to_owned(),
        group: group.clone(),
      })
    })
    .collect();

  if shells.is_empty() {
    return;
  }

  // Written before the program is killed, since the run's reaper takes the run down the moment it is gone.
  if let Err(why) = keep(data, leaving.execution, &shells) {
    eprintln!("{}: its running shells were not recorded: {why}", leaving.run);

    return;
  }

  // SAFETY: a signal to the process just read as the send's program touches nothing of this process's memory.
  unsafe {
    libc::kill(identity.pid, libc::SIGKILL);
  }

  let by = tokio::time::Instant::now() + Duration::from_secs(BACKGROUND_WORK.stop_bound_seconds);

  while identity.alive() && tokio::time::Instant::now() < by {
    tokio::time::sleep(Duration::from_millis(RESIDENT_RUN.end_poll_ms)).await;
  }

  let tasks: Vec<&str> = shells.iter().map(|shell| shell.task.as_str()).collect();

  println!("{}: its running shells are kept past its end: {}", leaving.run, tasks.join(", "));
}
