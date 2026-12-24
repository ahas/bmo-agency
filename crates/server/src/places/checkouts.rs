//! A support worker's worktree made at its launch (docs/worker-slots.md, 「Names and places」), and a
//! renamed worker's checkout moved to the directory its rename names (「A worker of its own in a
//! worktree」), its row pointed there only once it stands there. A job of the worker at work holds the
//! checkout's lock and puts the move off to the next pass.

use std::path::Path;
use std::process::{Output, Stdio};

use policy::agent_renames::{AGENT_RENAMES, RenamedKind};
use store::run;

use super::{AgentRow, Ground, locks};

/// The command a repository sets a fresh worktree up with: the script of this name in its own
/// `package.json`. The repository knows what it needs installed and linked; this side only runs it.
pub const WORKTREE_SETUP_SCRIPT: &str = "worktree:setup";

/// The testbed's own declaration, whose `[test] setup` installs a checkout where no setup script is named.
const TESTBED_DECLARATION: &str = "testbed.toml";

/// The testbed's answer where a declared setup line failed: its not-run exit (the testbed's docs/boundary.md,
/// 「`setup`」). Any other failing answer, an older testbed that knows no `setup` among them, is said and passed.
const SETUP_NOT_RUN: i32 = 75;

/// The programs a checkout's setup runs and the data root the testbed keeps its ready mark under.
#[derive(Clone, Debug)]
pub struct Installers {
  /// Bun, which runs a manifest's setup script.
  pub bun: String,
  /// The testbed, which runs a declaration's `[test] setup`.
  pub testbed: String,
  /// The data root handed to the testbed, so its mark is the one a job's own change check reads.
  pub data_root: std::path::PathBuf,
}

impl Installers {
  /// The machine's own programs, each by its bare name where the machine names none.
  pub fn of(ground: &Ground) -> Self {
    let program = |name: &str| {
      ground
        .machine()
        .program(name)
        .map_or_else(|| name.to_owned(), |path| path.to_string_lossy().into_owned())
    };

    Self {
      bun: program("bun"),
      testbed: program("bmo-testbed"),
      data_root: ground.roots.data.clone(),
    }
  }
}

// A folder that lost its worktree registration cleared, off the async threads.
pub(super) async fn clear_disconnected(worker: &str, cwd: &str, base_cwd: &str) -> Result<(), String> {
  let (cwd, base_cwd) = (cwd.to_owned(), base_cwd.to_owned());

  tokio::task::spawn_blocking(move || super::job_trees::clear_disconnected(&cwd, &base_cwd))
    .await
    .map_err(|why| why.to_string())
    .and_then(|cleared| cleared)
    .map_err(|why| format!("{worker}: {why}"))
}

// The row of a support checkout on this machine and the name of its base; none for any other.
async fn support_row(ground: &Ground, worker: &str) -> Result<Option<(AgentRow, String)>, String> {
  let Some(row) = AgentRow::checkout_named(&ground.db, worker).await.map_err(|refused| refused.detail)?
  else {
    return Ok(None);
  };
  let Some(base) = row.support_of.as_deref().map(str::trim).filter(|base| !base.is_empty()) else {
    return Ok(None);
  };

  if row.node.is_some() {
    return Ok(None);
  }

  let base = base.to_owned();

  Ok(Some((row, base)))
}

