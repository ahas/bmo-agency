//! This machine's room for the launcher (docs/agent-control.md, 「Room on the machine」): the node service
//! reports the machine's standing, agency judges the machine's five limits over it and its own two over the
//! jobs at work, keeps the launcher's notice of a held launch and says when the room has returned.

use agent_session::JobMark;
use policy::fill_marks;
use policy::machine_room::{CountLimit, MACHINE_ROOM, MachineLimit};
use sea_orm::DatabaseConnection;
use serde::{Deserialize, Serialize};
use store::all;

use crate::Refusal;
use crate::events::{Bus, Event};
use crate::peers::machines::{Machines, Standing};
use crate::queue::orderer::Orderer;
use crate::queue::settings;

const LIMIT_PREFIX: &str = "machine_limit:";
const LAUNCH_HELD: &str = "machine_launch_held";
const WORKER_JOB: &str = "worker_job:";

/// A worker at work on this machine, which is also the name of its place, with the job its send named.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AtWork {
  pub worker: String,
  pub job: Option<JobMark>,
}

/// This machine's room as the launcher reads it: `jobs` counts the jobs in progress, which the job-count limit
/// is judged on, and `browser_jobs` every job at work with a browser running.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Room {
  pub held: Vec<String>,
  pub jobs: u64,
  pub browser_jobs: u64,
  pub browsers: u64,
}

/// The launcher's notice of launches held: when, and on what.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LaunchHeld {
  pub at: i64,
  pub held: Vec<String>,
}

/// The room returned under a held launch's notice, which is let go (docs/api.md, 「Events」).
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MachineRoomReturned {
  pub at: i64,
  pub held: Vec<String>,
}

impl Event for MachineRoomReturned {
  const NAME: &'static str = "launch-room.changed";
}

#[derive(Serialize, Deserialize)]
struct JobKept {
  job: i64,
  item: Option<i64>,
}

/// The job a worker's send named kept beside the worker while the send goes, or let go where none is
/// named. A store that cannot keep it is said on the error stream; the send goes on all the same.
pub async fn keep_worker_job(db: &DatabaseConnection, worker: &str, job: Option<JobMark>) {
  let key = format!("{WORKER_JOB}{worker}");
  let kept = match job {
    Some(job) => {
      let value = serde_json::json!(JobKept {
        job: job.job,
        item: job.item
      });

      settings::set(db, &key, &value.to_string()).await
    }
    None => settings::forget(db, &key).await,
  };

  if let Err(refusal) = kept {
    eprintln!("agency: the job of {worker}'s send could not be kept: {}", refusal.detail);
  }
}

/// Every worker standing on this machine, its row naming no work node, with a run open in the executions naming
/// it or a job at work in it, by name, each with the job its send named or the job at work there.
pub async fn at_work(db: &DatabaseConnection) -> Result<Vec<AtWork>, Refusal> {
  let rows = all(
    db,
    r#"SELECT DISTINCT (e."body"::json ->> 'agent') AS "name", s."value" AS "job" FROM "agent_executions" e
       LEFT JOIN "settings" s ON s."key" = $1 || (e."body"::json ->> 'agent')
       WHERE (e."body"::json ->> 'endedAt') IS NULL AND (e."body"::json ->> 'agent') IS NOT NULL
         AND NOT EXISTS (SELECT 1 FROM "supervisors" WHERE "name" = (e."body"::json ->> 'agent'))
       ORDER BY "name""#,
    vec![WORKER_JOB.into()],
  )
  .await?;
  let workers = crate::queue::workers::workers(db).await?;
  // A checkout standing on a work node is at work there, not on this machine.
  let elsewhere: Vec<String> = workers
    .iter()
    .filter(|worker| worker.node.is_some())
    .map(|worker| worker.name.clone())
    .collect();
  // Only a run naming a checkout of this machine says a job is at work: a run that names its own place — a
  // job's thrown-away send and its native child, a room's daemon, a role's agent — is no worker here, and the
  // job's own row below counts its checkout once.
  let here: Vec<String> = workers
    .iter()
    .filter(|worker| worker.node.is_none())
    .map(|worker| worker.name.clone())
    .collect();

  let mut working = rows
    .iter()
    .filter(|row| row.try_get::<String>("", "name").is_ok_and(|name| here.contains(&name)))
    .map(|row| {
      let job = row
        .try_get::<Option<String>>("", "job")?
        .and_then(|job| serde_json::from_str::<JobKept>(&job).ok())
        .map(|kept| JobMark {
          job: kept.job,
          item: kept.item,
        });

      Ok(AtWork {
        worker: row.try_get("", "name")?,
        job,
      })
    })
    .collect::<Result<Vec<_>, Refusal>>()?;

  // A job the queue launched runs as an execution that names no agent, so the jobs' own rows say which checkouts
  // a job is at work in: each counted once, beside the runs above.
  for (job, item, worker) in crate::queue::holds::jobs_at_work(db).await? {
    if elsewhere.contains(&worker) || working.iter().any(|one| one.worker == worker) {
      continue;
    }

    working.push(AtWork {
      worker,
      job: Some(JobMark {
        job,
        item: Some(item),
      }),
    });
  }

  working.sort_by(|one, other| one.worker.cmp(&other.worker));

  Ok(working)
}

