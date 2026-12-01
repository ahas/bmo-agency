//! A reset the owner asked of a worker's sessions (docs/session-resets.md), carried out where no job of
//! its runs: every session kept at its checkout handed over, so the next run there opens a new one.

use store::{one, run};

use crate::places::Ground;
use crate::{Refusal, now_ms};

/// The worker's sessions let go of where a reset waits for them: every session kept at its checkout,
/// whatever its role, provider and model. Answers whether one waited.
pub async fn carry_out_worker_reset(ground: &Ground, worker: &str) -> Result<bool, Refusal> {
  let db = &ground.db;
  let waiting = one(
    db,
    r#"SELECT "id" FROM "session_resets" WHERE "agent" = $1 AND "chat_id" IS NULL AND "done_at" IS NULL ORDER BY "id" LIMIT 1"#,
    vec![worker.into()],
  )
  .await?;

  if waiting.is_none() {
    return Ok(false);
  }

  if let Some(path) = crate::worker_session::records::checkout_path(db, worker).await? {
    crate::apart_sessions::hand_over_path(db, &path).await?;
  }
  let settled = run(
    db,
    r#"UPDATE "session_resets" SET "done_at" = $1 WHERE "agent" = $2 AND "chat_id" IS NULL AND "done_at" IS NULL"#,
    vec![(now_ms() / 1000).into(), worker.into()],
  )
  .await?;

  Ok(settled > 0)
}
