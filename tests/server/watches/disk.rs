//! The background work's disk writes: the rule that caps them while others' reads are slow, raises the cap
//! and lifts it, and the pass that carries it out.

use std::fs;
use std::os::unix::fs::{MetadataExt as _, symlink};
use std::path::PathBuf;
use std::time::{Duration, Instant};

use agency_server::watches::disk::{Change, Disk, Limit, Pass, Sources, Unit, changes, next};
use agency_server::watches::units::Manager;
use harness_providers::Machine;
use tempfile::TempDir;

use super::processors::{SUDO, SYSTEMCTL};
use crate::support::common::executable;

const MB: u64 = 1_000_000;
const SLOW: Disk = Disk {
  read_ms: 1.0,
  other_reads: 20.0,
};
const QUICK: Disk = Disk {
  read_ms: 0.2,
  other_reads: 200.0,
};

fn total(limit: Limit) -> Option<u64> {
  limit.total.map(|total| total / MB)
}

#[test]
fn a_slow_disk_others_read_caps_the_total_and_lowers_it_to_the_floor_alone() {
  let now = Instant::now();
  let started = next(Limit::default(), SLOW, now);
  let lowered = next(started, SLOW, now);

  assert_eq!(total(started), Some(100));
  assert_eq!(total(lowered), Some(50));
  assert_eq!(total(next(lowered, SLOW, now)), Some(50));
}

#[test]
fn a_disk_nobody_else_reads_is_not_capped_however_slow() {
  let alone = Disk {
    read_ms: 30.0,
    other_reads: 19.0,
  };

  assert_eq!(next(Limit::default(), alone, Instant::now()), Limit::default());
}

#[test]
fn each_calm_span_raises_the_total_and_past_the_limit_lifts_it() {
  let start = Instant::now();
  let mut limit = next(Limit::default(), SLOW, start);
  let mut totals = Vec::new();

  for pass in 1..=40 {
    limit = next(limit, QUICK, start + Duration::from_secs(pass * 5));

    if totals.last() != Some(&total(limit)) {
      totals.push(total(limit));
    }
  }

  assert_eq!(totals, [Some(100), Some(150), Some(225), Some(337), Some(506), None]);

  let raised = Limit {
    total: Some(337 * MB),
    calm_since: None,
  };

  assert_eq!(total(next(raised, SLOW, start)), Some(100), "slow again after a raise");
}

fn unit(name: &str, write: u64, cap: Option<u64>) -> Unit {
  Unit {
    manager: Manager::User,
    name: name.to_owned(),
    bound: true,
    write: Some((write * MB) as f64),
    cap: cap.map(|cap| cap * MB),
  }
}

fn ruled(units: &[Unit], total: Option<u64>) -> Vec<(String, Change)> {
  changes(units, total.map(|total| total * MB))
    .into_iter()
    .map(|(unit, change)| (unit.name.clone(), change))
    .collect()
}

#[test]
fn the_units_that_write_share_the_total_and_the_others_are_let_go() {
  let units = [
    unit("first", 80, None),
    unit("second", 5, None),
    unit("small", 4, None),
    unit("stopped", 1, Some(50)),
    Unit {
      bound: false,
      ..unit("spared", 90, Some(50))
    },
    Unit {
      write: None,
      ..unit("unread", 0, Some(50))
    },
  ];

  assert_eq!(
    ruled(&units, Some(100)),
    [
      ("first".to_owned(), Change::Cap(50 * MB)),
      ("second".to_owned(), Change::Cap(50 * MB)),
      ("stopped".to_owned(), Change::Lift),
      ("spared".to_owned(), Change::Lift),
    ]
  );
  assert_eq!(
    ruled(&units, None),
    ["stopped", "spared", "unread"].map(|name| (name.to_owned(), Change::Lift))
  );
}

#[test]
fn units_held_below_the_writers_floor_are_not_let_go_for_it() {
  let units: Vec<Unit> = (0..20)
    .map(|number| Unit {
      write: Some(2_500_000.0),
      cap: Some(2_500_000),
      ..unit(&format!("run-{number}"), 0, None)
    })
    .collect();

  assert_eq!(ruled(&units, Some(50)), []);
}

struct Stand {
  root: TempDir,
  pass: Pass,
  start: Instant,
}