/// A support checkout made where it is missing, before its program is stood: a worktree detached at its base
/// checkout's main branch, the submodules first and the repository's own setup after them, or an empty folder
/// where the base is no git checkout. What an earlier job that has ended left in it is cleared first (「A support
/// checkout after its job」), and a worktree standing detached is then brought up to main where nothing in it is
/// open — no tracked change, and no commit main does not hold — and left as it stands otherwise, as one standing on
/// a branch always is. A base, an umbrella's support checkout, which is the umbrella's own folder, and one on a node
/// are left as they are.
pub async fn ensure_support_checkout(ground: &Ground, worker: &str) -> Result<(), String> {
  let Some((row, base)) = support_row(ground, worker).await? else { return Ok(()) };
  let Some(cwd) = row.cwd.as_deref().filter(|cwd| !cwd.is_empty()) else { return Ok(()) };
  let Some(base_row) =
    AgentRow::checkout_named(&ground.db, &base).await.map_err(|refused| refused.detail)?
  else {
    return Ok(());
  };
  let Some(base_cwd) = base_row.cwd.as_deref().filter(|cwd| !cwd.is_empty()) else {
    return Ok(());
  };

  let Some(checkout) = crate::queue::workers::worker_row(&ground.db, worker)
    .await
    .map_err(|refused| refused.detail)?
  else {
    return Ok(());
  };

  if checkout.umbrella {
    return Ok(());
  }

  // Two launches never make one worktree at once; the one that waits, however long the other's making
  // takes, finds it standing when it looks.
  let lock = locks::lock_path(&ground.roots.data, cwd);
  let _held = locks::hold(lock).await.map_err(|why| format!("{worker}: the lock of {cwd}: {why}"))?;

  clear_disconnected(worker, cwd, base_cwd).await?;

  // What an ended job left is parked and its folder taken away first; a record made before the folders moved
  // under the data root names its new folder after it, which is where the worktree is made.
  let cwd = match left_by_ended_job(ground, worker).await? {
    Some((job, item)) => {
      cleared(ground, &checkout, base_cwd, job, item).await?;

      crate::queue::workers::worker_row(&ground.db, worker)
        .await
        .map_err(|refused| refused.detail)?
        .map_or_else(|| cwd.to_owned(), |checkout| checkout.cwd)
    }
    None => cwd.to_owned(),
  };
  let cwd = cwd.as_str();

  if !Path::new(base_cwd).join(".git").exists() {
    return std::fs::create_dir_all(cwd).map_err(|why| format!("{worker}: {cwd}: {why}"));
  }

  let installers = Installers::of(ground);
  let (base_cwd, cwd) = (base_cwd.to_owned(), cwd.to_owned());

  if Path::new(&cwd).join(".git").exists() {
    return tokio::task::spawn_blocking(move || bring_up(&base_cwd, &cwd, &installers))
      .await
      .map_err(|why| format!("{worker}: {why}"))?;
  }

  tokio::task::spawn_blocking(move || {
    super::job_trees::mirror(&cwd, &base_cwd)?;
    make_worktree(&base_cwd, &cwd, &installers)
  })
  .await
  .map_err(|why| format!("{worker}: {why}"))?
}

/// A job's own support checkout put on the job's branch as the job launches (docs/worker-slots.md, 「A job's own
/// branch」), cut from the remote's main fetched just before and set up where it moved, under the checkout's lock.
/// The same checkouts as `ensure_support_checkout` are left as they stand, and so is one holding anything open on
/// main; a checkout git cannot put there is said on the error stream and the job works where it stands.
pub async fn put_job_on_branch(ground: &Ground, worker: &str, item: i64) -> Result<(), String> {
  if item <= 0 {
    return Ok(());
  }

  let Some((_, base)) = support_row(ground, worker).await? else { return Ok(()) };
  let Some(base_cwd) = AgentRow::checkout_named(&ground.db, &base)
    .await
    .map_err(|refused| refused.detail)?
    .and_then(|base_row| base_row.cwd.filter(|cwd| !cwd.is_empty()))
  else {
    return Ok(());
  };
  let Some(checkout) = crate::queue::workers::worker_row(&ground.db, worker)
    .await
    .map_err(|refused| refused.detail)?
  else {
    return Ok(());
  };

  if checkout.umbrella || !Path::new(&checkout.cwd).join(".git").exists() {
    return Ok(());
  }

  let lock = locks::lock_path(&ground.roots.data, &checkout.cwd);
  let _held = locks::hold(lock)
    .await
    .map_err(|why| format!("{worker}: the lock of {}: {why}", checkout.cwd))?;
  let installers = Installers::of(ground);
  let (cwd, branch) = (checkout.cwd.clone(), super::loan_branch::job_branch(item));
  let placed = tokio::task::spawn_blocking(move || {
    if super::loan_branch::open_on_main(&cwd, &base_cwd) {
      return Ok(false);
    }

    super::loan_branch::put_on_branch(&cwd, &base_cwd, &branch, &installers)
  })
  .await
  .map_err(|why| format!("{worker}: {why}"))?;

  if let Err(why) = placed {
    eprintln!("{worker}: its checkout was not put on the job's branch: {why}");
  }

  Ok(())
}

