//! The disk writes of the work running in the background: the rule that says when they are capped, to what
//! and on which units, and the pass that carries it out while others' reads are slow
//! (docs/agent-control.md, 「The background work's disk」).

use std::collections::{BTreeMap, BTreeSet};
use std::os::unix::fs::MetadataExt as _;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use harness_providers::Machine;
use policy::background_disk::BACKGROUND_DISK;
use policy::background_processors::BACKGROUND_PROCESSORS;
use procfs::FromRead as _;
use tokio::sync::Mutex;

use super::processors::runs_background_work;
use super::units::{Manager, Units, blocks, patterns, set_at_run_time};

const MB: u64 = 1_000_000;
const PROPERTY: &str = "IOWriteBandwidthMax";

/// What the rule keeps from one pass to the next.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Limit {
  /// What the background work may write together, in bytes a second; none where nothing is capped.
  pub total: Option<u64>,
  /// Since when no reading was slow, while there is a total.
  pub calm_since: Option<Instant>,
}

/// The disk between two passes.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Disk {
  /// The average time of a read, in milliseconds; zero where nothing was read.
  pub read_ms: f64,
  /// The reads a second that work outside the background made.
  pub other_reads: f64,
}

/// One unit as the rule reads it.
#[derive(Debug, Clone, PartialEq)]
pub struct Unit {
  pub manager: Manager,
  pub name: String,
  /// Whether it is background work the cap holds.
  pub bound: bool,
  /// What it wrote a second since the pass before, swap left out; none where no pass before counted it.
  pub write: Option<f64>,
  /// The cap this pass set on it, in bytes a second.
  pub cap: Option<u64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Change {
  Lift,
  Cap(u64),
}

/// The total after `disk` was read at `now`.
pub fn next(limit: Limit, disk: Disk, now: Instant) -> Limit {
  let policy = &*BACKGROUND_DISK;
  let slow =
    disk.read_ms >= policy.slow_read_ms && disk.other_reads >= policy.other_reads_per_second as f64;

  if slow {
    let total = match limit.total {
      Some(total) if total <= policy.start_mb * MB => policy.floor_mb * MB,
      _ => policy.start_mb * MB,
    };

    return Limit {
      total: Some(total),
      calm_since: None,
    };
  }

  let Some(total) = limit.total else { return Limit::default() };
  let since = limit.calm_since.unwrap_or(now);

  if now.duration_since(since) < Duration::from_secs(policy.calm_seconds) {
    return Limit {
      total: Some(total),
      calm_since: Some(since),
    };
  }

  let raised = total.saturating_mul(policy.raise_percent) / 100;

  match raised <= policy.lift_above_mb * MB {
    true => Limit {
      total: Some(raised),
      calm_since: Some(now),
    },
    false => Limit::default(),
  }
}

// A unit held to less than the writers' floor still counts while it uses half of what it may.
fn writes(unit: &Unit) -> bool {
  let floor = BACKGROUND_DISK.writer_mb * MB;
  let least = unit.cap.map_or(floor, |cap| floor.min(cap / 2));

  unit.write.is_some_and(|rate| rate >= least as f64)
}

/// What is to change of `units` with `total` shared equally among those that write.
pub fn changes(units: &[Unit], total: Option<u64>) -> Vec<(&Unit, Change)> {
  let writers = units.iter().filter(|unit| unit.bound && writes(unit)).count() as u64;

  units
    .iter()
    .filter_map(|unit| {
      let lift = unit.cap.map(|_| (unit, Change::Lift));
      let Some(total) = total.filter(|_| unit.bound) else { return lift };

      // Nothing is known of a unit no pass has counted, so it stays as it is.
      unit.write?;

      if !writes(unit) {
        return lift;
      }

      let share = total / writers;

      (unit.cap != Some(share)).then_some((unit, Change::Cap(share)))
    })
    .collect()
}

/// One unit as `systemctl show` tells it.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Listed {
  manager: Manager,
  name: String,
  bound: bool,
  group: Option<String>,
  accounted: bool,
  cap: Option<u64>,
}

