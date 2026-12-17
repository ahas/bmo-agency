//! A checkout lent to a job put on the job's branch, and parked there as the loan is given back
//! (docs/worker-slots.md, 「A checkout lent to a job」, 「Loans across a job's review」). It runs git in the
//! checkout itself, so it reaches only a checkout on this machine; one on a work node is lent as it stands.

use std::path::Path;

use policy::fill_marks;
use policy::workers::WORKERS;

use super::base_mains::main_and_remote;
use super::checkouts::{Installers, branch_exists, git_at, main_branch, set_up};

/// The branch a job of an item works on in a checkout lent to it.
pub fn job_branch(item: i64) -> String {
  format!("work/{item}")
}

/// Whether a branch has a shape agency gives a job's branch: `work/<item>`, or `work/<item>-<commit>` as a
/// cleared worktree parks onto where the first already stands elsewhere.
pub fn is_job_branch(branch: &str) -> bool {
  let Some(rest) = branch.strip_prefix("work/") else { return false };
  let made_of =
    |text: &str, kind: fn(&u8) -> bool| !text.is_empty() && text.bytes().all(|byte| kind(&byte));

  match rest.split_once('-') {
    None => made_of(rest, u8::is_ascii_digit),
    Some((item, commit)) => made_of(item, u8::is_ascii_digit) && made_of(commit, u8::is_ascii_hexdigit),
  }
}

/// The branch a checkout has checked out, none where it stands detached or cannot be read.
pub fn standing_branch(cwd: &str) -> Option<String> {
  git_at(cwd, &["symbolic-ref", "--quiet", "--short", "HEAD"])
    .ok()
    .filter(|branch| !branch.is_empty())
}

// Whether anything stands open in the checkout, tracked or not.
pub(super) fn has_open(cwd: &str) -> Result<bool, String> {
  Ok(!git_at(cwd, &["status", "--porcelain"])?.is_empty())
}

// What is open in the checkout committed onto the branch it stands on, unchecked: parked work.
fn park(cwd: &str, branch: &str) -> Result<(), String> {
  if !has_open(cwd)? {
    return Ok(());
  }

  let message = fill_marks(&WORKERS.park_message, &[("checkout", cwd), ("branch", branch)]);

  git_at(cwd, &["add", "--all"])?;
  git_at(
    cwd,
    &["-c", "commit.gpgsign=false", "commit", "--no-verify", "--quiet", "--message", &message],
  )
  .map(|_| ())
  .map_err(|why| format!("what was open in {cwd} could not be parked on {branch}: {why}"))
}

/// Whether a checkout stands on main with something open in it: somebody's work, which no loan takes. Main is read
/// off `base`, the repository's base checkout.
pub fn open_on_main(cwd: &str, base: &str) -> bool {
  standing_branch(cwd).is_some_and(|standing| standing == main_branch(base))
    && has_open(cwd).unwrap_or(true)
}

/// A checkout put on the job's branch (docs/worker-slots.md, 「A job's own branch」): what was open there on a
/// branch other than main and the job's parked onto that branch, which is then deleted where main already holds
/// all of it; the job's branch checked out where it exists, and otherwise cut from the remote's main fetched just
/// before, with main written beside it in the repository's git config; and the repository's setup run where the
/// branch moved. A detached `HEAD` holding a commit main lacks is instead carried onto the job's branch, which is
/// made or moved there; a branch that `HEAD` does not carry on from fails the move, the checkout left as it stands.
/// Main is read off `base`, the repository's base checkout. Answers whether the checkout moved.
pub fn put_on_branch(cwd: &str, base: &str, branch: &str, installers: &Installers) -> Result<bool, String> {
  let standing = standing_branch(cwd);

  if standing.as_deref() == Some(branch) {
    return Ok(false);
  }

  let main = main_branch(base);
  let detached_ahead = standing.is_none() && {
    let tip = git_at(base, &["rev-parse", &main])?;

    git_at(cwd, &["merge-base", "--is-ancestor", "HEAD", &tip]).is_err()
  };
  let left = standing.filter(|other| *other != main);

  if let Some(other) = left.as_deref() {
    park(cwd, other)?;
  }

  let moved = if detached_ahead {
    carry(cwd, branch, &main)
  } else if branch_exists(cwd, branch) {
    git_at(cwd, &["switch", "--quiet", branch])
  } else {
    let from = start_point(base, &main);

    git_at(cwd, &["switch", "--quiet", "--no-track", "--create", branch, &from])
      .and_then(|_| git_at(cwd, &["config", &format!("branch.{branch}.bmo-main"), &main]))
  };

  moved.map_err(|why| format!("{cwd} could not be put on {branch}: {why}"))?;

  if let Some(other) = left.as_deref() {
    drop_if_landed(cwd, base, &main, other);
  }

  set_up(Path::new(cwd), installers, false)?;

  Ok(true)
}