/// A detached support worktree put on its base's main, still detached, and set up again, where nothing in it is
/// open: no tracked file changed, and its `HEAD` a commit main holds, so no job's work stands only there. One
/// standing on a branch, holding anything open, or already at main is left as it stands; a setup that fails says why.
pub fn bring_up(base: &str, cwd: &str, installers: &Installers) -> Result<(), String> {
  // A job stands on its branch between its stages, and detached there its next commit would be on none.
  if super::loan_branch::standing_branch(cwd).is_some() {
    return Ok(());
  }

  let main = main_branch(base);
  let (Ok(head), Ok(tip)) = (git_at(cwd, &["rev-parse", "HEAD"]), git_at(base, &["rev-parse", &main]))
  else {
    return Ok(());
  };

  if head == tip
    || !git_at(cwd, &["status", "--porcelain", "--untracked-files=no"]).is_ok_and(|open| open.is_empty())
    || git_at(cwd, &["merge-base", "--is-ancestor", "HEAD", &tip]).is_err()
  {
    return Ok(());
  }

  git_at(cwd, &["checkout", "--quiet", "--detach", &tip])
    .map_err(|why| format!("the worktree at {cwd} could not be put on {main}: {why}"))?;
  println!("{cwd}: brought up to {main} at {}", &tip[..tip.len().min(12)]);

  set_up(Path::new(cwd), installers, false)
}

// The worktree made and set up, or why it could not be: what a cut off removal left is deleted first, any other
// directory holding anything that is not a checkout is somebody's, and a worktree whose setup failed is taken
// away so the next launch makes it afresh rather than working in a half-installed one.
fn make_worktree(base: &str, cwd: &str, installers: &Installers) -> Result<(), String> {
  let at = Path::new(cwd);

  if super::job_trees::half_removed(cwd, base) {
    std::fs::remove_dir_all(at).map_err(|why| format!("{cwd}: {why}"))?;
    println!("{cwd}: what a cut off removal left was deleted");
  }

  if at.exists()
    && (!at.is_dir() || std::fs::read_dir(at).map_or(true, |mut entries| entries.next().is_some()))
  {
    return Err(format!(
      "{cwd} holds something that is not a worktree, so it cannot be a support worker's working path."
    ));
  }

  worktree_at(base, &["prune"])?;

  let main = main_branch(base);

  worktree_at(base, &["add", "--detach", cwd, &main])
    .map_err(|why| format!("the worktree at {cwd} could not be made from {main}: {why}"))?;

  if let Err(why) = set_up(at, installers, true) {
    if let Err(refused) = worktree_at(base, &["remove", "--force", cwd]) {
      eprintln!("{cwd}: git did not remove it, so its folder is deleted: {refused}");

      if let Err(left) = super::job_trees::discard(cwd, base) {
        eprintln!("{left}");
      }
    }

    return Err(why);
  }

  Ok(())
}

// The repository's own setup of a checkout: its submodules brought to the commit's pins first, what is open
// inside them thrown away where `discard` says the tree is no one's yet, then the script its manifest names
// where it names one, and otherwise the setup its testbed declaration names.
pub(super) fn set_up(at: &Path, installers: &Installers, discard: bool) -> Result<(), String> {
  bring_submodules(at, discard)?;

  if !setup_script(at) {
    return declared_setup(at, installers);
  }

  // The setup runs until its script exits, however long a cold install takes.
  let done = std::process::Command::new(&installers.bun)
    .args(["run", WORKTREE_SETUP_SCRIPT])
    .current_dir(at)
    .stdin(Stdio::null())
    .output()
    .map_err(|why| format!("{}: {why}", at.display()))?;
  let code = done.status.code();

  if code == Some(0) {
    return Ok(());
  }

  let said = last_said(&done);

  Err(format!(
    "{WORKTREE_SETUP_SCRIPT} failed in {} ({}):\n{said}",
    at.display(),
    code.map_or_else(|| "ended by a signal".to_owned(), |code| code.to_string())
  ))
}