// A job-count limit as the settings table holds it, its default where the row is missing or no positive
// number, and none where the policy sets no default either.
async fn count_limit(db: &DatabaseConnection, name: &str, of: &CountLimit) -> Result<Option<u64>, Refusal> {
  let held = settings::get(db, &format!("{LIMIT_PREFIX}{name}")).await?;

  Ok(
    held
      .and_then(|value| value.trim().parse::<u64>().ok())
      .filter(|value| *value > 0)
      .or(of.default),
  )
}

/// A limit as the settings table holds it, its default where the row is missing or no positive number.
pub async fn machine_limit(db: &DatabaseConnection, name: &str, of: &MachineLimit) -> Result<f64, Refusal> {
  let held = settings::get(db, &format!("{LIMIT_PREFIX}{name}")).await?;

  Ok(
    held
      .and_then(|value| value.trim().parse::<f64>().ok())
      .filter(|value| value.is_finite() && *value > 0.0)
      .unwrap_or(of.default),
  )
}

// A figure to a tenth, as the machine's own reasons write it.
fn tenth(value: f64) -> String {
  format!("{}", (value * 10.0).round() / 10.0)
}

// A limit as written in a reason, without a point where it is whole.
fn shown(value: f64) -> String {
  format!("{value}")
}

/// The jobs at work, and of them those whose place runs a browser in the standing.
pub fn counted(at_work: &[AtWork], standing: &Standing) -> (u64, u64) {
  let browsing = at_work
    .iter()
    .filter(|worker| standing.scopes.iter().any(|place| place.scope == worker.worker && place.browsers > 0))
    .count();

  (at_work.len() as u64, browsing as u64)
}

/// This machine's room: the machine's four limits over the standing the node service reports, then
/// agency's own job-count limits met. A standing that cannot be read holds nothing of the machine's part
/// and counts no browser.
pub async fn room(db: &DatabaseConnection, nodes: &dyn Machines) -> Result<Room, Refusal> {
  room_counting(db, nodes, Scope::All).await
}

/// The machine's room for a checkout lent to a job already running: its memory, load and disk, but not its count
/// of jobs, which a loan does not raise.
pub async fn loan_room(db: &DatabaseConnection, nodes: &dyn Machines) -> Result<LaunchRoom, Refusal> {
  Ok(room_counting(db, nodes, Scope::NoJobCounts).await?.into())
}

/// The machine's room for a job labelled to start now: its memory and disk alone, which running short of fails the
/// jobs going on with it.
pub async fn urgent_room(db: &DatabaseConnection, nodes: &dyn Machines) -> Result<LaunchRoom, Refusal> {
  Ok(room_counting(db, nodes, Scope::MemoryAndDisk).await?.into())
}

// Which limits a reading of the room judges.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Scope {
  All,
  NoJobCounts,
  MemoryAndDisk,
}

