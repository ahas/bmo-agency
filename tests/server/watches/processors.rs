//! The background work's share of the processors, the units bound to it, and the pass that binds them.

use std::fs;
use std::path::Path;

use agency_server::watches::processors::{Binder, Processors, Share, rebindings, share};
use agency_server::watches::units::Manager;
use harness_providers::Machine;
use tempfile::TempDir;

use crate::support::common::executable;

// A machine of `cores` two-thread cores, thread `n + cores` beside thread `n`, its L3 caches of `per_cache`
// cores each, or none.
fn machine(cores: u32, per_cache: Option<u32>) -> TempDir {
  let root = tempfile::tempdir().unwrap();

  fs::write(root.path().join("online"), format!("0-{}\n", cores * 2 - 1)).unwrap();

  for thread in 0..cores * 2 {
    let core = thread % cores;
    let own = root.path().join(format!("cpu{thread}"));

    fs::create_dir_all(own.join("topology")).unwrap();
    fs::write(own.join("topology/thread_siblings_list"), format!("{core},{}\n", core + cores)).unwrap();

    if let Some(per_cache) = per_cache {
      let first = core / per_cache * per_cache;
      let last = first + per_cache - 1;

      fs::create_dir_all(own.join("cache/index3")).unwrap();
      fs::write(
        own.join("cache/index3/shared_cpu_list"),
        format!("{first}-{last},{}-{}\n", first + cores, last + cores),
      )
      .unwrap();
    }
  }

  root
}

fn taken(cores: u32, per_cache: Option<u32>, percent: u64) -> Processors {
  share(machine(cores, per_cache).path(), percent).unwrap().background
}

#[test]
fn the_share_is_whole_cores_from_the_highest_cache_down_leaving_one() {
  assert_eq!(taken(12, Some(6), 50), (6..12).chain(18..24).collect());
  assert_eq!(taken(12, Some(6), 75), (3..12).chain(15..24).collect());
  assert_eq!(taken(4, None, 50), [2, 3, 6, 7].into());
  assert_eq!(taken(2, None, 1), [1, 3].into());
  assert_eq!(taken(2, None, 99), [1, 3].into());
  assert_eq!(taken(1, None, 50), [0, 1].into());
  assert_eq!(taken(12, Some(6), 100), (0..24).collect());
  assert_eq!(taken(12, Some(6), u64::MAX), (0..24).collect());
}

fn unit(id: &str, transient: &str, slice: &str, allowed: &str) -> String {
  format!("Slice={slice}\nAllowedCPUs={allowed}\nId={id}\nTransient={transient}\n")
}

fn halves() -> Share {
  Share {
    background: [2, 3, 6, 7].into(),
    all: (0..8).collect(),
  }
}

fn bound(manager: Manager, units: &[String], share: &Share, spared: &[&str]) -> Vec<(String, Processors)> {
  let spared: Vec<String> = spared.iter().map(|&pattern| pattern.to_owned()).collect();

  rebindings(manager, &units.join("\n"), share, &spared)
    .into_iter()
    .map(|rebinding| (rebinding.unit, rebinding.processors))
    .collect()
}

#[test]
fn sessions_top_slices_and_detached_work_are_bound_and_the_services_are_not() {
  let units = [
    unit("herdr.service", "no", "app.slice", ""),
    unit("run-u1.service", "yes", "app.slice", ""),
    unit("run-u2.scope", "yes", "app.slice", "0-7"),
    unit("bmo.slice", "no", "-.slice", ""),
    unit("bmo-command-1f2e-toolu_9.scope", "yes", "bmo-command.slice", ""),
    unit("bmo-check.slice", "no", "bmo.slice", ""),
    unit("app.slice", "no", "-.slice", ""),
    unit("session.slice", "no", "-.slice", ""),
    unit("-.slice", "no", "", ""),
    unit("database.service", "no", "app.slice", ""),
    unit("init.scope", "yes", "-.slice", ""),
    unit("bmo-node-link-u4.service", "yes", "app.slice", ""),
    unit("run-u3.service", "yes", "app.slice", "2-3 6-7"),
    unit("app-com.google.Chrome-7.scope", "yes", "app.slice", ""),
    unit("snap.firefox.firefox-7.scope", "yes", "app.slice", ""),
    unit("tmux-spawn-7.scope", "yes", "app.slice", ""),
    unit("bmo-talk-7.scope", "yes", "app.slice", ""),
  ];
  let share = halves();
  let expected: Vec<(String, Processors)> =
    ["herdr.service", "run-u1.service", "run-u2.scope", "bmo.slice"]
      .map(|id| (id.to_owned(), share.background.clone()))
      .into();

  assert_eq!(bound(Manager::User, &units, &share, &[]), expected);
}

#[test]
fn of_the_system_manager_only_transient_services_are_bound() {
  let units = [
    unit("run-u1.service", "yes", "system.slice", ""),
    unit("session-3.scope", "yes", "user-1000.slice", ""),
    unit("docker.service", "no", "system.slice", ""),
    unit("machine.slice", "no", "-.slice", ""),
  ];
  let share = halves();

  assert_eq!(
    bound(Manager::System, &units, &share, &[]),
    [("run-u1.service".to_owned(), share.background)]
  );
}

