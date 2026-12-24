//! A support checkout's job tree under the data root's workbench (docs/worker-slots.md, 「Names and places」): the
//! folder each launch's worktree is made in, the sibling repositories its code reaches by relative paths standing
//! beside it as links to their main copies, else their base checkouts, or to the checkouts its job holds of them
//! (「A checkout lent to a job」), and the whole tree taken away once its job has ended (「A support checkout after
//! its job」).

use std::collections::{BTreeSet, HashSet};
use std::ffi::OsString;
use std::path::{Path, PathBuf};

use super::checkouts::{git_at, git_with, worktree_at};
use crate::queue::workers::{Worker, job_tree_of, job_tree_path};
use crate::repositories::Repository;

/// The folder a job tree mirrors: the deepest folder holding the folder every git base on this machine stands in,
/// so each one reaches the others below it as it does from its own base. An umbrella's folder, a base on a node and
/// one that is no git checkout are no code tree of their own and are passed over; none where no base is left.
pub fn mirrored_root(repositories: &[Repository]) -> Option<PathBuf> {
  let mut parents = repositories
    .iter()
    .filter(|repository| repository.grows() && !repository.umbrella)
    .map(|repository| crate::queue::paths::resolve(&repository.path))
    .filter(|base| base.join(".git").exists())
    .filter_map(|base| base.parent().map(Path::to_path_buf));
  let mut root = parents.next()?;

  for parent in parents {
    while !parent.starts_with(&root) {
      root = root.parent()?.to_path_buf();
    }
  }

  Some(root)
}

/// The folder the repositories' main copies stand in under a workbench (docs/worker-slots.md, 「The main copies」),
/// each at the path its base stands at below the mirrored root, so a job tree reads them where it reads the bases.
pub const MAINS: &str = "mains";

/// Where the main copy of the base at `base` stands: under the data root's workbench, at the base's path below the
/// mirrored root; none for a base outside it.
pub fn main_copy_path(data_root: &Path, base: &Path, root: &Path) -> Option<PathBuf> {
  let below = base.strip_prefix(root).ok()?;

  (below.components().next().is_some()).then(|| data_root.join("workbench").join(MAINS).join(below))
}

/// The folder a new support checkout of `repository` is made at: under the data root's workbench, by its name.
pub fn new_checkout_path(
  data_root: &Path,
  name: &str,
  repository: &Repository,
  repositories: &[Repository],
) -> String {
  let base = crate::queue::paths::resolve(&repository.path);
  let root = base.join(".git").exists().then(|| mirrored_root(repositories)).flatten();

  job_tree_path(data_root, name, &repository.path, root.as_deref())
}

/// The folders above a support checkout's worktree in its job tree made, each holding a link to every entry of the
/// folder it mirrors but the one the worktree's own path goes on through, so `..` from the worktree reaches the
/// sibling repositories as it does from the base. An entry already standing is left as it is; nothing for a
/// checkout that stands in no job tree.
pub fn mirror(cwd: &str, base_cwd: &str) -> Result<(), String> {
  let Some((top, real)) = job_tree_of(cwd, base_cwd) else { return Ok(()) };
  let below = crate::queue::paths::resolve(cwd);
  let below: Vec<_> = below.strip_prefix(&top).map_err(|why| why.to_string())?.components().collect();
  let (mut at, mut mirrored) = (top, real);

  for step in below {
    std::fs::create_dir_all(&at).map_err(|why| format!("{}: {why}", at.display()))?;

    let entries = std::fs::read_dir(&mirrored).map_err(|why| format!("{}: {why}", mirrored.display()))?;

    for entry in entries.flatten() {
      let name = entry.file_name();
      let link = at.join(&name);

      if name.as_os_str() == step.as_os_str() || link.symlink_metadata().is_ok() {
        continue;
      }

      std::os::unix::fs::symlink(entry.path(), &link)
        .map_err(|why| format!("{}: {why}", link.display()))?;
    }

    at.push(step);
    mirrored.push(step);
  }

  Ok(())
}

/// Another checkout a job holds, as a job tree links to it: the base checkout's folder it stands in for and its own.
pub struct Held {
  pub base: String,
  pub cwd: String,
}

