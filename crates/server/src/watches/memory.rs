//! The memory the work running in the background shares: the rule that says which of its units is capped,
//! raised, taken back from or let go, and the pass that carries it out and keeps the named services from being
//! swapped out (docs/agent-control.md, 「The background work's memory」).

use std::cmp::Reverse;
use std::collections::BTreeMap;
use std::io::{self, Write as _};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use harness_providers::Machine;
use policy::background_memory::BACKGROUND_MEMORY;
use policy::background_processors::BACKGROUND_PROCESSORS;
use policy::run_groups::RUN_GROUPS;
use procfs::FromRead as _;
use tokio::sync::Mutex;

use super::units::{Manager, Units, blocks, patterns};
use crate::command_scope::is_command_scope;

const MIB: u64 = 1024 * 1024;

/// What a unit is to the memory cap.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Standing {
  /// Background work, its memory counted in the sum and held to the cap.
  Bound,
  /// Background work the policy or the owner spares.
  Spared,
  /// Not background work, or holding a `MemoryHigh` of its own.
  Other,
}

/// One unit as the rule reads it.
#[derive(Debug, Clone, PartialEq)]
pub struct Unit {
  pub manager: Manager,
  pub name: String,
  pub standing: Standing,
  /// The memory it holds, in bytes.
  pub current: u64,
  /// The cap this pass set on it, none where it holds none.
  pub cap: Option<u64>,
  /// The anonymous pages it read back a second since the pass before, none where no pass before counted them.
  pub refaults: Option<f64>,
  /// Its memory pressure, `some avg10`.
  pub pressure: f64,
  /// Whether its cap was raised since it was set.
  pub raised: bool,
  /// How long it has held its cap, none where it holds none.
  pub capped_for: Option<Duration>,
}

/// The machine's memory, in bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Room {
  pub total: u64,
  pub available: u64,
}

/// What is to be done with a unit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Change {
  Lift,
  Cap(u64),
  Raise(u64),
  /// This much of its memory is to be taken back and its cap lowered to what it then holds.
  TakeBack(u64),
}

fn pressed(unit: &Unit) -> bool {
  unit.refaults.is_some_and(|rate| rate >= BACKGROUND_MEMORY.refaults_per_second as f64)
    || unit.pressure >= BACKGROUND_MEMORY.pressure_percent as f64
}

// A command pressing on its cap is left held for a while, and raised then so that a sound one never stands still.
fn held_back(unit: &Unit) -> bool {
  let span = Duration::from_secs(BACKGROUND_MEMORY.hold_seconds);

  is_command_scope(&unit.name) && unit.capped_for.is_none_or(|capped| capped < span)
}

// The units to cap, the largest first and the sessions' own last, until those capped and never raised hold
// `over` together. A system unit's cap may never be set, so it counts only once it stands.
fn heaviest<'a>(
  bound: impl Iterator<Item = &'a Unit> + Clone,
  floor: u64,
  over: u64,
) -> Vec<(&'a Unit, Change)> {
  let session =
    |unit: &Unit| unit.manager == Manager::User && BACKGROUND_PROCESSORS.session_units.contains(&unit.name);
  let mut held = 0;
  let mut capped = Vec::new();

  for sessions in [false, true] {
    let turn = bound.clone().filter(|unit| session(unit) == sessions);

    held += turn
      .clone()
      .filter(|unit| unit.cap.is_some() && !unit.raised)
      .map(|unit| unit.current)
      .sum::<u64>();

    let mut free: Vec<&Unit> = turn.filter(|unit| unit.cap.is_none() && unit.current >= floor).collect();

    free.sort_by_key(|unit| Reverse(unit.current));

    for unit in free {
      if held >= over {
        return capped;
      }

      if unit.manager == Manager::User {
        held += unit.current;
      }

      capped.push((unit, Change::Cap(unit.current)));
    }
  }

  capped
}

