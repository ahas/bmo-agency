//! What the job guard stands on in the shell hook's process (docs/live-claude-guard.md): the testbed's
//! `classify` verb for a heavy command and its `call` verb for the runs that never started, agency's store for the accounts' record directories, the job's
//! live-Claude opening, its own checkout and the ones it borrowed, the machine's own configuration directory,
//! and the job service for the job's item, which says whether the job reviews a pull request. The store is opened once, and only where a reading needs it; one
//! that cannot be reached answers that nothing is known.

use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;

use harness_machine::members;
use harness_providers::Machine;
use policy::job_checks::JOB_CHECKS;
use sea_orm::DatabaseConnection;
use tokio::sync::OnceCell;

use super::live_claude;
use super::tool_brief::READ_SECONDS;
use crate::command_reading::browser;
use crate::command_reading::job_guard::JobGround;
use crate::command_reading::paid_keys::PaidKey;
use crate::command_reading::reviewed::Review;
use crate::command_reading::testbed::{CallRuns, Classified, every_call};
use crate::command_reading::writes::{
  Checkouts, DeployTree, ForeignCheckout, STRUCTURE_DOCUMENT, SealedTree,
};
use crate::control::claude_accounts::{accounts, named_machine_config_dir};
use crate::places::checkouts::git_at;
use crate::places::job_trees::MAINS;
use crate::queue::holds::JOB_HOLDER;
use crate::queue::job_browser::{self, BrowserMark, GivenBack};
use crate::queue::orderer::JobService;
use crate::queue::paths::resolve;
use crate::queue::workers::{Worker, job_tree_of, workers};
use crate::watches::pull_requests::review_of;
use store::{all, one, run};

/// The testbed's binary, found on the path as every caller finds it.
const TESTBED: &str = "bmo-testbed";

// The testbed's `call` answer for the ids, or nothing where it cannot be asked or does not read.
async fn call_runs(ids: &[String]) -> Option<CallRuns> {
  let done = tokio::process::Command::new(TESTBED)
    .args(["call", "--json"])
    .args(ids)
    .stdin(Stdio::null())
    .stderr(Stdio::null())
    .kill_on_drop(true)
    .output()
    .await
    .inspect_err(|why| eprintln!("job-guard: {TESTBED}: {why}"))
    .ok()?;

  done.status.success().then(|| serde_json::from_slice(&done.stdout).ok()).flatten()
}

/// The job guard's ground for one call of the hook.
pub struct StoreGround {
  data_root: PathBuf,
  machine: Machine,
  run: Option<String>,
  store: OnceCell<Option<DatabaseConnection>>,
  job: OnceCell<Option<Job>>,
  given_back: OnceCell<GivenBack>,
}

// The job working in this program's run, as agency's store holds it.
#[derive(Clone, Debug)]
struct Job {
  id: i64,
  worker: String,
}

impl StoreGround {
  /// The ground under a data root, for the job this process runs for where it is a job's.
  pub fn new(data_root: &Path, machine: Machine) -> Self {
    Self {
      data_root: data_root.to_path_buf(),
      machine,
      run: live_claude::job_run(),
      store: OnceCell::new(),
      job: OnceCell::new(),
      given_back: OnceCell::new(),
    }
  }

  // The latest job working in the run, whatever its state: the program asking is that job's own.
  async fn job(&self) -> Option<&Job> {
    self
      .job
      .get_or_init(|| async {
        let run = crate::job_facts::latest_in_run(self.db().await?, self.run.as_deref()?)
          .await
          .inspect_err(|why| eprintln!("job-guard: {why}"))
          .ok()??;

        Some(Job {
          id: run.id,
          worker: run.checkout,
        })
      })
      .await
      .as_ref()
  }

  // The looks of the mark's calls the testbed says never started, asked once for the hook's call and only where
  // the mark holds any; nothing where it cannot be asked or its answer does not read.
  async fn given_back(&self, mark: &BrowserMark) -> &GivenBack {
    self
      .given_back
      .get_or_init(|| async {
        if mark.calls.is_empty() {
          return GivenBack::new();
        }

        let ids: Vec<String> = mark.calls.keys().cloned().collect();
        let answer = every_call(&ids, call_runs).await;

        browser::given_back(mark, &answer, self.machine.var("HOME").unwrap_or_default())
      })
      .await
  }