// The testbed's declared setup run in a checkout that has a declaration, bounded by the policy's
// `setup_seconds`, with the ready mark it shares with the job's own change check: a line that failed is the
// setup's failure, while a testbed that is missing, too old to know the verb or cut short is said on the error
// stream and the checkout goes on as it stands, as a change check would ready it anyway.
fn declared_setup(at: &Path, installers: &Installers) -> Result<(), String> {
  if !at.join(TESTBED_DECLARATION).is_file() {
    return Ok(());
  }

  let seconds = policy::workers::WORKERS.setup_seconds.to_string();
  let done = std::process::Command::new("timeout")
    .args(["-k", "10", &seconds, &installers.testbed, "setup"])
    .current_dir(at)
    .env("BMO_DATA_DIR", &installers.data_root)
    .stdin(Stdio::null())
    .output();
  let done = match done {
    Ok(done) => done,
    Err(why) => {
      eprintln!("{}: the declared setup did not run: {why}", at.display());

      return Ok(());
    }
  };
  let said = last_said(&done);

  match done.status.code() {
    Some(0) => {
      println!("{}: {said}", at.display());

      Ok(())
    }
    Some(SETUP_NOT_RUN) => Err(format!("the declared setup failed in {}:\n{said}", at.display())),
    code => {
      let code = code.map_or_else(|| "ended by a signal".to_owned(), |code| code.to_string());

      eprintln!("{}: the declared setup did not finish ({code}): {said}", at.display());

      Ok(())
    }
  }
}

// The last lines a setup's run printed, what it wrote to the error stream after the rest.
fn last_said(done: &Output) -> String {
  let whole = format!("{}{}", String::from_utf8_lossy(&done.stdout), String::from_utf8_lossy(&done.stderr));
  let lines: Vec<&str> = whole.trim().lines().collect();

  lines[lines.len().saturating_sub(8)..].join("\n")
}

// The repository's main branch, which a support worker's worktree is detached at: the branch the base
// checkout stands on where that is not a job's; on a job's branch, the one it was put on from where that
// was written down and still exists; and otherwise the one the remote's head names, then `main`, then
// `master`.
pub(super) fn main_branch(base: &str) -> String {
  if let Ok(standing) = git_at(base, &["symbolic-ref", "--quiet", "--short", "HEAD"])
    && !standing.is_empty()
  {
    if !standing.starts_with("work/") {
      return standing;
    }

    let key = format!("branch.{standing}.bmo-main");

    if let Ok(from) = git_at(base, &["config", "--get", &key])
      && !from.is_empty()
      && !from.starts_with("work/")
      && branch_exists(base, &from)
    {
      return from;
    }
  }

  if let Ok(head) = git_at(base, &["symbolic-ref", "--quiet", "--short", "refs/remotes/origin/HEAD"])
    && let Some((_, branch)) = head.split_once('/')
  {
    return branch.to_owned();
  }

  ["main", "master"]
    .into_iter()
    .find(|name| branch_exists(base, name))
    .unwrap_or("main")
    .to_owned()
}

pub(super) fn branch_exists(base: &str, branch: &str) -> bool {
  git_at(base, &["rev-parse", "--verify", "--quiet", &format!("refs/heads/{branch}")]).is_ok()
}

// Whether the repository names a setup script for its fresh worktrees.
fn setup_script(at: &Path) -> bool {
  std::fs::read_to_string(at.join("package.json"))
    .ok()
    .and_then(|text| serde_json::from_str::<serde_json::Value>(&text).ok())
    .is_some_and(|manifest| manifest["scripts"][WORKTREE_SETUP_SCRIPT].is_string())
}

/// One `git worktree` command in a checkout, under its repository's worktrees lock.
pub(super) fn worktree_at(cwd: &str, args: &[&str]) -> Result<String, String> {
  let lock = locks::worktrees_lock_path(cwd)?;
  let _held = locks::hold_waiting(&lock).map_err(|why| format!("{}: {why}", lock.display()))?;

  git_at(cwd, &[&["worktree"], args].concat())
}

// Git in a directory, asked nothing on its terminal and handed no editor: what it printed, or why it
// failed.
pub fn git_at(cwd: &str, args: &[&str]) -> Result<String, String> {
  git_with(cwd, args, &[])
}

/// `git_at` with these variables set beside its own.
pub(super) fn git_with(cwd: &str, args: &[&str], env: &[(&str, &Path)]) -> Result<String, String> {
  let done = std::process::Command::new("git")
    .arg("-C")
    .arg(cwd)
    .args(args)
    .envs(env.iter().copied())
    .env("GIT_EDITOR", "true")
    .env("GIT_TERMINAL_PROMPT", "0")
    .stdin(Stdio::null())
    .output()
    .map_err(|why| format!("git: {why}"))?;

  if done.status.success() {
    return Ok(String::from_utf8_lossy(&done.stdout).trim().to_owned());
  }

  let said = String::from_utf8_lossy(&done.stderr).trim().to_owned();

  Err(if said.is_empty() { format!("git {} failed", args.join(" ")) } else { said })
}

