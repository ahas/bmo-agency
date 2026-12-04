//! A support checkout's job tree under the data root's workbench (docs/worker-slots.md, 「Names and places」): the
//! folder each launch's worktree is made in, the sibling repositories its code reaches by relative paths standing
//! beside it as links to their base checkouts, and the whole tree taken away once its job has ended (「A support
//! checkout after its job」).

use std::path::{Path, PathBuf};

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

/// A support checkout's folder taken away once what its job left is parked (「A support checkout after its job」): a
/// worktree removed from its base's repository, then its whole job tree with the links beside it, which name the
/// base checkouts and are removed as links; an empty folder removed. A folder standing elsewhere than a job tree,
/// one made beside its base before the folders moved, goes the same way where it is a worktree of the base.
/// Whether it went.
pub fn take_away(checkout: &Worker, base_cwd: &str) -> Result<bool, String> {
  let cwd = Path::new(&checkout.cwd);

  if !cwd.exists() {
    return Ok(true);
  }

  if Path::new(base_cwd).join(".git").exists() {
    if !cwd.join(".git").is_file() {
      return Ok(false);
    }

    super::checkouts::git_at(base_cwd, &["worktree", "remove", "--force", &checkout.cwd])?;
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