async fn room_counting(
  db: &DatabaseConnection,
  nodes: &dyn Machines,
  scope: Scope,
) -> Result<Room, Refusal> {
  let standing = nodes.machine_standing().await.unwrap_or_else(|fault| {
    eprintln!("agency: the machine's standing: {fault}");
    Standing::unread()
  });
  let working = at_work(db).await?;
  let mut held = vec![];

  if let Some(reading) = &standing.reading {
    let full = reading.memory.as_ref().and_then(|memory| memory.full.as_ref()).map(|full| full.avg60);

    if let Some(full) = full {
      let limit = machine_limit(db, "launch_memory_full_pct", &MACHINE_ROOM.launch_memory_full_pct).await?;

      if full >= limit {
        held.push(fill_marks(
          &MACHINE_ROOM.launch_memory_full_pct.held,
          &[("value", &tenth(full)), ("limit", &shown(limit))],
        ));
      }
    }

    let limit =
      machine_limit(db, "launch_memory_available_gb", &MACHINE_ROOM.launch_memory_available_gb).await?;

    if reading.mem_available_gb < limit {
      held.push(fill_marks(
        &MACHINE_ROOM.launch_memory_available_gb.held,
        &[("value", &tenth(reading.mem_available_gb)), ("limit", &shown(limit))],
      ));
    }

    let limit = machine_limit(db, "launch_load_per_thread", &MACHINE_ROOM.launch_load_per_thread).await?;

    if scope != Scope::MemoryAndDisk
      && reading.threads > 0
      && reading.load1 / reading.threads as f64 >= limit
    {
      held.push(fill_marks(
        &MACHINE_ROOM.launch_load_per_thread.held,
        &[
          ("value", &tenth(reading.load1)),
          ("threads", &reading.threads.to_string()),
          ("limit", &shown(limit)),
        ],
      ));
    }

    let limit = machine_limit(db, "launch_disk_free_gb", &MACHINE_ROOM.launch_disk_free_gb).await?;

    if let Some(free) = reading.disk_free_gb
      && free < limit
    {
      held.push(fill_marks(
        &MACHINE_ROOM.launch_disk_free_gb.held,
        &[("value", &tenth(free)), ("limit", &shown(limit))],
      ));
    }
  }

  let (_, browser_jobs) = counted(&working, &standing);
  // The job-count limit counts the jobs going on now: a job that rests on a road, a review or its close is left
  // out, though its browser still counts among the browser jobs.
  let resting = crate::queue::holds::checkouts_resting(db).await?;
  let jobs = working.iter().filter(|one| !resting.contains(&one.worker)).count() as u64;

  for (name, of, count) in [
    ("launch_jobs", &MACHINE_ROOM.launch_jobs, jobs),
    ("launch_browser_jobs", &MACHINE_ROOM.launch_browser_jobs, browser_jobs),
  ] {
    if scope != Scope::All {
      continue;
    }

    let Some(limit) = count_limit(db, name, of).await? else { continue };

    if count >= limit {
      held.push(fill_marks(&of.held, &[("jobs", &count.to_string()), ("limit", &limit.to_string())]));
    }
  }

  Ok(Room {
    held,
    jobs,
    browser_jobs,
    browsers: u64::try_from(standing.browsers).unwrap_or(0),
  })
}

/// This machine's room as the launch-room resource answers it: whether a launch may start, every reason
/// it may not, the jobs in progress and the jobs with a browser running.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LaunchRoom {
  pub held: bool,
  pub reasons: Vec<String>,
  pub job_count: u64,
  pub browser_job_count: u64,
}

impl From<Room> for LaunchRoom {
  fn from(room: Room) -> Self {
    LaunchRoom {
      held: !room.held.is_empty(),
      reasons: room.held,
      job_count: room.jobs,
      browser_job_count: room.browser_jobs,
    }
  }
}

/// The room the launcher reads: the machine's own reasons, and the reasons the launcher itself left.
pub async fn launch_room(db: &DatabaseConnection, nodes: &dyn Machines) -> Result<LaunchRoom, Refusal> {
  let room = room(db, nodes).await?;
  let mut reasons = room.held;

  if let Some(notice) = launch_held(db).await? {
    reasons.extend(notice.held);
  }

  Ok(LaunchRoom {
    held: !reasons.is_empty(),
    reasons,
    job_count: room.jobs,
    browser_job_count: room.browser_jobs,
  })
}

/// The launcher's notice kept, or withdrawn where it holds nothing.
pub async fn tell_launch_held(db: &DatabaseConnection, notice: &LaunchHeld) -> Result<(), Refusal> {
  if notice.held.is_empty() {
    return settings::forget(db, LAUNCH_HELD).await;
  }

  settings::set(db, LAUNCH_HELD, &serde_json::json!(notice).to_string()).await
}