/// The submodules the commit a checkout stands on pins, each cloned where it is missing and put on the
/// pinned commit (docs/worker-slots.md, 「Names and places」). A submodule that does not stand on its
/// pin has its pinned commit fetched first, from the checkout the place is a worktree of and
/// otherwise from the submodule's remote, and is moved again, so a pin standing on a branch outside
/// the submodule's default, or one its remote never received, comes up as it does in the base. One whose
/// remote does not answer the clone is cloned from the base's copy instead. A folder an older commit tracked where a submodule now
/// stands keeps only what git ignored in it, installs and builds, which would refuse the clone, so it
/// is emptied first. `discard` throws away what is open inside a submodule, for a tree no one works in;
/// without it git refuses to move a submodule over open work, and that refusal is the answer.
pub fn bring_submodules(cwd: &Path, discard: bool) -> Result<(), String> {
  let (declared, listed) =
    git_here(cwd, &["config", "--file", ".gitmodules", "--get-regexp", r"^submodule\..*\.path$"]);

  // No `.gitmodules`, or one declaring nothing: git answers no, and there is nothing to bring.
  if !declared {
    return Ok(());
  }

  if !git_here(cwd, &["submodule", "sync", "--quiet", "--recursive"]).0 {
    return Err("could not read the submodules' addresses".to_owned());
  }

  // The checkout this place is a worktree of, whose own submodules stand: where a pin's commit waits
  // when the submodule's remote carries no copy of it.
  let base = owning_checkout(cwd);

  for path in listed.lines().filter_map(|line| line.split_once(' ').map(|(_, path)| path)) {
    let Some(pin) = pin_at(cwd, path) else {
      continue;
    };

    let at = cwd.join(path);

    // A folder an older commit tracked where a submodule now stands would refuse the clone, so it is
    // emptied first.
    if !at.join(".git").exists()
      && let Ok(entries) = std::fs::read_dir(&at)
    {
      for entry in entries.flatten() {
        let gone = if entry.file_type().is_ok_and(|kind| kind.is_dir()) {
          std::fs::remove_dir_all(entry.path())
        } else {
          std::fs::remove_file(entry.path())
        };

        if let Err(why) = gone {
          return Err(format!("{}: {why}", entry.path().display()));
        }
      }
    }

    // Cloned where missing and put on the pin, git's own fetch of a pin its remote carries included.
    let _ = bring_onto(cwd, path, discard);

    if stands_on(&at, &pin) {
      continue;
    }

    // A fresh clone holds the branches standing at its remote's heads, and a pinned commit may wait on
    // none of them, or on no remote at all: the checkout this place is a worktree of holds what its own
    // submodules stood on, so its objects are taken from there first, and otherwise from the remote.
    let base_copy = base.as_ref().map(|main| Path::new(main).join(path).to_string_lossy().into_owned());

    // A submodule whose remote did not answer the clone has no repository of its own yet, and a fetch
    // run in its folder would reach the superproject: it is cloned from the base's copy instead, and
    // its remote is named the declared address again after it.
    if !at.join(".git").exists()
      && let Some(from) = &base_copy
    {
      clone_from_copy(cwd, path, from, discard);
    }

    if at.join(".git").exists() && !base_copy.is_some_and(|from| fetch(&at, &from, &pin)) {
      fetch(&at, "origin", &pin);
    }

    // The move tried again with the pin's objects in hand, its own submodules after it.
    if !bring_onto(cwd, path, discard) || !stands_on(&at, &pin) {
      return Err(format!("could not bring the submodule {} of {} to its pin", path, cwd.display()));
    }
  }

  Ok(())
}

// The commit a checkout's index pins at a path, where a commit is pinned there.
fn pin_at(cwd: &Path, path: &str) -> Option<String> {
  let (_, staged) = git_here(cwd, &["ls-files", "--stage", "--", path]);

  staged
    .lines()
    .find(|line| line.starts_with("160000 "))
    .and_then(|line| line.split_whitespace().nth(1))
    .map(str::to_owned)
}

