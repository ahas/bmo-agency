//! What other parts of agency read back out of the agent log by a job: the run log writes these rows, so it answers
//! for what they hold.

use sea_orm::DatabaseConnection;
use store::{Fault, all, one};

/// One note of a job's log: its line's id, when it was written and its text.
pub struct Note {
  pub id: i64,
  pub at: i64,
  pub text: String,
}

/// A job's latest note opening with `prefix`.
pub async fn latest_note(db: &DatabaseConnection, job: i64, prefix: &str) -> Result<Option<Note>, Fault> {
  let row = one(
    db,
    r#"SELECT "id", "at", "text" FROM "agent_log"
       WHERE "job_id" = $1 AND "kind" = 'note' AND starts_with("text", $2) ORDER BY "id" DESC LIMIT 1"#,
    vec![job.into(), prefix.to_owned().into()],
  )
  .await?;

  Ok(row.and_then(|row| {
    Some(Note {
      id: row.try_get("", "id").ok()?,
      at: row.try_get("", "at").unwrap_or_default(),
      text: row.try_get("", "text").ok()?,
    })
  }))
}

/// Whether a job's session said or did anything after the line `after`: words, a tool call or its answer.
pub async fn went_on_after(db: &DatabaseConnection, job: i64, after: i64) -> Result<bool, Fault> {
  let row = one(
    db,
    r#"SELECT 1 AS "found" FROM "agent_log"
       WHERE "job_id" = $1 AND "id" > $2 AND "kind" IN ('text', 'tool', 'tool-result') LIMIT 1"#,
    vec![job.into(), after.into()],
  )
  .await?;

  Ok(row.is_some())
}

/// A job's latest `count` lines of words its session said, newest first, empty ones left out.
pub async fn latest_words(db: &DatabaseConnection, job: i64, count: i64) -> Result<Vec<String>, Fault> {
  let rows = all(
    db,
    r#"SELECT "text" FROM "agent_log"
       WHERE "job_id" = $1 AND "kind" = 'text' AND "text" <> '' ORDER BY "id" DESC LIMIT $2"#,
    vec![job.into(), count.into()],
  )
  .await?;

  Ok(rows.iter().filter_map(|row| row.try_get::<String>("", "text").ok()).collect())
}