/// The links of a checkout's job tree set to what its job holds now (docs/worker-slots.md, 「A checkout lent to a
/// job」): the folder of each held checkout's base reached through a link to that checkout, a base with a main copy
/// reached through a link to that copy (「The main copies」), the folders above either made real folders of links
/// where they were one link, a worktree no main copy stands for left unlinked, and every other entry linked to the
/// real one again, a folder of links nothing held or copied stands below folded back into one link. Each entry is
/// settled from what is held and copied, so a link an earlier job left goes; a link is never followed, nor anything
/// but a link removed, and a real folder with a `.git` of its own, a worktree or clone standing in the tree, is
/// passed over with all it holds. Nothing for a checkout that stands in no job tree.
pub fn wire(cwd: &str, base_cwd: &str, held: &[Held]) -> Result<(), String> {
  let Some((top, real)) = job_tree_of(cwd, base_cwd) else { return Ok(()) };
  let mains = top.parent().and_then(Path::parent).map(|workbench| workbench.join(MAINS));
  let own = crate::queue::paths::resolve(cwd);
  let own = own.strip_prefix(&top).map_err(|why| why.to_string())?.to_path_buf();
  let wanted: Vec<(PathBuf, PathBuf)> = held
    .iter()
    .filter_map(|other| {
      let below = crate::queue::paths::resolve(&other.base).strip_prefix(&real).ok()?.to_path_buf();

      (below.components().next().is_some() && !own.starts_with(&below) && !below.starts_with(&own))
        .then(|| (below, crate::queue::paths::resolve(&other.cwd)))
    })
    .collect();

  settle(&top, &real, Path::new(""), &own, &wanted, mains.as_deref())
}

// One real folder of a job tree settled against the folder it mirrors: `below` is its path under the tree's top,
// `own` the worktree's, `wanted` each held checkout's path there with its folder, and `mains` the folder of the main
// copies standing for the mirrored one, where there is one.
fn settle(
  at: &Path,
  mirrored: &Path,
  below: &Path,
  own: &Path,
  wanted: &[(PathBuf, PathBuf)],
  mains: Option<&Path>,
) -> Result<(), String> {
  let names: BTreeSet<OsString> = [mirrored, at]
    .iter()
    .filter_map(|folder| std::fs::read_dir(folder).ok())
    .flat_map(|entries| entries.flatten().map(|entry| entry.file_name()))
    .collect();

  for name in names {
    let (link, real, path) = (at.join(&name), mirrored.join(&name), below.join(&name));
    let standing = link.symlink_metadata().ok();
    let is_link = standing.as_ref().is_some_and(|meta| meta.file_type().is_symlink());
    let is_folder = standing.as_ref().is_some_and(|meta| meta.is_dir());
    let copy = mains.map(|mains| mains.join(&name));

    if path == own {
      continue;
    }

    if own.starts_with(&path) {
      if is_folder {
        settle(&link, &real, &path, own, wanted, copy.as_deref())?;
      }

      continue;
    }

    // Its links are its own. A linked `.git` is the tree's mirror of a repository, which is settled like any.
    if is_folder && link.join(".git").symlink_metadata().is_ok_and(|git| !git.is_symlink()) {
      continue;
    }

    if let Some((_, target)) = wanted.iter().find(|(held, _)| *held == path) {
      if standing.is_none() || is_link {
        point(&link, target)?;
      }

      continue;
    }

    if wanted.iter().any(|(held, _)| held.starts_with(&path)) {
      if is_link {
        std::fs::remove_file(&link).map_err(|why| format!("{}: {why}", link.display()))?;
      }

      if standing.is_none() || is_link {
        std::fs::create_dir(&link).map_err(|why| format!("{}: {why}", link.display()))?;
      }

      if standing.is_none() || is_link || is_folder {
        settle(&link, &real, &path, own, wanted, copy.as_deref())?;
      }

      continue;
    }

    // A base read at its main copy, not at the checkout people and jobs work in (「The main copies」).
    if let Some(copy) = copy.as_deref().filter(|copy| copy.join(".git").exists()) {
      if is_folder && !is_link {
        if !only_links(&link) {
          continue;
        }

        std::fs::remove_dir_all(&link).map_err(|why| format!("{}: {why}", link.display()))?;
      }

      point(&link, copy)?;

      continue;
    }

    // A folder holding main copies below it: a real folder of links, settled entry by entry.
    if let Some(copy) = copy.as_deref().filter(|copy| copy.is_dir()) {
      if is_link {
        std::fs::remove_file(&link).map_err(|why| format!("{}: {why}", link.display()))?;
      }

      if standing.is_none() || is_link {
        std::fs::create_dir(&link).map_err(|why| format!("{}: {why}", link.display()))?;
      }

      settle(&link, &real, &path, own, wanted, Some(copy))?;

      continue;
    }

    // A worktree no main copy stands for is a leftover of someone's work, no repository's code: left unlinked, so
    // a search through the tree never reads it for the repository it was cut from.
    if real.join(".git").is_file() {
      if is_link {
        std::fs::remove_file(&link).map_err(|why| format!("{}: {why}", link.display()))?;
      }

      continue;
    }

    let real_stands = real.symlink_metadata().is_ok();

    if standing.is_none() || is_link {
      if real_stands {
        point(&link, &real)?;
      } else if is_link {
        std::fs::remove_file(&link).map_err(|why| format!("{}: {why}", link.display()))?;
      }
    } else if is_folder {
      settle(&link, &real, &path, own, &[], None)?;

      if real.is_dir() && only_links(&link) {
        std::fs::remove_dir_all(&link).map_err(|why| format!("{}: {why}", link.display()))?;
        point(&link, &real)?;
      }
    }
  }

  Ok(())
}

