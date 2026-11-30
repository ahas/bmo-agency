//! Which jobs stand in the machine's turn (docs/role-agents.md, 「When an agent is busy」): testing, waiting to
//! test, or resting on their own background work. The testbed's lanes, a testing close's line and the job
//! service's items under a close are read every few seconds, and each standing job's mark is kept on its row,
//! where every reading of a busy agent leaves the seat of a marked job out. Each testbed run is the one it
//! records by process: a job is marked only where the run's process is its own pane program or a descendant of
//! it, never by the checkout's path, so a run in a checkout a job shares with a sibling or the supervisor is
//! nobody but the job that started it. A commit a close merged that waits for its repository's batch deployment
//! marks no job: the job goes on to its review and its next stage meanwhile.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use agent_host::identity::process_stat;
use bmo_testbed_client::{Page, Queue};
use sea_orm::DatabaseConnection;
use serde::Deserialize;
use serde_json::Value;
use store::{Fault, all, run};

use crate::order_run::dispatch::JOB_OWNER;
use crate::queue::orderer::JobService;
use crate::watches::closes::{self, Close};

/// The condition a slot request answers where it carries a run at work: no job standing in the machine's turn
/// owns it, a job's request being owned by `JOB_OWNER` and the job's id. Laid into every reading of the requests
/// that tells a busy agent.
pub const AT_WORK: &str = r#"NOT EXISTS (SELECT 1 FROM "jobs" AS "in_turn"
       WHERE "in_turn"."machine_turn" AND "role_slot_requests"."owner" = 'job-' || "in_turn"."id")"#;

/// The runs whose program has ended its turn and rests while the round waits only for its own background work,
/// as each round's watch names them (docs/role-agents.md, 「When an agent is busy」): kept in the process, since the
/// door that watches the round and this watch stand in the same server, and a restart ends every round with it.
static PARKED: std::sync::LazyLock<std::sync::Mutex<BTreeSet<String>>> =
  std::sync::LazyLock::new(|| std::sync::Mutex::new(BTreeSet::new()));

/// Says whether the run `run` waits on its own background work alone, its program resting.
pub fn park(run: &str, parked: bool) {
  let mut runs = PARKED.lock().unwrap_or_else(std::sync::PoisonError::into_inner);

  if parked {
    runs.insert(run.to_owned());
  } else {
    runs.remove(run);
  }
}

/// The runs waiting on their own background work alone, as they stand now.
pub fn parked() -> BTreeSet<String> {
  PARKED.lock().unwrap_or_else(std::sync::PoisonError::into_inner).clone()
}

/// The command whose status prints the testbed's lanes and a repository's close line.
const TESTBED: &str = "bmo-testbed";

/// The testbed declaration at a checkout's root, and the records a deployment keeps under its deploy root (the
/// testbed's docs/deploy.md, 「The places」).
const DECLARATION: &str = "testbed.toml";
const DEPLOYED: &str = "deployed.json";

/// What `bmo-testbed status --json` prints, as far as the machine's turn reads it: the page of both lanes, and
/// the close line of the repository it ran in, null outside one. The close line's entries are the testbed's own
/// shape, which its published client does not carry; only their processes are read.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Status {
  queues: Page<Queue>,
  close_line: Option<CloseLine>,
}

#[derive(Deserialize)]
struct CloseLine {
  holder: Option<CloseEntry>,
  waiting: Vec<CloseEntry>,
}

#[derive(Deserialize)]
struct CloseEntry {
  pid: i64,
}

/// One reading of the machine's turn: the processes that hold a lane or a close line's turn or wait in line for
/// one, and the runs resting on their own background work. A reading that failed leaves its part empty.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Reading {
  /// The processes the testbed's lanes and close lines record, each the process that asked for its own turn.
  pub runs: BTreeSet<i64>,
  /// The runs waiting on their own background work alone, their programs resting.
  pub parked: BTreeSet<String>,
}

impl Reading {
  /// The processes `bmo-testbed status --json` records: every lane's seat holders, waiters and runs placed on
  /// another machine, and its close line's holder and waiters, each by its own pid.
  pub fn testing_in(printed: &str) -> Result<BTreeSet<i64>, String> {
    let status: Status = serde_json::from_str(printed).map_err(|why| why.to_string())?;
    let lanes = status
      .queues
      .items
      .iter()
      .flat_map(|lane| lane.holder.iter().chain(&lane.holders).chain(&lane.waiting).chain(&lane.placed))
      .map(|entry| entry.pid);
    let close = status
      .close_line
      .iter()
      .flat_map(|line| line.holder.iter().chain(line.waiting.iter()))
      .map(|entry| entry.pid);

    Ok(lanes.chain(close).collect())
  }
}

