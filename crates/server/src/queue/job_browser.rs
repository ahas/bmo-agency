//! The browser mark of one job's send (docs/live-claude-guard.md, 「A job looks at a screen once, and once more
//! after a mend」): which part of the job's plan the send carries out, and how often it has run each browser file
//! and stood each screen up. Whoever hands a send writes it anew, the job guard reads and counts it, and a job
//! with no mark is held to nothing.

use std::collections::BTreeMap;

use sea_orm::{ConnectionTrait, TransactionTrait};
use serde::{Deserialize, Serialize};
use store::{one, run};

use super::settings;
use crate::Refusal;

const PREFIX: &str = "job_browser:";

#[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq, Serialize)]
pub struct BrowserMark {
  /// The part the send carries out and how many the plan holds; none for a send of no part.
  pub part: Option<(u32, u32)>,
  /// How often the send has run each browser file and stood each screen up.
  #[serde(default)]
  pub runs: BTreeMap<String, u32>,
}

impl BrowserMark {
  /// Whether parts still follow this send's, so the screen is not its to look at.
  pub fn middle(&self) -> bool {
    self.part.is_some_and(|(part, parts)| part < parts)
  }

  pub fn run_count(&self, what: &str) -> u32 {
    self.runs.get(what).copied().unwrap_or(0)
  }
}

fn key(job: i64) -> String {
  format!("{PREFIX}{job}")
}

/// A send of the job begins: its part, and nothing run yet.
pub async fn begin(db: &impl ConnectionTrait, job: i64, part: Option<(u32, u32)>) -> Result<(), Refusal> {
  let mark = BrowserMark {
    part,
    runs: BTreeMap::new(),
  };

  settings::set(db, &key(job), &serde_json::to_string(&mark).unwrap_or_default()).await
}

/// The job's mark, or none where no send of it wrote one.
pub async fn read(db: &impl ConnectionTrait, job: i64) -> Result<Option<BrowserMark>, Refusal> {
  Ok(settings::get(db, &key(job)).await?.and_then(|value| serde_json::from_str(&value).ok()))
}

/// One run more of each thing named. The row is locked while it is counted, since the calls of one turn are
/// judged by hooks running side by side.
pub async fn count<C: ConnectionTrait + TransactionTrait>(
  db: &C,
  job: i64,
  ran: &[String],
) -> Result<(), Refusal> {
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

  if let Some(mut mark) = mark {
    for what in ran {
      *mark.runs.entry(what.clone()).or_default() += 1;
    }

    run(
      &held,
      r#"UPDATE "settings" SET "value" = $2 WHERE "key" = $1"#,
      vec![key(job).into(), serde_json::to_string(&mark).unwrap_or_default().into()],
    )
    .await?;
  }

  held.commit().await?;

  Ok(())
}

/// The job's mark gone, once the job has ended.
pub async fn forget(db: &impl ConnectionTrait, job: i64) -> Result<(), Refusal> {
  settings::forget(db, &key(job)).await
}