#[test]
fn a_unit_since_spared_gets_every_processor_back_and_a_value_of_its_own_stays() {
  let units = [
    unit("run-kept.service", "yes", "app.slice", "2-3 6-7"),
    unit("run-own.service", "yes", "app.slice", "0"),
    unit("run-new.service", "yes", "app.slice", ""),
  ];
  let share = halves();

  assert_eq!(
    bound(Manager::User, &units, &share, &["run-*"]),
    [("run-kept.service".to_owned(), share.all)]
  );
}

#[test]
fn a_share_of_every_processor_changes_only_a_unit_held_to_fewer() {
  let units = [
    unit("run-u1.service", "yes", "app.slice", ""),
    unit("run-u2.service", "yes", "app.slice", "2-3 6-7"),
  ];
  let every = Share {
    background: (0..8).collect(),
    all: (0..8).collect(),
  };

  assert_eq!(
    bound(Manager::User, &units, &every, &[]),
    [("run-u2.service".to_owned(), every.all.clone())]
  );
}

// `systemctl` answers each manager's units from a file beside it and keeps what it is told; `gone.service`
// can no longer be set. `sudo` keeps what it is asked and runs it, unless a file `refused` stands beside it.
pub(super) const SYSTEMCTL: &str = r#"#!/bin/sh
here=${0%/*}
case "$*" in
  "--user show "*) cat "$here/user" ;;
  "show "*) cat "$here/system" ;;
  --version) ;;
  *gone.service*) echo "Unit gone.service not found." >&2; exit 1 ;;
  *) echo "systemctl $*" >> "$here/calls" ;;
esac
"#;

pub(super) const SUDO: &str = r#"#!/bin/sh
here=${0%/*}
echo sudo >> "$here/calls"
[ -e "$here/refused" ] && { echo "sudo: a password is required" >&2; exit 1; }
shift
exec "$@"
"#;

struct Stand {
  root: TempDir,
  // Held for as long as the binder reads it.
  _cpus: TempDir,
  binder: Binder,
}

impl Stand {
  fn new(controllers: &str) -> Self {
    let root = tempfile::tempdir().unwrap();
    let cpus = machine(4, None);
    let bin = root.path().join("bin");

    executable(&bin.join("systemctl"), SYSTEMCTL);
    executable(&bin.join("sudo"), SUDO);
    fs::write(root.path().join("controllers"), controllers).unwrap();

    let path = [("PATH".to_owned(), bin.to_string_lossy().into_owned())];
    let binder = Binder::new(
      Machine::with_env(path, root.path()),
      cpus.path().to_path_buf(),
      root.path().join("controllers"),
    );
    let stand = Self {
      root,
      _cpus: cpus,
      binder,
    };

    stand.shows("user", &[]);
    stand.shows("system", &[]);
    stand
  }

  fn bin(&self) -> &Path {
    self.root.path()
  }

  fn shows(&self, manager: &str, units: &[String]) {
    fs::write(self.bin().join("bin").join(manager), units.join("\n")).unwrap();
  }

  async fn pass(&self) -> (Vec<String>, Vec<String>) {
    let calls = self.bin().join("bin/calls");
    let _ = fs::remove_file(&calls);
    let lines = self.binder.pass(50, &[]).await;
    let calls = fs::read_to_string(calls).unwrap_or_default();

    (calls.lines().map(str::to_owned).collect(), lines)
  }
}

const SET_USER: &str = "systemctl --user set-property --runtime";

#[tokio::test]
async fn a_pass_sets_what_differs_of_both_managers_and_again_after_a_restart() {
  let stand = Stand::new("cpuset cpu memory pids\n");
  let unbound = [unit("gone.service", "yes", "app.slice", ""), unit("bmo.slice", "no", "-.slice", "")];

  stand.shows("user", &unbound);
  stand.shows("system", &[unit("run-u1.service", "yes", "system.slice", "")]);

  let (calls, lines) = stand.pass().await;

  assert_eq!(
    calls,
    [
      format!("{SET_USER} bmo.slice AllowedCPUs=2-3,6-7"),
      "sudo".to_owned(),
      "sudo".to_owned(),
      "systemctl set-property --runtime run-u1.service AllowedCPUs=2-3,6-7".to_owned(),
    ]
  );
  assert!(lines.iter().any(|line| line.contains("gone.service was not set")), "{lines:?}");

  stand.shows("user", &[unit("bmo.slice", "no", "-.slice", "2-3 6-7")]);
  stand.shows("system", &[unit("run-u1.service", "yes", "system.slice", "2-3 6-7")]);

  assert_eq!(stand.pass().await, (vec![], vec![]));

  stand.shows("user", &[unit("bmo.slice", "no", "-.slice", "")]);

  let (calls, _) = stand.pass().await;

  assert_eq!(calls, [format!("{SET_USER} bmo.slice AllowedCPUs=2-3,6-7")]);
}

#[tokio::test]
async fn without_delegation_or_sudo_that_manager_is_left_and_it_is_said_once() {
  let stand = Stand::new("cpu memory pids\n");

  fs::write(stand.bin().join("bin/refused"), "").unwrap();
  stand.shows("user", &[unit("bmo.slice", "no", "-.slice", "")]);
  stand.shows("system", &[unit("run-u1.service", "yes", "system.slice", "")]);

  let (calls, lines) = stand.pass().await;

  assert_eq!(calls, ["sudo"]);
  assert_eq!(lines.len(), 2, "{lines:?}");
  assert_eq!(stand.pass().await, (vec![], vec![]));
}