// Whether a submodule's working tree stands on a commit.
fn stands_on(at: &Path, commit: &str) -> bool {
  git_here(at, &["rev-parse", "--verify", "--quiet", "HEAD"]).1 == commit
}

// A submodule asked for a commit from one source: another checkout's copy of it, by path, or the
// remote's name. Whether the source answers.
fn fetch(at: &Path, source: &str, commit: &str) -> bool {
  git_here(at, &["fetch", "--quiet", source, commit]).0
}

// A submodule cloned from another checkout's copy of it, its remote named the address `.gitmodules`
// declares again after it. The copy is a local path, whose transport git allows a submodule only when
// told so; the address is handed to this one run, so the shared configuration keeps the declared one.
fn clone_from_copy(cwd: &Path, path: &str, copy: &str, discard: bool) {
  let Some(name) = submodule_name(cwd, path) else {
    return;
  };

  let address = format!("submodule.{name}.url={copy}");
  let mut args = vec!["-c", "protocol.file.allow=always", "-c", &address];
  args.extend(["submodule", "update", "--quiet", "--init"]);

  if discard {
    args.push("--force");
  }

  args.extend(["--", path]);

  if !git_here(cwd, &args).0 {
    return;
  }

  let (declared, url) =
    git_here(cwd, &["config", "--file", ".gitmodules", &format!("submodule.{name}.url")]);

  if declared {
    git_here(&cwd.join(path), &["remote", "set-url", "origin", &url]);
  }
}

// The name `.gitmodules` gives the submodule at a path.
fn submodule_name(cwd: &Path, path: &str) -> Option<String> {
  let (_, listed) =
    git_here(cwd, &["config", "--file", ".gitmodules", "--get-regexp", r"^submodule\..*\.path$"]);

  listed.lines().find_map(|line| {
    let (key, at) = line.split_once(' ')?;

    (at == path)
      .then(|| key.strip_prefix("submodule.")?.strip_suffix(".path").map(str::to_owned))
      .flatten()
  })
}

// One submodule brought onto the commit its parent records: initialized and cloned where missing, its
// own submodules after it, open work thrown away where `discard` says the tree is no one's.
fn bring_onto(cwd: &Path, path: &str, discard: bool) -> bool {
  let mut args = vec!["submodule", "update", "--quiet", "--init", "--recursive"];

  if discard {
    args.push("--force");
  }

  args.extend(["--", path]);

  git_here(cwd, &args).0
}

/// The checkout a linked worktree belongs to; nothing for a directory that is no linked worktree. The
/// setup asks it in its own blocking pass; `main_checkout_of` answers the same for the async roads.
fn owning_checkout(cwd: &Path) -> Option<String> {
  let (own_read, own) = git_here(cwd, &["rev-parse", "--path-format=absolute", "--git-dir"]);
  let (common_read, common) = git_here(cwd, &["rev-parse", "--path-format=absolute", "--git-common-dir"]);

  if !own_read || !common_read || own == common {
    return None;
  }

  common.strip_suffix("/.git").map(str::to_owned)
}

// Git in a place, asked nothing on its terminal and handed no editor: whether it worked, and what it said.
fn git_here(cwd: &Path, args: &[&str]) -> (bool, String) {
  let ran = std::process::Command::new("git")
    .args(args)
    .current_dir(cwd)
    .env("GIT_EDITOR", "true")
    .env("GIT_TERMINAL_PROMPT", "0")
    .stdin(Stdio::null())
    .output();

  match ran {
    Ok(done) => (done.status.success(), String::from_utf8_lossy(&done.stdout).trim().to_owned()),
    Err(_) => (false, String::new()),
  }
}

async fn git(cwd: &Path, args: &[&str]) -> Option<String> {
  let output = tokio::process::Command::new("git")
    .arg("-C")
    .arg(cwd)
    .args(args)
    .env("GIT_TERMINAL_PROMPT", "0")
    .stdin(std::process::Stdio::null())
    .output()
    .await
    .ok()?;

  output
    .status
    .success()
    .then(|| String::from_utf8_lossy(&output.stdout).trim().to_owned())
}