// The job's branch made at a detached `HEAD`, or moved up to it, so no commit there is left on no branch.
fn carry(cwd: &str, branch: &str, main: &str) -> Result<String, String> {
  if !branch_exists(cwd, branch) {
    git_at(cwd, &["switch", "--quiet", "--create", branch])?;

    return git_at(cwd, &["config", &format!("branch.{branch}.bmo-main"), main]);
  }

  let tip = format!("refs/heads/{branch}");

  if git_at(cwd, &["merge-base", "--is-ancestor", &tip, "HEAD"]).is_err() {
    let head = git_at(cwd, &["rev-parse", "HEAD"])?;
    let held = git_at(cwd, &["rev-parse", &tip])?;

    return Err(format!("its detached HEAD {head} does not carry on from {branch} at {held}"));
  }

  git_at(cwd, &["switch", "--quiet", "--force-create", branch])
}

// The commit a job's new branch is cut from: the remote's main, fetched first within the policy's
// `branch_fetch_seconds`, where the base follows a remote whose main git here has fetched before, whatever the base's
// own main holds: a commit made there and never pushed is nobody's reviewed work, and a branch cut over it would carry
// it onto the remote's main at the job's close. Where no remote main is known, main as this machine has it. A fetch
// that fails is said on the error stream and the branch is cut from what git last knew of the remote.
fn start_point(base: &str, main: &str) -> String {
  let Some((_, follows)) = main_and_remote(base) else {
    return main.to_owned();
  };
  let theirs = format!("refs/remotes/{follows}/{main}");

  // A remote whose main git here never fetched is one nothing tracks, which is left alone.
  if git_at(base, &["rev-parse", "--verify", "--quiet", &theirs]).is_err() {
    return main.to_owned();
  }

  if let Err(why) = bounded_fetch(base, &follows, main) {
    eprintln!("{base}: {follows}/{main} was not fetched before a job's branch was cut: {why}");
  }

  theirs
}

// The remote's main fetched into what git here knows of it, cut short past the policy's bound.
fn bounded_fetch(base: &str, follows: &str, main: &str) -> Result<(), String> {
  let seconds = WORKERS.branch_fetch_seconds.to_string();
  let done = std::process::Command::new("timeout")
    .args(["-k", "5", &seconds, "git", "-C", base, "fetch", "--quiet", "--no-tags", follows, main])
    .env("GIT_TERMINAL_PROMPT", "0")
    .stdin(std::process::Stdio::null())
    .output()
    .map_err(|why| format!("git: {why}"))?;

  match done.status.success() {
    true => Ok(()),
    false => Err(String::from_utf8_lossy(&done.stderr).trim().to_owned()),
  }
}

/// A job's branch deleted where it stands nowhere and main, here or at the remote, holds all of it: the branch a
/// close has landed. Every other branch, and one git refuses to delete, is left.
pub fn drop_if_landed(cwd: &str, base: &str, main: &str, branch: &str) {
  if !branch.starts_with("work/") || !branch_exists(cwd, branch) {
    return;
  }

  let mut holders = vec![format!("refs/heads/{main}")];

  if let Some((_, follows)) = main_and_remote(base) {
    holders.push(format!("refs/remotes/{follows}/{main}"));
  }

  let tip = format!("refs/heads/{branch}");
  let landed = holders
    .iter()
    .any(|holder| git_at(cwd, &["merge-base", "--is-ancestor", &tip, holder]).is_ok());

  // `--force`, since git's own test reads the branch against the checkout's HEAD rather than main.
  if landed && git_at(cwd, &["branch", "--delete", "--force", "--quiet", branch]).is_ok() {
    println!("{cwd}: {branch} deleted, its work landed on {main}");
  }
}

