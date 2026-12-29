//! The background work's memory: the rule that caps, raises, takes back and lifts, which units it reads as
//! background work, and the pass that carries it out.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use agency_server::watches::memory::{Change, Pass, Room, Standing, Unit, changes, listed};
use agency_server::watches::units::Manager;
use harness_providers::Machine;
use tempfile::TempDir;

use super::processors::{SUDO, SYSTEMCTL};
use crate::support::common::executable;

const MIB: u64 = 1024 * 1024;

// A machine of 1000 MiB with the policy's numbers: the cap is 400, memory is short under 250 available and
// enough from 350, and a unit under 30 is left uncapped.
fn room(available: u64) -> Room {
  Room {
    total: 1000 * MIB,
    available: available * MIB,
  }
}

fn bound(name: &str, current: u64, cap: Option<u64>) -> Unit {
  Unit {
    manager: Manager::User,
    name: name.to_owned(),
    standing: Standing::Bound,
    current: current * MIB,
    cap: cap.map(|cap| cap * MIB),
    refaults: Some(0.0),
    pressure: 0.0,
    raised: false,
    capped_for: cap.map(|_| Duration::ZERO),
  }
}

fn ruled(units: &[Unit], available: u64, percent: u64) -> Vec<(String, Change)> {
  changes(units, room(available), percent)
    .into_iter()
    .map(|(unit, change)| (unit.name.clone(), change))
    .collect()
}

fn each(changes: &[(&str, Change)]) -> Vec<(String, Change)> {
  changes.iter().map(|&(name, change)| (name.to_owned(), change)).collect()
}

#[test]
fn nothing_is_capped_until_memory_is_short_and_then_each_unit_at_what_it_holds() {
  let units = [bound("large", 500, None), bound("small", 29, None)];

  assert_eq!(ruled(&units, 600, 40), []);
  assert_eq!(ruled(&units, 300, 40), []);
  assert_eq!(ruled(&units, 100, 40), each(&[("large", Change::Cap(500 * MIB))]));
}

#[test]
fn a_capped_unit_pressed_by_refaults_or_by_pressure_is_raised_even_between_the_thresholds() {
  let refaulting = Unit {
    refaults: Some(1000.0),
    ..bound("refaulting", 300, Some(200))
  };
  let stalling = Unit {
    pressure: 20.0,
    ..bound("stalling", 100, Some(150))
  };

  assert_eq!(
    ruled(&[refaulting, stalling], 300, 40),
    each(&[("refaulting", Change::Raise(600 * MIB)), ("stalling", Change::Raise(300 * MIB)),])
  );

  // A cap at the machine's whole memory is raised no further, however the unit stays pressed.
  let whole = Unit {
    pressure: 60.0,
    ..bound("whole", 500, Some(1000))
  };

  assert_eq!(ruled(&[whole], 300, 40), []);
}

#[test]
fn memory_is_taken_back_only_from_the_largest_user_unit_never_raised_and_already_counted() {
  let raised = Unit {
    raised: true,
    ..bound("raised", 400, Some(400))
  };
  let uncounted = Unit {
    refaults: None,
    ..bound("uncounted", 350, Some(350))
  };
  let system = Unit {
    manager: Manager::System,
    ..bound("system", 320, Some(320))
  };
  let mut units =
    vec![raised, uncounted, system, bound("next", 300, Some(300)), bound("least", 50, Some(50))];

  assert_eq!(ruled(&units, 100, 40), each(&[("next", Change::TakeBack(128 * MIB))]));

  // What is over the cap is all that is taken, and nothing in the pass that caps a unit.
  assert_eq!(
    ruled(&[bound("over", 410, Some(410))], 100, 40),
    each(&[("over", Change::TakeBack(10 * MIB))])
  );

  units.push(bound("new", 100, None));

  assert_eq!(ruled(&units, 100, 40), each(&[("new", Change::Cap(100 * MIB))]));

  // A system unit's cap, which may never be set, does not put the taking off.
  let unset = Unit {
    manager: Manager::System,
    ..bound("unset", 500, None)
  };

  assert_eq!(
    ruled(&[unset, bound("next", 100, Some(100))], 100, 40),
    each(&[("unset", Change::Cap(500 * MIB)), ("next", Change::TakeBack(128 * MIB)),])
  );
}