fn share_of(whole: u64, percent: u64) -> u64 {
  whole.saturating_mul(percent) / 100
}

/// What is to change of `units`, both managers' together, with `percent` of the machine's memory their cap.
pub fn changes(units: &[Unit], room: Room, percent: u64) -> Vec<(&Unit, Change)> {
  let policy = &*BACKGROUND_MEMORY;
  let bound = || units.iter().filter(|unit| unit.standing == Standing::Bound);
  let lifted = |unit: &&Unit| unit.standing == Standing::Spared && unit.cap.is_some();
  let mut changes: Vec<(&Unit, Change)> =
    units.iter().filter(lifted).map(|unit| (unit, Change::Lift)).collect();
  let sum: u64 = bound().map(|unit| unit.current).sum();
  let cap = share_of(room.total, percent);
  let enough = percent >= 100
    || room.available >= share_of(room.total, policy.enough_percent)
    || sum <= share_of(cap, policy.release_share_percent);

  if enough {
    changes.extend(bound().filter(|unit| unit.cap.is_some()).map(|unit| (unit, Change::Lift)));

    return changes;
  }

  // A cap at the machine's whole memory holds nothing back, so pressure that stays raises it no further.
  changes.extend(bound().filter(|unit| pressed(unit) && !held_back(unit)).filter_map(|unit| {
    let held = unit.cap.filter(|&held| held < room.total)?;

    Some((unit, Change::Raise(held.max(unit.current).saturating_mul(2))))
  }));

  if room.available >= share_of(room.total, policy.short_percent) || sum <= cap {
    return changes;
  }

  let floor = share_of(room.total, policy.floor_percent);
  let capped = heaviest(bound(), floor, sum - cap);

  // A system unit's cap may never be set, and nothing is taken from one: only a user unit's puts the taking off.
  let caps_user = capped.iter().any(|(unit, _)| unit.manager == Manager::User);

  changes.extend(capped);

  if caps_user {
    return changes;
  }

  let largest = bound()
    .filter(|unit| unit.manager == Manager::User && unit.cap.is_some() && !unit.raised)
    .filter(|unit| unit.refaults.is_some() && !pressed(unit))
    .max_by_key(|unit| unit.current);

  if let Some(unit) = largest {
    let amount = policy.give_back_mb.saturating_mul(MIB).min(sum - cap);

    changes.push((unit, Change::TakeBack(amount)));
  }

  changes
}

/// One unit as `systemctl show` tells it, with what the pass reads and writes it by.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Listed {
  pub name: String,
  pub standing: Standing,
  /// Its control group's path under the hierarchy's root, none where it has no processes.
  pub group: Option<String>,
  pub current: u64,
  pub cap: Option<u64>,
  /// Its `MemorySwapMax` as told.
  pub swap: String,
  /// Whether this pass set that `MemorySwapMax`.
  pub swap_set: bool,
}

// Whether a property stands in a drop-in written for this run of the machine, which `set-property --runtime`
// does and a unit's own file or a transient unit's creation does not.
fn set_at_run_time(drop_ins: &str, property: &str) -> bool {
  let file = format!("/50-{property}.conf");

  drop_ins
    .split_whitespace()
    .any(|path| path.starts_with("/run/") && path.ends_with(&file))
}

// The parts of a control group's path below the manager's own unit.
fn below_manager(manager: Manager, group: &str) -> Vec<&str> {
  let parts: Vec<&str> = group.split('/').filter(|part| !part.is_empty()).collect();
  let own = parts.iter().position(|part| part.starts_with("user@") && part.ends_with(".service"));

  match (manager, own) {
    (Manager::User, Some(own)) => parts[own + 1..].to_vec(),
    _ => parts,
  }
}

