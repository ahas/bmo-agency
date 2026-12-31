//! An idle base checkout's main brought up to the remote's (docs/worker-slots.md, 「The base checkout's main
//! brought up to the remote's」): the close moves the remote's main alone, and main read off the base is what a
//! new support worktree is detached at. Only a fast-forward moves it, and only where nothing holds the base. A
//! base left on a job's branch that main already holds is put back on main. Beside it each repository's main copy
//! is kept on the remote's main whatever its base stands on (「The main copies」): what other repositories build
//! against by path in their job trees.

use std::path::Path;
use std::sync::Arc;

use super::checkouts::{Installers, bring_submodules, git_at, main_branch, set_up, worktree_at};
use super::loan_branch::{has_open, is_job_branch, standing_branch};
use super::workspace::same_place;
use super::{Ground, locks};
use crate::queue::holds::is_free;
use crate::repositories::{self, Repository};

/// What a pass knows of each remote's main: fetched first, or as git on this machine last recorded it, which a
/// close run here leaves current since its push records the remote's main.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Remote {
  Fetched,
  AsKnown,
}

/// What one pass did, by repository: the bases whose main it moved, those it put back on main from a job's
/// branch, those git refused to move, and the main copies it made or moved.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Pass {
  pub moved: Vec<String>,
  pub returned: Vec<String>,
  pub refused: Vec<String>,
  pub copied: Vec<String>,
}

// What became of one base's main.
enum Outcome {
  Moved,
  Left,
}

// What became of one base, its main and its checkout.
#[derive(Default)]
struct Brought {
  moved: bool,
  returned: bool,
}

/// One pass over every repository whose base stands on this machine, each base passed over that something
/// holds, and each refusal said on the error stream.
pub async fn pass(ground: &Ground, remote: Remote) -> Result<Pass, String> {
  let mut pass = Pass::default();
  let every = repositories::every(&ground.db).await.map_err(|fault| fault.to_string())?;
  let root = super::job_trees::mirrored_root(&every);

  for repository in every {
    if repository.umbrella || repository.node.as_deref().is_some_and(|node| !node.is_empty()) {
      continue;
    }

    match keep_copy(ground, &repository, root.as_deref(), remote).await {
      Ok(true) => pass.copied.push(repository.name.clone()),
      Ok(false) => {}
      Err(why) => eprintln!("{}: its main copy was not kept on the remote's main: {why}", repository.name),
    }

    match bring_up(ground, &repository, remote).await {
      Ok(brought) => {
        if brought.moved {
          pass.moved.push(repository.name.clone());
        }
        if brought.returned {
          pass.returned.push(repository.name);
        }
      }
      Err(why) => {
        eprintln!("{}: its main was not brought up to the remote's: {why}", repository.name);
        pass.refused.push(repository.name);
      }
    }
  }

  for name in &pass.moved {
    println!("{name}: its main brought up to the remote's");
  }

  for name in &pass.returned {
    println!("{name}: its base checkout put back on main from a landed job's branch");
  }

  for name in &pass.copied {
    println!("{name}: its main copy stands on the remote's main");
  }

  Ok(pass)
}

/// A pass from what git already knows, started on its own once a job's send has ended, so a close that send ran
/// reaches the base at once. Only on agency's own data root: a copy moves no checkout.
pub fn after_send(ground: &Arc<Ground>) {
  if !ground.roots.own_data_root() {
    return;
  }

  let ground = ground.clone();

  tokio::spawn(async move {
    if let Err(why) = pass(&ground, Remote::AsKnown).await {
      eprintln!("agency: the bases' mains were not brought up: {why}");
    }
  });
}

// One base brought up where nothing holds it: no hold of the checkout, a job at work in it among them, and no
// lock of its own or its agent's held. The locks stay held while git moves it: main first, then the checkout
// put back on it, since only a main brought up holds what a close just landed.
async fn bring_up(ground: &Ground, repository: &Repository, remote: Remote) -> Result<Brought, String> {
  if !is_free(&ground.db, &repository.name).await.map_err(|refusal| refusal.detail)? {
    return Ok(Brought::default());
  }

  let data = &ground.roots.data;
  let cwd = crate::queue::paths::resolve(&repository.path).to_string_lossy().into_owned();

  // The fetch takes no lock, so a remote slow to answer holds up no launch on the base.
  if remote == Remote::Fetched {
    let at = cwd.clone();

    tokio::task::spawn_blocking(move || fetch(&at)).await.map_err(|why| why.to_string())??;
  }

  let Some(_checkout) = locks::try_hold(&locks::lock_path(data, &cwd)) else {
    return Ok(Brought::default());
  };
  let Some(_agent) = locks::try_hold(&locks::agent_lock_path(data, &super::checkout_key(&repository.name)))
  else {
    return Ok(Brought::default());
  };
  let installers = Installers::of(ground);

  tokio::task::spawn_blocking(move || {
    let moved = fast_forward(&cwd, &installers)?;

    Ok(Brought {
      moved: matches!(moved, Outcome::Moved),
      returned: return_to_main(&cwd, &installers)?,
    })
  })
  .await
  .map_err(|why| why.to_string())?
}