/// caps one large command alone, the session's unit last, and no system unit's unset cap shields another
#[test]
fn the_heaviest_is_capped_first_and_only_until_what_is_over_is_held() {
  let command = bound("bmo-command-a.scope", 300, None);
  let other = bound("bmo-command-b.scope", 100, None);
  let session = |current, cap| bound("herdr.service", current, cap);
  let alone = each(&[("bmo-command-a.scope", Change::Cap(300 * MIB))]);

  assert_eq!(ruled(&[other, session(200, None), command.clone()], 100, 40), alone);
  assert_eq!(
    ruled(&[session(500, None), bound("bmo-command-b.scope", 100, None)], 100, 40),
    each(&[
      ("bmo-command-b.scope", Change::Cap(100 * MIB)),
      ("herdr.service", Change::Cap(500 * MIB))
    ])
  );

  // A session capped already shields no command.
  assert_eq!(ruled(&[session(200, Some(200)), command.clone()], 100, 40)[0], alone[0]);

  let system = Unit {
    manager: Manager::System,
    ..bound("system.service", 500, None)
  };

  assert_eq!(
    ruled(&[system, command], 100, 40),
    each(&[
      ("system.service", Change::Cap(500 * MIB)),
      ("bmo-command-a.scope", Change::Cap(300 * MIB))
    ])
  );
}

#[test]
fn caps_are_lifted_by_enough_memory_a_small_sum_or_no_cap_and_a_spared_unit_s_always() {
  let spared = Unit {
    standing: Standing::Spared,
    ..bound("spared", 900, Some(900))
  };
  let units = [bound("capped", 380, Some(380)), bound("free", 100, None), spared];
  let all = each(&[("spared", Change::Lift), ("capped", Change::Lift)]);

  assert_eq!(ruled(&units, 350, 40), all);
  assert_eq!(ruled(&units, 100, 100), all);
  assert_eq!(ruled(&[bound("capped", 360, Some(360))], 100, 40), each(&[("capped", Change::Lift)]));
  assert_eq!(ruled(&units[2..], 100, 40), each(&[("spared", Change::Lift)]));
}

const USER_ROOT: &str = "/user.slice/user-1000.slice/user@1000.service";

struct Shown<'a> {
  id: &'a str,
  transient: bool,
  group: String,
  current: u64,
  high: &'a str,
  swap: &'a str,
  drop_ins: &'a str,
}

impl<'a> Shown<'a> {
  fn new(id: &'a str, group: String) -> Self {
    Self {
      id,
      transient: true,
      group,
      current: 500,
      high: "infinity",
      swap: "infinity",
      drop_ins: "",
    }
  }

  fn in_slice(id: &'a str, slice: &str) -> Self {
    Self::new(id, format!("{USER_ROOT}/{slice}/{id}"))
  }

  fn system(id: &'a str) -> Self {
    Self::new(id, format!("/system.slice/{id}"))
  }

  fn text(&self) -> String {
    let transient = if self.transient { "yes" } else { "no" };

    format!(
      "MemoryCurrent={}\nId={}\nTransient={transient}\nControlGroup={}\nMemoryHigh={}\n\
       MemorySwapMax={}\nDropInPaths={}\n",
      self.current * MIB,
      self.id,
      self.group,
      self.high,
      self.swap,
      self.drop_ins,
    )
  }
}

const CAPPED: &str = "/run/user/1000/systemd/user.control/a.d/50-MemoryHigh.conf";