/// The checkout a linked worktree belongs to; none for a directory that is no linked worktree.
async fn main_checkout_of(cwd: &Path) -> Option<String> {
  let own = git(cwd, &["rev-parse", "--path-format=absolute", "--git-dir"]).await?;
  let common = git(cwd, &["rev-parse", "--path-format=absolute", "--git-common-dir"]).await?;

  if Path::new(&own) == Path::new(&common) {
    return None;
  }

  common.strip_suffix("/.git").map(str::to_owned)
}

/// The worktree moved under its checkout's lock, taken without waiting; whether it now stands there.
async fn move_worktree(ground: &Ground, from: &str, to: &str) -> bool {
  let Some(main) = main_checkout_of(Path::new(from)).await else { return false };

  if Path::new(to).exists() {
    return false;
  }

  let Some(_held) = locks::try_hold(&locks::lock_path(&ground.roots.data, from)) else {
    return false;
  };

  let _worktrees = match locks::hold_worktrees(Path::new(&main)).await {
    Ok(held) => held,
    Err(why) => {
      eprintln!("{from}: not moved: {why}");

      return false;
    }
  };

  git(Path::new(&main), &["worktree", "move", from, to]).await.is_some() && Path::new(to).exists()
}

/// One worker's checkout moved from the directory its row still names to the one its rename names, and
/// the row pointed there once it stands there; whether it moved.
pub async fn move_checkout(ground: &Ground, worker: &str, from: &str, to: &str) -> bool {
  match AgentRow::checkout_named(&ground.db, worker).await {
    Ok(Some(row)) if row.node.is_none() && row.cwd.as_deref() == Some(from) => {}
    Ok(_) => return false,
    Err(refusal) => {
      eprintln!("{worker}: {}", refusal.detail);

      return false;
    }
  }

  if !move_worktree(ground, from, to).await {
    return false;
  }

  match run(
    &ground.db,
    r#"UPDATE "repositories" SET "path" = $1 WHERE "name" = $2"#,
    vec![to.into(), worker.into()],
  )
  .await
  {
    Ok(_) => {
      println!("{worker}: checkout moved to {to}");

      true
    }
    Err(fault) => {
      eprintln!("{worker}: the moved checkout is not written: {fault}");

      false
    }
  }
}

/// Every renamed worker whose row still names its old directory, moved.
pub async fn move_renamed(ground: &Ground) {
  for rename in AGENT_RENAMES.renames.iter().filter(|rename| rename.kind == RenamedKind::Repository) {
    if let Some(cwd) = &rename.cwd {
      move_checkout(ground, &rename.to, &cwd.from, &cwd.to).await;
    }
  }
}

// The last job of a support checkout that has ended since its leftovers were last cleared, by its id and its item;
// none where none has.
async fn left_by_ended_job(ground: &Ground, worker: &str) -> Result<Option<(i64, i64)>, String> {
  let Some(checkout) = crate::queue::workers::worker_row(&ground.db, worker)
    .await
    .map_err(|refused| refused.detail)?
  else {
    return Ok(None);
  };
  let (Some(repository), Some(slot)) = (checkout.support_of.as_deref(), checkout.support_slot) else {
    return Ok(None);
  };
  let row = store::one(
    &ground.db,
    r#"SELECT j."id", j."item_id" FROM "jobs" j
       WHERE j."worker_name" = $1 AND j."state" NOT IN ('starting', 'running', 'reviewing')
         AND j."id" > COALESCE((SELECT s."cleared_through" FROM "support_checkouts" s
                                WHERE s."repository" = $2 AND s."slot" = $3), 0)
       ORDER BY j."id" DESC LIMIT 1"#,
    vec![worker.into(), repository.into(), slot.into()],
  )
  .await
  .map_err(|why| why.to_string())?;

  Ok(match row {
    Some(row) => Some((
      row.try_get("", "id").map_err(|why| why.to_string())?,
      row.try_get("", "item_id").map_err(|why| why.to_string())?,
    )),
    None => None,
  })
}