// A link at `link` naming `target`, made where it is missing and made again where it names another.
fn point(link: &Path, target: &Path) -> Result<(), String> {
  if std::fs::read_link(link).is_ok_and(|named| named == target) {
    return Ok(());
  }

  if link.symlink_metadata().is_ok() {
    std::fs::remove_file(link).map_err(|why| format!("{}: {why}", link.display()))?;
  }

  std::os::unix::fs::symlink(target, link).map_err(|why| format!("{}: {why}", link.display()))
}

// Whether a folder holds links and nothing else, at least one.
fn only_links(folder: &Path) -> bool {
  let Ok(entries) = std::fs::read_dir(folder) else { return false };
  let mut any = false;

  for entry in entries {
    match entry.and_then(|entry| entry.file_type()) {
      Ok(kind) if kind.is_symlink() => any = true,
      _ => return false,
    }
  }

  any
}

/// Whether the folder at a support checkout's path is what a removal cut off partway left: inside the slot's own
/// job tree, of a base that is a git checkout, and holding no `.git` of any kind. Read off the files alone, since
/// git run there answers for whatever repository stands above.
pub fn half_removed(cwd: &str, base_cwd: &str) -> bool {
  let at = Path::new(cwd);

  at.is_dir()
    && Path::new(base_cwd).join(".git").exists()
    && at
      .join(".git")
      .symlink_metadata()
      .is_err_and(|why| why.kind() == std::io::ErrorKind::NotFound)
    && job_tree_of(cwd, base_cwd).is_some()
}

/// A support checkout's folder whose registration is gone, or now names another folder, cleared before git is run
/// in it: deleted where it holds nothing the repository does not, and otherwise moved into the checkout's `kept/`.
/// Only a folder in a job tree of a base that is a git checkout is looked at.
pub fn clear_disconnected(cwd: &str, base_cwd: &str) -> Result<(), String> {
  let at = Path::new(cwd);
  let Some((top, _)) = job_tree_of(cwd, base_cwd) else { return Ok(()) };

  if !Path::new(base_cwd).join(".git").exists() || !disconnected(at) {
    return Ok(());
  }

  match holds_nothing_new(cwd, base_cwd) {
    Ok(true) => {
      println!("{cwd}: its worktree registration was lost and it holds nothing new, so it is deleted");

      discard(cwd, base_cwd)
    }
    Ok(false) => set_aside(at, &top),
    Err(why) => {
      eprintln!("{cwd}: what it holds could not be read, so it is kept: {why}");

      set_aside(at, &top)
    }
  }
}

// Read off the files alone: where another folder has taken the registration, git run here would change that
// folder's state. Anything unreadable but a missing file leaves the folder as connected.
fn disconnected(at: &Path) -> bool {
  let pointer = at.join(".git");

  if !pointer.symlink_metadata().is_ok_and(|meta| meta.is_file()) {
    return false;
  }

  let Ok(text) = std::fs::read_to_string(&pointer) else { return false };
  let Some(named) = text.trim_end().strip_prefix("gitdir: ") else { return false };
  let registration = at.join(named);

  if registration
    .symlink_metadata()
    .is_err_and(|why| why.kind() == std::io::ErrorKind::NotFound)
  {
    return true;
  }

  let Ok(back) = std::fs::read_to_string(registration.join("gitdir")) else {
    return false;
  };

  match (registration.join(back.trim_end()).canonicalize(), pointer.canonicalize()) {
    (Ok(back), Ok(own)) => back != own,
    (Err(why), _) => why.kind() == std::io::ErrorKind::NotFound,
    _ => false,
  }
}