/// The launcher's notice of launches held, where one stands.
pub async fn launch_held(db: &DatabaseConnection) -> Result<Option<LaunchHeld>, Refusal> {
  Ok(
    settings::get(db, LAUNCH_HELD)
      .await?
      .and_then(|value| serde_json::from_str(&value).ok()),
  )
}

/// One pass of the held launch's watch: where a notice stands and nothing holds a launch any more, the
/// notice is let go and the room's return published. A notice the launcher replaced meanwhile stands.
/// Answers whether the room returned.
pub async fn watch_held(
  db: &DatabaseConnection,
  nodes: &dyn Machines,
  events: &Bus,
) -> Result<bool, Refusal> {
  let Some(kept) = settings::get(db, LAUNCH_HELD).await? else {
    return Ok(false);
  };

  if !room(db, nodes).await?.held.is_empty() {
    return Ok(false);
  }

  let gone = store::run(
    db,
    r#"DELETE FROM "settings" WHERE "key" = $1 AND "value" = $2"#,
    vec![LAUNCH_HELD.into(), kept.clone().into()],
  )
  .await?;

  if gone == 0 {
    return Ok(false);
  }

  if let Ok(notice) = serde_json::from_str::<LaunchHeld>(&kept) {
    events.publish(MachineRoomReturned {
      at: notice.at,
      held: notice.held,
    });
  }

  Ok(true)
}

/// The settings row the last state of the room told to the owner stands in: `held`, `free`, or `short:<epoch ms>`
/// while a shortage has lasted since that moment and not yet long enough to be told.
pub const ROOM_TOLD: &str = "machine_room_told";

/// One pass of the room's watch for the owner (docs/agent-control.md, 「A launch waits for room」): the machine read.
/// A shortage that has lasted `held_long_seconds` is owed once to the owner's private room as `machine-room-held`
/// with each reason, and its end after that as `machine-room-returned`, which rides the next round rather than
/// opening one; a shortage that ends before is told to no one. A deployment that names no receiver keeps and tells
/// nothing. Answers the state read.
pub async fn watch_room(
  db: &DatabaseConnection,
  nodes: &dyn Machines,
  vars: &std::collections::BTreeMap<String, String>,
) -> Result<&'static str, String> {
  use policy::job_notices::JOB_NOTICES;

  use crate::outbox::{self, Keep, Notice, Receiver};

  let fault = |why: Refusal| why.detail;
  let held = room(db, nodes).await.map_err(fault)?.held;
  let state = if held.is_empty() { "free" } else { "held" };

  if Receiver::of(vars).is_none() {
    return Ok(state);
  }

  let kept = settings::get(db, ROOM_TOLD).await.map_err(fault)?;
  let now = crate::now_ms();
  let since = kept
    .as_deref()
    .and_then(|word| word.strip_prefix("short:"))
    .and_then(|at| at.parse::<i64>().ok());

  let told_held = kept.as_deref() == Some("held");
  let (event, summary, order) = if state == "free" {
    if !told_held {
      if kept.as_deref() != Some("free") {
        settings::set(db, ROOM_TOLD, "free").await.map_err(fault)?;
      }

      return Ok(state);
    }

    (
      "machine-room-returned",
      "The machine has room again",
      JOB_NOTICES.machine_returned_order.clone(),
    )
  } else {
    if told_held {
      return Ok(state);
    }

    let since = since.unwrap_or(now);
    let long =
      i64::try_from(MACHINE_ROOM.clocks.held_long_seconds.saturating_mul(1000)).unwrap_or(i64::MAX);

    if now - since < long {
      if kept.as_deref() != Some(&format!("short:{since}")) {
        settings::set(db, ROOM_TOLD, &format!("short:{since}")).await.map_err(fault)?;
      }

      return Ok(state);
    }

    (
      "machine-room-held",
      "The machine is short of room",
      fill_marks(&JOB_NOTICES.machine_held_order, &[("reasons", &held.join("; "))]),
    )
  };
  let body = crate::watches::availability::owner_instruction(
    event,
    event,
    summary.to_owned(),
    order,
    &Orderer::default(),
  );
  let notice = Notice::instruction(body, Keep::Once);
  let notice = if event == "machine-room-returned" { notice.riding() } else { notice };

  outbox::owe(db, vars, notice).await?;
  settings::set(db, ROOM_TOLD, state).await.map_err(fault)?;
  println!("machine: the room is {state}, owed to the owner");

  Ok(state)
}
