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
