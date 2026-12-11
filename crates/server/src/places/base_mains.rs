//! An idle base checkout's main brought up to the remote's (docs/worker-slots.md, 「The base checkout's main
//! brought up to the remote's」): the close moves the remote's main alone, and main read off the base is what a
//! new support worktree is detached at. Only a fast-forward moves it, and only where nothing holds the base. A
//! base left on a job's branch that main already holds is put back on main. Beside it each repository's main copy
//! is kept on the remote's main whatever its base stands on (「The main copies」): what other repositories build
//! against by path in their job trees.

use std::path::Path;
use std::sync::Arc;

use super::checkouts::{Installers, git_at, main_branch, set_up};
use super::loan_branch::{has_open, is_job_branch, standing_branch};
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

/// A pass from what git already knows, started on its own once a job's turn has ended, so a close that turn ran
/// reaches the base at once. Only on agency's own data root: a copy moves no checkout.
pub fn after_turn(ground: &Arc<Ground>) {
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
// base's locks and asks nothing of what holds the base, since it is a worktree of its own that only this pass
// moves: what people or jobs leave open in the base, or the branch it stands on, never reaches it. Answers whether
// it was made or moved.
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

/// The main copy of the base at `base` standing at `copy`, detached at the remote's main: a worktree of the base
/// made where none stands, its head moved to the remote's main where that moved and what was left in it put away,
/// and the repository's setup run after either. A folder standing there that is no worktree is somebody's and is
/// left. Answers whether the copy was made or moved.
pub fn keep_main_copy(base: &str, copy: &Path, installers: &Installers) -> Result<bool, String> {
  let Some((main, follows)) = remote_main(base) else { return Ok(false) };
  let Ok(theirs) = git_at(
    base,
    &["rev-parse", "--verify", "--quiet", &format!("refs/remotes/{follows}/{main}^{{commit}}")],
  ) else {
    return Ok(false);
  };
  let at = copy.to_string_lossy().into_owned();

  if copy.join(".git").exists() {
    if git_at(&at, &["rev-parse", "HEAD"]).is_ok_and(|head| head == theirs) {
      return Ok(false);
    }

    git_at(&at, &["checkout", "--detach", "--force", "--quiet", &theirs])?;
  } else {
    if std::fs::read_dir(copy).is_ok_and(|mut entries| entries.next().is_some()) {
      return Err(format!("{at} stands and is no main copy, so none is made there"));
    }

    if let Some(parent) = copy.parent() {
      std::fs::create_dir_all(parent).map_err(|why| format!("{}: {why}", parent.display()))?;
    }

    git_at(base, &["worktree", "add", "--detach", "--quiet", &at, &theirs])?;
  }

  if let Err(why) = set_up(copy, installers, false) {
    eprintln!("{at}: its main copy moved, and its setup failed: {why}");
  }

  Ok(true)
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

// Whether two paths name one directory, however each is spelled.
fn same_place(one: &str, other: &str) -> bool {
  match (std::fs::canonicalize(one), std::fs::canonicalize(other)) {
    (Ok(one), Ok(other)) => one == other,
    _ => one == other,
  }
}