  async fn stored_mark(&self) -> Option<BrowserMark> {
    let (job, db) = (self.job().await?, self.db().await?);

    job_browser::read(db, job.id)
      .await
      .inspect_err(|why| eprintln!("job-guard: {}", why.detail))
      .ok()?
  }

  async fn db(&self) -> Option<&DatabaseConnection> {
    self
      .store
      .get_or_init(|| async {
        super::store(&self.data_root)
          .await
          .inspect_err(|why| eprintln!("job-guard: {why}"))
          .ok()
      })
      .await
      .as_ref()
  }
}

impl JobGround for StoreGround {
  async fn classify(&self, line: &str) -> Option<Classified> {
    let done = tokio::process::Command::new(TESTBED)
      .args(["classify", "--json", line])
      .stdin(Stdio::null())
      .stderr(Stdio::null())
      .kill_on_drop(true)
      .output()
      .await
      .inspect_err(|why| eprintln!("job-guard: {TESTBED}: {why}"))
      .ok()?;

    // Light is 0 and heavy 1; anything else is words it could not read.
    match done.status.code() {
      Some(0 | 1) => serde_json::from_slice(&done.stdout).ok(),
      _ => None,
    }
  }

  async fn config_dirs(&self) -> Vec<String> {
    let mut dirs = Vec::new();

    // A session with no configuration home of its own, on a machine that knows no home, has no machine directory to guard.
    match named_machine_config_dir(&self.machine) {
      Ok(dir) => dirs.push(dir),
      Err(why) => eprintln!("job-guard: {why}"),
    }

    if let Some(db) = self.db().await {
      match accounts(db).await {
        Ok(held) => dirs.extend(held.iter().map(|account| account.records_dir(&self.machine))),
        Err(why) => eprintln!("job-guard: {}", why.error),
      }
    }

    dirs.iter().map(|dir| dir.to_string_lossy().into_owned()).collect()
  }

  async fn opening(&self) -> Option<i64> {
    let run = self.run.as_deref()?;
    let row = one(
      self.db().await?,
      r#"SELECT "id" FROM "live_claude_openings" WHERE "run" = $1 ORDER BY "id" DESC LIMIT 1"#,
      vec![run.into()],
    )
    .await
    .ok()??;

    row.try_get::<i64>("", "id").ok()
  }

  async fn record(&self, opening: i64, what: &str) {
    let Some(db) = self.db().await else { return };

    if let Err(why) = run(
      db,
      r#"INSERT INTO "live_claude_runs" ("opening_id", "what", "ran_at") VALUES ($1, $2, $3)"#,
      vec![opening.into(), what.into(), crate::now_ms().into()],
    )
    .await
    {
      eprintln!("job-guard: {why}");
    }
  }

  async fn browser_mark(&self) -> Option<BrowserMark> {
    let mark = self.stored_mark().await?;

    Some(mark.less(self.given_back(&mark).await))
  }

  async fn paid_keys(&self) -> Vec<PaidKey> {
    // The members file is read whether the store answers or not.
    let members = members::read(&members::path(&self.data_root))
      .inspect_err(|why| eprintln!("job-guard: {why}"))
      .unwrap_or_default();

    crate::paid_calls::keys(self.db().await, &members, &self.data_root).await
  }

  fn git(&self, folder: &str, args: &[&str]) -> Result<String, String> {
    git_at(folder, args)
  }

  async fn review(&self) -> Option<Review> {
    let (job, db) = (self.job().await?, self.db().await?);
    let id = crate::job_facts::item_of(db, job.id)
      .await
      .inspect_err(|why| eprintln!("job-guard: {}", why.detail))
      .ok()??;
    let vars = self.machine.vars().map(|(name, value)| (name.to_owned(), value.to_owned())).collect();
    let Some(service) = JobService::of(&vars) else {
      eprintln!("job-guard: item {id}: the deployment names no job service or no credential for it");
      return None;
    };
    // Bounded, so a job service that does not answer refuses the command rather than holding the hook.
    let item = tokio::time::timeout(Duration::from_secs(READ_SECONDS), service.item(id))
      .await
      .map_err(|why| why.to_string())
      .and_then(|read| read)
      .inspect_err(|why| eprintln!("job-guard: item {id}: {why}"))
      .ok()??;

    review_of(&item)
  }