/// A lent checkout parked as its loan is given back: what is open committed onto the job's branch, and the
/// repository's own checkout — the one git keeps the repository in — put back on main, the branch deleted where
/// main already holds all of it. A worktree stays on the branch, and a checkout the job moved off its branch is
/// left as it stands.
pub fn give_back(cwd: &str, branch: &str) -> Result<(), String> {
  if standing_branch(cwd).as_deref() != Some(branch) {
    return Ok(());
  }

  park(cwd, branch)?;

  if !Path::new(cwd).join(".git").is_dir() {
    return Ok(());
  }

  let main = main_branch(cwd);

  git_at(cwd, &["switch", "--quiet", &main])
    .map_err(|why| format!("{cwd} could not be put back on {main}: {why}"))?;
  // Refused while main lacks some of it, which keeps the branch.
  let _ = git_at(cwd, &["branch", "--delete", "--quiet", branch]);

  Ok(())
}

/// A support worktree an ended job of `item` stood in, cleared for the next job (docs/worker-slots.md, 「A support
/// checkout after its job」): what the job left — anything open, tracked or not, and any commit main does not hold
/// — parked on the branch it stands on where that is not main, else on `work/<item>` made at its `HEAD`, or on
/// `work/<item>-<commit>` where that branch already stands elsewhere; then detached at the last commit main and the
/// parked work share, and every file git does not track deleted, while what git ignores stays. The branch it stood
/// on and `work/<item>` are then deleted where main holds all of them. Main is read off
/// `base`, the repository's base checkout.
pub fn clear(cwd: &str, base: &str, item: i64) -> Result<(), String> {
  let main = main_branch(base);
  let tip = git_at(base, &["rev-parse", &main])?;
  let head = git_at(cwd, &["rev-parse", "HEAD"])?;
  let kept = git_at(cwd, &["merge-base", "--is-ancestor", &head, &tip]).is_err();

  if has_open(cwd)? || kept {
    let branch = match standing_branch(cwd).filter(|standing| *standing != main) {
      Some(standing) => standing,
      None => {
        let named = job_branch(item);
        let branch = if branch_exists(cwd, &named) {
          format!("{named}-{}", &head[..head.len().min(12)])
        } else {
          named
        };

        git_at(cwd, &["switch", "--quiet", "--create", &branch])
          .map_err(|why| format!("{cwd} could not be put on {branch}: {why}"))?;

        branch
      }
    };

    park(cwd, &branch)?;
  }

  let head = git_at(cwd, &["rev-parse", "HEAD"])?;
  let shared = git_at(cwd, &["merge-base", &head, &tip])?;

  let left = standing_branch(cwd);

  git_at(cwd, &["checkout", "--quiet", "--detach", &shared])
    .map_err(|why| format!("{cwd} could not be detached at {shared}: {why}"))?;
  git_at(cwd, &["clean", "-d", "--force", "--quiet"])
    .map_err(|why| format!("the untracked files of {cwd} could not be deleted: {why}"))?;

  for branch in left.into_iter().chain([job_branch(item)]) {
    drop_if_landed(cwd, base, &main, &branch);
  }

  Ok(())
}

/// An empty-folder support checkout emptied for the next job (docs/worker-slots.md, 「A support checkout after its
/// job」).
pub fn empty(cwd: &str) -> Result<(), String> {
  let Ok(entries) = std::fs::read_dir(cwd) else { return Ok(()) };

  for entry in entries.flatten() {
    let gone = if entry.file_type().is_ok_and(|kind| kind.is_dir()) {
      std::fs::remove_dir_all(entry.path())
    } else {
      std::fs::remove_file(entry.path())
    };

    gone.map_err(|why| format!("{}: {why}", entry.path().display()))?;
  }

  Ok(())
}
