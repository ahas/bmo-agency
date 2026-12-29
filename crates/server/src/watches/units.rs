//! What the passes over systemd's units share: asking a manager for its units, setting one's property and
//! saying once what cannot be done.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::{Mutex, OnceLock, PoisonError};

use harness_machine::model_use::with_user_bus;
use harness_providers::Machine;

/// Which of systemd's managers a unit is of.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Manager {
  User,
  System,
}

impl Manager {
  fn scope(self) -> &'static [&'static str] {
    match self {
      Manager::User => &["--user"],
      Manager::System => &[],
    }
  }
}

/// The properties of each unit `shown`, what `systemctl show` answers of many units, tells.
pub fn blocks(shown: &str) -> impl Iterator<Item = BTreeMap<&str, &str>> {
  shown
    .split("\n\n")
    .map(|block| block.lines().filter_map(|line| line.split_once('=')).collect())
}

/// The unit name patterns of the policy and of the owner together.
pub fn patterns(policy: &[String], owner: &[String]) -> Vec<glob::Pattern> {
  policy
    .iter()
    .chain(owner)
    .filter_map(|pattern| glob::Pattern::new(pattern).ok())
    .collect()
}

async fn answered(program: &Path, args: &[&str]) -> Result<String, String> {
  let mut command = std::process::Command::new(program);

  command.args(args).stdin(Stdio::null());
  with_user_bus(&mut command);

  let done = tokio::process::Command::from(command)
    .output()
    .await
    .map_err(|error| error.to_string())?;

  if done.status.success() {
    Ok(String::from_utf8_lossy(&done.stdout).into_owned())
  } else {
    Err(String::from_utf8_lossy(&done.stderr).trim().to_owned())
  }
}

/// One pass's road to both managers, and what it has found it cannot do, each said once.
pub struct Units {
  machine: Machine,
  sudo: OnceLock<Result<(), String>>,
  told: Mutex<BTreeSet<String>>,
}

impl Units {
  /// `machine` finds `systemctl` and `sudo`.
  pub fn new(machine: Machine) -> Self {
    Self {
      machine,
      sudo: OnceLock::new(),
      told: Mutex::default(),
    }
  }

  pub fn systemctl(&self) -> Option<PathBuf> {
    self.machine.program("systemctl")
  }

  /// `properties` of every loaded unit of the `types` of one manager.
  pub async fn show(
    &self,
    systemctl: &Path,
    manager: Manager,
    types: &str,
    properties: &[&str],
  ) -> Result<String, String> {
    let mut asked = [manager.scope(), &["show", "*", types]].concat();

    for property in properties {
      asked.extend(["-p", property]);
    }

    answered(systemctl, &asked).await
  }

  /// What a change of one manager's units runs through: `sudo` for the system manager's, asked once whether
  /// it runs `systemctl` with no password, so a refusal is not asked every pass.
  pub async fn root(&self, systemctl: &Path, manager: Manager) -> Result<Option<PathBuf>, String> {
    if manager == Manager::User {
      return Ok(None);
    }

    let sudo = self.machine.program("sudo").ok_or("there is no sudo")?;

    if self.sudo.get().is_none() {
      let program = systemctl.to_string_lossy();
      let probed = answered(&sudo, &["-n", &program, "--version"]).await.map(drop);

      let _ = self.sudo.set(probed);
    }

    match self.sudo.get() {
      Some(Err(why)) => Err(why.clone()),
      _ => Ok(Some(sudo)),
    }
  }

  /// One property set for the run of the machine, through what [`Units::root`] answered.
  pub async fn set(
    &self,
    systemctl: &Path,
    manager: Manager,
    root: Option<&Path>,
    unit: &str,
    assignment: &str,
  ) -> Result<(), String> {
    let set = [manager.scope(), &["set-property", "--runtime", unit, assignment]].concat();
    let done = match root {
      Some(sudo) => {
        let program = systemctl.to_string_lossy();

        answered(sudo, &[&["-n", &program], set.as_slice()].concat()).await
      }
      None => answered(systemctl, &set).await,
    };

    done.map(drop)
  }

  /// The user manager's failed `units` cleared.
  pub async fn reset_failed(&self, systemctl: &Path, units: &[String]) -> Result<(), String> {
    let asked: Vec<&str> =
      ["--user", "reset-failed"].into_iter().chain(units.iter().map(String::as_str)).collect();

    answered(systemctl, &asked).await.map(drop)
  }

  pub fn say_once(&self, lines: &mut Vec<String>, line: String) {
    if self.told.lock().unwrap_or_else(PoisonError::into_inner).insert(line.clone()) {
      lines.push(line);
    }
  }
}
