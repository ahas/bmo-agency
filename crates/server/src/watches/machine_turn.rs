//! Which jobs stand in the machine's turn (docs/role-agents.md, 「When an agent is busy」): resting on their own
//! background work, or in a shell command of their turn, so that nothing of them asks the model. The rest is
//! named by each round's watch and the shell command by the turn's watch as it reads the turn's open calls, read
//! every few seconds; each running job's mark is kept on its row, where every reading of a busy agent leaves the
//! seat of a marked job out. A job whose turn is on the model marks nothing, and a job not running is never
//! marked. Beside it each standing job is marked by whether its item carries a close that merged its commit, read
//! off the job service's items under a close: such a job holds no seat of its agent, while its turns on the model
//! still count against its registration's most runs at once.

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

/// The condition a slot request answers where it holds its agent's seat at work: no job owns it that stands in
/// the machine's turn, under review or with its item's commit merged, a job's request being owned by `JOB_OWNER`
/// and the job's id. Laid into every reading of the requests that tells a busy agent or a role's cap.
pub const AT_WORK: &str = r#"NOT EXISTS (SELECT 1 FROM "jobs" AS "in_turn"
       WHERE ("in_turn"."machine_turn" OR "in_turn"."state" = 'reviewing' OR "in_turn"."close_merged")
         AND "role_slot_requests"."owner" = 'job-' || "in_turn"."id")"#;

/// The condition a slot request answers where its run's turn is on the model: no job owns it that stands in the
/// machine's turn or under review, whether its item's commit merged or not. Laid into every reading of the
/// requests that counts a registration's most runs at once.
pub const ON_MODEL: &str = r#"NOT EXISTS (SELECT 1 FROM "jobs" AS "in_turn"
       WHERE ("in_turn"."machine_turn" OR "in_turn"."state" = 'reviewing')
         AND "role_slot_requests"."owner" = 'job-' || "in_turn"."id")"#;

/// The runs whose program has ended its turn and rests while the round waits only for its own background work,
/// as each round's watch names them; and the runs whose turn waits on shell commands alone, as the turn's watch
/// reads its open calls. Kept in the process, since the watches that name them and this one stand in the same
/// server, and a restart picks every turn up again with watches of its own.
static PARKED: LazyLock<Mutex<BTreeSet<String>>> = LazyLock::new(|| Mutex::new(BTreeSet::new()));
static IN_COMMAND: LazyLock<Mutex<BTreeSet<String>>> = LazyLock::new(|| Mutex::new(BTreeSet::new()));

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

/// Reads the run `run`'s open calls off its turn's `records` from `from`: the run stands in a shell command while
/// it has a call open and every one of them names a shell command, a subagent or any other tool it waits on
/// being work on the model.
pub fn read_calls(run: &str, records: &[Value], from: usize) {
  let open = tool_uses(records, from);
  let in_command =
    !open.is_empty() && open.iter().all(|used| used.input.get("command").and_then(Value::as_str).is_some());

  note(&IN_COMMAND, run, in_command);
}

/// The runs whose turn waits on shell commands alone, as they stand now.
pub fn in_command() -> BTreeSet<String> {
  IN_COMMAND.lock().unwrap_or_else(PoisonError::into_inner).clone()
}

/// The run `run`'s turn has ended: it neither rests nor waits on anything until a turn of it is read again.
pub fn released(run: &str) {
  park(run, false);
  note(&IN_COMMAND, run, false);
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
  /// The runs whose turn waits on shell commands alone.
  pub in_command: BTreeSet<String>,
  /// The items whose closes merged a commit that waits for its deployment, none of them testing.
  pub merged: BTreeSet<i64>,
}

impl Reading {
  /// The items among `closes` whose closes merged a commit that waits for its deployment, none of them testing.
  pub fn merged_of(closes: &BTreeMap<i64, Vec<Close>>) -> BTreeSet<i64> {
    closes
      .iter()
      .filter(|(_, closes)| {
        !closes.iter().any(Close::testing) && closes.iter().any(|close| close.waiting().is_some())
      })
      .map(|(item, _)| *item)
      .collect()
  }

  /// Whether a running job of run `run` stands in the machine's turn: resting on its own background work, or in a
  /// shell command of its turn.
  pub fn holds(&self, run: &str) -> bool {
    self.source(run).is_some()
  }