// A repository's main copy kept on the remote's main (「The main copies」): made where it is missing, moved where
// the remote's main moved, and set up as every checkout agency moves under its installs is. It takes none of the
// base's locks and asks nothing of what holds the base, since it is a worktree of its own that only this pass and
// the testbed's checks move: what people or jobs leave open in the base, or the branch it stands on, never reaches
// it. Answers whether this pass made or moved it.
async fn keep_copy(
  ground: &Ground,
  repository: &Repository,
  root: Option<&Path>,
  remote: Remote,
) -> Result<bool, String> {
  let base = crate::queue::paths::resolve(&repository.path);

  if !base.join(".git").exists() {
    return Ok(false);
  }

  let Some(copy) = root.and_then(|root| super::job_trees::main_copy_path(&ground.roots.data, &base, root))
  else {
    return Ok(false);
  };
  let base = base.to_string_lossy().into_owned();
  let installers = Installers::of(ground);

  tokio::task::spawn_blocking(move || {
    let Some((main, follows)) = remote_main(&base) else { return Ok(false) };

    if remote == Remote::Fetched {
      git_at(&base, &["fetch", "--quiet", &follows, &main])?;
    }

    keep_main_copy(&base, &copy, &installers)
  })
  .await
  .map_err(|why| why.to_string())?
}

/// The main copy of the base at `base` standing at `copy`, detached at the remote's main and marked: a worktree of
/// the base made where none stands, its head moved to the remote's main where that moved and what was left in it
/// put away, and the repository's setup run where its mark names another commit, whoever moved it. A copy somebody
/// holds still is left for a later pass, and a folder standing there that is no worktree is somebody's and is
/// left. Answers whether this call made or moved the copy.
pub fn keep_main_copy(base: &str, copy: &Path, installers: &Installers) -> Result<bool, String> {
  let Some((main, follows)) = remote_main(base) else { return Ok(false) };
  let published = format!("refs/remotes/{follows}/{main}^{{commit}}");
  let theirs = || git_at(base, &["rev-parse", "--verify", "--quiet", &published]);
  let Ok(wanted) = theirs() else { return Ok(false) };
  let at = copy.to_string_lossy().into_owned();
  let moved = if copy.join(".git").exists() {
    move_copy(copy, &at, &theirs)?
  } else {
    make_copy(base, copy, &at, &wanted)?;
    true
  };

  set_up_copy(copy, &at, installers)?;

  Ok(moved)
}

fn make_copy(base: &str, copy: &Path, at: &str, commit: &str) -> Result<(), String> {
  if std::fs::read_dir(copy).is_ok_and(|mut entries| entries.next().is_some()) {
    return Err(format!("{at} stands and is no main copy, so none is made there"));
  }

  if let Some(parent) = copy.parent() {
    std::fs::create_dir_all(parent).map_err(|why| format!("{}: {why}", parent.display()))?;
  }

  worktree_at(base, &["add", "--detach", "--quiet", at, commit])?;

  // Marked only once whole, so no check reads it half made. A submodule that does not come is the setup's to say.
  let _ = bring_submodules(copy, false);

  write_mark(&locks::main_copy_mark(at)?, "")
}

// The copy put on the remote's main under its lock, submodules with it, so no bench is laid from half of either;
// whether it moved. The remote's main is read again under the lock, since a check may have fetched and moved the
// copy meanwhile.
fn move_copy(copy: &Path, at: &str, theirs: &dyn Fn() -> Result<String, String>) -> Result<bool, String> {
  let mark = locks::main_copy_mark(at)?;
  let head = || git_at(at, &["rev-parse", "HEAD"]);
  let standing = head()?;

  if standing == theirs()? {
    // A copy from before the marks was set up as it was moved.
    if !mark.exists() {
      write_mark(&mark, &standing)?;
    }

    return Ok(false);
  }

  let Some(_alone) = locks::try_hold(&mark) else { return Ok(false) };
  let (before, commit) = (head()?, theirs()?);

  if before == commit {
    return Ok(false);
  }

  let checkout = |commit: &str| git_at(at, &["checkout", "--detach", "--force", "--quiet", commit]);

  checkout(&commit)?;

  if let Err(why) = bring_submodules(copy, false) {
    checkout(&before)?;
    let _ = bring_submodules(copy, false);

    return Err(why);
  }

  Ok(true)
}

// The repository's setup run where the copy's mark names another commit than it stands on, and the commit written
// there whether or not the setup passed, so a failing one is said once. One pass at a time sets a copy up, and none
// while the copy is being moved.
fn set_up_copy(copy: &Path, at: &str, installers: &Installers) -> Result<(), String> {
  let mark = locks::main_copy_mark(at)?;
  let due = || -> Result<Option<String>, String> {
    let head = git_at(at, &["rev-parse", "HEAD"])?;

    Ok((std::fs::read_to_string(&mark).ok().as_deref() != Some(head.as_str())).then_some(head))
  };

  if due()?.is_none() {
    return Ok(());
  }

  let turn = locks::lock_path(&installers.data_root, &format!("main-copy-setup:{at}"));
  let Some(_setting) = locks::try_hold(&turn) else { return Ok(()) };

  if locks::try_hold(&mark).is_none() {
    return Ok(());
  }

  let Some(head) = due()? else { return Ok(()) };

  if let Err(why) = set_up(copy, installers, false) {
    eprintln!("{at}: its main copy moved, and its setup failed: {why}");
  }

  write_mark(&mark, &head)
}

