//! What agency itself reads of the jobs, one named read each: a run's job, an agent's, a checkout's, and the
//! conditions its line lays on the jobs' rows. The jobs are the pipeline's to write; only a
//! repository's rename, inside its own transaction, and a stop from a shell no server answers are written here.

use sea_orm::{ConnectionTrait, DatabaseConnection, QueryResult};
use store::{Fault, all, one};

use crate::Refusal;

/// The send the review asks for once its examination reached the close: the job runs its own close, and the
/// permission the review wrote for the commit it passed is what lets it merge
/// (docs/job-review.md, 「The close's send」).
pub const CLOSE: &str = "close";

/// The send that asks a job for its final report, past every stage of its plan.
const FINAL: &str = "final";

// The states a job is at work or under review in, as the rest of agency reads "at work".
pub const LIVE: &str = "('starting', 'running', 'reviewing')";

/// The name a job stands for: its orderer where its row names one, else its holder, which is what a job launched
/// for no named orderer stands on (docs/agent-control.md, 「Words for a running job」).
pub const ORDERER_SQL: &str = r#"COALESCE(NULLIF(j."ordered_by", ''), j."holder_name")"#;

/// The states a job takes words in: from its launch to its end.
pub const RUNNING: [&str; 3] = ["starting", "running", "reviewing"];

/// The condition a slot request answers where it holds its agent's seat at work: no job owns it whose review is
/// parked or whose item's commit merged, a job's request being owned by `JOB_OWNER` and the job's id; a job holds
/// its agent through every other send and wait but a wait for a road or a supply, where it gives its request back
/// (docs/role-agents.md, 「When an agent is busy」). Laid into every
/// reading of the requests that tells a busy agent or a role's cap.
pub const AT_WORK: &str = r#"NOT EXISTS (SELECT 1 FROM "jobs" AS "held"
       WHERE ("held"."close_merged" OR ("held"."state" = 'reviewing' AND "held"."review_parked"))
         AND "role_slot_requests"."owner" = 'job-' || "held"."id")"#;

/// The condition a slot request answers where its run's send is on the model: no job owns it that stands resting
/// or under review, whether its item's commit merged or not. Laid into every reading of the
/// requests that counts a registration's most runs at once.
pub const ON_MODEL: &str = r#"NOT EXISTS (SELECT 1 FROM "jobs" AS "held"
       WHERE ("held"."resting" OR "held"."state" = 'reviewing')
         AND "role_slot_requests"."owner" = 'job-' || "held"."id")"#;

