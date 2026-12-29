//! The processors the work running in the background is bound to, and which of a manager's units are to be
//! bound to them, and the pass that holds them there (docs/agent-control.md, 「The background work's
//! processors」).

use std::collections::{BTreeMap, BTreeSet};
use std::io;
use std::path::{Path, PathBuf};

use harness_providers::Machine;
use policy::background_processors::BACKGROUND_PROCESSORS;

use super::units::{Manager, Units, blocks, patterns};
use crate::command_scope;

pub type Processors = BTreeSet<u32>;

/// The background work's share of the machine's processors, and every processor online.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Share {
  pub background: Processors,
  pub all: Processors,
}

/// A unit to be bound anew, and the processors it is to have.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rebinding {
  pub unit: String,
  pub processors: Processors,
}

// The kernel writes `0-5,12-17` and `systemctl show` writes `0-5 12-17`; no maintained library reads either.
fn processor_list(text: &str) -> Option<Processors> {
  let mut processors = Processors::new();

  for range in text.split([',', ' ']).map(str::trim).filter(|range| !range.is_empty()) {
    let (first, last) = range.split_once('-').unwrap_or((range, range));

    processors.extend(first.parse::<u32>().ok()?..=last.parse::<u32>().ok()?);
  }

  Some(processors)
}

fn read_list(path: &Path) -> io::Result<Processors> {
  let text = std::fs::read_to_string(path)?;

  processor_list(&text).ok_or_else(|| {
    io::Error::new(io::ErrorKind::InvalidData, format!("{} is no processor list", path.display()))
  })
}

/// `percent` of the physical cores under `sys_cpu` (`/sys/devices/system/cpu`), whole cores taken from the
/// highest-numbered L3 cache's down, at least one taken and at least one left.
pub fn share(sys_cpu: &Path, percent: u64) -> io::Result<Share> {
  let all = read_list(&sys_cpu.join("online"))?;
  let mut cores = BTreeSet::new();

  for processor in &all {
    let own = sys_cpu.join(format!("cpu{processor}"));
    let siblings = read_list(&own.join("topology/thread_siblings_list"))?;
    let cache = match read_list(&own.join("cache/index3/shared_cpu_list")) {
      Err(error) if error.kind() == io::ErrorKind::NotFound => all.clone(),
      read => read?,
    };

    cores.insert((cache, siblings));
  }

  let count = cores.len() as u64;
  let background = if percent >= 100 || count <= 1 {
    all.clone()
  } else {
    let taken = (count * percent / 100).clamp(1, count - 1);

    cores
      .into_iter()
      .rev()
      .take(taken as usize)
      .flat_map(|(_, siblings)| siblings)
      .collect()
  };

  Ok(Share { background, all })
}

pub(super) fn runs_background_work(
  manager: Manager,
  unit: &str,
  properties: &BTreeMap<&str, &str>,
) -> bool {
  let transient = properties.get("Transient") == Some(&"yes");
  let listed = |names: &[String]| names.iter().any(|name| name == unit);

  match manager {
    Manager::System => transient && unit.ends_with(".service"),
    Manager::User if unit.ends_with(".slice") => {
      properties.get("Slice") == Some(&"-.slice") && !listed(&BACKGROUND_PROCESSORS.unbound_slices)
    }
    // A command's scope takes its processors from the slice it stands in, which is bound.
    Manager::User if properties.get("Slice") == Some(&command_scope::SLICE) => false,
    Manager::User => {
      listed(&BACKGROUND_PROCESSORS.session_units)
        || (transient && (unit.ends_with(".service") || unit.ends_with(".scope")))
    }
  }
}

/// The units of `shown`, what `systemctl show -p Id -p Transient -p Slice -p AllowedCPUs` answers of one
/// manager's, that are to change: background work not on its share, and a unit since spared, by the policy or
/// by `spared`, that still holds the share and is given every processor back.
pub fn rebindings(manager: Manager, shown: &str, share: &Share, spared: &[String]) -> Vec<Rebinding> {
  let spared = patterns(&BACKGROUND_PROCESSORS.spared_units, spared);
  let mut rebindings = Vec::new();

  for properties in blocks(shown) {
    let Some(&unit) = properties.get("Id") else { continue };

    if !runs_background_work(manager, unit, &properties) {
      continue;
    }

    let held = match properties.get("AllowedCPUs") {
      Some(&list) if !list.is_empty() => processor_list(list),
      _ => Some(share.all.clone()),
    };
    let wanted = if !spared.iter().any(|pattern| pattern.matches(unit)) {
      &share.background
    } else if held.as_ref() == Some(&share.background) {
      &share.all
    } else {
      continue;
    };

    if held.as_ref() != Some(wanted) {
      rebindings.push(Rebinding {
        unit: unit.to_owned(),
        processors: wanted.clone(),
      });
    }
  }

  rebindings
}

