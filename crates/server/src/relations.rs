//! The account service's relation tuples as agency's server reaches them (docs/account-isolation.md, 「Relations」):
//! every access and ownership decision is a check there, and the owner relations of the rows agency files under an
//! account or a unit are written there by `reconcile`, which sets the account service right against the store: a
//! row's owner written where it is missing, and one agency wrote for a row gone or moved removed.

use std::collections::BTreeSet;
use std::time::{SystemTime, UNIX_EPOCH};

use axum::http::StatusCode;
use sea_orm::ConnectionTrait;
use store::statements::{all, run};
pub use tool_call::relations::{Kind, PLATFORM, Relation, Relations, Subject, Tuple, Unanswered};

use crate::Refusal;
use crate::places::Ground;

/// The account service's relations, as the ground names the service.
pub fn of(ground: &Ground) -> Relations {
  Relations::new(crate::apps::service(ground))
}

/// Whether the tuple holds.
pub async fn holds(ground: &Ground, tuple: &Tuple) -> Result<bool, Unanswered> {
  of(ground).check(tuple).await
}

/// Whether a person stands as a platform administrator: `admin` on the platform.
pub async fn is_admin(ground: &Ground, user: i64) -> Result<bool, Unanswered> {
  of(ground).is_admin(user).await
}

/// Whether a person may change an object: `editor` on it, which its owner holds.
pub async fn edits(ground: &Ground, user: i64, object: &str) -> Result<bool, Unanswered> {
  holds(ground, &Tuple::new(Subject::User(user), Relation::Editor, object)).await
}

/// Whether a person may see or use an object: `viewer` on it, which its owner holds.
pub async fn views(ground: &Ground, user: i64, object: &str) -> Result<bool, Unanswered> {
  holds(ground, &Tuple::new(Subject::User(user), Relation::Viewer, object)).await
}

/// A check the account service did not answer: nothing is allowed on it, and the call is no fault of the caller's.
impl From<Unanswered> for Refusal {
  fn from(why: Unanswered) -> Self {
    eprintln!("agency: {why}");

    Refusal::new(
      StatusCode::SERVICE_UNAVAILABLE,
      "access-unchecked",
      "Whether the signed-in person may do this could not be checked: the account service did not answer",
    )
  }
}

/// The owner a row is filed under, as a subject: its unit where a unit owns it, else its account.
pub fn owner(account: Option<i64>, unit: Option<i64>) -> Option<Subject> {
  match (unit, account) {
    (Some(unit), _) => Some(Subject::Unit(unit)),
    (None, Some(account)) => Some(Subject::User(account)),
    (None, None) => None,
  }
}

// Each owned row's object and owner, as the store holds them now.
const OWNED: &str = r#"
  SELECT 'agency/supervisor:' || "name" AS "object", 'user:' || "owner_account"::text AS "subject"
    FROM "supervisors" WHERE "owner_account" IS NOT NULL
  UNION
  SELECT 'agency/agent:' || "name",
         CASE WHEN "owner_unit" IS NOT NULL THEN 'unit:' || "owner_unit"::text ELSE 'user:' || "owner_account"::text END
    FROM "role_agents" WHERE "owner_unit" IS NOT NULL OR "owner_account" IS NOT NULL
  UNION
  SELECT 'agency/repository:' || "name",
         CASE WHEN "owner_unit" IS NOT NULL THEN 'unit:' || "owner_unit"::text ELSE 'user:' || "owner_account"::text END
    FROM "repositories" WHERE "owner_unit" IS NOT NULL OR "owner_account" IS NOT NULL
  UNION
  SELECT 'agency/claude-login:' || "id",
         CASE WHEN "owner_unit" IS NOT NULL THEN 'unit:' || "owner_unit"::text ELSE 'user:' || "owner_account"::text END
    FROM "claude_accounts" WHERE "owner_unit" IS NOT NULL OR "owner_account" IS NOT NULL
  UNION
  SELECT 'agency/key:' || "id"::text,
         CASE WHEN "owner_unit" IS NOT NULL THEN 'unit:' || "owner_unit"::text ELSE 'user:' || "owner_account"::text END
    FROM "personal_supply" WHERE "owner_unit" IS NOT NULL OR "owner_account" IS NOT NULL
  UNION
  SELECT 'agency/model:' || "name",
         CASE WHEN "owner_unit" IS NOT NULL THEN 'unit:' || "owner_unit"::text ELSE 'user:' || "owner_account"::text END
    FROM "registered_models" WHERE "owner_unit" IS NOT NULL OR "owner_account" IS NOT NULL
  UNION
  SELECT 'agency/node:' || "node", 'user:' || "owner_account"
    FROM "person_nodes" WHERE "owner_account" <> ''
  UNION
  SELECT 'agency/node:' || "node", 'unit:' || "unit"::text
    FROM "unit_nodes"
  UNION
  SELECT 'agency/provider:' || "name",
         CASE WHEN "owner_unit" IS NOT NULL THEN 'unit:' || "owner_unit"::text ELSE 'user:' || "owner_account"::text END
    FROM "custom_providers" WHERE "owner_unit" IS NOT NULL OR "owner_account" IS NOT NULL