/// Every process behind the runs `runs`: each run's own process and, walked up the machine's process tree, the
/// process that started it and every one above it. `parent` names a process's parent, and none where it has none
/// to walk to. A job's pane program stands in this set exactly when one of the recorded runs was started inside
/// that pane, directly or through a process it spawned, so the set is what tells which panes own a testbed run.
pub fn behind(runs: &BTreeSet<i64>, parent: &impl Fn(i64) -> Option<i64>) -> BTreeSet<i64> {
  let mut chain = BTreeSet::new();

  for &start in runs {
    let mut pid = start;
    // Each process entered once: one already in the chain was walked to its root by an earlier run, so its
    // ancestors stand here already, and walking past process 1 or into one the kernel no longer names ends it.
    while pid > 1 && chain.insert(pid) {
      match parent(pid) {
        Some(above) => pid = above,
        None => break,
      }
    }
  }

  chain
}

/// The testbed declaration at a checkout's root, as far as the machine's turn reads it: the repository's name and
/// its deploy root.
#[derive(Deserialize)]
struct Declaration {
  name: Option<String>,
  deploy: Option<Deploy>,
}

#[derive(Deserialize)]
struct Deploy {
  root: Option<String>,
}

fn declaration(checkout: &Path) -> Option<Declaration> {
  toml::from_str(&std::fs::read_to_string(checkout.join(DECLARATION)).ok()?).ok()
}

/// The name the testbed declaration in `checkout` gives its repository.
pub(crate) fn declared_name(checkout: &Path) -> Option<String> {
  declaration(checkout)?.name.filter(|name| !name.is_empty())
}

/// The deploy root the testbed declaration in `checkout` names, a leading `~/` read against `home`.
pub(crate) fn deploy_root(checkout: &Path, home: &Path) -> Option<PathBuf> {
  let root = declaration(checkout)?.deploy?.root?;

  Some(root.strip_prefix("~/").map_or_else(|| PathBuf::from(&root), |rest| home.join(rest)))
}

/// The checkouts a repository's commits are read in, by the name it goes by: each base checkout `bases` names
/// with its repository row's name, by the name its testbed declaration gives, else by that row's name.
pub fn checkouts_by_name<'a>(
  bases: impl IntoIterator<Item = (&'a str, &'a Path)>,
) -> BTreeMap<String, PathBuf> {
  bases
    .into_iter()
    .map(|(row, base)| (declared_name(base).unwrap_or_else(|| row.to_owned()), base.to_path_buf()))
    .collect()
}

/// The base checkouts of the repositories on this machine, by the name each goes by; none where the rows do not
/// read.
pub(crate) async fn local_checkouts(db: &DatabaseConnection) -> BTreeMap<String, PathBuf> {
  match crate::repositories::every(db).await {
    Ok(rows) => checkouts_by_name(
      rows
        .iter()
        .filter(|row| row.node.is_none())
        .map(|row| (row.name.as_str(), Path::new(&row.path))),
    ),
    Err(why) => {
      eprintln!("machine turn: the repositories were not read: {}", why.detail);

      BTreeMap::new()
    }
  }
}

pub(crate) fn read_json(path: &Path) -> Option<Value> {
  serde_json::from_str(&std::fs::read_to_string(path).ok()?).ok()
}

/// Whether `commit` is `deployed` or an ancestor of it, as git answers in `checkout`; none where git cannot
/// tell, a commit the checkout does not hold among them.
pub(crate) async fn held_by(checkout: &Path, commit: &str, deployed: &str) -> Option<bool> {
  let status = tokio::process::Command::new("git")
    .args(["merge-base", "--is-ancestor", commit, deployed])
    .current_dir(checkout)
    .stdin(std::process::Stdio::null())
    .stdout(std::process::Stdio::null())
    .stderr(std::process::Stdio::null())
    .status()
    .await
    .ok()?;

  match status.code() {
    Some(0) => Some(true),
    Some(1) => Some(false),
    _ => None,
  }
}

