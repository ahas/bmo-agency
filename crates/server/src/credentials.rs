//! The credentials a road may name (docs/supply.md, 「A road naming a credential」): a Claude account by its id on
//! the provider that holds logins, and a key of the gateway's roads, a row of personal supply a person or a unit
//! owns, by `key:<row>`. Who may name which is the row's owner's: the platform's own, a person's own and their
//! path's units', a unit's own and its path's; and the source a person's run takes on a named credential is its
//! owner's, which the person's supply order must hold.

use sea_orm::DatabaseConnection;
use store::{all, one};

use crate::control::Refused;
use crate::control::claude_accounts::{self, Account};

/// The mark a road's credential names a key row by, before the row's id.
pub const KEY_MARK: &str = "key:";

/// The key row a road's credential names, where it names one.
pub fn key_id(reference: &str) -> Option<i64> {
  reference.strip_prefix(KEY_MARK)?.parse().ok()
}

/// The reference a road names a key row by.
pub fn key_reference(id: i64) -> String {
  format!("{KEY_MARK}{id}")
}

/// A key of a gateway road: a row of personal supply, a person's or a unit's.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Key {
  pub id: i64,
  pub owner_account: Option<i64>,
  pub owner_unit: Option<i64>,
  pub road: String,
  pub secret: String,
  pub place: i64,
  pub enabled: bool,
  pub refused_at: Option<i64>,
}

impl Key {
  /// Whether a run may go out on it now: switched on and not found refused.
  pub fn open(&self) -> bool {
    self.enabled && self.refused_at.is_none()
  }
}

const KEY_COLUMNS: &str =
  r#""id", "owner_account", "owner_unit", "road", "secret", "place", "enabled", "refused_at""#;

fn key_of(row: &sea_orm::QueryResult) -> Result<Key, Refused> {
  Ok(Key {
    id: row.try_get("", "id")?,
    owner_account: row.try_get("", "owner_account")?,
    owner_unit: row.try_get("", "owner_unit")?,
    road: row.try_get("", "road")?,
    secret: row.try_get("", "secret")?,
    place: row.try_get("", "place")?,
    enabled: row.try_get("", "enabled")?,
    refused_at: row.try_get("", "refused_at")?,
  })
}

/// One key row by its id, none where the store holds none.
pub async fn key(db: &DatabaseConnection, id: i64) -> Result<Option<Key>, Refused> {
  one(
    db,
    &format!(r#"SELECT {KEY_COLUMNS} FROM "personal_supply" WHERE "id" = $1"#),
    vec![id.into()],
  )
  .await?
  .as_ref()
  .map(key_of)
  .transpose()
}

/// Every key row, in each owner's order of its road.
pub async fn keys(db: &DatabaseConnection) -> Result<Vec<Key>, Refused> {
  all(
    db,
    &format!(r#"SELECT {KEY_COLUMNS} FROM "personal_supply" ORDER BY "road", "place", "id""#),
    vec![],
  )
  .await?
  .iter()
  .map(key_of)
  .collect()
}

/// Whose a credential is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Owner {
  /// The platform's: no person's and no unit's, or the administrator's own.
  Platform,
  Person(i64),
  Unit(i64),
}

impl Owner {
  /// The owner of a Claude account.
  pub fn of_account(account: &Account, administrator: Option<i64>) -> Self {
    if claude_accounts::platform_owned(account, administrator) {
      return Self::Platform;
    }

    match (account.owner_account, account.owner_unit) {
      (_, Some(unit)) => Self::Unit(unit),
      (Some(person), None) => Self::Person(person),
      (None, None) => Self::Platform,
    }
  }

  /// The owner of a key row.
  pub fn of_key(key: &Key) -> Self {
    match (key.owner_account, key.owner_unit) {
      (Some(person), _) => Self::Person(person),
      (None, Some(unit)) => Self::Unit(unit),
      (None, None) => Self::Platform,
    }
  }
}

/// Whose row a road stands on, with the units whose credentials it may name: a person's path, nearest first, or a
/// unit with its own path, itself first.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Holder {
  /// The deployment's own row, or the administrator's.
  Platform,
  Person {
    account: i64,
    units: Vec<i64>,
  },
  Unit {
    units: Vec<i64>,
  },
}