fn background(manager: Manager, name: &str, transient: bool, below: &[&str]) -> bool {
  let listed = |names: &[String], name: &str| names.iter().any(|listed| listed == name);
  let service = name.ends_with(".service");

  match manager {
    Manager::System => transient && service,
    Manager::User => {
      (service || name.ends_with(".scope"))
        && (listed(&BACKGROUND_PROCESSORS.session_units, name)
          || transient
          || below.first().is_some_and(|top| {
            top.ends_with(".slice") && !listed(&BACKGROUND_PROCESSORS.unbound_slices, top)
          }))
    }
  }
}

/// The units of `shown`, what `systemctl show` answers of one manager's, `spared` being the owner's spared
/// patterns beside the policy's.
pub fn listed(manager: Manager, shown: &str, spared: &[String]) -> Vec<Listed> {
  let spared = patterns(&BACKGROUND_PROCESSORS.spared_units, spared);
  let mut units = Vec::new();

  for properties in blocks(shown) {
    let told = |property: &str| properties.get(property).copied().unwrap_or_default();
    let name = told("Id");

    if name.is_empty() {
      continue;
    }

    let group = Some(told("ControlGroup")).filter(|group| !group.is_empty());
    let below = group.map_or_else(Vec::new, |group| below_manager(manager, group));
    let high = told("MemoryHigh").parse::<u64>().ok();
    let ours = set_at_run_time(told("DropInPaths"), "MemoryHigh");
    let is_spared = spared
      .iter()
      .any(|pattern| pattern.matches(name) || below.iter().any(|part| pattern.matches(part)));
    let standing =
      if !background(manager, name, told("Transient") == "yes", &below) || (high.is_some() && !ours) {
        Standing::Other
      } else if is_spared {
        Standing::Spared
      } else {
        Standing::Bound
      };
    let current = told("MemoryCurrent").parse::<u64>().ok();

    units.push(Listed {
      name: name.to_owned(),
      standing,
      group: group.filter(|_| current.is_some()).map(str::to_owned),
      current: current.unwrap_or_default(),
      cap: high.filter(|_| ours),
      swap: told("MemorySwapMax").to_owned(),
      swap_set: set_at_run_time(told("DropInPaths"), "MemorySwapMax"),
    });
  }

  units
}

/// The commands' scopes of `shown` that failed longer ago than `kept`, `now` and the times shown being the
/// monotonic clock's microseconds: ended for memory and read by nobody.
pub fn stale_scopes(shown: &str, now: u64, kept: Duration) -> Vec<String> {
  let kept = u64::try_from(kept.as_micros()).unwrap_or(u64::MAX);

  blocks(shown)
    .filter(|unit| unit.get("ActiveState") == Some(&"failed"))
    .filter(|unit| {
      unit
        .get("InactiveEnterTimestampMonotonic")
        .and_then(|at| at.parse::<u64>().ok())
        .is_some_and(|at| now.saturating_sub(at) > kept)
    })
    .filter_map(|unit| unit.get("Id").filter(|name| is_command_scope(name)).map(|name| (*name).to_owned()))
    .collect()
}

// The monotonic clock, as systemd stamps a unit's changes by it, in microseconds.
fn monotonic() -> u64 {
  let mut now = libc::timespec {
    tv_sec: 0,
    tv_nsec: 0,
  };

  // SAFETY: clock_gettime writes the one value it is handed.
  unsafe { libc::clock_gettime(libc::CLOCK_MONOTONIC, &raw mut now) };

  u64::try_from(now.tv_sec).unwrap_or(0) * 1_000_000 + u64::try_from(now.tv_nsec).unwrap_or(0) / 1000
}

/// What one pass keeps of a unit for the next.
#[derive(Debug, Clone, Copy, Default)]
struct Kept {
  refaults: Option<(u64, Instant)>,
  raised: bool,
  /// Since when it has been seen capped.
  capped: Option<Instant>,
}

/// The pass over both of systemd's managers.
pub struct Pass {
  units: Units,
  cgroups: PathBuf,
  meminfo: PathBuf,
  clock: fn() -> u64,
  kept: Mutex<BTreeMap<(Manager, String), Kept>>,
}