// What job `job` of `item` left in a support checkout parked on its branch and the checkout's folder taken away,
// under the checkout's lock the caller holds, and the checkout marked cleared through that job; its record stays,
// so the next launch of its slot makes the folder afresh from main, and a record made before the folders moved
// under the data root is pointed at its folder there. A worktree that cannot be parked says why and stays as it
// stands.
async fn cleared(
  ground: &Ground,
  checkout: &crate::queue::workers::Worker,
  base_cwd: &str,
  job: i64,
  item: i64,
) -> Result<(), String> {
  let worker = checkout.name.clone();
  let (moving, base) = (checkout.clone(), base_cwd.to_owned());
  // A worktree, whose `.git` is a file, is parked and taken away; the folder of a repository whose base is no git
  // checkout is taken away; and anything else where a worktree belongs, a clone of its own among it, is somebody's
  // and is left alone.
  let done = tokio::task::spawn_blocking(move || {
    let git_base = Path::new(&base).join(".git").exists();

    if git_base && Path::new(&moving.cwd).join(".git").is_file() {
      super::loan_branch::clear(&moving.cwd, &base, item)?;
    }

    super::job_trees::take_away(&moving, &base)
  })
  .await
  .map_err(|why| format!("{worker}: {why}"))?;

  let gone = match done {
    Ok(gone) => gone,
    Err(why) => {
      eprintln!("{worker}: what job {job} left was not cleared: {why}");

      return Ok(());
    }
  };
  let path = match gone {
    true => fresh_path(ground, checkout).await?,
    false => None,
  };

  run(
    &ground.db,
    r#"UPDATE "support_checkouts" SET "cleared_through" = $2, "path" = COALESCE("path", $3)
       WHERE "repository" || '-w' || "slot"::text = $1 AND "cleared_through" < $2"#,
    vec![worker.clone().into(), job.into(), path.into()],
  )
  .await
  .map_err(|why| why.to_string())?;
  if gone {
    println!("{worker}: what job {job} left was parked and its folder taken away");
  } else {
    println!(
      "{worker}: after job {job}, {} is no worktree of the base and was left as it stands",
      checkout.cwd
    );
  }

  Ok(())
}

// The folder under the data root a support checkout's next launch makes it at, where its record keeps none.
async fn fresh_path(
  ground: &Ground,
  checkout: &crate::queue::workers::Worker,
) -> Result<Option<String>, String> {
  let every = crate::repositories::every(&ground.db).await.map_err(|fault| fault.to_string())?;
  let Some(repository) = every.iter().find(|repository| repository.name == checkout.repository()) else {
    return Ok(None);
  };

  Ok(Some(super::job_trees::new_checkout_path(
    &ground.roots.data,
    &checkout.name,
    repository,
    &every,
  )))
}

/// What an ended job left in a support checkout cleared now, where no job is at work in it (docs/worker-slots.md,
/// 「A support checkout after its job」): the pass a job's end and the idle clock run, under the checkout's lock, so
/// a launch waits for it before the next job is handed the checkout.
pub async fn clear_after_job(ground: &Ground, worker: &str) -> Result<(), String> {
  let Some(checkout) = crate::queue::workers::worker_row(&ground.db, worker)
    .await
    .map_err(|refused| refused.detail)?
  else {
    return Ok(());
  };

  if checkout.umbrella
    || checkout.node.is_some()
    || checkout.support_slot.is_none()
    || checkout.cwd.is_empty()
  {
    return Ok(());
  }

  let Some(base) = crate::queue::workers::worker_row(&ground.db, checkout.repository())
    .await
    .map_err(|refused| refused.detail)?
  else {
    return Ok(());
  };

  if !Path::new(&checkout.cwd).exists() {
    return Ok(());
  }

  let lock = locks::lock_path(&ground.roots.data, &checkout.cwd);
  let _held = locks::hold(lock)
    .await
    .map_err(|why| format!("{worker}: the lock of {}: {why}", checkout.cwd))?;

  // A checkout something holds again, a job lent it or the next job's launch, is not taken from under it: a
  // launch parks what an ended job left itself (`ensure_support_checkout`), and a loan works on what stands.
  if crate::queue::holds::job_at_work(&ground.db, worker)
    .await
    .map_err(|refused| refused.detail)?
    || !crate::queue::holds::is_free(&ground.db, worker)
      .await
      .map_err(|refused| refused.detail)?
  {
    return Ok(());
  }

  clear_disconnected(worker, &checkout.cwd, &base.cwd).await?;

  match left_by_ended_job(ground, worker).await? {
    Some((job, item)) => cleared(ground, &checkout, &base.cwd, job, item).await,
    None => Ok(()),
  }
}