  async fn take_browser(&self, call: Option<&str>, ran: &[String]) -> Option<String> {
    let mark = self.stored_mark().await?;
    let back = self.given_back(&mark).await;
    let (job, db) = (self.job().await?, self.db().await?);

    job_browser::take(db, job.id, call, ran, back, JOB_CHECKS.browser_runs)
      .await
      .inspect_err(|why| eprintln!("job-guard: {}", why.detail))
      .ok()?
  }

  async fn deploy_trees(&self) -> Vec<DeployTree> {
    let (Some(db), Some(home)) = (self.db().await, self.machine.var("HOME").map(Path::new)) else {
      return Vec::new();
    };

    crate::deployed::local_checkouts(db)
      .await
      .into_iter()
      .filter_map(|(repository, checkout)| {
        let root = crate::deployed::deploy_root(&checkout, home)?;

        Some(DeployTree {
          repository,
          root: root.to_string_lossy().into_owned(),
        })
      })
      .collect()
  }

  async fn checkouts(&self) -> Checkouts {
    let (Some(job), Some(db)) = (self.job().await, self.db().await) else {
      return Checkouts::default();
    };
    let known = match workers(db).await {
      Ok(known) => known,
      Err(why) => {
        eprintln!("job-guard: {}", why.detail);
        return Checkouts::default();
      }
    };
    let Some(own) = known.iter().find(|checkout| checkout.name == job.worker) else {
      return Checkouts::default();
    };
    let borrowed: Vec<String> = match all(
      db,
      r#"SELECT "worker_name" FROM "assignments" WHERE "holder_name" = $1 AND "state" IN ('held', 'running')"#,
      vec![format!("{JOB_HOLDER}{}", job.id).into()],
    )
    .await
    {
      Ok(rows) => rows.iter().filter_map(|row| row.try_get("", "worker_name").ok()).collect(),
      Err(why) => {
        eprintln!("job-guard: {why}");
        return Checkouts::default();
      }
    };
    let path = |checkout: &Worker| resolve(&checkout.cwd).to_string_lossy().into_owned();
    let here: Vec<&Worker> = known
      .iter()
      .filter(|checkout| !checkout.cwd.is_empty() && checkout.node == own.node)
      .collect();
    let (writes_in, others): (Vec<&Worker>, Vec<&Worker>) = here.into_iter().partition(|checkout| {
      checkout.name == own.name || borrowed.contains(&checkout.name) || path(checkout) == path(own)
    });

    // An umbrella guards the files its folder tracks, for its own job and every other: it is no other worker's
    // checkout beyond them, so a place below its folder that no checkout names stays unguarded.
    let sealed = writes_in
      .iter()
      .chain(&others)
      .filter(|checkout| checkout.umbrella)
      .map(|checkout| SealedTree {
        repository: checkout.repository().to_owned(),
        cwd: path(checkout),
        tracked: tracked_files(&path(checkout)),
      })
      .collect();

    let checkouts = Checkouts {
      sealed,
      own: writes_in.iter().map(|checkout| path(checkout)).collect(),
      foreign: others
        .into_iter()
        .filter(|checkout| !checkout.umbrella)
        .map(|checkout| ForeignCheckout {
          worker: checkout.name.clone(),
          repository: checkout.repository().to_owned(),
          cwd: path(checkout),
        })
        .collect(),
    };
    let trees: Vec<(PathBuf, PathBuf)> = writes_in
      .iter()
      .filter_map(|checkout| {
        let base = known.iter().find(|base| base.name == checkout.repository())?;

        job_tree_of(&checkout.cwd, &base.cwd)
      })
      .collect();
    let bases: Vec<(String, String)> = known
      .iter()
      .filter(|base| {
        base.name == base.repository() && base.node.is_none() && !base.cwd.is_empty() && !base.umbrella
      })
      .map(|base| (base.repository().to_owned(), path(base)))
      .collect();
    let checkouts = with_main_copies(checkouts, &trees, &bases);

    through_trees(checkouts, &trees)
  }
}