// The data folder's device as a mapped one over two partitions of the disk 259:0, or that disk itself.
impl Stand {
  fn new(controllers: &str, rotational: &str) -> Self {
    let root = tempfile::tempdir().unwrap();
    let at = |path: &str| root.path().join(path);
    let device = fs::metadata(root.path()).unwrap().dev();
    let number = format!("{}:{}", libc::major(device), libc::minor(device));

    for folder in ["bin", "devices", "disk/queue", "disk/p3", "disk/p4", "mapped/slaves", "cgroups"] {
      fs::create_dir_all(at(folder)).unwrap();
    }

    fs::write(at("disk/dev"), "259:0\n").unwrap();
    fs::write(at("disk/queue/rotational"), rotational).unwrap();

    for partition in ["p3", "p4"] {
      fs::write(at("disk").join(partition).join("partition"), "3\n").unwrap();
      symlink(at("disk").join(partition), at("mapped/slaves").join(partition)).unwrap();
    }

    symlink(at("mapped"), at("devices").join(number)).unwrap();
    executable(&at("bin/systemctl"), SYSTEMCTL);
    executable(&at("bin/sudo"), SUDO);
    fs::write(at("controllers"), controllers).unwrap();

    let path = [("PATH".to_owned(), at("bin").to_string_lossy().into_owned())];
    let pass = Pass::new(
      Machine::with_env(path, root.path()),
      Sources {
        cgroups: at("cgroups"),
        devices: at("devices"),
        diskstats: at("diskstats"),
        controllers: at("controllers"),
        data: root.path().to_path_buf(),
      },
    );
    let stand = Self {
      pass,
      start: Instant::now(),
      root,
    };

    stand.shows("user", &[]);
    stand.shows("system", &[]);
    stand.disk(0, 0);
    stand
  }

  fn at(&self, path: &str) -> PathBuf {
    self.root.path().join(path)
  }

  fn shows(&self, manager: &str, units: &[String]) {
    fs::write(self.at("bin").join(manager), units.join("\n")).unwrap();
  }

  fn disk(&self, reads: u64, milliseconds: u64) {
    self.merging_disk(reads, 0, milliseconds);
  }

  fn merging_disk(&self, reads: u64, merged: u64, milliseconds: u64) {
    let line = format!(" 259 0 nvme0n1 {reads} {merged} 0 {milliseconds} 0 0 0 0 0 0 0\n");

    fs::write(self.at("diskstats"), line).unwrap();
  }

  // The mapped device's line stands beside the disk's and counts the same bytes.
  fn used(&self, group: &str, written_mb: u64, swapped_mb: u64) {
    self.used_reading(group, written_mb, swapped_mb, 0);
  }

  fn used_reading(&self, group: &str, written_mb: u64, swapped_mb: u64, reads: u64) {
    let folder = self.at("cgroups").join(group);
    let written = written_mb * MB;
    let line = |number: &str| format!("{number} rbytes=0 wbytes={written} rios={reads} wios=0\n");
    let pages = swapped_mb * MB / procfs::page_size();

    fs::create_dir_all(&folder).unwrap();
    fs::write(folder.join("io.stat"), line("259:0") + &line("252:0")).unwrap();
    fs::write(folder.join("memory.stat"), format!("anon 1\npswpout {pages}\n")).unwrap();
  }

  async fn pass(&self, seconds: u64) -> (Vec<String>, Vec<String>) {
    let calls = self.at("bin/calls");
    let _ = fs::remove_file(&calls);
    let lines = self.pass.run(&[], self.start + Duration::from_secs(seconds)).await;
    let calls = fs::read_to_string(calls).unwrap_or_default();

    (calls.lines().map(str::to_owned).collect(), lines)
  }

  fn held(&self, unit: &str, bytes: u64) -> String {
    format!(
      "systemctl --user set-property --runtime {unit} IOWriteBandwidthMax={} {bytes}",
      self.root.path().display()
    )
  }
}

// A transient service as `systemctl show` tells it, holding `cap` bytes a second set at run time, or one of its
// own.
fn shown(id: &str, group: &str, cap: Option<(u64, bool)>) -> String {
  let mut told =
    format!("Id={id}\nTransient=yes\nSlice=app.slice\nControlGroup=/{group}\nIOAccounting=yes\n");

  if let Some((bytes, run_time)) = cap {
    told.push_str(&format!("IOWriteBandwidthMax=/data {bytes}\n"));

    if run_time {
      told.push_str(&format!("DropInPaths=/run/user/1/{id}.d/50-IOWriteBandwidthMax.conf\n"));
    }
  }

  told
}

fn lifted(unit: &str) -> String {
  format!("systemctl --user set-property --runtime {unit} IOWriteBandwidthMax=")
}

const DELEGATED: &str = "cpuset cpu io memory pids\n";