fn listed(manager: Manager, shown: &str, spared: &[String]) -> Vec<Listed> {
  let spared = patterns(&BACKGROUND_PROCESSORS.spared_units, spared);

  blocks(shown)
    .filter_map(|properties| {
      let told = |property: &str| properties.get(property).copied().unwrap_or_default();
      let name = *properties.get("Id")?;
      // `systemctl show` names the device's path, then the bytes, and leaves the property out where unset.
      let held = told(PROPERTY).split_whitespace().last();
      let ours = set_at_run_time(told("DropInPaths"), PROPERTY);
      let bound = runs_background_work(manager, name, &properties)
        && !spared.iter().any(|pattern| pattern.matches(name))
        && (held.is_none() || ours);

      Some(Listed {
        manager,
        name: name.to_owned(),
        bound,
        group: Some(told("ControlGroup")).filter(|group| !group.is_empty()).map(str::to_owned),
        accounted: told("IOAccounting") == "yes",
        cap: held.and_then(|bytes| bytes.parse().ok()).filter(|_| ours),
      })
    })
    .collect()
}

// A unit below another bound one is held by that one's cap already.
fn unnest(units: &mut [Listed]) {
  let groups: Vec<String> =
    units.iter().filter(|unit| unit.bound).filter_map(|unit| unit.group.clone()).collect();

  for unit in units {
    let Some(group) = &unit.group else { continue };

    unit.bound &= !groups
      .iter()
      .any(|held| group.strip_prefix(held).is_some_and(|below| below.starts_with('/')));
  }
}

// The whole disks under a block device's sysfs folder: a partition's is its parent, a mapped device's those
// of the devices under it.
fn whole_disks(device: &Path, found: &mut BTreeSet<PathBuf>) -> std::io::Result<()> {
  let device = device.canonicalize()?;
  let under: Vec<PathBuf> = match std::fs::read_dir(device.join("slaves")) {
    Ok(entries) => entries.map(|entry| Ok(entry?.path())).collect::<std::io::Result<_>>()?,
    Err(error) if error.kind() == std::io::ErrorKind::NotFound => Vec::new(),
    Err(error) => return Err(error),
  };

  if device.join("partition").exists() {
    let parent = device.parent().ok_or_else(|| std::io::Error::other("a partition of no disk"))?;

    return whole_disks(parent, found);
  }

  if under.is_empty() {
    found.insert(device);

    return Ok(());
  }

  under.iter().try_for_each(|device| whole_disks(device, found))
}

/// A unit's counters as one pass read them.
#[derive(Debug, Clone, Copy)]
struct Counted {
  written: u64,
  swapped: u64,
  reads: u64,
}

/// The disk's read counters.
#[derive(Debug, Clone, Copy)]
struct Spindle {
  reads: u64,
  merged: u64,
  milliseconds: u64,
}

#[derive(Default)]
struct Kept {
  limit: Limit,
  disk: Option<(Spindle, Instant)>,
  units: BTreeMap<(Manager, String), Counted>,
}

/// Where the pass reads the kernel.
pub struct Sources {
  /// The control groups' root.
  pub cgroups: PathBuf,
  /// The block devices by number, `/sys/dev/block`.
  pub devices: PathBuf,
  pub diskstats: PathBuf,
  /// The user manager's `cgroup.controllers`.
  pub controllers: PathBuf,
  /// The folder whose disk is kept quick.
  pub data: PathBuf,
}

/// The pass over both of systemd's managers.
pub struct Pass {
  units: Units,
  from: Sources,
  kept: Mutex<Kept>,
}

impl Pass {
  /// `machine` finds `systemctl` and `sudo`.
  pub fn new(machine: Machine, from: Sources) -> Self {
    Self {
      units: Units::new(machine),
      from,
      kept: Mutex::default(),
    }
  }

  /// The pass of this machine over the disk `data` stands on, for the user this process runs as.
  pub fn here(machine: Machine, data: PathBuf) -> Self {
    // SAFETY: getuid has no preconditions and cannot fail.
    let user = unsafe { libc::getuid() };
    let controllers =
      format!("/sys/fs/cgroup/user.slice/user-{user}.slice/user@{user}.service/cgroup.controllers");

    Self::new(
      machine,
      Sources {
        cgroups: "/sys/fs/cgroup".into(),
        devices: "/sys/dev/block".into(),
        diskstats: "/proc/diskstats".into(),
        controllers: controllers.into(),
        data,
      },
    )
  }