struct Reached {
  systemctl: PathBuf,
  listed: Vec<(Manager, Listed)>,
  /// The commands' scopes to be cleared.
  stale: Vec<String>,
  /// Whether both managers were read.
  whole: bool,
}

impl Pass {
  /// `machine` finds `systemctl` and `sudo`, `cgroups` is the control groups' root and `meminfo` the kernel's
  /// memory reading.
  pub fn new(machine: Machine, cgroups: PathBuf, meminfo: PathBuf) -> Self {
    Self {
      units: Units::new(machine),
      cgroups,
      meminfo,
      clock: monotonic,
      kept: Mutex::default(),
    }
  }

  /// The pass reading the monotonic clock's microseconds off `clock`.
  #[must_use]
  pub fn clocked(self, clock: fn() -> u64) -> Self {
    Self { clock, ..self }
  }

  /// The pass of this machine.
  pub fn here(machine: Machine) -> Self {
    Self::new(machine, "/sys/fs/cgroup".into(), "/proc/meminfo".into())
  }

  /// One pass at `now`: the services `unswapped` or the policy names are kept from being swapped out, and the
  /// background work's units are held to `percent` of the machine's memory while it is short. No unit is
  /// stopped or restarted. Answers the lines to log.
  pub async fn run(
    &self,
    percent: u64,
    spared: &[String],
    unswapped: &[String],
    now: Instant,
  ) -> Vec<String> {
    let mut lines = Vec::new();
    let Some(reached) = self.reach(spared, &mut lines).await else { return lines };

    self.keep_unswapped(&reached, unswapped, &mut lines).await;
    self.clear_stale(&reached, &mut lines).await;

    // The cap is on both managers' sum, and one of them unread would pass for a small one.
    if reached.whole {
      self.hold(&reached, percent, now, &mut lines).await;
    }

    lines
  }

  async fn reach(&self, spared: &[String], lines: &mut Vec<String>) -> Option<Reached> {
    let Some(systemctl) = self.units.systemctl() else {
      self.units.say_once(lines, "there is no systemctl, so no memory is capped".to_owned());

      return None;
    };
    let properties = [
      "Id",
      "Transient",
      "ControlGroup",
      "MemoryCurrent",
      "MemoryHigh",
      "MemorySwapMax",
      "DropInPaths",
      "ActiveState",
      "InactiveEnterTimestampMonotonic",
    ];
    let mut units = Vec::new();
    let mut whole = true;
    let mut stale = Vec::new();
    let kept = Duration::from_secs(RUN_GROUPS.kept_minutes.unsigned_abs() * 60);

    for (manager, types) in [(Manager::User, "--type=service,scope"), (Manager::System, "--type=service")] {
      match self.units.show(&systemctl, manager, types, &properties).await {
        Ok(shown) => {
          units.extend(listed(manager, &shown, spared).into_iter().map(|unit| (manager, unit)));

          if manager == Manager::User {
            stale = stale_scopes(&shown, (self.clock)(), kept);
          }
        }
        Err(why) => {
          whole = false;
          self
            .units
            .say_once(lines, format!("the {manager:?} manager's memory cannot be read: {why}"));
        }
      }
    }

    Some(Reached {
      systemctl,
      listed: units,
      stale,
      whole,
    })
  }

  async fn keep_unswapped(&self, reached: &Reached, unswapped: &[String], lines: &mut Vec<String>) {
    let unswapped = patterns(&BACKGROUND_MEMORY.unswapped_units, unswapped);

    for (manager, unit) in &reached.listed {
      if !unit.name.ends_with(".service") {
        continue;
      }

      let named = unswapped.iter().any(|pattern| pattern.matches(&unit.name));
      let (value, done) = if named && unit.swap != "0" {
        ("0", format!("{} kept from being swapped out", unit.name))
      } else if !named && unit.swap == "0" && unit.swap_set {
        ("infinity", format!("{} may be swapped out again", unit.name))
      } else {
        continue;
      };
      let assignment = format!("MemorySwapMax={value}");

      if self.set(reached, *manager, &unit.name, &assignment, lines).await {
        lines.push(done);
      }
    }
  }

