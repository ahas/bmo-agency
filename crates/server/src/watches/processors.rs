//! The processors the work running in the background is bound to, and which of a manager's units are to be
//! bound to them (docs/api.md, 「settings」).

use std::collections::{BTreeMap, BTreeSet};
use std::io;
use std::path::Path;

use policy::background_processors::BACKGROUND_PROCESSORS;

pub type Processors = BTreeSet<u32>;

/// The background work's share of the machine's processors, and every processor online.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Share {
  pub background: Processors,
  pub all: Processors,
}

/// Which of systemd's managers a unit is of.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Manager {
  User,
  System,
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

fn runs_background_work(manager: Manager, unit: &str, properties: &BTreeMap<&str, &str>) -> bool {
  let transient = properties.get("Transient") == Some(&"yes");
  let listed = |names: &[String]| names.iter().any(|name| name == unit);

  match manager {
    Manager::System => transient && unit.ends_with(".service"),
    Manager::User if unit.ends_with(".slice") => {
      properties.get("Slice") == Some(&"-.slice") && !listed(&BACKGROUND_PROCESSORS.unbound_slices)
    }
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
  let spared: Vec<glob::Pattern> = BACKGROUND_PROCESSORS
    .spared_units
    .iter()
    .chain(spared)
    .filter_map(|pattern| glob::Pattern::new(pattern).ok())
    .collect();
  let mut rebindings = Vec::new();

  for block in shown.split("\n\n") {
    let properties: BTreeMap<&str, &str> = block.lines().filter_map(|line| line.split_once('=')).collect();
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