#[test]
fn background_work_is_counted_and_a_spared_unit_an_ordinary_one_and_one_with_its_own_value_are_not() {
  let fixed = |id, slice| Shown {
    transient: false,
    ..Shown::in_slice(id, slice)
  };
  let units = [
    Shown::in_slice("run-u1.service", "app.slice"),
    Shown::in_slice("bmo-command-1f2e-toolu_9.scope", "bmo.slice/bmo-command.slice"),
    fixed("herdr.service", "app.slice"),
    fixed("check.scope", "bmo.slice/bmo-check.slice"),
    fixed("database.service", "app.slice"),
    Shown::in_slice("bmo-node-link-u4.service", "bmo.slice"),
    Shown::in_slice("kept.service", "bmo.slice/bmo-kept.slice"),
    Shown {
      high: "1048576",
      ..Shown::in_slice("own.service", "app.slice")
    },
    Shown {
      high: "1048576",
      drop_ins: CAPPED,
      ..Shown::in_slice("set.service", "app.slice")
    },
    Shown {
      drop_ins: CAPPED,
      ..Shown::in_slice("lifted.service", "app.slice")
    },
  ];
  let shown = units.map(|unit| unit.text()).join("\n");
  let read: Vec<(String, Standing, bool)> = listed(Manager::User, &shown, &["bmo-kept.*".to_owned()])
    .into_iter()
    .map(|unit| (unit.name, unit.standing, unit.cap.is_some()))
    .collect();
  let expected = [
    ("run-u1.service", Standing::Bound, false),
    ("bmo-command-1f2e-toolu_9.scope", Standing::Bound, false),
    ("herdr.service", Standing::Bound, false),
    ("check.scope", Standing::Bound, false),
    ("database.service", Standing::Other, false),
    ("bmo-node-link-u4.service", Standing::Spared, false),
    ("kept.service", Standing::Spared, false),
    ("own.service", Standing::Other, false),
    ("set.service", Standing::Bound, true),
    ("lifted.service", Standing::Bound, false),
  ]
  .map(|(name, standing, capped)| (name.to_owned(), standing, capped));

  assert_eq!(read, expected);
}

struct Stand {
  root: TempDir,
}

impl Stand {
  fn new(available: u64) -> Self {
    let stand = Self {
      root: tempfile::tempdir().unwrap(),
    };

    executable(&stand.bin("systemctl"), SYSTEMCTL);
    executable(&stand.bin("sudo"), SUDO);
    stand.shows(&[], &[]);
    stand.leaves(available);
    stand
  }

  fn bin(&self, name: &str) -> PathBuf {
    self.root.path().join("bin").join(name)
  }

  fn pass(&self) -> Pass {
    let path = [("PATH".to_owned(), self.bin("").to_string_lossy().into_owned())];
    let root = self.root.path();

    Pass::new(Machine::with_env(path, root), root.join("cgroup"), root.join("meminfo"))
  }

  fn shows(&self, user: &[Shown], system: &[Shown]) {
    for (manager, units) in [("user", user), ("system", system)] {
      let shown: Vec<String> = units.iter().map(Shown::text).collect();

      fs::write(self.bin(manager), shown.join("\n")).unwrap();
    }
  }

  // The machine's own reading, its total and available memory replaced.
  fn leaves(&self, available: u64) {
    let meminfo: String = fs::read_to_string("/proc/meminfo")
      .unwrap()
      .lines()
      .map(|line| match line.split(':').next() {
        Some("MemTotal") => "MemTotal: 1024000 kB\n".to_owned(),
        Some("MemAvailable") => format!("MemAvailable: {} kB\n", available * 1024),
        _ => format!("{line}\n"),
      })
      .collect();

    fs::write(self.root.path().join("meminfo"), meminfo).unwrap();
  }

  fn group(&self, unit: &Shown) -> PathBuf {
    let group = self.root.path().join("cgroup").join(unit.group.trim_start_matches('/'));

    fs::create_dir_all(&group).unwrap();
    group
  }