fn written_list(processors: &Processors) -> String {
  let mut ranges: Vec<(u32, u32)> = Vec::new();

  for &processor in processors {
    match ranges.last_mut() {
      Some((_, last)) if *last + 1 == processor => *last = processor,
      _ => ranges.push((processor, processor)),
    }
  }

  let ranges =
    ranges.into_iter().map(
      |(first, last)| {
        if first == last { first.to_string() } else { format!("{first}-{last}") }
      },
    );

  ranges.collect::<Vec<_>>().join(",")
}

/// The pass over both of systemd's managers.
pub struct Binder {
  units: Units,
  sys_cpu: PathBuf,
  controllers: PathBuf,
}

impl Binder {
  /// `machine` finds `systemctl` and `sudo`, `sys_cpu` is the processors' sysfs folder and `controllers` the
  /// user manager's `cgroup.controllers`.
  pub fn new(machine: Machine, sys_cpu: PathBuf, controllers: PathBuf) -> Self {
    Self {
      units: Units::new(machine),
      sys_cpu,
      controllers,
    }
  }

  /// The binder of this machine, for the user this process runs as.
  pub fn here(machine: Machine) -> Self {
    // SAFETY: getuid has no preconditions and cannot fail.
    let user = unsafe { libc::getuid() };
    let controllers =
      format!("/sys/fs/cgroup/user.slice/user-{user}.slice/user@{user}.service/cgroup.controllers");

    Self::new(machine, "/sys/devices/system/cpu".into(), controllers.into())
  }

  /// One pass: every unit that is to change is bound anew, and none is stopped or restarted. Answers the lines
  /// to log.
  pub async fn pass(&self, percent: u64, spared: &[String]) -> Vec<String> {
    let mut lines = Vec::new();
    let share = match share(&self.sys_cpu, percent) {
      Ok(share) => share,
      Err(error) => {
        self.units.say_once(&mut lines, format!("the processors cannot be read: {error}"));

        return lines;
      }
    };

    let delegated = std::fs::read_to_string(&self.controllers)
      .is_ok_and(|held| held.split_whitespace().any(|controller| controller == "cpuset"));

    if delegated {
      self.bind(Manager::User, &share, spared, &mut lines).await;
    } else {
      self.units.say_once(
        &mut lines,
        "the user manager holds no cpuset delegation, so its units are left as they are".to_owned(),
      );
    }

    self.bind(Manager::System, &share, spared, &mut lines).await;

    lines
  }

  async fn bind(&self, manager: Manager, share: &Share, spared: &[String], lines: &mut Vec<String>) {
    let types = match manager {
      Manager::User => "--type=service,scope,slice",
      Manager::System => "--type=service",
    };
    let Some(systemctl) = self.units.systemctl() else {
      self.units.say_once(lines, "there is no systemctl, so no unit is bound".to_owned());

      return;
    };
    let properties = ["Id", "Transient", "Slice", "AllowedCPUs"];
    let shown = match self.units.show(&systemctl, manager, types, &properties).await {
      Ok(shown) => shown,
      Err(why) => {
        self
          .units
          .say_once(lines, format!("the {manager:?} manager's units cannot be read: {why}"));

        return;
      }
    };
    let rebindings = rebindings(manager, &shown, share, spared);

    if rebindings.is_empty() {
      return;
    }

    let root = match self.units.root(&systemctl, manager).await {
      Ok(root) => root,
      Err(why) => {
        self
          .units
          .say_once(lines, format!("the system manager's units are left as they are: {why}"));

        return;
      }
    };

    for Rebinding { unit, processors } in rebindings {
      let allowed = format!("AllowedCPUs={}", written_list(&processors));
      let done = self.units.set(&systemctl, manager, root.as_deref(), &unit, &allowed).await;

      // A unit may be gone by now; the others are bound all the same.
      match done {
        Ok(()) => lines.push(format!("{unit} set to {allowed}")),
        Err(why) => self.units.say_once(lines, format!("{unit} was not set to {allowed}: {why}")),
      }
    }
  }
}