  /// Which part of the reading holds a running job of run `run`, as the code every line telling it puts words
  /// to: `work` where its program rests on its own background work, `command` where its turn waits on shell
  /// commands alone; none where the reading leaves the job's turn on the model.
  fn code(&self, run: &str) -> Option<&'static str> {
    if self.parked.contains(run) {
      Some(HOLDING_WORK)
    } else if self.in_command.contains(run) {
      Some(HOLDING_COMMAND)
    } else {
      None
    }
  }

  /// The same part, named as the line telling a mark's turn says it.
  pub fn source(&self, run: &str) -> Option<&'static str> {
    match self.code(run) {
      Some(HOLDING_WORK) => Some("resting on its own background work"),
      Some(HOLDING_COMMAND) => Some("in a shell command of its turn"),
      _ => None,
    }
  }
}

/// Which part of the machine's turn holds a run, as the code a line telling it puts words to: its program
/// resting on its own background work, its turn waiting on shell commands alone, or, marked with nothing of
/// this process naming it (a turn taken up across a restart, or a mark left by one before it), standing in the
/// machine's turn simply.
pub const HOLDING_WORK: &str = "work";
pub const HOLDING_COMMAND: &str = "command";
pub const HOLDING_MARKED: &str = "marked";

/// Which part of this process's reading holds the run `run`, by its code; none where no part names it. A queue
/// reading a seat's own job asks this beside the job's stored mark, so a seat is told as resting only while a
/// watch of this server names the part that rests.
pub fn holding(run: &str) -> Option<&'static str> {
  let rests =
    |set: &Mutex<BTreeSet<String>>| set.lock().unwrap_or_else(PoisonError::into_inner).contains(run);

  if rests(&PARKED) {
    Some(HOLDING_WORK)
  } else if rests(&IN_COMMAND) {
    Some(HOLDING_COMMAND)
  } else {
    None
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
  merged: bool,
}

async fn standing(db: &DatabaseConnection) -> Result<Vec<Standing>, Fault> {
  all(
    db,
    r#"SELECT "id", "item_id", "run_name", "state", "machine_turn", "close_merged" FROM "jobs"
        WHERE "state" IN ('starting', 'running', 'reviewing') OR "machine_turn" OR "close_merged""#,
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
      merged: row.try_get("", "close_merged")?,
    })
  })
  .collect()
}

/// The items the job service holds under a close, each with where its closes stand.
async fn closing(service: &JobService) -> Result<BTreeMap<i64, Vec<Close>>, String> {
  Ok(
    closes::every_recorded(service)
      .await?
      .iter()
      .filter_map(|item| Some((item["id"].as_i64()?, closes::of(item))))
      .collect(),
  )
}

/// One pass: the machine's turn and the merged closes read, and each standing job marked by them. A test's ground
/// reads nothing; a reading of the closes that fails marks no job merged.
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
    in_command: in_command(),
    merged: Reading::merged_of(&closes),
  };

  if let Err(why) = mark(db, &reading).await {
    eprintln!("machine turn: the jobs were not marked: {}", why.detail);
  }
}

/// Each running job marked by the reading, and every other job unmarked; each standing job marked merged where its
/// item's close merged its commit. Answers the jobs whose marks changed, each turn of a mark told in one line of
/// the log.
pub async fn mark(db: &DatabaseConnection, reading: &Reading) -> Result<Vec<i64>, Fault> {
  let mut changed = vec![];

  for job in standing(db).await? {
    let named = job.run.as_deref();
    let in_turn = job.state == "running" && named.is_some_and(|run| reading.holds(run));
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
        true => reading.source(run_name).unwrap_or("named by no part of the reading"),
        false => "the reading no longer names it",
      };
      eprintln!(
        "machine turn: job {} is {} (item {}, run {run_name}): {source}",
        job.id,
        if in_turn { "marked" } else { "unmarked" },
        job.item,
      );
    }

    let merged = reading.merged.contains(&job.item) && job.state != "ended";

    if merged != job.merged {
      run(
        db,
        r#"UPDATE "jobs" SET "close_merged" = $2 WHERE "id" = $1"#,
        vec![job.id.into(), merged.into()],
      )
      .await?;

      if !changed.contains(&job.id) {
        changed.push(job.id);
      }

      eprintln!(
        "machine turn: job {} {} its agent's seat (item {}, run {run_name}): {}",
        job.id,
        if merged { "frees" } else { "holds" },
        job.item,
        if merged {
          "its item's close merged its commit"
        } else {
          "its item's close no longer stands merged"
        },
      );
    }
  }

  Ok(changed)
}
