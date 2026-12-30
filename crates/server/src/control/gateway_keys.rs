//! The keys for the gateway's roads as the store holds them (docs/supply.md), each a person's or a unit's. Every
//! reading and change names the owner, so a call for one owner reaches no key of another.

use sea_orm::{ConnectionTrait, QueryResult};
use store::{all, one, run};

use super::Refused;
use crate::now_ms;

const COLUMNS: &str = r#""id", "road", "secret", "place", "enabled", "refused_at", "added_at""#;

/// Whose a key is.
#[derive(Clone, Copy, Debug)]
pub(super) enum Owner {
  Person(i64),
  Unit(i64),
}

impl Owner {
  fn column(self) -> &'static str {
    match self {
      Self::Person(_) => "owner_account",
      Self::Unit(_) => "owner_unit",
    }
  }

  fn id(self) -> i64 {
    match self {
      Self::Person(id) | Self::Unit(id) => id,
    }
  }
}

/// One key; its secret is a name, never a value.
pub(super) struct Key {
  pub id: i64,
  pub road: String,
  pub secret: String,
  pub place: i64,
  pub enabled: bool,
  pub refused_at: Option<i64>,
  pub added_at: i64,
}

impl Key {
  fn read(row: &QueryResult) -> Result<Self, Refused> {
    Ok(Self {
      id: row.try_get("", "id")?,
      road: row.try_get("", "road")?,
      secret: row.try_get("", "secret")?,
      place: row.try_get("", "place")?,
      enabled: row.try_get("", "enabled")?,
      refused_at: row.try_get("", "refused_at")?,
      added_at: row.try_get("", "added_at")?,
    })
  }
}

/// The owner's keys by road and place.
pub(super) async fn list(db: &impl ConnectionTrait, owner: Owner) -> Result<Vec<Key>, Refused> {
  let column = owner.column();

  all(
    db,
    &format!(
      r#"SELECT {COLUMNS} FROM "personal_supply" WHERE "{column}" = $1 ORDER BY "road", "place", "id""#
    ),
    vec![owner.id().into()],
  )
  .await?
  .iter()
  .map(Key::read)
  .collect()
}

/// The owner's key of this id, none where it is no key of theirs.
pub(super) async fn find(db: &impl ConnectionTrait, owner: Owner, id: i64) -> Result<Option<Key>, Refused> {
  let column = owner.column();

  one(
    db,
    &format!(r#"SELECT {COLUMNS} FROM "personal_supply" WHERE "id" = $1 AND "{column}" = $2"#),
    vec![id.into(), owner.id().into()],
  )
  .await?
  .as_ref()
  .map(Key::read)
  .transpose()
}

/// Whether the secret stands already as one of the owner's keys for the road, `but` aside.
pub(super) async fn secret_taken(
  db: &impl ConnectionTrait,
  owner: Owner,
  road: &str,
  secret: &str,
  but: Option<i64>,
) -> Result<bool, Refused> {
  let column = owner.column();
  let taken = one(
    db,
    &format!(
      r#"SELECT 1 AS "taken" FROM "personal_supply"
         WHERE "{column}" = $1 AND "road" = $2 AND "secret" = $3 AND "id" IS DISTINCT FROM $4"#
    ),
    vec![owner.id().into(), road.into(), secret.into(), but.into()],
  )
  .await?;

  Ok(taken.is_some())
}

/// A key added last of the owner's keys of the road.
pub(super) async fn add(
  db: &impl ConnectionTrait,
  owner: Owner,
  road: &str,
  secret: &str,
) -> Result<Key, Refused> {
  let column = owner.column();
  let added = one(
    db,
    &format!(
      r#"INSERT INTO "personal_supply" ("{column}", "road", "secret", "place", "added_at")
         VALUES ($1, $2, $3,
           (SELECT COALESCE(MAX("place"), 0) + 1 FROM "personal_supply" WHERE "{column}" = $1 AND "road" = $2),
           $4)
         RETURNING {COLUMNS}"#
    ),
    vec![owner.id().into(), road.into(), secret.into(), now_ms().into()],
  )
  .await?
  .ok_or_else(|| Refused::failed("the key was not written"))?;

  Key::read(&added)
}

/// The owner's key turned on or off; one turned on is no longer refused.
pub(super) async fn set_enabled(
  db: &impl ConnectionTrait,
  owner: Owner,
  id: i64,
  enabled: bool,
) -> Result<(), Refused> {
  let column = owner.column();

  run(
    db,
    &format!(
      r#"UPDATE "personal_supply" SET "enabled" = $2,
           "refused_at" = CASE WHEN $2 THEN NULL ELSE "refused_at" END
         WHERE "id" = $1 AND "{column}" = $3"#
    ),
    vec![id.into(), enabled.into(), owner.id().into()],
  )
  .await?;

  Ok(())
}

/// The owner's key removed.
pub(super) async fn remove(db: &impl ConnectionTrait, owner: Owner, id: i64) -> Result<(), Refused> {
  let column = owner.column();

  run(
    db,
    &format!(r#"DELETE FROM "personal_supply" WHERE "id" = $1 AND "{column}" = $2"#),
    vec![id.into(), owner.id().into()],
  )
  .await?;

  Ok(())
}

/// Whether the owner holds a key that is on.
pub(super) async fn any_enabled(db: &impl ConnectionTrait, owner: Owner) -> Result<bool, Refused> {
  let column = owner.column();
  let held = one(
    db,
    &format!(r#"SELECT 1 AS "held" FROM "personal_supply" WHERE "{column}" = $1 AND "enabled" LIMIT 1"#),
    vec![owner.id().into()],
  )
  .await?;

  Ok(held.is_some())
}
