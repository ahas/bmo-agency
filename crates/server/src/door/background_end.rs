//! Background work a supervisor's program still runs, ended (docs/agent-control.md, 「Background work on a line
//! that carries it apart」): the one ending a stop of a turn and a stop of one task both go through.

use std::time::Duration;

use policy::background_work::BACKGROUND_WORK;

use super::place_run::write_stopped;
use super::stand::end_program;
use super::tool_clock::{end_processes, task_processes, tree_processes};
use crate::lines::place::Place;
use crate::now_ms;

/// What an ending came to: whether it ended the place's program, and the processes still standing once its bound
/// passed.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Ended {
  pub program_ended: bool,
  pub left: Vec<i32>,
}

/// The named tasks of the place's program ended within the policy's bound. They are written down as stopped
/// first, so their rooms are told of the stop rather than of whatever notice the ending draws from the program.
/// Then, where `whole_program`, the program itself is ended, which takes every task of it along and which its loop
/// stands again on the same session; otherwise the named shells' own processes, and those they began, are ended
/// and the program stays. Every process of the work still standing is then ended, a polite end and a kill past
/// the grace. A place on a node has no process read here: the program's end through its link is what reaches it.
pub async fn end_tasks(place: &Place, tasks: &[String], whole_program: bool) -> Ended {
  let bound = Duration::from_secs(BACKGROUND_WORK.stop_bound_seconds);
  let grace = Duration::from_millis(BACKGROUND_WORK.stop_grace_ms);
  let local = place.node().is_none();
  let running = place.program_alive();
  let program = running.as_ref().map(|running| running.pid).filter(|_| local);

  if let Err(why) = write_stopped(&place.path, tasks, now_ms()) {
    eprintln!("{}: the background record: {why}", place.path.display());
  }

  let pids = if whole_program {
    let pids = program.map(tree_processes).unwrap_or_default();
    let _ = tokio::time::timeout(bound, end_program(place)).await;

    pids
  } else {
    program.map(|program| task_processes(program, tasks)).unwrap_or_default()
  };
  let left = tokio::time::timeout(bound, end_processes(&pids, grace)).await.unwrap_or(pids);
  // The program that stood is asked after by its own process, never by whatever the place names now: its loop
  // may already have stood the next one.
  let program_ended =
    whole_program && running.is_some_and(|running| !place.alive(running.pid, running.birth.as_deref()));

  Ended {
    program_ended,
    left,
  }
}
