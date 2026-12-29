//! The permits of a job's calls on a paid key (docs/paid-calls.md): a job writes a request, the supervisor grants
//! it a gateway key of its own, written once into a private file under the data root's `env/` with its digest alone
//! kept, and every call on the permit is kept against it.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use harness_machine::members::Member;
use harness_providers::member::costs_nothing;
use sea_orm::{ConnectionTrait, DatabaseConnection, QueryResult, TransactionTrait};
use store::{Fault, all, one, run};
use tool_call::secret_space::SecretSpace;

use crate::command_reading::paid_keys::PaidKey;

/// The folder under the data root's `env/` the permits' keys stand in.
pub const KEY_FOLDER: &str = "llm-gateway-permits";

const HOUR_MS: i64 = 3_600_000;

/// Millionths of a dollar in a dollar.
pub const MICROS: f64 = 1_000_000.0;

/// Where a permit's key stands under the data root.
pub fn key_path(data_root: &Path, permit: i64) -> PathBuf {
  data_root.join("env").join(KEY_FOLDER).join(format!("{permit}.key"))
}

/// A paid model an account's call key reaches, with the key file it spends, under the data root's `env/`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PaidModel {
  pub name: String,
  pub key_file: String,
}

/// The paid models of an account: its own members, and each member of a road on each open key it holds itself,
/// named as the gateway serves them (docs/own-llm.md, 「Personal members」).
pub async fn models_of(
  db: &DatabaseConnection,
  members: &[Member],
  account: i64,
) -> Result<Vec<PaidModel>, Fault> {
  let paid = || members.iter().filter(|member| !costs_nothing(member));
  let mut models: Vec<PaidModel> = paid()
    .filter(|member| member.account == Some(account))
    .map(|member| PaidModel {
      name: member.name.clone(),
      key_file: member.key_file.clone(),
    })
    .collect();
  let space = SecretSpace::Person(account.to_string());
  let keys = all(
    db,
    r#"SELECT "id", "road", "secret" FROM "personal_supply"
       WHERE "owner_account" = $1 AND "enabled" AND "refused_at" IS NULL ORDER BY "road", "place", "id""#,
    vec![account.into()],
  )
  .await?;
  let mut first_of = None;

  for key in keys {
    let id: i64 = key.try_get("", "id")?;
    let road: String = key.try_get("", "road")?;
    let secret: String = key.try_get("", "secret")?;
    let key_file = space.address(&secret);

    if space.name_at(&key_file) != Some(secret.as_str()) {
      continue;
    }

    let first = first_of.as_ref() != Some(&road);

    for member in paid().filter(|member| member.road.as_deref() == Some(road.as_str())) {
      let marks = [Some(format!("k{id}")), first.then(|| format!("u{account}"))];

      models.extend(marks.into_iter().flatten().map(|mark| PaidModel {
        name: format!("{}@{mark}", member.name),
        key_file: key_file.clone(),
      }));
    }

    first_of = Some(road);
  }

  Ok(models)
}

// The secrets of the accounts billed by their key and every person's and unit's own keys, each with its road
// where it has one.
async fn stored_keys(
  db: &DatabaseConnection,
  data_root: &Path,
) -> Result<Vec<(String, Option<String>)>, Fault> {
  let env = data_root.join("env");
  let accounts = all(
    db,
    r#"SELECT "key_file" FROM "claude_accounts" WHERE "credential_kind" = 'api-key' AND "key_file" <> ''"#,
    vec![],
  )
  .await?;
  let mut keys = Vec::new();

  for account in accounts {
    let file: String = account.try_get("", "key_file")?;

    if let Ok(below) = Path::new(&file).strip_prefix(&env) {
      keys.push((below.to_string_lossy().into_owned(), None));
    }
  }

  let supply = all(
    db,
    r#"SELECT "owner_account", "owner_unit", "road", "secret" FROM "personal_supply""#,
    vec![],
  )
  .await?;

  for row in supply {
    let space = match row.try_get::<Option<i64>>("", "owner_account")? {
      Some(account) => Some(SecretSpace::Person(account.to_string())),
      None => row.try_get::<Option<i64>>("", "owner_unit")?.map(SecretSpace::Unit),
    };

    if let Some(space) = space {
      keys.push((space.address(&row.try_get::<String>("", "secret")?), Some(row.try_get("", "road")?)));
    }
  }

  Ok(keys)
}

