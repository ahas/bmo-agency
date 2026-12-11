//! What the rest of agency reads of a job's row, each read written once. The jobs table is the job pipeline's own;
//! a module outside the pipeline asks it here rather than writing its own SQL over the table, so the reads the
//! pipeline owes the rest of agency stand in one place.

use sea_orm::{ConnectionTrait, DatabaseConnection, QueryResult};
use store::{Fault, all, one};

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

// The states a job is at work or under review in, as the rest of agency reads "at work".
const LIVE: &str = "('starting', 'running', 'reviewing')";

/// Every job at work or under review in a checkout, newest first: `id`, `worker_name`, `room_id`.
pub async fn live_in_checkout(db: &DatabaseConnection, checkout: &str) -> Result<Vec<QueryResult>, Fault> {
  all(
    db,
    &format!(r#"SELECT "id", "worker_name", "room_id" FROM "jobs" WHERE "worker_name" = $1 AND "state" IN {LIVE} ORDER BY "id" DESC"#),
    vec![checkout.into()],
  )
  .await
}

/// The latest job whose turns went on a session: `id`, `worker_name`, `session_id`, `room_id`.
pub async fn latest_of_session(
  db: &DatabaseConnection,
  session: &str,
) -> Result<Option<QueryResult>, Fault> {
  one(
    db,
    r#"SELECT "id", "worker_name", "session_id", "room_id" FROM "jobs"
       WHERE "session_id" = $1 ORDER BY "id" DESC LIMIT 1"#,
    vec![session.into()],
  )
  .await
}

/// Every job an agent carries now, or every agent's where none is named, oldest first: at work, or under review and
/// not parked, its close not merged: `id`, `item_id`, `item_agent`.
pub async fn carried_by<C: ConnectionTrait>(
  db: &C,
  agent: Option<String>,
) -> Result<Vec<QueryResult>, Fault> {
  all(
    db,
    r#"SELECT "id", "item_id", "item_agent" FROM "jobs"
       WHERE "item_agent" IS NOT NULL AND "item_agent" <> '' AND NOT "close_merged"
         AND ("state" IN ('starting', 'running') OR ("state" = 'reviewing' AND NOT "review_parked"))
         AND ($1::text IS NULL OR "item_agent" = $1)
       ORDER BY "id""#,
    vec![agent.into()],
  )
  .await
}

/// The latest job at work or under review in a checkout: `id`, `item_id`, `role`.
pub async fn latest_live_in_checkout(
  db: &DatabaseConnection,
  checkout: &str,
) -> Result<Vec<QueryResult>, Fault> {
  all(
    db,
    &format!(r#"SELECT "id", "item_id", "role" FROM "jobs" WHERE "worker_name" = $1 AND "state" IN {LIVE} ORDER BY "id" DESC LIMIT 1"#),
    vec![checkout.into()],
  )
  .await
}

/// An item's latest twenty jobs, newest first: `id`, `state`, `worker_name`, `review_stage`, `review_stages`.
pub async fn latest_of_item(db: &DatabaseConnection, item: i64) -> Result<Vec<QueryResult>, Fault> {
  all(
    db,
    r#"SELECT "id", "state", "worker_name", "review_stage", "review_stages" FROM "jobs" WHERE "item_id" = $1
         ORDER BY "id" DESC LIMIT 20"#,
    vec![item.into()],
  )
  .await
}

/// The items jobs hold: every one a job is at work on or under review for, and every one an ended job kept its lease
/// of: `item_id`.
pub async fn items_held(db: &DatabaseConnection) -> Result<Vec<QueryResult>, Fault> {
  all(
    db,
    &format!(
      r#"SELECT DISTINCT "item_id" FROM "jobs" WHERE "item_id" > 0
         AND ("state" IN {LIVE} OR ("state" = 'ended' AND "lease_kept"))"#
    ),
    vec![],
  )
  .await
}

/// Every job starting or running, the oldest start first: `id`, `item_id`, `worker_name`, `state`, `started_at`,
/// `run_name`.
pub async fn starting_or_running(db: &DatabaseConnection) -> Result<Vec<QueryResult>, Fault> {
  all(
    db,
    r#"SELECT "id", "item_id", "worker_name", "state", "started_at", "run_name" FROM "jobs"
       WHERE "state" IN ('starting', 'running') ORDER BY "started_at""#,
    vec![],
  )
  .await
}

/// Whether a job is at work on an item or under review for it, or ended on it since `since`.
pub async fn holds_item(db: &DatabaseConnection, item: i64, since: i64) -> Result<bool, Fault> {
  let row = one(
    db,
    &format!(
      r#"SELECT 1 AS "held" FROM "jobs" WHERE "item_id" = $1
         AND ("state" IN {LIVE} OR "ended_at" >= $2) LIMIT 1"#
    ),
    vec![item.into(), since.into()],
  )
  .await?;

  Ok(row.is_some())
}

/// Every job at work or under review, with its item and the agent the item names: `item_id`, `item_agent`.
pub async fn live_items(db: &DatabaseConnection) -> Result<Vec<QueryResult>, Fault> {
  all(
    db,
    &format!(r#"SELECT "item_id", "item_agent" FROM "jobs" WHERE "state" IN {LIVE}"#),
    vec![],
  )
  .await
}

/// Every running job marked as holding the machine's turn and naming its agent, oldest first: `id`, `item_id`,
/// `item_agent`, `run_name`.
pub async fn resting_in_machine_turn(db: &DatabaseConnection) -> Result<Vec<QueryResult>, Fault> {
  all(
    db,
    r#"SELECT "id", "item_id", "item_agent", "run_name" FROM "jobs"
         WHERE "machine_turn" AND "state" = 'running'
           AND "item_agent" IS NOT NULL AND "item_agent" <> ''
         ORDER BY "id""#,
    vec![],
  )
  .await
}

/// Whether a job went out for an agent since `since`.
pub async fn went_out_for(db: &DatabaseConnection, agent: &str, since: i64) -> Result<bool, Fault> {
  let row = one(
    db,
    r#"SELECT 1 AS "one" FROM "jobs" WHERE "item_agent" = $1 AND "started_at" >= $2 LIMIT 1"#,
    vec![agent.into(), since.into()],
  )
  .await?;

  Ok(row.is_some())
}

/// Every job at work or under review but an item's own, oldest first: `id`, `item_agent`, `state`, `worker_name`,
/// `machine_turn`, `run_name`.
pub async fn live_beside(db: &DatabaseConnection, item: i64) -> Result<Vec<QueryResult>, Fault> {
  all(
    db,
    &format!(
      r#"SELECT "id", "item_agent", "state", "worker_name", "machine_turn", "run_name" FROM "jobs"
       WHERE "state" IN {LIVE} AND "item_id" <> $1
       ORDER BY "id""#
    ),
    vec![item.into()],
  )
  .await
}

/// Whether an agent carries a job at work or under review now.
pub async fn agent_at_work(db: &DatabaseConnection, agent: &str) -> Result<bool, Fault> {
  let row = one(
    db,
    &format!(r#"SELECT count(*) AS "n" FROM "jobs" WHERE "item_agent" = $1 AND "state" IN {LIVE}"#),
    vec![agent.into()],
  )
  .await?;

  Ok(row.is_some_and(|row| row.try_get::<i64>("", "n").unwrap_or_default() > 0))
}

/// Whether every job of an item has ended, one of them since `since`.
pub async fn item_jobs_ended(db: &DatabaseConnection, item: i64, since: i64) -> Result<bool, Fault> {
  let row = one(
    db,
    r#"SELECT
         count(*) FILTER (WHERE "state" NOT IN ('ended', 'stopped')) AS "open",
         count(*) FILTER (WHERE "state" IN ('ended', 'stopped') AND "ended_at" >= $2) AS "closed"
       FROM "jobs" WHERE "item_id" = $1"#,
    vec![item.into(), since.into()],
  )
  .await?;

  Ok(row.is_some_and(|row| {
    row.try_get::<i64>("", "open").unwrap_or(1) == 0
      && row.try_get::<i64>("", "closed").unwrap_or_default() > 0
  }))
}

/// The jobs of an agent, or every agent's where none is named: those ended since `since` where it is named, else those
/// at work or under review: `worker_name`, `item_agent`.
pub async fn of_agent(
  db: &DatabaseConnection,
  since: Option<i64>,
  agent: Option<&str>,
) -> Result<Vec<QueryResult>, Fault> {
  let lived = match since {
    Some(_) => r#""ended_at" >= $1"#.to_owned(),
    None => format!(r#""state" IN {LIVE}"#),
  };

  all(
    db,
    &format!(
      r#"SELECT "worker_name", "item_agent" FROM "jobs"
         WHERE {lived} AND (COALESCE($2, '') = '' OR "item_agent" = $2)"#
    ),
    vec![since.unwrap_or_default().into(), agent.unwrap_or_default().to_owned().into()],
  )
  .await
}

/// The jobs at work or under review on any of `items`, a JSON array of their ids, oldest first, with what the review
/// stands on: `id`, `item_id`, `state`, the review's stages, stage, waits, hold, question, check, turn and since,
/// `run_name`, `item_agent`, and `orderer`, the supervisor who ordered it, else its holder.
pub async fn live_of_items(db: &DatabaseConnection, items: &str) -> Result<Vec<QueryResult>, Fault> {
  all(
    db,
    &format!(
      r#"SELECT "id", "item_id", "state", "review_stages", "review_stage", "review_waits", "held_for", "held_kind",
              "held_of", "wait_since", "run_name", "item_agent", "review_parked", "review_question",
              "review_check", "review_turn", "review_since",
              COALESCE(NULLIF("ordered_by", ''), "holder_name") AS "orderer"
       FROM "jobs"
       WHERE "state" IN {LIVE}
         AND "item_id" IN (SELECT jsonb_array_elements($1::jsonb)::bigint)
       ORDER BY "id""#
    ),
    vec![items.into()],
  )
  .await
}

/// How the latest ended job of each of `items`, a JSON array of their ids, ended: `item_id`, `state`.
pub async fn last_ended_of_items(db: &DatabaseConnection, items: &str) -> Result<Vec<QueryResult>, Fault> {
  all(
    db,
    &format!(
      r#"SELECT DISTINCT ON ("item_id") "item_id", "state"
       FROM "jobs"
       WHERE "state" NOT IN {LIVE}
         AND "item_id" IN (SELECT jsonb_array_elements($1::jsonb)::bigint)
       ORDER BY "item_id", "ended_at" DESC NULLS LAST, "id" DESC"#
    ),
    vec![items.into()],
  )
  .await
}
