//! The account service's relation tuples as agency's server reaches them (docs/account-isolation.md, 「Relations」):
//! every access and ownership decision is a check there, and the owner relations of the rows agency files under an
//! account or a unit are written there by `reconcile`, which sets the account service right against the store: a
//! row's owner written where it is missing, and one agency wrote for a row gone or moved removed.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Mutex, PoisonError};

use sea_orm::ConnectionTrait;
use store::{all, run};
pub use tool_call::relations::{Kind, PLATFORM, Relation, Relations, Subject, Tuple, Unanswered, Untaken};

use crate::now_ms;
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

/// The owner a row is filed under, as a subject: its unit where a unit owns it, else its account.
pub fn owner(account: Option<i64>, unit: Option<i64>) -> Option<Subject> {
  match (unit, account) {
    (Some(unit), _) => Some(Subject::Unit(unit)),
    (None, Some(account)) => Some(Subject::User(account)),
    (None, None) => None,
  }
}

// Each owned row's object and owner, as the store holds them now: a person's or a unit's, and the platform's, `system:root`,
// for a row neither files it under.
const OWNED: &str = r#"
  SELECT 'agency/supervisor:' || "name" AS "object",
         COALESCE('user:' || "owner_account"::text, 'system:root') AS "subject"
    FROM "supervisors"
  UNION
  SELECT 'agency/agent:' || "name",
         CASE WHEN "owner_unit" IS NOT NULL THEN 'unit:' || "owner_unit"::text
              WHEN "owner_account" IS NOT NULL THEN 'user:' || "owner_account"::text
              ELSE 'system:root' END
    FROM "role_agents"
  UNION
  SELECT 'agency/repository:' || "name",
         CASE WHEN "owner_unit" IS NOT NULL THEN 'unit:' || "owner_unit"::text
              WHEN "owner_account" IS NOT NULL THEN 'user:' || "owner_account"::text
              ELSE 'system:root' END
    FROM "repositories"
  UNION
  SELECT 'agency/claude-login:' || "id",
         CASE WHEN "owner_unit" IS NOT NULL THEN 'unit:' || "owner_unit"::text
              WHEN "owner_account" IS NOT NULL THEN 'user:' || "owner_account"::text
              ELSE 'system:root' END
    FROM "claude_accounts"
  UNION
  SELECT 'agency/key:' || "id"::text,
         CASE WHEN "owner_unit" IS NOT NULL THEN 'unit:' || "owner_unit"::text ELSE 'user:' || "owner_account"::text END
    FROM "personal_supply" WHERE "owner_unit" IS NOT NULL OR "owner_account" IS NOT NULL
  UNION
  SELECT 'agency/model:' || "name",
         CASE WHEN "owner_unit" IS NOT NULL THEN 'unit:' || "owner_unit"::text
              WHEN "owner_account" IS NOT NULL THEN 'user:' || "owner_account"::text
              ELSE 'system:root' END
    FROM "registered_models"
  UNION
  SELECT 'agency/node:' || "node",
         CASE WHEN "owner_account" <> '' THEN 'user:' || "owner_account" ELSE 'system:root' END
    FROM "person_nodes"
  UNION
  SELECT 'agency/node:' || "node", 'unit:' || "unit"::text
    FROM "unit_nodes"
  UNION
  SELECT 'agency/provider:' || "name",
         CASE WHEN "owner_unit" IS NOT NULL THEN 'unit:' || "owner_unit"::text
              WHEN "owner_account" IS NOT NULL THEN 'user:' || "owner_account"::text
              ELSE 'system:root' END
    FROM "custom_providers"
  UNION
  SELECT "object", 'user:' || "owner_account"
    FROM "catalogue_owners"
"#;

// The right each supervisor of a shared pair holds to read the other's memory.
const SHARED: &str = r#"
  SELECT 'agency/memory:' || "second" AS "object", 'agency/supervisor:' || "first" AS "subject"
    FROM "supervisor_memory_shares"
  UNION
  SELECT 'agency/memory:' || "first", 'agency/supervisor:' || "second" FROM "supervisor_memory_shares"
"#;