/// Whether `commit` is live, as the deployment record of the repository in `checkout` reads: the commit that runs
/// is it or, as git answers in `checkout`, holds it; none where the record or git cannot tell.
pub(crate) async fn live(checkout: &Path, commit: &str, home: &Path) -> Option<bool> {
  let root = deploy_root(checkout, home)?;
  let deployed = read_json(&root.join(DEPLOYED))?["commit"].as_str()?.to_owned();

  match deployed == commit {
    true => Some(true),
    false => held_by(checkout, commit, &deployed).await,
  }
}

/// One job a reading may mark: running or under review, or marked still.
struct Standing {
  id: i64,
  item: i64,
  run: Option<String>,
  state: String,
  path: Option<String>,
  session: String,
  pane: Option<i64>,
  marked: bool,
}

/// The jobs a reading may mark, each with the checkout its seat was last let in at (which a job under review
/// keeps though its slot was given back, read only to know which close line to print), its session, and the
/// process its open turn names as its pane program — the one a testbed run it started stands under.
async fn standing(db: &DatabaseConnection) -> Result<Vec<Standing>, Fault> {
  all(
    db,
    r#"SELECT j."id", j."item_id", j."run_name", j."state", j."machine_turn", j."session_id",
              (SELECT r."path" FROM "role_slot_requests" r
                WHERE r."owner" = $1 || j."id"
                ORDER BY r."sequence" DESC LIMIT 1) AS "path",
              (SELECT l."program_pid" FROM "turn_liveness" l
                WHERE l."run" = j."run_name" AND l."ended_at" IS NULL
                ORDER BY l."opened_at" DESC LIMIT 1) AS "pane"
         FROM "jobs" j
        WHERE j."state" IN ('starting', 'running', 'reviewing') OR j."machine_turn""#,
    vec![JOB_OWNER.into()],
  )
  .await?
  .iter()
  .map(|row| {
    Ok(Standing {
      id: row.try_get("", "id")?,
      item: row.try_get("", "item_id")?,
      run: row.try_get("", "run_name")?,
      state: row.try_get("", "state")?,
      path: row.try_get("", "path")?,
      session: row.try_get("", "session_id").ok().flatten().unwrap_or_default(),
      pane: row.try_get("", "pane").ok().flatten(),
      marked: row.try_get("", "machine_turn")?,
    })
  })
  .collect()
}

/// What the testbed's status prints run in `folder`: its lanes, and the close line of the repository the folder
/// is of, each entry by its process.
async fn testing(folder: &Path) -> Result<BTreeSet<i64>, String> {
  let printed = tokio::process::Command::new(TESTBED)
    .args(["status", "--json"])
    .current_dir(folder)
    .stdin(std::process::Stdio::null())
    .output()
    .await
    .map_err(|why| format!("{TESTBED} status did not run: {why}"))?;

  if !printed.status.success() {
    return Err(format!("{TESTBED} status ended {}", printed.status));
  }

  Reading::testing_in(&String::from_utf8_lossy(&printed.stdout))
}

/// The items the job service holds under a close, each with where its closes stand.
async fn closing(service: &JobService) -> Result<BTreeMap<i64, Vec<Close>>, String> {
  Ok(
    closes::items(service)
      .await?
      .iter()
      .filter_map(|item| Some((item["id"].as_i64()?, closes::of(&item["labels"]))))
      .collect(),
  )
}

/// One pass: the machine's turn read and each standing job marked by it. A test's ground reads nothing; a reading
/// that fails marks nothing from it, so a job no reading names is at work.
pub async fn pass(db: &DatabaseConnection, vars: &BTreeMap<String, String>, data_root: &Path) {
  if crate::job_end::test_ground(vars) {
    return;
  }

  let closes = match JobService::of(vars) {
    Some(service) => closing(&service).await.unwrap_or_else(|why| {
      eprintln!("machine turn: the items under a close were not read: {why}");

      BTreeMap::new()
    }),
    None => BTreeMap::new(),
  };
  let lanes = testing(data_root).await.unwrap_or_else(|why| {
    eprintln!("machine turn: the testbed's lanes were not read: {why}");

    BTreeSet::new()
  });
  let reading = match read(db, &closes, lanes).await {
    Ok(reading) => reading,
    Err(why) => return eprintln!("machine turn: the standing jobs were not read: {}", why.detail),
  };

  if let Err(why) = mark(db, &reading, data_root).await {
    eprintln!("machine turn: the jobs were not marked: {}", why.detail);
  }
}