/// The item a job works; none where the job is unknown or names no item.
pub async fn item_of(db: &DatabaseConnection, job: i64) -> Result<Option<i64>, Refusal> {
  let row = one(db, r#"SELECT "item_id" FROM "jobs" WHERE "id" = $1"#, vec![job.into()]).await?;

  Ok(match row {
    Some(row) => row.try_get::<Option<i64>>("", "item_id")?,
    None => None,
  })
}

/// The stage of the item's work order a job's next send works, as its row stands (docs/run-records.md, 「The
/// run ledger」): the stage under way, which every send the review asks for keeps, the rework, the answer to a
/// question, the correction's work and the close's send among them; the final report's send stands past every
/// stage and works the plan's last one, or its one where the item holds no plan of steps. None where the row
/// stands at no stage and no final report, which no send going out does.
pub async fn stage_worked(db: &DatabaseConnection, id: i64) -> Result<Option<i64>, String> {
  let fault =
    |why: &dyn std::fmt::Display| format!("job {id}: where its review stands could not be read: {why}");
  let Some(row) = one(
    db,
    r#"SELECT "review_stage" AS "stage", "review_step" AS "step", "review_stages" AS "stages"
         FROM "jobs" WHERE "id" = $1"#,
    vec![id.into()],
  )
  .await
  .map_err(|why| fault(&why.detail))?
  else {
    return Ok(None);
  };

  match row.try_get::<Option<i64>>("", "stage").map_err(|why| fault(&why))? {
    Some(stage) => Ok(Some(stage)),
    None
      if row.try_get::<Option<String>>("", "step").map_err(|why| fault(&why))?.as_deref()
        == Some(FINAL) =>
    {
      let stages: Vec<String> =
        kept(row.try_get::<Option<String>>("", "stages").map_err(|why| fault(&why))?, "review_stages")
          .map_err(|why| format!("job {id}: {why}"))?;

      Ok(Some(i64::try_from(stages.len()).unwrap_or_default().max(1)))
    }
    None => Ok(None),
  }
}

/// What a column keeps as JSON, empty where it keeps nothing; text that cannot be read is an error naming the
/// column.
pub fn kept<T: serde::de::DeserializeOwned + Default>(
  text: Option<String>,
  column: &str,
) -> Result<T, String> {
  match text {
    Some(text) => {
      serde_json::from_str(&text).map_err(|why| format!("its {column} could not be read: {why}"))
    }
    None => Ok(T::default()),
  }
}

/// Where a job stands: `starting`, `running`, `reviewing` or how it ended; none where the job is unknown.
pub async fn state_of(db: &DatabaseConnection, job: i64) -> Result<Option<String>, Refusal> {
  let row = one(db, r#"SELECT "state" FROM "jobs" WHERE "id" = $1"#, vec![job.into()]).await?;

  Ok(row.and_then(|row| row.try_get::<String>("", "state").ok()))
}

/// The programs' sessions of the jobs at work or under review: every one the job's runs named and the one its
/// review holds to continue.
pub async fn live_sessions<C: ConnectionTrait>(db: &C) -> Result<Vec<String>, Fault> {
  all(
    db,
    &format!(
      r#"SELECT "run_liveness"."session" AS "session" FROM "run_liveness" JOIN "jobs"
           ON "run_liveness"."run" IN ('job-' || "jobs"."id", "jobs"."run_name")
         WHERE "jobs"."state" IN {LIVE}
         UNION
         SELECT "review_session"::jsonb ->> 'session' FROM "jobs" WHERE "state" IN {LIVE}"#
    ),
    vec![],
  )
  .await?
  .iter()
  .filter_map(|row| row.try_get::<Option<String>>("", "session").map_err(Fault::from).transpose())
  .collect()
}

/// The session a job's sends go on, as its row names it; none where it names none.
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

/// A job's slot request as the seat of its run is read off it: the role it asks, the path it names, the job's
/// checkout, the seat it was let in on and whether it stands active.
pub struct SeatRequest {
  pub role: String,
  pub path: String,
  pub checkout: String,
  pub seat: Option<String>,
  pub active: bool,
}

/// Every slot request of a job's that names a path and stands active, or whose job is at work or under review,
/// newest first.
pub async fn seat_requests<C: ConnectionTrait>(db: &C) -> Result<Vec<SeatRequest>, Fault> {
  all(
    db,
    &format!(
      r#"SELECT "held"."role", "held"."path", "held"."seat", "held"."state", "jobs"."worker_name"
         FROM "role_slot_requests" AS "held" JOIN "jobs" ON "held"."owner" = 'job-' || "jobs"."id"
         WHERE "held"."path" IS NOT NULL AND ("held"."state" = 'active' OR "jobs"."state" IN {LIVE})
         ORDER BY "held"."sequence" DESC"#
    ),
    vec![],
  )
  .await?
  .iter()
  .map(|row| {
    Ok(SeatRequest {
      role: row.try_get("", "role")?,
      path: row.try_get("", "path")?,
      checkout: row.try_get("", "worker_name")?,
      seat: row.try_get("", "seat")?,
      active: row.try_get::<String>("", "state")? == "active",
    })
  })
  .collect()
}

/// Every job an agent carries now, or every agent's where none is named, oldest first: at work, or under review and
/// not parked, its close not merged, and not waiting for a road or a supply, which hold no seat: `id`, `item_id`,
/// `item_agent`.
pub async fn carried_by<C: ConnectionTrait>(
  db: &C,
  agent: Option<String>,
) -> Result<Vec<QueryResult>, Fault> {
  let road = crate::job_hold::ROAD;
  let supply = crate::job_hold::SUPPLY;

  all(
    db,
    &format!(
      r#"SELECT "id", "item_id", "item_agent" FROM "jobs"
         WHERE "item_agent" IS NOT NULL AND "item_agent" <> '' AND NOT "close_merged"
           AND ("state" IN ('starting', 'running') OR ("state" = 'reviewing' AND NOT "review_parked"))
           AND "held_kind" IS DISTINCT FROM '{road}' AND "held_kind" IS DISTINCT FROM '{supply}'
           AND ($1::text IS NULL OR "item_agent" = $1)
         ORDER BY "id""#
    ),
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

/// What a job a session worked in is named by: its run, its item, and the agent the item names.
pub struct Named {
  pub run: String,
  pub item: i64,
  pub agent: Option<String>,
}

/// The job a session id names, for its name alone: one that runs before one that has ended, the newest first.
pub async fn named_by_session(db: &DatabaseConnection, session: &str) -> Result<Option<Named>, Fault> {
  let row = store::one(
    db,
    r#"SELECT COALESCE(j."run_name", 'job-' || j."id") AS "run", j."item_id", j."item_agent" FROM "jobs" j
       WHERE j."session_id" = $1
          OR EXISTS (SELECT 1 FROM "job_sessions" s WHERE s."session_id" = $1 AND s."job_id" = j."id")
       ORDER BY j."state" IN ('starting', 'running', 'reviewing') DESC, j."id" DESC LIMIT 1"#,
    vec![session.into()],
  )
  .await?;

  row
    .map(|row| {
      Ok(Named {
        run: row.try_get("", "run")?,
        item: row.try_get("", "item_id")?,
        agent: row.try_get("", "item_agent")?,
      })
    })
    .transpose()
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