  fn refaulted(&self, unit: &Shown, count: u64) {
    let stat = format!("anon 1\nworkingset_refault_anon {count}\n");

    fs::write(self.group(unit).join("memory.stat"), stat).unwrap();
  }

  // What the pass asked of systemd and the lines it logged.
  async fn run(&self, pass: &Pass, now: Instant) -> (Vec<String>, Vec<String>) {
    let calls = self.bin("calls");
    let _ = fs::remove_file(&calls);
    let lines = pass.run(40, &[], &[], now).await;
    let calls = fs::read_to_string(calls).unwrap_or_default();

    (calls.lines().map(str::to_owned).collect(), lines)
  }
}

fn set_user(unit: &str, assignment: &str) -> String {
  format!("systemctl --user set-property --runtime {unit} {assignment}")
}

fn read(path: &Path) -> String {
  fs::read_to_string(path).unwrap()
}

#[tokio::test]
async fn a_cap_is_set_taken_back_from_raised_and_lifted_by_a_new_server() {
  let stand = Stand::new(100);
  let unit = || Shown::in_slice("run-u1.service", "app.slice");
  let held = |high, current| Shown {
    high,
    current,
    drop_ins: CAPPED,
    ..unit()
  };
  let group = stand.group(&unit());
  let pass = stand.pass();
  let start = Instant::now();
  let at = |seconds| start + Duration::from_secs(seconds);

  stand.refaulted(&unit(), 0);
  stand.shows(&[unit()], &[]);

  let (calls, lines) = stand.run(&pass, start).await;

  assert_eq!(calls, [set_user("run-u1.service", "MemoryHigh=500M")]);
  assert_eq!(lines.len(), 1, "{lines:?}");

  // The kernel is asked for the memory first, and the cap then follows what the unit holds.
  fs::write(group.join("memory.reclaim"), "").unwrap();
  fs::write(group.join("memory.current"), format!("{}\n", 401 * MIB - 1)).unwrap();
  stand.shows(&[held("524288000", 500)], &[]);

  let (calls, lines) = stand.run(&pass, at(5)).await;

  assert_eq!(read(&group.join("memory.reclaim")), (100 * MIB).to_string());
  assert_eq!(calls, [set_user("run-u1.service", "MemoryHigh=401M")]);
  assert_eq!(lines, Vec::<String>::new());

  stand.refaulted(&unit(), 50_000);
  stand.shows(&[held("420478976", 401)], &[]);

  let (calls, lines) = stand.run(&pass, at(10)).await;

  assert_eq!(calls, [set_user("run-u1.service", "MemoryHigh=802M")]);
  assert_eq!(lines.len(), 1, "{lines:?}");

  // Raised, it is not taken from again, though it refaults no more.
  stand.shows(&[held("840957952", 500)], &[]);

  assert_eq!(stand.run(&pass, at(15)).await, (vec![], vec![]));

  stand.leaves(600);

  let (calls, _) = stand.run(&stand.pass(), at(20)).await;

  assert_eq!(calls, [set_user("run-u1.service", "MemoryHigh=infinity")]);
}

#[tokio::test]
async fn named_services_are_kept_from_swap_whatever_the_memory_and_let_go_only_where_the_pass_set_it() {
  let stand = Stand::new(600);
  let mark = "/run/systemd/system.control/a.d/50-MemorySwapMax.conf";
  let database = Shown::system("postgresql@16-main.service");
  let was_named = Shown {
    swap: "0",
    drop_ins: mark,
    ..Shown::in_slice("was.service", "app.slice")
  };
  let own = Shown {
    swap: "0",
    ..Shown::in_slice("own.service", "app.slice")
  };

  stand.shows(&[was_named, own], &[database]);

  let pass = stand.pass();
  let (calls, _) = stand.run(&pass, Instant::now()).await;

  assert_eq!(
    calls,
    [
      set_user("was.service", "MemorySwapMax=infinity"),
      "sudo".to_owned(),
      "sudo".to_owned(),
      "systemctl set-property --runtime postgresql@16-main.service MemorySwapMax=0".to_owned(),
    ]
  );
}

