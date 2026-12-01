//! Which jobs stand in the machine's turn (docs/role-agents.md, 「When an agent is busy」): resting on their own
//! background work, or waiting in the foreground on a deployment of a commit their item's close merged. The rest
//! is named by each round's watch, the foreground wait by the turn's watch as it reads the turn's open calls, and
//! the closes by the job service's items under a close, read every few seconds; each running job's mark is kept
//! on its row, where every reading of a busy agent leaves the seat of a marked job out. Every test, run and close
//! a job runs itself in the foreground is its own work and marks nothing, and a job not running is never marked.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex, PoisonError};

use sea_orm::DatabaseConnection;
use serde::Deserialize;
use serde_json::Value;
use store::{Fault, all, run};

use crate::door::tool_clock::tool_uses;
use crate::queue::orderer::JobService;
use crate::watches::closes::{self, Close};

/// The condition a slot request answers where it carries a run at work: no job that waits owns it, standing in
/// the machine's turn or under review, a job's request being owned by `JOB_OWNER` and the job's id. Laid into
/// every reading of the requests that tells a busy agent.
pub const AT_WORK: &str = r#"NOT EXISTS (SELECT 1 FROM "jobs" AS "in_turn"
       WHERE ("in_turn"."machine_turn" OR "in_turn"."state" = 'reviewing')
         AND "role_slot_requests"."owner" = 'job-' || "in_turn"."id")"#;

/// The runs whose program has ended its turn and rests while the round waits only for its own background work,
/// as each round's watch names them; and the runs whose turn waits in the foreground on a call reading a deploy
/// tree's record, as the turn's watch reads its open calls. Kept in the process, since the watches that name them
/// and this one stand in the same server, and a restart picks every turn up again with watches of its own.
static PARKED: LazyLock<Mutex<BTreeSet<String>>> = LazyLock::new(|| Mutex::new(BTreeSet::new()));
static ON_DEPLOYMENT: LazyLock<Mutex<BTreeSet<String>>> = LazyLock::new(|| Mutex::new(BTreeSet::new()));

fn note(set: &Mutex<BTreeSet<String>>, run: &str, standing: bool) {
  let mut runs = set.lock().unwrap_or_else(PoisonError::into_inner);

  if standing {
    runs.insert(run.to_owned());
  } else {
    runs.remove(run);
  }
}

/// Says whether the run `run` waits on its own background work alone, its program resting.
pub fn park(run: &str, parked: bool) {
  note(&PARKED, run, parked);
}

/// The runs waiting on their own background work alone, as they stand now.
pub fn parked() -> BTreeSet<String> {
  PARKED.lock().unwrap_or_else(PoisonError::into_inner).clone()
}

/// Whether a shell command reads a deploy tree's record of the commit that runs: it names that record by its
/// path, as the call clock reads the job's own work a call waits on by the path its command names.
pub fn reads_deploy_record(command: &str) -> bool {
  command.contains(&format!("/{DEPLOYED}"))
}

/// Reads the run `run`'s open calls off its turn's `records` from `from`: the run waits on a deployment while
/// one of them is a shell command reading a deploy tree's record.
pub fn read_calls(run: &str, records: &[Value], from: usize) {
  let waits = tool_uses(records, from)
    .iter()
    .filter_map(|used| used.input.get("command").and_then(Value::as_str))
    .any(reads_deploy_record);

  note(&ON_DEPLOYMENT, run, waits);
}

/// The runs whose turn waits in the foreground on a call reading a deploy tree's record, as they stand now.
pub fn on_deployment() -> BTreeSet<String> {
  ON_DEPLOYMENT.lock().unwrap_or_else(PoisonError::into_inner).clone()
}

/// The run `run`'s turn has ended: it neither rests nor waits on anything until a turn of it is read again.
pub fn released(run: &str) {
  park(run, false);
  note(&ON_DEPLOYMENT, run, false);
}

/// The testbed declaration at a checkout's root, and the records a deployment keeps under its deploy root (the
/// testbed's docs/deploy.md, 「The places」).
const DECLARATION: &str = "testbed.toml";
const DEPLOYED: &str = "deployed.json";