// The right each open run holds to act for its owner, or of the one run named: the person's object and the run as its
// subject. A run of no account acts for no one.
fn acting(run: Option<i64>) -> String {
  let only = run.map_or_else(String::new, |id| format!(r#" AND "id" = {id}"#));

  format!(
    r#"SELECT 'agency/user:' || "owner_account"::text AS "object", 'agency/run:' || "id"::text AS "subject"
         FROM "runs" WHERE "finished_at" IS NULL AND "owner_account" IS NOT NULL{only}"#
  )
}

// One pass writes at a time, so a write of a run's right and a reconcile never take each other's pair twice.
static ONE_AT_A_TIME: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

/// What this process remembers of the writes and removals not made, by object and subject: a pair whose subject
/// does not exist is not written again, and each reason a pair failed for is said once until it succeeds.
#[derive(Default)]
pub struct Misses(Mutex<BTreeMap<(String, String), Missed>>);

#[derive(Default)]
struct Missed {
  no_subject: bool,
  said: BTreeSet<String>,
}

impl Misses {
  fn held(&self) -> std::sync::MutexGuard<'_, BTreeMap<(String, String), Missed>> {
    self.0.lock().unwrap_or_else(PoisonError::into_inner)
  }

  fn no_subject(&self, pair: &(String, String)) -> bool {
    self.held().get(pair).is_some_and(|missed| missed.no_subject)
  }

  // Keeps why the pair was not taken, and whether that is yet to be said.
  fn missed(&self, pair: &(String, String), why: &Untaken) -> bool {
    let mut held = self.held();
    let missed = held.entry(pair.clone()).or_default();

    missed.no_subject = matches!(why, Untaken::NoSubject(_));
    missed.said.insert(why.to_string())
  }

  fn taken(&self, pair: &(String, String)) {
    self.held().remove(pair);
  }

  // Forgets the pairs of the pass's scope that no row names and agency holds no write of.
  fn keep(&self, scope: Scope, wanted: &BTreeSet<(String, String)>, written: &BTreeSet<(String, String)>) {
    self
      .held()
      .retain(|pair, _| !scope.covers(&pair.1) || wanted.contains(pair) || written.contains(pair));
  }
}

/// The writes one pass sets right: every one, those of the runs, or those of one run.
#[derive(Clone, Copy)]
enum Scope {
  Every,
  Runs,
  Run(i64),
}

impl Scope {
  // The query of the writes agency made within the scope.
  fn kept(self) -> String {
    let every = r#"SELECT "object", "subject" FROM "relation_writes""#;

    match self {
      Self::Every => every.to_owned(),
      Self::Runs => format!(r#"{every} WHERE "subject" LIKE 'agency/run:%'"#),
      Self::Run(run) => format!(r#"{every} WHERE "subject" = 'agency/run:{run}'"#),
    }
  }

  fn covers(self, subject: &str) -> bool {
    match self {
      Self::Every => true,
      Self::Runs => subject.starts_with("agency/run:"),
      Self::Run(run) => subject == format!("agency/run:{run}"),
    }
  }
}

/// What one reconcile changed: the owner relations written and removed.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Reconciled {
  pub written: usize,
  pub removed: usize,
}

/// Sets the account service's relations right against the store: each owned row's owner, each open run's right and
/// each shared pair's rights written where agency has not written it, and each one agency wrote that no row names any
/// longer removed. A relation the service does not answer for is left for the next pass, one whose subject does not
/// exist is not written again by this process; a standalone deployment, where no relation store stands, and one
/// naming no account service are passed over.
pub async fn reconcile(ground: &Ground) -> Result<Reconciled, String> {
  let relations = of(ground);

  if !relations.judges() || !relations.named() {
    return Ok(Reconciled::default());
  }

  let _held = ONE_AT_A_TIME.lock().await;
  let db = &ground.db;
  let mut wanted = pairs(db, OWNED).await?;

  wanted.extend(pairs(db, &acting(None)).await?);
  wanted.extend(pairs(db, SHARED).await?);

  settle(ground, &relations, wanted, Scope::Every).await
}

/// Sets the right of each open run to act for its owner right against the store, on a beat much shorter than the
/// owner relations': written for each run open and taken away for each one that has ended or whose agent moved to
/// another account.
pub async fn reconcile_runs(ground: &Ground) -> Result<Reconciled, String> {
  let relations = of(ground);

  if !relations.judges() || !relations.named() {
    return Ok(Reconciled::default());
  }

  let _held = ONE_AT_A_TIME.lock().await;
  let wanted = pairs(&ground.db, &acting(None)).await?;

  settle(ground, &relations, wanted, Scope::Runs).await
}

/// Sets the right of one run to act for its owner right against the store, as the run is opened or closed: written
/// where the run is open and its agent is an account's, taken away where it has ended. What it cannot write the beat
/// of `reconcile_runs` writes again, so a run is never left without or with a right it should not hold for longer
/// than that beat.
pub async fn settle_run(ground: &Ground, run: i64) {
  let relations = of(ground);

  if !relations.judges() || !relations.named() {
    return;
  }

  let _held = ONE_AT_A_TIME.lock().await;
  let outcome = async {
    let wanted = pairs(&ground.db, &acting(Some(run))).await?;

    settle(ground, &relations, wanted, Scope::Run(run)).await
  }
  .await;

  if let Err(why) = outcome {
    eprintln!("agency: the right of run {run} to act for its owner was not set right: {why}");
  }
}

// Writes each pair wanted that the writes of the scope do not hold, and removes each of those that is no longer
// wanted.
async fn settle(
  ground: &Ground,
  relations: &Relations,
  wanted: BTreeSet<(String, String)>,
  scope: Scope,
) -> Result<Reconciled, String> {
  let db = &ground.db;
  let misses = &ground.relation_misses;
  let written = pairs(db, &scope.kept()).await?;
  let mut done = Reconciled::default();

  misses.keep(scope, &wanted, &written);

  for pair @ (object, subject) in wanted.difference(&written) {
    let Some(tuple) = tuple_of(object, subject) else { continue };

    if misses.no_subject(pair) {
      continue;
    }

    match relations.write(&tuple).await {
      Ok(()) => {
        misses.taken(pair);
        run(
          db,
          r#"INSERT INTO "relation_writes" ("object", "subject", "written_at") VALUES ($1, $2, $3)
             ON CONFLICT DO NOTHING"#,
          vec![object.clone().into(), subject.clone().into(), now_ms().into()],
        )
        .await
        .map_err(|fault| fault.to_string())?;
        done.written += 1;
      }
      Err(why) => {
        if misses.missed(pair, &why) {
          eprintln!("agency: the relation of {object} was not written: {why}");
        }
      }
    }
  }

  for pair @ (object, subject) in written.difference(&wanted) {
    let Some(tuple) = tuple_of(object, subject) else { continue };

    match relations.remove(&tuple).await {
      Ok(()) => {
        misses.taken(pair);
        run(
          db,
          r#"DELETE FROM "relation_writes" WHERE "object" = $1 AND "subject" = $2"#,
          vec![object.clone().into(), subject.clone().into()],
        )
        .await
        .map_err(|fault| fault.to_string())?;
        done.removed += 1;
      }
      Err(why) => {
        if misses.missed(pair, &why) {
          eprintln!("agency: the relation of {object} was not removed: {why}");
        }
      }
    }
  }

  Ok(done)
}

/// The owner relation of each row the store holds, as `reconcile` writes them: a row filed under an account or a unit
/// is theirs, any other the platform's, `system:root`.
pub async fn owned<C: ConnectionTrait>(db: &C) -> Result<Vec<Tuple>, String> {
  Ok(
    pairs(db, OWNED)
      .await?
      .iter()
      .filter_map(|(object, subject)| tuple_of(object, subject))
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

// The tuple of a stored pair: an owner relation of a person, a unit or the platform, the right of a run to act for
// its owner, or of a supervisor to read another's memory; none where its subject is no such.
fn tuple_of(object: &str, subject: &str) -> Option<Tuple> {
  let (subject, relation) = match subject.split_once(':')? {
    ("user", id) => (Subject::User(id.parse().ok()?), Relation::Owner),
    ("unit", id) => (Subject::Unit(id.parse().ok()?), Relation::Owner),
    ("system", "root") => (Subject::System, Relation::Owner),
    ("agency/run", id) => (Subject::Run(id.parse().ok()?), Relation::ActFor),
    ("agency/supervisor", name) => (Subject::Supervisor(name.to_owned()), Relation::Viewer),
    _ => return None,
  };

  Some(Tuple::new(subject, relation, object))
}

/// Whether a person may change or work on an object: `editor` on it, as the account service's relations answer, the
/// one judgement whoever owns it; its rules give a platform administrator every object.
pub async fn may_edit(ground: &Ground, user: i64, object: &str) -> Result<bool, Unanswered> {
  holds(ground, &Tuple::new(Subject::User(user), Relation::Editor, object)).await
}