#[tokio::test]
async fn a_writing_unit_is_held_while_others_reads_are_slow_and_let_go_once_it_stops() {
  let stand = Stand::new(DELEGATED, "0\n");
  let slice = "Id=bmo.slice\nTransient=no\nSlice=-.slice\nControlGroup=/bmo\nIOAccounting=yes\n".to_owned();
  let others = [
    shown("run-u1.service", "bmo/u1", Some((1, true))),
    shown("run-own.service", "own", Some((1, false))),
    shown("run-swap.service", "swap", None),
  ];
  let units = [vec![slice.clone()], others.to_vec()].concat();

  // The nested unit's cap is set from outside only after the first pass, so that pass takes on no total.
  let first = [slice.clone(), shown("run-u1.service", "bmo/u1", None), others[2].clone()];

  stand.shows("user", &first);

  for (group, written) in [("bmo", 0), ("bmo/u1", 0), ("own", 0), ("swap", 0)] {
    stand.used(group, written, 0);
  }

  assert_eq!(stand.pass(0).await.0, Vec::<String>::new(), "no pass before counted anything");

  stand.shows("user", &units);
  stand.used("bmo", 500, 0);
  stand.used("swap", 500, 500);
  stand.disk(1000, 5000);

  let (calls, lines) = stand.pass(5).await;

  assert_eq!(calls, [stand.held("bmo.slice", 100 * MB), lifted("run-u1.service")]);
  assert!(lines.iter().any(|line| line.contains("bmo.slice held to 100 MB/s")), "{lines:?}");

  let held = slice
    + "IOWriteBandwidthMax=/data 100000000\nDropInPaths=/run/user/1/bmo.slice.d/50-IOWriteBandwidthMax.conf\n";

  stand.shows("user", &[held]);

  assert_eq!(stand.pass(10).await.0, [lifted("bmo.slice")]);
}

#[tokio::test]
async fn a_unit_the_kernel_does_not_count_yet_is_asked_to_be() {
  let stand = Stand::new(DELEGATED, "0\n");

  stand.shows(
    "user",
    &[shown("run-u1.service", "u1", None).replace("Accounting=yes", "Accounting=no")],
  );

  assert_eq!(
    stand.pass(0).await.0,
    ["systemctl --user set-property --runtime run-u1.service IOAccounting=yes"]
  );
}

#[tokio::test]
async fn a_cap_an_earlier_server_left_is_taken_on_and_lifted_as_the_disk_stays_quick() {
  let stand = Stand::new(DELEGATED, "0\n");

  stand.shows("user", &[shown("run-u1.service", "u1", Some((500 * MB, true)))]);
  stand.used("u1", 0, 0);

  assert_eq!(stand.pass(0).await.0, Vec::<String>::new());

  stand.used("u1", 2000, 0);

  assert_eq!(stand.pass(5).await.0, Vec::<String>::new());

  stand.used("u1", 40_000, 0);

  assert_eq!(stand.pass(36).await.0, [lifted("run-u1.service")]);
}

#[tokio::test]
async fn without_io_delegation_nothing_is_capped_a_held_cap_is_lifted_and_it_is_said_once() {
  let stand = Stand::new("cpuset cpu memory pids\n", "0\n");

  stand.shows("user", &[shown("run-u1.service", "u1", Some((MB, true)))]);

  let (calls, lines) = stand.pass(0).await;

  assert_eq!(calls, [lifted("run-u1.service")]);
  assert!(lines.iter().any(|line| line.contains("no io delegation")), "{lines:?}");

  stand.shows("user", &[shown("run-u1.service", "u1", None)]);

  assert_eq!(stand.pass(5).await, (vec![], vec![]));
}

#[tokio::test]
async fn a_rotating_disk_is_said_once_and_left() {
  let stand = Stand::new(DELEGATED, "1\n");

  stand.shows("user", &[shown("run-u1.service", "u1", None)]);

  let (calls, lines) = stand.pass(0).await;

  assert_eq!(calls, Vec::<String>::new());
  assert!(lines.iter().any(|line| line.contains("rotating disk")), "{lines:?}");
  assert_eq!(stand.pass(5).await, (vec![], vec![]));
}

// A writer counted by both passes, and a reader on a slow disk that only the second one sees.
async fn capped_beside_a_new_reader(background_reads: u64, reads: u64, merged: u64) -> bool {
  let stand = Stand::new(DELEGATED, "0\n");
  let writer = shown("run-u1.service", "u1", None);

  stand.shows("user", std::slice::from_ref(&writer));
  stand.used("u1", 0, 0);
  stand.pass(0).await;

  stand.shows("user", &[writer, shown("run-u2.service", "u2", None)]);
  stand.used("u1", 500, 0);
  stand.used_reading("u2", 0, 0, background_reads);
  stand.merging_disk(reads, merged, reads * 5);

  !stand.pass(5).await.0.is_empty()
}

#[tokio::test]
async fn only_reads_from_outside_the_background_bring_the_cap_on() {
  assert!(!capped_beside_a_new_reader(1000, 1000, 0).await, "all its own, from a unit first seen");
  assert!(capped_beside_a_new_reader(0, 1000, 0).await);
  assert!(capped_beside_a_new_reader(900, 500, 500).await, "merged reads are reads a unit counts");
}