/// One reading of the machine's turn. A reading that failed leaves its part empty.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Reading {
  /// The runs waiting on their own background work alone, their programs resting.
  pub parked: BTreeSet<String>,
  /// The runs whose turn waits in the foreground on a call reading a deploy tree's record.
  pub on_deployment: BTreeSet<String>,
  /// The items whose closes leave a commit waiting for its deployment and none testing.
  pub awaiting_deployment: BTreeSet<i64>,
}

impl Reading {
  /// The items among `closes` whose closes leave a commit waiting for its deployment and none testing.
  pub fn awaiting(closes: &BTreeMap<i64, Vec<Close>>) -> BTreeSet<i64> {
    closes
      .iter()
      .filter(|(_, closes)| {
        !closes.iter().any(Close::testing) && closes.iter().any(|close| close.waiting().is_some())
      })
      .map(|(item, _)| *item)
      .collect()
  }

  /// Whether a running job of item `item` and run `run` stands in the machine's turn: resting on its own
  /// background work, or waiting in the foreground on a deploy tree's record while its item's commit waits.
  pub fn holds(&self, item: i64, run: &str) -> bool {
    self.source(item, run).is_some()
  }

  /// The part of the reading that holds a running job of item `item` and run `run`, named as the line telling a
  /// mark's turn says it; none where the reading leaves the job at work.
  pub fn source(&self, item: i64, run: &str) -> Option<&'static str> {
    if self.parked.contains(run) {
      Some("resting on its own background work")
    } else if self.on_deployment.contains(run) && self.awaiting_deployment.contains(&item) {
      Some("waiting in the foreground on a deployment")
    } else {
      None
    }
  }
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

/// One job a reading may mark: starting, running or under review, or marked still.
struct Standing {
  id: i64,
  item: i64,
  run: Option<String>,
  state: String,
  marked: bool,
}

async fn standing(db: &DatabaseConnection) -> Result<Vec<Standing>, Fault> {
  all(
    db,
    r#"SELECT "id", "item_id", "run_name", "state", "machine_turn" FROM "jobs"
        WHERE "state" IN ('starting', 'running', 'reviewing') OR "machine_turn""#,
    vec![],
  )
  .await?
  .iter()
  .map(|row| {
    Ok(Standing {
      id: row.try_get("", "id")?,
      item: row.try_get("", "item_id")?,
      run: row.try_get("", "run_name")?,
      state: row.try_get("", "state")?,
      marked: row.try_get("", "machine_turn")?,
    })
  })
  .collect()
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
pub async fn pass(db: &DatabaseConnection, vars: &BTreeMap<String, String>) {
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
  let reading = Reading {
    parked: parked(),
    on_deployment: on_deployment(),
    awaiting_deployment: Reading::awaiting(&closes),
  };

  if let Err(why) = mark(db, &reading).await {
    eprintln!("machine turn: the jobs were not marked: {}", why.detail);
  }
}

/// Each running job marked by the reading, and every other job unmarked; answers the jobs whose mark changed,
/// each turn of a mark told in one line of the log.
pub async fn mark(db: &DatabaseConnection, reading: &Reading) -> Result<Vec<i64>, Fault> {
  let mut changed = vec![];

  for job in standing(db).await? {
    let named = job.run.as_deref();
    let in_turn = job.state == "running" && named.is_some_and(|run| reading.holds(job.item, run));
    let run_name = named.unwrap_or("-");

    if in_turn != job.marked {
      run(
        db,
        r#"UPDATE "jobs" SET "machine_turn" = $2 WHERE "id" = $1"#,
        vec![job.id.into(), in_turn.into()],
      )
      .await?;
      changed.push(job.id);

      let source = match in_turn {
        true => reading.source(job.item, run_name).unwrap_or("named by no part of the reading"),
        false => "the reading no longer names it",
      };
      eprintln!(
        "machine turn: job {} is {} (item {}, run {run_name}): {source}",
        job.id,
        if in_turn { "marked" } else { "unmarked" },
        job.item,
      );
    }
  }

  Ok(changed)
}