  async fn clear_stale(&self, reached: &Reached, lines: &mut Vec<String>) {
    if reached.stale.is_empty() {
      return;
    }

    match self.units.reset_failed(&reached.systemctl, &reached.stale).await {
      Ok(()) => lines.push(format!("cleared the failed scopes {}", reached.stale.join(", "))),
      Err(why) => self.units.say_once(lines, format!("the failed scopes were not cleared: {why}")),
    }
  }

  // Whether the property was set; what stood in the way is said once.
  async fn set(
    &self,
    reached: &Reached,
    manager: Manager,
    unit: &str,
    assignment: &str,
    lines: &mut Vec<String>,
  ) -> bool {
    let root = match self.units.root(&reached.systemctl, manager).await {
      Ok(root) => root,
      Err(why) => {
        self
          .units
          .say_once(lines, format!("the system manager's memory is left as it is: {why}"));

        return false;
      }
    };
    let done = self.units.set(&reached.systemctl, manager, root.as_deref(), unit, assignment).await;

    if let Err(why) = &done {
      let property = assignment.split('=').next().unwrap_or(assignment);

      self.units.say_once(lines, format!("{property} of {unit} was not set: {why}"));
    }

    done.is_ok()
  }

  fn group_file(&self, group: &str, file: &str) -> PathBuf {
    self.cgroups.join(group.trim_start_matches('/')).join(file)
  }

  fn number(&self, group: &str, file: &str) -> Option<u64> {
    std::fs::read_to_string(self.group_file(group, file)).ok()?.trim().parse().ok()
  }

  fn refault_count(&self, group: &str) -> Option<u64> {
    let stat = std::fs::read_to_string(self.group_file(group, "memory.stat")).ok()?;

    stat
      .lines()
      .find_map(|line| line.strip_prefix("workingset_refault_anon "))?
      .parse()
      .ok()
  }

  fn pressure(&self, group: &str) -> f64 {
    procfs::MemoryPressure::from_file(self.group_file(group, "memory.pressure"))
      .map_or(0.0, |pressure| f64::from(pressure.some.avg10))
  }

  fn room(&self) -> Result<Room, String> {
    let meminfo = procfs::Meminfo::from_file(&self.meminfo).map_err(|why| why.to_string())?;
    let available = meminfo.mem_available.ok_or("it names no available memory")?;

    Ok(Room {
      total: meminfo.mem_total,
      available,
    })
  }

  // The unit as the rule reads it, its refaults counted against the pass before.
  fn reading(&self, manager: Manager, listed: &Listed, kept: &mut Kept, now: Instant) -> Unit {
    let group = listed.group.as_deref();
    let count = group.and_then(|group| self.refault_count(group));
    let refaults = count.zip(kept.refaults).and_then(|(count, (before, at))| {
      let seconds = now.duration_since(at).as_secs_f64();

      count.checked_sub(before).filter(|_| seconds > 0.0).map(|read| read as f64 / seconds)
    });

    kept.refaults = count.map(|count| (count, now));
    kept.raised &= listed.cap.is_some();
    kept.capped = listed.cap.map(|_| kept.capped.unwrap_or(now));

    Unit {
      manager,
      name: listed.name.clone(),
      standing: listed.standing,
      current: listed.current,
      cap: listed.cap,
      refaults,
      pressure: group.map_or(0.0, |group| self.pressure(group)),
      raised: kept.raised,
      capped_for: kept.capped.map(|since| now.duration_since(since)),
    }
  }

