//! A reset the owner asked of a checkout's sessions (docs/session-resets.md, 「Who holds a session」): every
//! session kept at its folder handed over, so the next run there opens a new one. The ask is kept under the
//! checkout's name and a run is seated under its agent's, so the two meet at the folder. It is carried out once
//! asked where no job is at work in the checkout, and otherwise by the next run that takes a kept session at the
//! folder once no job begun before the ask is at work there.

use sea_orm::ConnectionTrait;
use store::{all, one, run};

use crate::places::Ground;
use crate::queue::holds::job_at_work_from_before;
use crate::queue::paths::resolve;
use crate::worker_session::records::checkout_path;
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

  let path = checkout_path(db, worker).await?;

  settle(db, worker, path.as_deref()).await
}

/// The waiting resets of the checkout whose folder `path` is, carried out ahead of a run taking a kept session
/// there, unless a job begun before its ask is still at work in the checkout. Answers whether one was.
pub async fn carry_out_at_path(db: &impl ConnectionTrait, path: &str) -> Result<bool, Refusal> {
  // An ask names a checkout; the run names its folder.
  let waiting = all(
    db,
    r#"SELECT "agent", MAX("asked_at") AS "asked_at" FROM "session_resets"
       WHERE "chat_id" IS NULL AND "done_at" IS NULL
         AND "agent" NOT IN (SELECT "name" FROM "supervisors")
       GROUP BY "agent""#,
    vec![],
  )
  .await?;
  let taken_at = resolve(path);
  let mut carried = false;

  for row in waiting {
    let checkout: String = row.try_get("", "agent")?;
    let asked_at: i64 = row.try_get("", "asked_at")?;
    let Some(folder) = checkout_path(db, &checkout).await? else { continue };

    if resolve(&folder) != taken_at {
      continue;
    }

    // The ask is kept in seconds and a job's start in milliseconds: a job begun within the ask's second is
    // read as begun before it, so the ask waits for it.
    if job_at_work_from_before(db, &checkout, (asked_at + 1) * 1000).await? {
      continue;
    }

    // The folder as the run writes it, where the repository row spells it otherwise.
    if folder != path {
      crate::apart_sessions::hand_over_path(db, path).await?;
    }
    carried |= settle(db, &checkout, Some(&folder)).await?;
  }

  Ok(carried)
}

// Every session kept at the checkout's folder handed over and its waiting asks settled; answers whether one was.
async fn settle(db: &impl ConnectionTrait, checkout: &str, folder: Option<&str>) -> Result<bool, Refusal> {
  if let Some(folder) = folder {
    crate::apart_sessions::hand_over_path(db, folder).await?;
  }

  let settled = run(
    db,
    r#"UPDATE "session_resets" SET "done_at" = $1 WHERE "agent" = $2 AND "chat_id" IS NULL AND "done_at" IS NULL"#,
    vec![(now_ms() / 1000).into(), checkout.into()],
  )
  .await?;

  Ok(settled > 0)
}