/// Every paid key's file under `env/`, with the models it pays for: the paid members' keys, those of the accounts
/// billed by their key and the people's and units' own. Where the store cannot be read, the members' alone are known.
pub async fn keys(db: Option<&DatabaseConnection>, members: &[Member], data_root: &Path) -> Vec<PaidKey> {
  let paid: Vec<&Member> = members.iter().filter(|member| !costs_nothing(member)).collect();
  let mut keys: BTreeMap<String, Vec<String>> = BTreeMap::new();

  for member in &paid {
    keys.entry(member.key_file.clone()).or_default().push(member.name.clone());
  }

  if let Some(db) = db {
    match stored_keys(db, data_root).await {
      Ok(stored) => {
        for (file, road) in stored {
          let models = paid.iter().filter(|member| road.is_some() && member.road == road);

          keys.entry(file).or_default().extend(models.map(|member| member.name.clone()));
        }
      }
      Err(why) => eprintln!("paid-calls: the keys the store names could not be read: {why}"),
    }
  }

  // An empty name would stand for the whole folder.
  keys.remove("");
  keys.into_iter().map(|(file, models)| PaidKey { file, models }).collect()
}

/// What a job asks to have permitted.
#[derive(Clone, Debug)]
pub struct Request {
  pub run: String,
  pub job: i64,
  pub item: i64,
  pub account: i64,
  pub model: PaidModel,
  pub purpose: String,
  pub calls: i64,
  pub usd_micros: Option<i64>,
}

/// The request written, not yet granted: its permit's number.
pub async fn request(db: &DatabaseConnection, asked: &Request, now_ms: i64) -> Result<i64, Fault> {
  let written = one(
    db,
    r#"INSERT INTO "paid_call_permits"
         ("run", "job", "item", "account", "key_file", "model", "purpose", "calls", "usd_micros", "asked_at")
       VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10) RETURNING "id""#,
    vec![
      asked.run.clone().into(),
      asked.job.into(),
      asked.item.into(),
      asked.account.into(),
      asked.model.key_file.clone().into(),
      asked.model.name.clone().into(),
      asked.purpose.clone().into(),
      asked.calls.into(),
      asked.usd_micros.into(),
      now_ms.into(),
    ],
  )
  .await?
  .ok_or_else(|| Fault::new("the permit's number was not answered"))?;

  Ok(written.try_get("", "id")?)
}

/// One permit, with what was spent on it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Permit {
  pub id: i64,
  pub run: String,
  pub key_file: String,
  pub model: String,
  pub purpose: String,
  pub calls: i64,
  pub usd_micros: Option<i64>,
  pub granted_at: Option<i64>,
  pub expires_at: Option<i64>,
  pub closed_at: Option<i64>,
  /// The calls sent on it.
  pub used: i64,
  /// The cost known of those calls.
  pub spent_micros: i64,
  /// The answered calls whose price is unknown.
  pub unpriced: i64,
  /// The calls whose cost has not come.
  pub pending: i64,
}

/// Where a permit stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
  Waiting,
  Open,
  Spent,
  Expired,
  Closed,
}

impl Permit {
  pub fn state(&self, now_ms: i64) -> State {
    if self.closed_at.is_some() {
      State::Closed
    } else if self.granted_at.is_none() {
      State::Waiting
    } else if self.expires_at.is_some_and(|at| at <= now_ms) {
      State::Expired
    } else if self.used >= self.calls || self.usd_micros.is_some_and(|most| self.spent_micros >= most) {
      State::Spent
    } else {
      State::Open
    }
  }

  fn of(row: &QueryResult) -> Result<Self, Fault> {
    Ok(Self {
      id: row.try_get("", "id")?,
      run: row.try_get("", "run")?,
      key_file: row.try_get("", "key_file")?,
      model: row.try_get("", "model")?,
      purpose: row.try_get("", "purpose")?,
      calls: row.try_get("", "calls")?,
      usd_micros: row.try_get("", "usd_micros")?,
      granted_at: row.try_get("", "granted_at")?,
      expires_at: row.try_get("", "expires_at")?,
      closed_at: row.try_get("", "closed_at")?,
      used: row.try_get("", "used")?,
      spent_micros: row.try_get("", "spent_micros")?,
      unpriced: row.try_get("", "unpriced")?,
      pending: row.try_get("", "pending")?,
    })
  }
}

const PERMITS: &str = r#"SELECT p.*, COUNT(c."id") AS "used",
    COALESCE(SUM(c."cost_micros"), 0)::bigint AS "spent_micros",
    COUNT(c."id") FILTER (WHERE c."cost_at" IS NOT NULL AND c."cost_micros" IS NULL AND c."status" IS NOT NULL)
      AS "unpriced",
    COUNT(c."id") FILTER (WHERE c."cost_at" IS NULL OR (c."cost_micros" IS NULL AND c."status" IS NULL))
      AS "pending"
  FROM "paid_call_permits" p LEFT JOIN "paid_calls" c ON c."permit" = p."id""#;