  async fn hold(&self, reached: &Reached, percent: u64, now: Instant, lines: &mut Vec<String>) {
    let room = match self.room() {
      Ok(room) => room,
      Err(why) => {
        self.units.say_once(lines, format!("the machine's memory cannot be read: {why}"));

        return;
      }
    };
    let mut kept = self.kept.lock().await;
    let mut before = std::mem::take(&mut *kept);
    let mut units = Vec::new();

    for (manager, listed) in &reached.listed {
      // A unit with no processes has no memory to hold, yet a cap left on it is still to be lifted.
      if listed.standing == Standing::Other || (listed.group.is_none() && listed.cap.is_none()) {
        continue;
      }

      let key = (*manager, listed.name.clone());
      let mut held = before.remove(&key).unwrap_or_default();

      units.push(self.reading(*manager, listed, &mut held, now));
      kept.insert(key, held);
    }

    for (unit, change) in changes(&units, room, percent) {
      let key = (unit.manager, unit.name.clone());

      match change {
        Change::Lift => {
          if self.set(reached, unit.manager, &unit.name, "MemoryHigh=infinity", lines).await {
            lines.push(format!("{}'s memory cap lifted", unit.name));
            kept.entry(key).or_default().raised = false;
          }
        }
        Change::Cap(bytes) => {
          if let Some(mib) = self.cap(reached, unit, bytes, lines).await {
            lines.push(format!("{} capped at {mib} MiB of memory", unit.name));
            kept.entry(key).or_default().capped = Some(now);
          }
        }
        Change::Raise(bytes) => {
          if let Some(mib) = self.cap(reached, unit, bytes, lines).await {
            lines.push(format!("{}'s memory cap raised to {mib} MiB", unit.name));
            kept.entry(key).or_default().raised = true;
          }
        }
        Change::TakeBack(amount) => self.take_back(reached, unit, amount, lines).await,
      }
    }
  }

  // The cap set, in whole MiB rounded up, and those MiB where it was.
  async fn cap(&self, reached: &Reached, unit: &Unit, bytes: u64, lines: &mut Vec<String>) -> Option<u64> {
    let mib = bytes.div_ceil(MIB);
    let assignment = format!("MemoryHigh={mib}M");

    self.set(reached, unit.manager, &unit.name, &assignment, lines).await.then_some(mib)
  }

  // The kernel takes the memory back before the cap is lowered, since a cap lowered onto memory in use holds
  // the user manager for seconds while it does the same.
  async fn take_back(&self, reached: &Reached, unit: &Unit, amount: u64, lines: &mut Vec<String>) {
    let group = reached
      .listed
      .iter()
      .find(|(manager, listed)| *manager == unit.manager && listed.name == unit.name)
      .and_then(|(_, listed)| listed.group.clone());
    let (Some(group), Some(held)) = (group, unit.cap) else { return };

    match reclaim(self.group_file(&group, "memory.reclaim"), amount).await {
      Ok(()) => {}
      // The kernel took back less than asked.
      Err(error) if error.kind() == io::ErrorKind::WouldBlock => {}
      Err(error) if error.kind() == io::ErrorKind::NotFound => return,
      Err(error) => {
        let line = format!("memory cannot be taken back from {}: {error}", unit.name);

        self.units.say_once(lines, line);

        return;
      }
    }

    if let Some(current) = self.number(&group, "memory.current")
      && current.div_ceil(MIB).saturating_mul(MIB) < held
    {
      self.cap(reached, unit, current, lines).await;
    }
  }
}

// The write waits for as long as the kernel reclaims.
async fn reclaim(file: PathBuf, amount: u64) -> io::Result<()> {
  let written = tokio::task::spawn_blocking(move || write_reclaim(&file, amount));

  written.await.map_err(io::Error::other)?
}

fn write_reclaim(file: &Path, amount: u64) -> io::Result<()> {
  let mut file = std::fs::OpenOptions::new().write(true).truncate(true).open(file)?;

  file.write_all(amount.to_string().as_bytes())
}