// Written in place: the file is the copy's lock, which one renamed over it would not carry.
fn write_mark(mark: &Path, commit: &str) -> Result<(), String> {
  std::fs::write(mark, commit).map_err(|why| format!("{}: {why}", mark.display()))
}

// The repository's main and the remote it follows, else `origin`, where the base is a checkout and that
// remote is one it has.
pub(super) fn main_and_remote(base: &str) -> Option<(String, String)> {
  if !Path::new(base).join(".git").exists() {
    return None;
  }

  let main = main_branch(base);
  let follows = git_at(base, &["config", "--get", &format!("branch.{main}.remote")])
    .ok()
    .filter(|name| !name.is_empty() && name != ".")
    .unwrap_or_else(|| "origin".to_owned());

  git_at(base, &["remote", "get-url", &follows]).ok().map(|_| (main, follows))
}

// The repository's main as its remote names it, whatever branch the base stands on: the remote's own `HEAD`, else
// its `main`, else its `master`, else main as read off the base; with the remote that main follows, else `origin`.
// None where the base is no checkout or names no remote.
fn remote_main(base: &str) -> Option<(String, String)> {
  let (fallback, follows) = main_and_remote(base)?;
  let known = |branch: &str| {
    git_at(base, &["rev-parse", "--verify", "--quiet", &format!("refs/remotes/{follows}/{branch}")]).is_ok()
  };
  let named =
    git_at(base, &["symbolic-ref", "--quiet", "--short", &format!("refs/remotes/{follows}/HEAD")])
      .ok()
      .and_then(|head| head.split_once('/').map(|(_, branch)| branch.to_owned()))
      .filter(|branch| !branch.is_empty());
  let main = named
    .or_else(|| ["main", "master"].into_iter().find(|branch| known(branch)).map(str::to_owned))
    .unwrap_or(fallback);

  Some((main, follows))
}

// The remote's main fetched into what git here knows of it.
fn fetch(base: &str) -> Result<(), String> {
  let Some((main, follows)) = main_and_remote(base) else { return Ok(()) };

  git_at(base, &["fetch", "--quiet", &follows, &main]).map(drop)
}

// The base's main fast-forwarded to the remote's where it stands under it: in place where the base has it
// checked out, the branch alone where nothing does, and nothing where another worktree has it.
fn fast_forward(base: &str, installers: &Installers) -> Result<Outcome, String> {
  let Some((main, follows)) = main_and_remote(base) else { return Ok(Outcome::Left) };
  let local = format!("refs/heads/{main}");
  let (Ok(ours), Ok(theirs)) = (
    git_at(base, &["rev-parse", "--verify", "--quiet", &local]),
    git_at(base, &["rev-parse", "--verify", "--quiet", &format!("refs/remotes/{follows}/{main}")]),
  ) else {
    return Ok(Outcome::Left);
  };

  if ours == theirs || git_at(base, &["merge-base", "--is-ancestor", &ours, &theirs]).is_err() {
    return Ok(Outcome::Left);
  }

  let standing = git_at(base, &["branch", "--list", &main, "--format=%(worktreepath)"])?;

  if standing.is_empty() {
    git_at(base, &["update-ref", "-m", "brought up to the remote's main", &local, &theirs, &ours])?;

    return Ok(Outcome::Moved);
  }

  if !same_place(&standing, base) {
    return Ok(Outcome::Left);
  }

  git_at(base, &["merge", "--ff-only", "--quiet", &theirs])?;

  if let Err(why) = set_up(Path::new(base), installers, false) {
    eprintln!("{base}: its main moved, and its setup failed: {why}");
  }

  Ok(Outcome::Moved)
}

// The base put back on main from a job's branch where that branch is spent: it has a shape agency gives a job's
// branch, nothing stands open, main holds every commit of it, and no other worktree has main checked out. The
// branch stays, and the repository's setup runs on the tree main brings; a setup that fails is said on the error
// stream and the move stands. Answers whether the base moved.
fn return_to_main(base: &str, installers: &Installers) -> Result<bool, String> {
  let Some(standing) = standing_branch(base).filter(|branch| is_job_branch(branch)) else {
    return Ok(false);
  };
  let main = main_branch(base);

  if has_open(base)?
    || git_at(base, &["merge-base", "--is-ancestor", "HEAD", &format!("refs/heads/{main}")]).is_err()
    || !git_at(base, &["branch", "--list", &main, "--format=%(worktreepath)"])?.is_empty()
  {
    return Ok(false);
  }

  git_at(base, &["switch", "--quiet", &main])
    .map_err(|why| format!("{base} could not leave {standing}: {why}"))?;

  if let Err(why) = set_up(Path::new(base), installers, false) {
    eprintln!("{base}: it was put back on {main}, and its setup failed: {why}");
  }

  Ok(true)
}