// Whether every file the folder holds, ignored ones aside, is content some commit of the repository has. Read
// through an index of its own, so no checkout's index is touched. Deletions alone are nothing new, since a
// removal cut off partway looks the same. Other worktrees' heads are not counted: a commit only one of them holds
// may be this folder's own, which goes with the registration.
fn holds_nothing_new(cwd: &str, base_cwd: &str) -> Result<bool, String> {
  let common = git_at(base_cwd, &["rev-parse", "--path-format=absolute", "--git-common-dir"])?;
  let scratch = tempfile::tempdir().map_err(|why| why.to_string())?;
  let index = scratch.path().join("index");
  let (git_dir, work_tree) = (format!("--git-dir={common}"), format!("--work-tree={cwd}"));
  let here = |args: &[&str]| {
    git_with(
      cwd,
      &[&[git_dir.as_str(), work_tree.as_str()], args].concat(),
      &[("GIT_INDEX_FILE", &index)],
    )
  };

  here(&["add", "-A"])?;

  let found = here(&["ls-files", "-s"])?;
  let known = git_at(base_cwd, &["rev-list", "--objects", "--single-worktree", "--all"])?;
  let known: HashSet<&str> = known.lines().filter_map(|line| line.split_whitespace().next()).collect();

  Ok(
    found
      .lines()
      .all(|line| line.split_whitespace().nth(1).is_some_and(|object| known.contains(object))),
  )
}

// The folder moved into `kept/` beside the job tree. Its `.git` goes only after the move: a folder with none
// still in the tree reads as a cut off removal's and would be deleted.
fn set_aside(at: &Path, top: &Path) -> Result<(), String> {
  let (Some(checkout), Some(name)) = (top.parent(), at.file_name()) else {
    return Err(format!("{}: no folder to keep it in", at.display()));
  };
  let kept = checkout.join("kept");
  let to = kept.join(format!("{}-{}", name.to_string_lossy(), chrono::Utc::now().timestamp_millis()));

  std::fs::create_dir_all(&kept).map_err(|why| format!("{}: {why}", kept.display()))?;
  std::fs::rename(at, &to).map_err(|why| format!("{}: {why}", at.display()))?;
  std::fs::remove_file(to.join(".git")).map_err(|why| format!("{}: {why}", to.display()))?;
  eprintln!(
    "{}: its worktree registration was lost and it holds work, moved to {}",
    at.display(),
    to.display()
  );

  Ok(())
}

// A worktree git cannot remove taken away as a folder, and the registration it leaves in the base pruned.
pub(super) fn discard(cwd: &str, base_cwd: &str) -> Result<(), String> {
  if Path::new(cwd).exists() {
    std::fs::remove_dir_all(cwd).map_err(|why| format!("{cwd}: {why}"))?;
  }

  if let Err(why) = worktree_at(base_cwd, &["prune"]) {
    eprintln!("{base_cwd}: its worktrees are not pruned: {why}");
  }

  Ok(())
}

/// A support checkout's folder taken away once what its job left is parked (「A support checkout after its job」): a
/// worktree removed from its base's repository, then its whole job tree with the links beside it, which name the
/// base checkouts and are removed as links; an empty folder removed. A folder standing elsewhere than a job tree,
/// one made beside its base before the folders moved, goes the same way where it is a worktree of the base. A
/// worktree git cannot remove, and what a cut off removal left, go as folders. Whether it went.
pub fn take_away(checkout: &Worker, base_cwd: &str) -> Result<bool, String> {
  let cwd = Path::new(&checkout.cwd);

  if !cwd.exists() {
    return Ok(true);
  }

  if Path::new(base_cwd).join(".git").exists() {
    if cwd.join(".git").is_file() {
      let removed = worktree_at(base_cwd, &["remove", "--force", &checkout.cwd]);

      if let Err(why) = removed {
        eprintln!("{}: git did not remove it, so its folder is deleted: {why}", checkout.cwd);
        discard(&checkout.cwd, base_cwd)?;
      }
    } else if half_removed(&checkout.cwd, base_cwd) {
      discard(&checkout.cwd, base_cwd)?;
    } else {
      return Ok(false);
    }
  } else {
    std::fs::remove_dir_all(cwd).map_err(|why| format!("{}: {why}", checkout.cwd))?;
  }

  if let Some((top, _)) = job_tree_of(&checkout.cwd, base_cwd)
    && top.exists()
  {
    std::fs::remove_dir_all(&top).map_err(|why| format!("{}: {why}", top.display()))?;
  }

  Ok(true)
}