"#;

/// What one reconcile changed: the owner relations written and removed.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Reconciled {
  pub written: usize,
  pub removed: usize,
}

/// Sets the account service's owner relations right against the store: each owned row's owner written where agency
/// has not written it, and each one agency wrote that no row names any longer removed. A relation the service does
/// not take is left for the next pass; a standalone deployment, where no relation store stands, and one naming no
/// account service are passed over.
pub async fn reconcile(ground: &Ground) -> Result<Reconciled, String> {
  static ONE_AT_A_TIME: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

  let relations = of(ground);

  if !relations.judges() || !relations.named() {
    return Ok(Reconciled::default());
  }

  let _held = ONE_AT_A_TIME.lock().await;
  let db = &ground.db;
  let wanted = pairs(db, OWNED).await?;
  let written = pairs(db, r#"SELECT "object", "subject" FROM "relation_writes""#).await?;
  let mut done = Reconciled::default();

  for (object, subject) in wanted.difference(&written) {
    let Some(tuple) = owner_tuple(object, subject) else { continue };

    match relations.write(&tuple).await {
      Ok(()) => {
        run(
          db,
          r#"INSERT INTO "relation_writes" ("object", "subject", "written_at") VALUES ($1, $2, $3)
             ON CONFLICT DO NOTHING"#,
          vec![object.clone().into(), subject.clone().into(), now().into()],
        )
        .await
        .map_err(|fault| fault.to_string())?;
        done.written += 1;
      }
      Err(why) => eprintln!("agency: the owner relation of {object} was not written: {why}"),
    }
  }

  for (object, subject) in written.difference(&wanted) {
    let Some(tuple) = owner_tuple(object, subject) else { continue };

    match relations.remove(&tuple).await {
      Ok(()) => {
        run(
          db,
          r#"DELETE FROM "relation_writes" WHERE "object" = $1 AND "subject" = $2"#,
          vec![object.clone().into(), subject.clone().into()],
        )
        .await
        .map_err(|fault| fault.to_string())?;
        done.removed += 1;
      }
      Err(why) => eprintln!("agency: the owner relation of {object} was not removed: {why}"),
    }
  }

  Ok(done)
}

/// The owner relation of each row the store files under an account or a unit, as `reconcile` writes them.
pub async fn owned<C: ConnectionTrait>(db: &C) -> Result<Vec<Tuple>, String> {
  Ok(
    pairs(db, OWNED)
      .await?
      .iter()
      .filter_map(|(object, subject)| owner_tuple(object, subject))
      .collect(),
  )
}

// The object and subject pairs a query reads.
async fn pairs<C: ConnectionTrait>(db: &C, sql: &str) -> Result<BTreeSet<(String, String)>, String> {
  all(db, sql, vec![])
    .await
    .map_err(|fault| fault.to_string())?
    .iter()
    .map(|row| {
      Ok((
        row.try_get::<String>("", "object").map_err(|why| why.to_string())?,
        row.try_get::<String>("", "subject").map_err(|why| why.to_string())?,
      ))
    })
    .collect()
}

// The owner tuple of a stored pair, none where its subject names no user or unit.
fn owner_tuple(object: &str, subject: &str) -> Option<Tuple> {
  let subject = match subject.split_once(':')? {
    ("user", id) => Subject::User(id.parse().ok()?),
    ("unit", id) => Subject::Unit(id.parse().ok()?),
    _ => return None,
  };

  Some(Tuple::new(subject, Relation::Owner, object))
}

fn now() -> i64 {
  SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |since| since.as_millis() as i64)
}

/// Whether a person may change or work on an object: `editor` on it, as the account service's relations answer, the
/// one judgement whoever owns it; its rules give a platform administrator every object.
pub async fn may_edit(ground: &Ground, user: i64, object: &str) -> Result<bool, Unanswered> {
  holds(ground, &Tuple::new(Subject::User(user), Relation::Editor, object)).await
}