#[tokio::test]
async fn a_manager_that_cannot_be_read_leaves_every_cap_as_it_stands() {
  let stand = Stand::new(100);
  let held = Shown {
    current: 100,
    high: "104857600",
    drop_ins: CAPPED,
    ..Shown::in_slice("run-u1.service", "app.slice")
  };

  stand.shows(&[held], &[]);
  fs::remove_file(stand.bin("system")).unwrap();

  let (calls, lines) = stand.run(&stand.pass(), Instant::now()).await;

  assert_eq!(calls, Vec::<String>::new());
  assert_eq!(lines.len(), 1, "{lines:?}");
}

#[tokio::test]
async fn without_sudo_the_system_manager_s_units_are_left_and_it_is_said_once() {
  let stand = Stand::new(600);

  fs::write(stand.bin("refused"), "").unwrap();
  stand.shows(&[], &[Shown::system("postgresql@16-main.service")]);

  let pass = stand.pass();
  let (calls, lines) = stand.run(&pass, Instant::now()).await;

  assert_eq!(calls, ["sudo"]);
  assert_eq!(lines.len(), 1, "{lines:?}");
  assert_eq!(stand.run(&pass, Instant::now()).await, (vec![], vec![]));
}

/// raises a pressed command only once it has held its cap for the policy's span, and another unit at once
#[tokio::test]
async fn a_pressed_command_is_raised_only_after_the_span() {
  let stand = Stand::new(300);
  let command = || Shown {
    high: "524288000",
    drop_ins: CAPPED,
    ..Shown::in_slice("bmo-command-a.scope", "bmo.slice/bmo-command.slice")
  };
  let run = || Shown {
    high: "524288000",
    drop_ins: CAPPED,
    ..Shown::in_slice("run-u1.scope", "app.slice")
  };

  for unit in [command(), run()] {
    let pressure =
      "some avg10=60.00 avg60=0.00 avg300=0.00 total=0\nfull avg10=0.00 avg60=0.00 avg300=0.00 total=0\n";

    fs::write(stand.group(&unit).join("memory.pressure"), pressure).unwrap();
  }

  stand.shows(&[command(), run()], &[]);

  let pass = stand.pass();
  let start = Instant::now();
  let raise = |unit| set_user(unit, "MemoryHigh=1000M");

  assert_eq!(stand.run(&pass, start).await.0, [raise("run-u1.scope")]);
  assert_eq!(stand.run(&pass, start + Duration::from_secs(119)).await.0, [raise("run-u1.scope")]);
  assert_eq!(
    stand.run(&pass, start + Duration::from_secs(120)).await.0,
    [raise("bmo-command-a.scope"), raise("run-u1.scope")]
  );
}

/// clears a command's scope that failed longer ago than a shell is kept, and no fresh one, standing one or
/// other unit
#[tokio::test]
async fn a_command_s_failed_scope_nobody_read_is_cleared_once_old() {
  const NOW: u64 = 100_000_000_000;

  let stand = Stand::new(600);
  let shown = |id: &str, state: &str, minutes: u64| {
    format!(
      "Id={id}\nActiveState={state}\nInactiveEnterTimestampMonotonic={}\n",
      NOW - minutes * 60_000_000
    )
  };
  let units = [
    shown("bmo-command-old.scope", "failed", 241),
    shown("bmo-command-fresh.scope", "failed", 239),
    shown("bmo-command-standing.scope", "active", 241),
    shown("run-old.scope", "failed", 241),
    shown("bmo-command-old.service", "failed", 241),
  ];

  fs::write(stand.bin("user"), units.join("\n")).unwrap();

  let (calls, _) = stand.run(&stand.pass().clocked(|| NOW), Instant::now()).await;

  assert_eq!(calls, ["systemctl --user reset-failed bmo-command-old.scope"]);
}