/// The permits of a run, or every one where none is named, oldest first.
pub async fn permits(db: &DatabaseConnection, run_name: Option<&str>) -> Result<Vec<Permit>, Fault> {
  all(
    db,
    &format!(r#"{PERMITS} WHERE $1::text IS NULL OR p."run" = $1 GROUP BY p."id" ORDER BY p."id""#),
    vec![run_name.map(str::to_owned).into()],
  )
  .await?
  .iter()
  .map(Permit::of)
  .collect()
}

/// The permits ever granted to any of `jobs`, oldest first.
pub async fn granted_to(db: &DatabaseConnection, jobs: &[i64]) -> Result<Vec<Permit>, Fault> {
  let mut granted = Vec::new();

  for job in jobs {
    let rows = all(
      db,
      &format!(r#"{PERMITS} WHERE p."job" = $1 AND p."granted_at" IS NOT NULL GROUP BY p."id""#),
      vec![(*job).into()],
    )
    .await?;

    for row in &rows {
      granted.push(Permit::of(row)?);
    }
  }

  granted.sort_by_key(|permit| permit.id);

  Ok(granted)
}

/// Millionths of a dollar as a person reads them.
pub fn dollars(micros: i64) -> String {
  format!("{:.4}", micros as f64 / MICROS)
}

/// One permit by its number.
pub async fn permit(db: &DatabaseConnection, id: i64) -> Result<Option<Permit>, Fault> {
  one(db, &format!(r#"{PERMITS} WHERE p."id" = $1 GROUP BY p."id""#), vec![id.into()])
    .await?
    .as_ref()
    .map(Permit::of)
    .transpose()
}

/// What a grant came to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Granted {
  Open { until_ms: i64 },
  Unknown,
  Already,
  Closed,
}

/// The permit opened with a key of its own, its limits the request's but where the grant states one.
pub async fn grant(
  db: &DatabaseConnection,
  data_root: &Path,
  id: i64,
  calls: Option<i64>,
  usd_micros: Option<i64>,
  now_ms: i64,
) -> Result<Granted, Fault> {
  let taken = db.begin().await?;
  // Held to the commit, so two grants cannot both write the key file.
  let Some(row) = one(
    &taken,
    r#"SELECT "granted_at", "closed_at" FROM "paid_call_permits" WHERE "id" = $1 FOR UPDATE"#,
    vec![id.into()],
  )
  .await?
  else {
    return Ok(Granted::Unknown);
  };

  if row.try_get::<Option<i64>>("", "closed_at")?.is_some() {
    return Ok(Granted::Closed);
  }

  if row.try_get::<Option<i64>>("", "granted_at")?.is_some() {
    return Ok(Granted::Already);
  }

  let until_ms = now_ms + policy::paid_calls::PAID_CALLS.open_hours * HOUR_MS;
  let key = crate::minted_token::fresh();

  crate::call_keys::written(&key_path(data_root, id), &key)?;
  run(
    &taken,
    r#"UPDATE "paid_call_permits" SET "key_hash" = $2, "granted_at" = $3, "expires_at" = $4,
         "calls" = COALESCE($5, "calls"), "usd_micros" = COALESCE($6, "usd_micros") WHERE "id" = $1"#,
    vec![
      id.into(),
      crate::call_keys::digest(&key).into(),
      now_ms.into(),
      until_ms.into(),
      calls.into(),
      usd_micros.into(),
    ],
  )
  .await?;
  taken.commit().await?;

  Ok(Granted::Open { until_ms })
}

fn removed(data_root: &Path, id: i64) -> Result<(), Fault> {
  let at = key_path(data_root, id);

  match std::fs::remove_file(&at) {
    Ok(()) => Ok(()),
    Err(why) if why.kind() == std::io::ErrorKind::NotFound => Ok(()),
    Err(why) => Err(Fault::new(format!("{}: {why}", at.display()))),
  }
}

/// The permit ended and its key file taken away; whether it was still standing.
pub async fn close<C: ConnectionTrait>(
  db: &C,
  data_root: &Path,
  id: i64,
  now_ms: i64,
) -> Result<bool, Fault> {
  let ended = run(
    db,
    r#"UPDATE "paid_call_permits" SET "closed_at" = $2 WHERE "id" = $1 AND "closed_at" IS NULL"#,
    vec![id.into(), now_ms.into()],
  )
  .await?;

  removed(data_root, id)?;

  Ok(ended > 0)
}

/// Every permit of an account taken, with its calls and key files; how many permits went.
pub async fn remove_account(db: &DatabaseConnection, data_root: &Path, account: i64) -> Result<u64, Fault> {
  let held =
    all(db, r#"SELECT "id" FROM "paid_call_permits" WHERE "account" = $1"#, vec![account.into()]).await?;

  for row in held {
    removed(data_root, row.try_get("", "id")?)?;
  }

  run(
    db,
    r#"DELETE FROM "paid_calls" WHERE "permit" IN (SELECT "id" FROM "paid_call_permits" WHERE "account" = $1)"#,
    vec![account.into()],
  )
  .await?;

  run(db, r#"DELETE FROM "paid_call_permits" WHERE "account" = $1"#, vec![account.into()]).await
}
