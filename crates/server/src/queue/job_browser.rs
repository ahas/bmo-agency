//! The browser mark of one job's send (docs/live-claude-guard.md, 「A job looks at a screen once, and once more
//! after a mend」): which part of the job's plan the send carries out, and how often it has run each browser file
//! and stood each screen up. Whoever hands a send writes it anew, the job guard reads and counts it, and a job
//! with no mark is held to nothing.

use std::collections::BTreeMap;

use sea_orm::{ConnectionTrait, TransactionTrait};
use store::{one, run};

pub use command_reading::browser::{BrowserMark, Counts, GivenBack};

use super::settings;
use crate::Refusal;

const PREFIX: &str = "job_browser:";

fn key(job: i64) -> String {
  format!("{PREFIX}{job}")
}

/// A send of the job begins: its part, and nothing run yet.
pub async fn begin(db: &impl ConnectionTrait, job: i64, part: Option<(u32, u32)>) -> Result<(), Refusal> {
  let mark = BrowserMark {
    part,
    ..BrowserMark::default()
  };

  settings::set(db, &key(job), &serde_json::to_string(&mark).unwrap_or_default()).await
}

/// The job's mark, or none where no send of it wrote one.
pub async fn read(db: &impl ConnectionTrait, job: i64) -> Result<Option<BrowserMark>, Refusal> {
  Ok(settings::get(db, &key(job)).await?.and_then(|value| serde_json::from_str(&value).ok()))
}

/// One run more of each thing named, unless one of them is past `limit` once `back` is given back: that one is
/// answered and nothing is counted. The row is locked while it is judged and counted, since the calls of one
/// turn are judged by hooks running side by side.
pub async fn take<C: ConnectionTrait + TransactionTrait>(
  db: &C,
  job: i64,
  call: Option<&str>,
  ran: &[String],
  back: &GivenBack,
  limit: u32,
) -> Result<Option<String>, Refusal> {
  let held = db.begin().await?;
  let row = one(
    &held,
    r#"SELECT "value" FROM "settings" WHERE "key" = $1 FOR UPDATE"#,
    vec![key(job).into()],
  )
  .await?;
  let mark = row
    .map(|row| row.try_get::<String>("", "value"))
    .transpose()?
    .and_then(|value| serde_json::from_str::<BrowserMark>(&value).ok());
  let mut past = None;

  if let Some(mut mark) = mark {
    past = mark.take(call, ran, back, limit);

    if past.is_none() {
      run(
        &held,
        r#"UPDATE "settings" SET "value" = $2 WHERE "key" = $1"#,
        vec![key(job).into(), serde_json::to_string(&mark).unwrap_or_default().into()],
      )
      .await?;
    }
  }

  held.commit().await?;

  Ok(past)
}

/// The job's mark gone, once the job has ended.
pub async fn forget(db: &impl ConnectionTrait, job: i64) -> Result<(), Refusal> {
  settings::forget(db, &key(job)).await
}
