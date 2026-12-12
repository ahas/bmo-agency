//! What holds a checkout now (docs/api.md, 「assignments and jobs」): an assignment `held` or `running`, or a
//! job in it, at work or under review. `POST /assignments`, a job's borrowing and the queue's notices read a
//! checkout as free by this one reading, and the assignments whose hold has ended are released before any of
//! them reads it. Its half of jobs at work is what a checkout's dev server and the running workers are read by.

use sea_orm::{ConnectionTrait, DatabaseConnection};
use store::{all, one, run};

use policy::workers::WORKERS;

use crate::Refusal;
use crate::control::Refused;
use crate::now_ms;
use crate::places::{job_trees, loan_branch};
use crate::queue::workers::{Worker, workers};

/// What opens the holder's name of an assignment a job took for itself, the job's number after it: a checkout it
/// borrowed from another repository.
pub const JOB_HOLDER: &str = "job:";

// The checkouts a job is at work in, one row a job: starting, running, or under review with its checkout kept,
// through every stage and round and the pauses between their turns. A macro, so the holding reading below is
// put together from it at compile time.
macro_rules! at_work {
  () => {
    concat!(r#"SELECT "worker_name" FROM "jobs" WHERE "#, at_work_state!())
  };
}

// The state a job's row holds while the job is at work, a condition on that row alone.
macro_rules! at_work_state {
  () => {
    r#"("state" IN ('starting', 'running') OR ("state" = 'reviewing' AND NOT "review_parked"))"#
  };
}

const AT_WORK: &str = at_work!();

// The checkouts held now, one row a hold: every assignment held or running, and every job at work or under review,
// paused or not, since a job keeps its own checkout through every round of its review (docs/worker-slots.md, 「A
// support checkout after its job」).
const HOLDING: &str = concat!(
  r#"SELECT "worker_name" FROM "assignments" WHERE "state" IN ('held', 'running') UNION ALL "#,
  r#"SELECT "worker_name" FROM "jobs" WHERE "state" IN ('starting', 'running', 'reviewing')"#
);

/// The assignments whose hold has ended, released: a running one whose job has ended, one lent to a job that gave
/// its checkout up, given back, and a held one a newer assignment of the same item follows, since an item is held on one checkout
/// at a time. No clock lets any other hold go.
pub async fn release_ended(db: &DatabaseConnection) -> Result<(), Refusal> {
  let now = now_ms();
  run(
    db,
    r#"UPDATE "assignments" a SET "state" = 'released', "changed_at" = $1
       WHERE a."state" = 'running'
         AND EXISTS (SELECT 1 FROM "jobs" j WHERE j."assignment_id" = a."id")
         AND NOT EXISTS (SELECT 1 FROM "jobs" j
               WHERE j."assignment_id" = a."id"
                 AND (j."state" IN ('starting', 'running') OR (j."state" = 'reviewing' AND NOT j."review_parked")))"#,
    vec![now.into()],
  )
  .await?;
  // A checkout lent to a job is given back once that job gives its checkout up (docs/worker-slots.md, 「Loans
  // across a job's review」): parked onto the job's branch first, held meanwhile.
  give_back_loans(db, now).await?;
  // A hold its item was assigned again after, under whichever holder, is one no job will start on: a hold left
  // under a name no session ends with goes here. A job's loan is no assignment of its item on either side.
  run(
    db,
    r#"UPDATE "assignments" a SET "state" = 'released', "changed_at" = $1
       WHERE a."state" = 'held'
         AND a."holder_name" NOT LIKE $2
         AND EXISTS (SELECT 1 FROM "assignments" b
               WHERE b."item_id" = a."item_id" AND (b."created_at", b."id") > (a."created_at", a."id")
                 AND b."holder_name" NOT LIKE $2)"#,
    vec![now.into(), format!("{JOB_HOLDER}%").into()],
  )
  .await?;

  Ok(())
}

/// The held assignments of an item that holders other than `holder` left, released as `holder` asks for the
/// item, since an item is held on one checkout at a time. A job's loan is no assignment of its item.
pub async fn release_others(db: &DatabaseConnection, item_id: i64, holder: &str) -> Result<(), Refusal> {
  run(
    db,
    r#"UPDATE "assignments" SET "state" = 'released', "changed_at" = $1
       WHERE "state" = 'held' AND "item_id" = $2 AND "holder_name" <> $3 AND "holder_name" NOT LIKE $4"#,
    vec![now_ms().into(), item_id.into(), holder.into(), format!("{JOB_HOLDER}%").into()],
  )
  .await?;

  Ok(())
}

// The loans whose job gave its checkout up, each given back: claimed by marking when its give-back began, so one
// reader alone parks it and nothing takes it half parked, then parked on this machine and released. A claim a
// stop of agency cut short is taken up again once the policy's seconds have passed.
async fn give_back_loans(db: &DatabaseConnection, now: i64) -> Result<(), Refusal> {
  let claimed = all(
    db,
    r#"UPDATE "assignments" a SET "returning_at" = $1
       WHERE a."state" = 'held'
         AND a."holder_name" LIKE $2
         AND (a."returning_at" IS NULL OR a."returning_at" < $4)
         AND NOT EXISTS (SELECT 1 FROM "jobs" j
               WHERE $3 || j."id"::text = a."holder_name"
                 AND (j."state" IN ('starting', 'running') OR (j."state" = 'reviewing' AND NOT j."review_parked")))
       RETURNING a."id", a."worker_name", a."item_id", a."holder_name""#,
    vec![
      now.into(),
      format!("{JOB_HOLDER}%").into(),
      JOB_HOLDER.into(),
      (now - WORKERS.loan_return_seconds * 1000).into(),
    ],
  )
  .await?;

  for loan in claimed {
    let id: i64 = loan.try_get("", "id")?;
    let worker: String = loan.try_get("", "worker_name")?;
    let item: i64 = loan.try_get("", "item_id")?;
    let checkout = crate::queue::workers::worker_row(db, &worker).await?;

    if let Some(checkout) = checkout.filter(|checkout| checkout.node.is_none() && !checkout.cwd.is_empty())
    {
      let branch = loan_branch::job_branch(item);
      let parked =
        tokio::task::spawn_blocking(move || loan_branch::give_back(&checkout.cwd, &branch)).await;

      match parked {
        Ok(Ok(())) => {}
        Ok(Err(why)) => eprintln!("loan {id} of {worker}: {why}; it is released as it stands"),
        Err(why) => eprintln!("loan {id} of {worker}: its give-back did not run: {why}"),
      }
    }

    // The lent checkout's tree, and the job's own, link to the base checkouts again (docs/worker-slots.md, 「A
    // checkout lent to a job」); the job's own is left to a later job at work in it, which linked it to its own.
    let holder: String = loan.try_get("", "holder_name")?;
    let own = match holder.strip_prefix(JOB_HOLDER).and_then(|job| job.parse::<i64>().ok()) {
      Some(job) => one(
        db,
        r#"SELECT j."worker_name" FROM "jobs" j WHERE j."id" = $1
             AND NOT EXISTS (SELECT 1 FROM "jobs" o
                   WHERE o."worker_name" = j."worker_name" AND o."id" <> j."id"
                     AND (o."state" IN ('starting', 'running') OR (o."state" = 'reviewing' AND NOT o."review_parked")))"#,
        vec![job.into()],
      )
      .await?
      .and_then(|row| row.try_get::<String>("", "worker_name").ok()),
      None => None,
    };

    for name in std::iter::once(worker.as_str()).chain(own.as_deref()) {
      if let Err(why) = unwire(db, name).await {
        eprintln!("loan {id} of {worker}: {name} not linked back: {}", why.error);
      }
    }

    run(
      db,
      r#"UPDATE "assignments" SET "state" = 'released', "changed_at" = $1 WHERE "id" = $2 AND "state" = 'held'"#,
      vec![crate::now_ms().into(), id.into()],
    )
    .await?;
  }

  Ok(())
}

/// Whether nothing holds a checkout now, read in whatever connection a caller holds.
pub async fn is_free<C: sea_orm::ConnectionTrait>(db: &C, checkout: &str) -> Result<bool, Refusal> {
  let held = one(
    db,
    &format!(r#"SELECT 1 AS "held" FROM ({HOLDING}) h WHERE h."worker_name" = $1 LIMIT 1"#),
    vec![checkout.into()],
  )
  .await?;

  Ok(held.is_none())
}

/// The checkouts something holds now, by name.
pub async fn held_checkouts(db: &DatabaseConnection) -> Result<Vec<String>, Refusal> {
  names(db, HOLDING).await
}

/// Whether a job is at work in a checkout now, in any stage or round of it (docs/worker-bench.md, 「It stands
/// only while a job runs」).
pub async fn job_at_work(db: &DatabaseConnection, checkout: &str) -> Result<bool, Refusal> {
  let at_work = one(
    db,
    &format!(r#"SELECT 1 AS "at_work" FROM ({AT_WORK}) w WHERE w."worker_name" = $1 LIMIT 1"#),
    vec![checkout.into()],
  )
  .await?;

  Ok(at_work.is_some())
}

/// Whether a job begun before `before`, in epoch milliseconds, is at work in a checkout now.
pub async fn job_at_work_from_before(
  db: &impl ConnectionTrait,
  checkout: &str,
  before: i64,
) -> Result<bool, Refusal> {
  let at_work = one(
    db,
    concat!(
      r#"SELECT 1 AS "at_work" FROM "jobs" WHERE "worker_name" = $1 AND "started_at" < $2 AND "#,
      at_work_state!(),
      " LIMIT 1"
    ),
    vec![checkout.into(), before.into()],
  )
  .await?;

  Ok(at_work.is_some())
}

/// The checkouts a job is at work in now, by name.
pub async fn checkouts_at_work(db: &DatabaseConnection) -> Result<Vec<String>, Refusal> {
  names(db, AT_WORK).await
}

/// The checkouts whose open jobs all rest rather than go on now, by name (docs/agent-control.md, 「Room on the
/// machine」): a job held waiting for a road, one waiting for a seat of its stage's role, one standing under
/// review, one whose turn is its close and one whose item's close merged its commit. The machine's count of jobs
/// leaves them out; a checkout with any job going on is not among them.
pub async fn checkouts_resting(db: &DatabaseConnection) -> Result<Vec<String>, Refusal> {
  let road = crate::job_hold::ROAD;
  let seat = crate::job_hold::SEAT;
  let close = crate::job_facts::CLOSE;

  names(
    db,
    &format!(
      r#"SELECT "worker_name" FROM "jobs" WHERE "state" IN ('starting', 'running', 'reviewing')
         EXCEPT SELECT "worker_name" FROM "jobs"
           WHERE "state" IN ('starting', 'running') AND "held_kind" IS DISTINCT FROM '{road}'
             AND "held_kind" IS DISTINCT FROM '{seat}'
             AND "review_turn" IS DISTINCT FROM '{close}' AND NOT "close_merged""#
    ),
  )
  .await
}

/// Every job at work now, by the checkout it works in: the job, its item and the checkout.
pub async fn jobs_at_work(db: &DatabaseConnection) -> Result<Vec<(i64, i64, String)>, Refusal> {
  Ok(
    all(
      db,
      concat!(
        r#"SELECT "id", "item_id", "worker_name" FROM "jobs" WHERE "#,
        at_work_state!(),
        r#" ORDER BY "id""#
      ),
      vec![],
    )
    .await?
    .iter()
    .filter_map(|row| {
      Some((
        row.try_get::<i64>("", "id").ok()?,
        row.try_get::<i64>("", "item_id").ok()?,
        row.try_get::<String>("", "worker_name").ok()?,
      ))
    })
    .collect(),
  )
}

// The checkouts a reading of checkout rows names, each once.
async fn names(db: &DatabaseConnection, rows: &str) -> Result<Vec<String>, Refusal> {
  Ok(
    all(db, &format!(r#"SELECT DISTINCT "worker_name" FROM ({rows}) h"#), vec![])
      .await?
      .iter()
      .filter_map(|row| row.try_get::<String>("", "worker_name").ok())
      .collect(),
  )
}

// The folder of a checkout's base checkout.
pub fn base_of(known: &[Worker], checkout: &Worker) -> Option<String> {
  known
    .iter()
    .find(|base| base.name == checkout.repository())
    .map(|base| base.cwd.clone())
    .filter(|cwd| !cwd.is_empty())
}

/// A checkout's job tree linked to the base checkouts alone again, as one no job holds anything beside; said on the
/// error stream where it cannot be.
pub async fn unwire(db: &sea_orm::DatabaseConnection, name: &str) -> Result<(), Refused> {
  let known = workers(db).await?;
  let Some(checkout) = known.iter().find(|checkout| checkout.name == name) else {
    return Ok(());
  };

  if checkout.node.is_some() || checkout.cwd.is_empty() {
    return Ok(());
  }

  let Some(base) = base_of(&known, checkout) else {
    return Ok(());
  };
  let cwd = checkout.cwd.clone();

  tokio::task::spawn_blocking(move || {
    if let Err(why) = job_trees::wire(&cwd, &base, &[]) {
      eprintln!("the job tree of {cwd} not linked back: {why}");
    }
  })
  .await
  .map_err(Refused::failed)
}

/// A session ended: every hold it took that no running job owns is released, so a worker held for a turn
/// that never started its job does not stay held once that turn's session is gone (docs/api.md,
/// 「assignments and jobs」). An assignment a job owns is left to that job's own end.
pub async fn release_held(db: &sea_orm::DatabaseConnection, holder: &str) -> Result<u64, Refused> {
  Ok(
    run(
      db,
      r#"UPDATE "assignments" a SET "state" = 'released', "changed_at" = $1
         WHERE a."state" = 'held' AND a."holder_name" = $2
           AND NOT EXISTS (SELECT 1 FROM "jobs" j
                 WHERE j."assignment_id" = a."id" AND j."state" IN ('starting', 'running', 'reviewing'))"#,
      vec![now_ms().into(), holder.into()],
    )
    .await?,
  )
}
