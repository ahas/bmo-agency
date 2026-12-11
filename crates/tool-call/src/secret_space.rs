//! Whose secret space a caller's secrets stand in (docs/tools.md, 「Whose secret space」), the console's secret
//! store's own rule: a unit's caller its unit's space and a person their own space whatever their standing. The
//! platform's space is no caller's default: what no account and no unit owns reads it only for a key that holds
//! `viewer` on `agency/secret-space:platform`. Every part of agency that reads or names a person's or a unit's secret
//! asks it here.

use std::fmt;
use std::path::{Path, PathBuf};
use std::str::FromStr;

/// The folder under the data root every secret space stands in.
const ENV: &str = "env";

/// The label a record carries its caller's space under, left out where none could be named.
pub const LABEL: &str = "secrets";

/// One secret space of the console's secret store.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum SecretSpace {
  /// The platform's, `env/` itself: what no account and no unit owns.
  Platform,
  /// A person's own, `env/users/<account>/`.
  Person(String),
  /// An organisation unit's, `env/units/<unit>/`.
  Unit(i64),
}

/// A caller's space could not be read, so none is named for them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Unreadable;

impl fmt::Display for Unreadable {
  fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
    formatter.write_str("the caller's secret space could not be read")
  }
}

impl std::error::Error for Unreadable {}

impl SecretSpace {
  /// The space a caller's secrets stand in: its unit's where it is filed under one; else the person's own; none for a
  /// caller no account and no unit owns, whose reading of the platform's space is a relation's to allow.
  pub fn of(unit: Option<i64>, account: Option<&str>) -> Option<Self> {
    match (unit, account) {
      (Some(unit), _) => Some(Self::Unit(unit)),
      (None, Some(account)) => Some(Self::Person(account.to_owned())),
      (None, None) => None,
    }
  }

  /// The space's path under `env/`, empty for the platform's.
  fn under_env(&self) -> PathBuf {
    match self {
      Self::Platform => PathBuf::new(),
      Self::Person(account) => Path::new("users").join(account),
      Self::Unit(unit) => Path::new("units").join(unit.to_string()),
    }
  }

  /// The space's folder under a data root, `env/` itself for the platform's.
  pub fn folder(&self, data_root: &Path) -> PathBuf {
    let env = data_root.join(ENV);

    match self {
      Self::Platform => env,
      _ => env.join(self.under_env()),
    }
  }

  /// A secret's address, its path under `env/`: the name alone in the platform space, the space's path and the name
  /// in any other.
  pub fn address(&self, name: &str) -> String {
    self.under_env().join(name).to_string_lossy().into_owned()
  }

  /// The secret's name an address in this space names, none for an address of another space.
  pub fn name_at<'a>(&self, address: &'a str) -> Option<&'a str> {
    let name = match self {
      Self::Platform => address,
      _ => address.strip_prefix(&format!("{}/", self.under_env().to_string_lossy()))?,
    };

    plain_name(name).then_some(name)
  }
}

/// The space as a record's label carries it: `platform`, `users/<account>` or `units/<unit>`.
impl fmt::Display for SecretSpace {
  fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
    match self {
      Self::Platform => formatter.write_str("platform"),
      _ => formatter.write_str(&self.under_env().to_string_lossy()),
    }
  }
}

impl FromStr for SecretSpace {
  type Err = String;

  fn from_str(label: &str) -> Result<Self, Self::Err> {
    let refused = || format!("{label:?} names no secret space");

    match label.split_once('/') {
      None if label == "platform" => Ok(Self::Platform),
      Some(("users", account)) if plain_name(account) => Ok(Self::Person(account.to_owned())),
      Some(("units", unit)) => unit.parse().map(Self::Unit).map_err(|_| refused()),
      _ => Err(refused()),
    }
  }
}

// Whether a name names one file of a folder and nothing outside it.
fn plain_name(name: &str) -> bool {
  !name.is_empty() && name != "." && name != ".." && !name.contains(['/', '\\', '\0'])
}
