//! Whose secret space a caller's secrets stand in (docs/tools.md, 「Whose secret space」), the console's secret
//! store's own rule: a unit's caller its unit's space, a person the platform space where the account service
//! answers them an administrator and their own space where it answers them none, and no space where their standing
//! cannot be read. Every part of agency that reads or names a person's or a unit's secret asks it here.

use std::fmt;
use std::future::Future;
use std::path::{Path, PathBuf};
use std::str::FromStr;
use std::time::Duration;

use serde_json::Value;

use crate::account_service::AccountService;

/// The folder under the data root every secret space stands in.
const ENV: &str = "env";

/// The label a record carries its caller's space under, left out where none could be named.
pub const LABEL: &str = "secrets";

/// How long a standing read waits on the account service before it is answered unreadable.
const ASK_SECONDS: u64 = 10;

/// One secret space of the console's secret store.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum SecretSpace {
  /// The platform's, `env/` itself: a platform administrator's, and what no account owns.
  Platform,
  /// A person's own, `env/users/<account>/`.
  Person(String),
  /// An organisation unit's, `env/units/<unit>/`.
  Unit(i64),
}

/// A person's standing could not be read, so no space is named for them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Unreadable;

impl fmt::Display for Unreadable {
  fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
    formatter.write_str("the account service did not answer whether the person is a platform administrator")
  }
}

impl std::error::Error for Unreadable {}

impl SecretSpace {
  /// The space a caller's secrets stand in: its unit's where it is filed under one, with no standing read; else the
  /// one the person's standing names, `administrator` asked only then; else the platform's, for a caller no account
  /// owns.
  pub async fn of<F, Fut>(
    unit: Option<i64>,
    account: Option<&str>,
    administrator: F,
  ) -> Result<Self, Unreadable>
  where
    F: FnOnce(String) -> Fut,
    Fut: Future<Output = Result<bool, Unreadable>>,
  {
    match (unit, account) {
      (Some(unit), _) => Ok(Self::Unit(unit)),
      (None, Some(account)) => Ok(Self::of_person(account, administrator(account.to_owned()).await?)),
      (None, None) => Ok(Self::Platform),
    }
  }

  /// A person's space as their standing names it.
  pub fn of_person(account: &str, administrator: bool) -> Self {
    if administrator { Self::Platform } else { Self::Person(account.to_owned()) }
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

/// The account service's path a person's standing is read at.
pub fn standing_path(account: &str) -> String {
  format!("/users/{account}")
}

/// Whether the account service's answer to the standing read names a platform administrator: a success whose body
/// carries `administrator` true or false; anything else, a user it does not hold among them, is unreadable.
pub fn administrator_in(status: u16, body: &Value) -> Result<bool, Unreadable> {
  if !(200..300).contains(&status) {
    return Err(Unreadable);
  }

  body.get("administrator").and_then(Value::as_bool).ok_or(Unreadable)
}

/// A person's standing asked of the account service directly, for a caller that holds no road of its own to it.
pub async fn ask_administrator(service: &AccountService, account: &str) -> Result<bool, Unreadable> {
  if service.address.is_empty() || service.token.is_empty() {
    return Err(Unreadable);
  }

  let url = format!("{}{}", service.address, standing_path(account));
  let client = bmo_app_transport::apply(reqwest::Client::builder(), &url)
    .timeout(Duration::from_secs(ASK_SECONDS))
    .build()
    .map_err(|_| Unreadable)?;
  let answer = client.get(&url).bearer_auth(&service.token).send().await.map_err(|_| Unreadable)?;
  let status = answer.status().as_u16();
  let body = answer.json::<Value>().await.unwrap_or(Value::Null);

  administrator_in(status, &body)
}