/// The machine's turn as it stands, from the testbed's `lanes` and the items' `closes` by item: the processes the
/// lanes record, the runs resting on their own background work, and, for a running job whose item's close in any
/// repository is testing, the processes its repository's close line records in its checkout. A close whose commit
/// waits for its deployment adds nothing.
pub async fn read(
  db: &DatabaseConnection,
  closes: &BTreeMap<i64, Vec<Close>>,
  lanes: BTreeSet<i64>,
) -> Result<Reading, Fault> {
  let mut reading = Reading {
    runs: lanes,
    parked: parked(),
  };

  for job in standing(db).await? {
    let (Some(path), Some(closes)) = (job.path.as_deref(), closes.get(&job.item)) else {
      continue;
    };

    if job.state == "running" && closes.iter().any(Close::testing) {
      match testing(Path::new(path)).await {
        Ok(named) => reading.runs.extend(named),
        Err(why) => eprintln!("machine turn: the close line at {path} was not read: {why}"),
      }
    }
  }

  Ok(reading)
}

/// Each standing job marked by the reading on this machine's own process tree, and a job no longer running or
/// under review unmarked; answers the jobs whose mark changed.
pub async fn mark(db: &DatabaseConnection, reading: &Reading, data: &Path) -> Result<Vec<i64>, Fault> {
  mark_with(db, reading, data, |pid| {
    process_stat(i32::try_from(pid).ok()?).map(|stat| i64::from(stat.ppid))
  })
  .await
}

/// As `mark`, walking each run's process up the tree named by `parent`, with the places of this machine's runs
/// read under `data`: a job stands in the machine's turn where one recorded run was started inside its own pane
/// program — that pane is the run or a process above it — never by its checkout, which a sibling job or the
/// supervisor's run shares. Its pane is the process its open turn names, else the one its place records for its
/// run, else the process on the machine whose command line carries its session; none of a job whose pane is
/// named by none of these, which no run can be its own.
pub async fn mark_with(
  db: &DatabaseConnection,
  reading: &Reading,
  data: &Path,
  parent: impl Fn(i64) -> Option<i64>,
) -> Result<Vec<i64>, Fault> {
  let mut changed = vec![];
  let behind = behind(&reading.runs, &parent);

  for job in standing(db).await? {
    // Only a running or under-review job can stand in the turn, and only for one is its pane resolved — reading
    // the places and the machine for it is spared every job no recorded run can mark.
    let in_turn = matches!(job.state.as_str(), "running" | "reviewing")
      && (pane_of(&job, data).is_some_and(|pane| behind.contains(&pane))
        || job.run.as_ref().is_some_and(|run| reading.parked.contains(run)));

    if in_turn != job.marked {
      run(
        db,
        r#"UPDATE "jobs" SET "machine_turn" = $2 WHERE "id" = $1"#,
        vec![job.id.into(), in_turn.into()],
      )
      .await?;
      changed.push(job.id);
    }
  }

  Ok(changed)
}

/// The program recorded for a run named `run` by the place it works in, where such a place stands on this
/// machine and still holds the process it recorded; none otherwise. It is what a server restart reads when it
/// picks the run's turn up, and so the pane of a turn that outlived the process which opened its row.
fn place_program(data: &Path, run: &str) -> Option<i64> {
  crate::apart_places::apart_places(data)
    .into_iter()
    .filter(|name| crate::apart_places::run_of(data, name).as_deref() == Some(run))
    .find_map(|name| {
      let place = crate::lines::place::Place::of(data, &name);

      place
        .node()
        .is_none()
        .then(|| place.program_alive())
        .flatten()
        .map(|running| i64::from(running.pid))
    })
}

/// The process `job`'s pane program runs as: the one its open turn named on its row; where its run has no turn
/// open, the one its place records for that run; else, where the job has a session to look for, the process on
/// the machine whose command line opens it. None where none of these names one, the case of a job whose pane
/// the machine does not show, which no recorded run can be its own.
fn pane_of(job: &Standing, data: &Path) -> Option<i64> {
  job
    .pane
    .or_else(|| job.run.as_ref().and_then(|run| place_program(data, run)))
    .or_else(|| {
      (!job.session.is_empty())
        .then(|| {
          crate::door::liveness::program_of_session(&job.session).map(|program| i64::from(program.pid))
        })
        .flatten()
    })
}