  // The number of the disk the data folder stands on, as `io.stat` and `diskstats` name it.
  fn disk(&self) -> Result<(i32, i32), String> {
    let held = std::fs::metadata(&self.from.data).map_err(|why| why.to_string())?.dev();
    let device = self.from.devices.join(format!("{}:{}", libc::major(held), libc::minor(held)));
    let mut disks = BTreeSet::new();

    whole_disks(&device, &mut disks)
      .map_err(|why| format!("{} cannot be read: {why}", device.display()))?;

    let (Some(disk), 1) = (disks.first(), disks.len()) else {
      return Err("the data folder stands on more than one disk".to_owned());
    };
    let read = |file: &str| {
      std::fs::read_to_string(disk.join(file))
        .map_err(|why| format!("{} cannot be read: {why}", disk.join(file).display()))
    };

    if read("queue/rotational")?.trim() != "0" {
      return Err("the data folder stands on a rotating disk".to_owned());
    }

    let number = read("dev")?;

    number
      .trim()
      .split_once(':')
      .and_then(|(major, minor)| Some((major.parse().ok()?, minor.parse().ok()?)))
      .ok_or_else(|| format!("{} names no device number", disk.display()))
  }

  // The kernel's per-device `key=value` lines of a control group, which no maintained library reads.
  fn counted(&self, group: &str, disk: (i32, i32)) -> Option<Counted> {
    let folder = self.from.cgroups.join(group.trim_start_matches('/'));
    let io = std::fs::read_to_string(folder.join("io.stat")).ok()?;
    let memory = std::fs::read_to_string(folder.join("memory.stat")).unwrap_or_default();
    let number = format!("{}:{}", disk.0, disk.1);
    let line = io.lines().find(|line| line.split_whitespace().next() == Some(number.as_str()));
    let told = |key: &str| {
      line
        .and_then(|line| {
          line
            .split_whitespace()
            .filter_map(|field| field.split_once('='))
            .find(|(name, _)| *name == key)
        })
        .and_then(|(_, value)| value.parse().ok())
        .unwrap_or(0)
    };
    let pages: u64 = memory
      .lines()
      .find_map(|line| line.strip_prefix("pswpout "))
      .and_then(|count| count.parse().ok())
      .unwrap_or(0);

    Some(Counted {
      written: told("wbytes"),
      swapped: pages.saturating_mul(procfs::page_size()),
      reads: told("rios"),
    })
  }

  /// One pass at `now`: the background work's units that write are capped while the disk's reads are slow
  /// for the others, and let go once they are not. No unit is stopped or restarted. Answers the lines to log.
  pub async fn run(&self, spared: &[String], now: Instant) -> Vec<String> {
    let mut lines = Vec::new();
    let Some(systemctl) = self.units.systemctl() else {
      self
        .units
        .say_once(&mut lines, "there is no systemctl, so no disk write is capped".to_owned());

      return lines;
    };
    let disk = match self.disk() {
      Ok(disk) => disk,
      Err(why) => {
        self.units.say_once(&mut lines, format!("no disk write is capped: {why}"));

        return lines;
      }
    };
    let Some(mut units) = self.list(&systemctl, spared, &mut lines).await else {
      return lines;
    };
    let delegated = std::fs::read_to_string(&self.from.controllers)
      .is_ok_and(|held| held.split_whitespace().any(|controller| controller == "io"));
    let mut kept = self.kept.lock().await;

    if !delegated {
      self.units.say_once(
        &mut lines,
        "the user manager holds no io delegation, so no disk write is capped".to_owned(),
      );

      for unit in units.iter().filter(|unit| unit.cap.is_some()) {
        self.apply(&systemctl, unit.manager, &unit.name, None, &mut lines).await;
      }

      *kept = Kept::default();

      return lines;
    }

    unnest(&mut units);
    self.hold(&systemctl, disk, &units, &mut kept, now, &mut lines).await;

    lines
  }

  // Both managers' units, or nothing where either cannot be read: its reads would pass for others'.
  async fn list(
    &self,
    systemctl: &Path,
    spared: &[String],
    lines: &mut Vec<String>,
  ) -> Option<Vec<Listed>> {
    let properties = ["Id", "Transient", "Slice", "ControlGroup", "IOAccounting", PROPERTY, "DropInPaths"];
    let mut units = Vec::new();

    for (manager, types) in
      [(Manager::User, "--type=service,scope,slice"), (Manager::System, "--type=service")]
    {
      match self.units.show(systemctl, manager, types, &properties).await {
        Ok(shown) => units.extend(listed(manager, &shown, spared)),
        Err(why) => {
          self
            .units
            .say_once(lines, format!("the {manager:?} manager's disk use cannot be read: {why}"));

          return None;
        }
      }
    }

    Some(units)
  }

