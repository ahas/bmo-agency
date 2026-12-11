//! What the rest of agency reads of a job's row, each read written once. The jobs table is the job pipeline's own;
//! a module outside the pipeline asks it here rather than writing its own SQL over the table, so the reads the
//! pipeline owes the rest of agency stand in one place.

use sea_orm::DatabaseConnection;
use store::one;

use crate::Refusal;

/// The item a job works; none where the job is unknown or names no item.
pub async fn item_of(db: &DatabaseConnection, job: i64) -> Result<Option<i64>, Refusal> {
  let row = one(db, r#"SELECT "item_id" FROM "jobs" WHERE "id" = $1"#, vec![job.into()]).await?;

  Ok(match row {
    Some(row) => row.try_get::<Option<i64>>("", "item_id")?,
    None => None,
  })
}

/// Where a job stands: `starting`, `running`, `reviewing` or how it ended; none where the job is unknown.
pub async fn state_of(db: &DatabaseConnection, job: i64) -> Result<Option<String>, Refusal> {
  let row = one(db, r#"SELECT "state" FROM "jobs" WHERE "id" = $1"#, vec![job.into()]).await?;

  Ok(row.and_then(|row| row.try_get::<String>("", "state").ok()))
}

/// The session a job's turns go on, as its row names it; none where it names none.
pub async fn session_of(db: &DatabaseConnection, job: i64) -> Result<Option<String>, Refusal> {
  let row = one(db, r#"SELECT "session_id" FROM "jobs" WHERE "id" = $1"#, vec![job.into()]).await?;

  Ok(row.and_then(|row| row.try_get::<Option<String>>("", "session_id").ok().flatten()))
}

/// The agent a job's item names to do the work; none where it names none.
pub async fn agent_of(db: &DatabaseConnection, job: i64) -> Result<Option<String>, Refusal> {
  let row = one(db, r#"SELECT "item_agent" FROM "jobs" WHERE "id" = $1"#, vec![job.into()]).await?;

  Ok(row.and_then(|row| row.try_get::<Option<String>>("", "item_agent").ok().flatten()))
}

/// The latest job a run was opened for, however it stands now.
pub struct InRun {
  pub id: i64,
  pub state: String,
  pub checkout: String,
}

/// The latest job opened under a run's name; none where no job was.
pub async fn latest_in_run(db: &DatabaseConnection, run: &str) -> Result<Option<InRun>, Refusal> {
  let row = one(
    db,
    r#"SELECT "id", "state", "worker_name" FROM "jobs" WHERE "run_name" = $1 ORDER BY "id" DESC LIMIT 1"#,
    vec![run.into()],
  )
  .await?;
  let Some(row) = row else { return Ok(None) };

  Ok(Some(InRun {
    id: row.try_get("", "id")?,
    state: row.try_get("", "state")?,
    checkout: row.try_get("", "worker_name")?,
  }))
}

/// A job that ended in a loop, kept as why it ended.
pub async fn ended_by_loop(db: &DatabaseConnection, job: i64) -> Result<u64, store::Fault> {
  store::run(db, r#"UPDATE "jobs" SET "end_cause" = 'loop' WHERE "id" = $1"#, vec![job.into()]).await
}

/// A job asked to end by hand, standing `stopped` as of `at` where it was still starting or running.
pub async fn stopped_by_hand(db: &DatabaseConnection, job: i64, at: i64) -> Result<u64, store::Fault> {
  store::run(
    db,
    r#"UPDATE "jobs" SET "state" = 'stopped', "outcome" = COALESCE("outcome", 'stopped'), "ended_at" = $1
       WHERE "id" = $2 AND "state" IN ('starting', 'running')"#,
    vec![at.into(), job.into()],
  )
  .await
}

/// Whether a job's run holds the machine's turn now, as the machine watch read it.
pub async fn in_machine_turn(
  db: &DatabaseConnection,
  job: i64,
  in_turn: bool,
) -> Result<u64, store::Fault> {
  store::run(
    db,
    r#"UPDATE "jobs" SET "machine_turn" = $2 WHERE "id" = $1"#,
    vec![job.into(), in_turn.into()],
  )
  .await
}

/// Whether a job's close merged its commit, as the machine watch read it.
pub async fn close_merged(db: &DatabaseConnection, job: i64, merged: bool) -> Result<u64, store::Fault> {
  store::run(
    db,
    r#"UPDATE "jobs" SET "close_merged" = $2 WHERE "id" = $1"#,
    vec![job.into(), merged.into()],
  )
  .await
}

/// A repository renamed where jobs name it among their repositories: `listed` matches its old name as the
/// list writes it, and `to` is the new one. Inside the rename's own transaction.
pub async fn repository_renamed<C: sea_orm::ConnectionTrait>(
  writing: &C,
  listed: &str,
  to: &str,
) -> Result<u64, store::Fault> {
  store::run(
    writing,
    r#"UPDATE "jobs" SET "named_repositories" = regexp_replace("named_repositories", $1, '\1' || $2 || '\2', 'g')
       WHERE "named_repositories" ~ $1"#,
    vec![listed.into(), to.into()],
  )
  .await
}
