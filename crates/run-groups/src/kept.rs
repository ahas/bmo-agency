//! A job's background work kept past its job's end (docs/run-groups.md, 「A job's background work kept past
//! its end」): the record of the shells an execution left running, what every take-down spares of them, and
//! their own end.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use agent_host::identity::ProcessIdentity;
use policy::run_groups::RUN_GROUPS;
use serde::{Deserialize, Serialize};

use super::{Mark, Timing, line, log, processes, records_dir, take_down, write_whole};

/// The processes a take-down passes over, each by its pid and its start in clock ticks since boot.
pub type Spared = BTreeSet<(i32, u64)>;

/// One shell a job left running, as its record keeps it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct KeptShell {
  pub job: i64,
  /// The job's run's name, as its environment carries it.
  pub run: String,
  /// The background task the shell runs as.
  pub task: String,
  pub command: String,
  pub description: Option<String>,
  pub backgrounded_at: i64,
  pub kept_at: i64,
  /// The shell's processes as they stood when it was kept.
  pub processes: Vec<ProcessIdentity>,
  /// The file its program writes the task's output to.
  pub output: String,
  /// The log the command writes, where one was found.
  pub log: Option<String>,
  pub cwd: String,
  /// The run's control group, as a whole path, where it has one.
  pub group: Option<PathBuf>,
}

/// The record of the shells one execution left running.
pub fn kept_path(data: &Path, execution: &str) -> PathBuf {
  records_dir(data).join("kept").join(format!("{execution}.json"))
}

/// The shells an execution left running recorded, so that no take-down ends them.
pub fn keep(data: &Path, execution: &str, shells: &[KeptShell]) -> std::io::Result<()> {
  write_whole(shells, &kept_path(data, execution))
}

/// Every record of kept shells under the data root, with the path each stands in.
pub fn kept_records(data: &Path) -> Vec<(PathBuf, Vec<KeptShell>)> {
  let Ok(entries) = std::fs::read_dir(records_dir(data).join("kept")) else {
    return vec![];
  };

  entries
    .flatten()
    .map(|entry| entry.path())
    .filter(|path| path.extension().is_some_and(|extension| extension == "json"))
    .filter_map(|path| {
      let shells = serde_json::from_slice(&std::fs::read(&path).ok()?).ok()?;

      Some((path, shells))
    })
    .collect()
}

fn processes_of(shells: &[KeptShell]) -> Spared {
  shells
    .iter()
    .flat_map(|shell| &shell.processes)
    .filter_map(|process: &ProcessIdentity| Some((process.pid, process.birth.parse().ok()?)))
    .collect()
}

/// What every take-down of a run passes over: the processes of every kept shell.
pub fn spared(data: &Path) -> Spared {
  kept_records(data).iter().flat_map(|(_, shells)| processes_of(shells)).collect()
}

// One record's shells seen to: left while they run inside their bound; else whatever stands of them and in
// their run's group is taken down, and the record removed once nothing does.
fn end_kept(data: &Path, path: &Path, shells: &[KeptShell], timing: Timing) -> Option<String> {
  let first = shells.first()?;
  let kept = processes_of(shells);
  let bound = RUN_GROUPS.kept_minutes * 60_000;
  let over = shells.iter().all(|shell| server_base::now_ms() - shell.kept_at >= bound);
  let alone = Mark::Kept {
    processes: kept.clone(),
    group: None,
  };

  if !over && !processes::members(&alone, std::process::id() as i32).none_left() {
    return None;
  }

  let taken = take_down(
    &Mark::Kept {
      processes: kept,
      group: first.group.clone(),
    },
    timing,
  );

  if !taken.left {
    let _ = std::fs::remove_file(path);
  }

  (!taken.found.is_empty()).then(|| {
    let line = format!("kept {}", line(&first.run, &first.cwd, &taken));

    log(data, &line);
    line
  })
}

/// Every record of kept shells seen to, of the runs that worked in `within` where it is named.
pub(super) fn sweep_kept(data: &Path, within: Option<&Path>, timing: Timing) -> Vec<String> {
  kept_records(data)
    .into_iter()
    .filter(|(_, shells)| {
      within.is_none_or(|within| shells.iter().all(|shell| Path::new(&shell.cwd).starts_with(within)))
    })
    .filter_map(|(path, shells)| end_kept(data, &path, &shells, timing))
    .collect()
}