  async fn hold(
    &self,
    systemctl: &Path,
    disk: (i32, i32),
    listed: &[Listed],
    kept: &mut Kept,
    now: Instant,
    lines: &mut Vec<String>,
  ) {
    let stats = match procfs::DiskStats::from_file(&self.from.diskstats) {
      Ok(stats) => stats,
      Err(why) => {
        self.units.say_once(lines, format!("the disks cannot be read: {why}"));

        return;
      }
    };
    let Some(stat) = stats.0.iter().find(|stat| (stat.major, stat.minor) == disk) else {
      self.units.say_once(lines, "the data folder's disk has no statistics".to_owned());

      return;
    };
    let read_now = Spindle {
      reads: stat.reads,
      merged: stat.merged,
      milliseconds: stat.time_reading,
    };
    let before = kept.disk.replace((read_now, now));
    let seconds = before.map_or(0.0, |(_, at)| now.duration_since(at).as_secs_f64());
    let mut counted = BTreeMap::new();
    let mut units = Vec::new();
    let mut background_reads = 0;
    // Whether some unit's reads cannot be told from the others' until the next pass.
    let mut uncounted = false;

    for unit in listed {
      if !unit.bound && unit.cap.is_none() {
        continue;
      }

      let now_counted = unit.group.as_deref().and_then(|group| self.counted(group, disk));

      // The kernel counts a unit's disk use only once something asks it to.
      if unit.bound && unit.group.is_some() && now_counted.is_none() && !unit.accounted {
        uncounted |= self.account(systemctl, unit, lines).await;
      }

      let key = (unit.manager, unit.name.clone());
      let earlier = kept.units.get(&key).copied();
      let since = now_counted.zip(earlier).filter(|_| seconds > 0.0);
      let write = since.map(|(after, before)| {
        let written = after.written.saturating_sub(before.written);
        let swapped = after.swapped.saturating_sub(before.swapped);

        written.saturating_sub(swapped) as f64 / seconds
      });

      // A unit first seen started its count since the pass before.
      if unit.bound {
        background_reads += now_counted
          .map_or(0, |after| after.reads.saturating_sub(earlier.map_or(0, |before| before.reads)));
      }

      counted.extend(now_counted.map(|counted| (key, counted)));
      units.push(Unit {
        manager: unit.manager,
        name: unit.name.clone(),
        bound: unit.bound,
        write,
        cap: unit.cap,
      });
    }

    kept.units = counted;

    let Some((disk_before, _)) = before.filter(|_| seconds > 0.0) else {
      // The caps an earlier server left are taken on as the total, to be raised and lifted as its own.
      let held: u64 = units.iter().filter_map(|unit| unit.cap).sum();

      kept.limit.total =
        Some(held).filter(|&held| held > 0).map(|held| held.max(BACKGROUND_DISK.floor_mb * MB));

      return;
    };
    let read = read_now.reads.saturating_sub(disk_before.reads);
    // A control group counts its reads before the disk merges them, so the disk's are counted the same way.
    let asked = read + read_now.merged.saturating_sub(disk_before.merged);
    let reading = Disk {
      read_ms: match read {
        0 => 0.0,
        read => read_now.milliseconds.saturating_sub(disk_before.milliseconds) as f64 / read as f64,
      },
      other_reads: asked.saturating_sub(background_reads) as f64 / seconds,
    };

    if !uncounted {
      kept.limit = next(kept.limit, reading, now);
    }

    for (unit, change) in changes(&units, kept.limit.total) {
      let cap = match change {
        Change::Lift => None,
        Change::Cap(bytes) => Some(bytes),
      };

      self.apply(systemctl, unit.manager, &unit.name, cap, lines).await;
    }
  }

  // Whether the unit is to be counted from now on.
  async fn account(&self, systemctl: &Path, unit: &Listed, lines: &mut Vec<String>) -> bool {
    self
      .units
      .assign(systemctl, unit.manager, &unit.name, "IOAccounting=yes", "disk writes", lines)
      .await
  }

  // The unit's cap set, or lifted where there is none.
  async fn apply(
    &self,
    systemctl: &Path,
    manager: Manager,
    unit: &str,
    cap: Option<u64>,
    lines: &mut Vec<String>,
  ) {
    let assignment = match cap {
      Some(bytes) => format!("{PROPERTY}={} {bytes}", self.from.data.display()),
      None => format!("{PROPERTY}="),
    };

    if self.units.assign(systemctl, manager, unit, &assignment, "disk writes", lines).await {
      lines.push(match cap {
        Some(bytes) => format!("{unit} held to {} MB/s of disk writes", bytes / MB),
        None => format!("{unit}'s disk write cap lifted"),
      });
    }
  }
}