/// The checkouts with the main copies a job's trees link their sibling repositories to, each guarded as another
/// worker's checkout by its own spelling (docs/worker-slots.md, 「The main copies」): the copy of every base below a
/// tree's mirrored folder stands at that path under its workbench's main copies, and a job borrows the repository to
/// change it, as it borrows any checkout. Each `(top, mirrored)` is a job tree's top and the folder it mirrors, and
/// each base is its repository with its path.
pub fn with_main_copies(
  mut checkouts: Checkouts,
  trees: &[(PathBuf, PathBuf)],
  bases: &[(String, String)],
) -> Checkouts {
  for (top, mirrored) in trees {
    let Some(mains) = top.parent().and_then(Path::parent).map(|workbench| workbench.join(MAINS)) else {
      continue;
    };

    for (repository, base) in bases {
      let Ok(below) = Path::new(base).strip_prefix(mirrored) else { continue };

      if below.as_os_str().is_empty() {
        continue;
      }

      let cwd = mains.join(below).to_string_lossy().into_owned();

      if !checkouts.foreign.iter().any(|checkout| checkout.cwd == cwd) {
        checkouts.foreign.push(ForeignCheckout {
          worker: format!("{repository} (main copy)"),
          repository: repository.clone(),
          cwd,
        });
      }
    }
  }

  checkouts
}

// The checkouts again as a job tree's links spell them (docs/worker-slots.md, 「Names and places」): the sibling
// repositories beside a job's worktree are links to their base checkouts, so a write through a link is a write in
// that checkout, and an umbrella's tracked files reached through the tree are its own. Each `(top, mirrored)` is a
// job tree's top and the folder it mirrors. The job's own worktree stands in its tree where its base's link would,
// so no spelling lands on a folder the job writes in.
pub fn through_trees(mut checkouts: Checkouts, trees: &[(PathBuf, PathBuf)]) -> Checkouts {
  let own = checkouts.own.clone();
  let spelled = |cwd: &str| -> Vec<String> {
    trees
      .iter()
      .filter_map(|(top, mirrored)| {
        let below = Path::new(cwd).strip_prefix(mirrored).ok()?;

        Some(top.join(below).to_string_lossy().trim_end_matches('/').to_owned())
      })
      .filter(|cwd| !own.contains(cwd))
      .collect()
  };
  let foreign: Vec<ForeignCheckout> = checkouts
    .foreign
    .iter()
    .flat_map(|checkout| {
      spelled(&checkout.cwd).into_iter().map(|cwd| ForeignCheckout {
        cwd,
        ..checkout.clone()
      })
    })
    .collect();
  let sealed: Vec<SealedTree> = checkouts
    .sealed
    .iter()
    .flat_map(|tree| {
      spelled(&tree.cwd).into_iter().map(|cwd| SealedTree {
        cwd,
        ..tree.clone()
      })
    })
    .collect();

  checkouts.foreign.extend(foreign);
  checkouts.sealed.extend(sealed);
  checkouts
}

// The files an umbrella's git tracks, relative to its folder, `STRUCTURE.md` left out for any job to mend; none where git
// cannot read them.
fn tracked_files(root: &str) -> Vec<String> {
  let listed = std::process::Command::new("git")
    .args(["-C", root, "ls-files", "-z"])
    .stdin(std::process::Stdio::null())
    .stderr(std::process::Stdio::null())
    .output();

  match listed {
    Ok(listed) if listed.status.success() => listed
      .stdout
      .split(|byte| *byte == 0)
      .filter(|file| !file.is_empty())
      .map(|file| String::from_utf8_lossy(file).into_owned())
      .filter(|file| file.rsplit('/').next() != Some(STRUCTURE_DOCUMENT))
      .collect(),
    _ => {
      eprintln!("job-guard: the files the umbrella at {root} tracks could not be read");
      vec![]
    }
  }
}