impl Holder {
  /// Whether a road of this holder may name a credential of `owner`, lendable where a Claude account is lent to
  /// other people's runs.
  pub fn may_name(&self, owner: Owner, lendable: bool) -> bool {
    match (self, owner) {
      (Self::Platform, Owner::Platform) => true,
      (Self::Platform, _) => false,
      (Self::Person { account, .. }, Owner::Person(person)) => *account == person || lendable,
      (Self::Person { units, .. } | Self::Unit { units }, Owner::Unit(unit)) => {
        units.contains(&unit) || lendable
      }
      (Self::Unit { .. }, Owner::Person(_)) => lendable,
      (Self::Person { .. } | Self::Unit { .. }, Owner::Platform) => lendable,
    }
  }
}

/// The source of a person's order a run on a credential of `owner` goes out on: their own, their unit's, or the
/// platform's.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Wanted {
  Personal,
  Organisation(i64),
  Platform,
}

/// What a person's run on a credential of `owner` takes: their own where it is theirs, a unit's of their `path`
/// where that unit's, and a platform source for every other, lent to them.
pub fn wanted(owner: Owner, person: i64, path: &[i64]) -> Wanted {
  match owner {
    Owner::Person(own) if own == person => Wanted::Personal,
    Owner::Unit(unit) if path.contains(&unit) => Wanted::Organisation(unit),
    _ => Wanted::Platform,
  }
}

/// The sources and units of a person's `order` a run on a credential it `wants` walks, the one source that
/// credential is; or the word of the source the order does not hold.
pub fn sources_for(
  wants: Wanted,
  order: &[String],
  units: &[i64],
) -> Result<(Vec<String>, Vec<i64>), &'static str> {
  use crate::supply::{PERSONAL, PLATFORM, organisation_word};

  let organisation = organisation_word();

  match wants {
    Wanted::Personal if order.iter().any(|source| source == PERSONAL) => {
      Ok((vec![PERSONAL.to_owned()], Vec::new()))
    }
    Wanted::Personal => Err(PERSONAL),
    Wanted::Organisation(unit)
      if order.iter().any(|source| source == organisation) && units.contains(&unit) =>
    {
      Ok((vec![organisation.to_owned()], vec![unit]))
    }
    Wanted::Organisation(_) => Err(organisation),
    Wanted::Platform => {
      let platform: Vec<String> = order
        .iter()
        .filter(|source| *source != PERSONAL && *source != organisation)
        .cloned()
        .collect();

      if platform.is_empty() { Err(PLATFORM) } else { Ok((platform, Vec::new())) }
    }
  }
}

/// The owner of the credential a road names on `provider`, with whether it is lent to other people's runs; none
/// where it names none the store holds, or a key of another road.
pub async fn owner_named(
  db: &DatabaseConnection,
  provider: &str,
  reference: &str,
) -> Result<Option<(Owner, bool)>, Refused> {
  if let Some(id) = key_id(reference) {
    return Ok(
      key(db, id)
        .await?
        .filter(|key| key.road == provider)
        .map(|key| (Owner::of_key(&key), false)),
    );
  }

  let administrator = claude_accounts::administrator(db).await?;

  Ok(
    claude_accounts::accounts(db)
      .await?
      .iter()
      .find(|account| account.id == reference)
      .map(|account| (Owner::of_account(account, administrator), account.lendable)),
  )
}

/// Whether a road on `provider` may name a key: a gateway road, whose credentials are rows of personal supply. Claude
/// Code names its logins, and the registry's provider its registrations by the model.
pub fn keyed_road(provider: &str) -> bool {
  provider != crate::supply::CLAUDE_CODE && provider != crate::supply::REGISTERED
}

/// The holder a row of `owner` or `unit` stands for: the platform for a row of neither or of the administrator's, a
/// person with their path, or a unit with its own.
pub async fn holder(
  ground: &crate::places::Ground,
  owner: Option<i64>,
  unit: Option<i64>,
) -> Result<Holder, Refused> {
  if let Some(unit) = unit {
    return Ok(Holder::Unit {
      units: crate::supply::sources::unit_path(ground, unit).await,
    });
  }

  let administrator = claude_accounts::administrator(&ground.db).await?;

  Ok(match owner {
    Some(account) if Some(account) != administrator => Holder::Person {
      account,
      units: crate::supply::sources::path_for(ground, account).await,
    },
    _ => Holder::Platform,
  })
}
