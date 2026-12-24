//! The support checkouts of the repositories, cleared, kept and let go (docs/worker-slots.md, 「A support checkout
//! after its job」): what an ended job left in one cleared, a worktree standing at a slot's path with no record
//! recorded, and one idle for the policy's hours, that nothing holds and with nothing open in it, taken away with
//! its record. Each checkout is
//! settled apart, and one that cannot be taken away is told once to the owner with how it is fixed.

use std::path::{Path, PathBuf};

use policy::fill_marks;
use policy::job_notices::JOB_NOTICES;
use policy::workers::WORKERS;
use store::{all, one, run};

use super::{Ground, locks};
use crate::outbox::{self, Keep, Notice};
use crate::queue::holds::is_free;
use crate::queue::orderer::Orderer;
use crate::queue::settings;
use crate::queue::workers::{Worker, support_worker};
use crate::repositories::{self, Repository};

/// What one pass did: the support checkouts it recorded, the ones it took away and the ones it could not take
/// away, by name.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Pass {
  pub recorded: Vec<String>,
  pub removed: Vec<String>,
  pub failed: Vec<String>,
}

/// The kind of the notice of a support checkout the pass cannot take away, followed by the checkout's name.
pub const CLEANUP_FAILED: &str = "support-cleanup-failed";

// The settings row the failure told for a checkout stands in, holding how it failed.
fn told_key(name: &str) -> String {
  format!("{CLEANUP_FAILED}:{name}")
}

/// Why an idle support checkout could not be taken away.
#[derive(Debug)]
enum Failed {
  /// The folder at its path is no worktree of the base, so git cannot remove it and it is never removed.
  NotWorktree(String),
  /// Anything else that failed: git's words, or the store's.
  Other(String),
}

impl Failed {
  fn kind(&self) -> &'static str {
    match self {
      Self::NotWorktree(_) => "not-worktree",
      Self::Other(_) => "failed",
    }
  }

  fn why(&self) -> &str {
    match self {
      Self::NotWorktree(why) | Self::Other(why) => why,
    }
  }
}

impl From<String> for Failed {
  fn from(why: String) -> Self {
    Self::Other(why)
  }
}

// The slots a worktree stands at beside the base, read off the directory the base stands in: each entry named
// after the base's folder, `-w` and a number from the first slot, holding a checkout.
fn standing_slots(base: &Path) -> Vec<i64> {
  let (Some(parent), Some(folder)) = (base.parent(), base.file_name().and_then(|name| name.to_str()))
  else {
    return vec![];
  };
  let prefix = format!("{folder}-w");
  let Ok(entries) = std::fs::read_dir(parent) else { return vec![] };
  let mut slots: Vec<i64> = entries
    .flatten()
    .filter(|entry| entry.path().join(".git").exists())
    .filter_map(|entry| entry.file_name().to_str()?.strip_prefix(&prefix)?.parse::<i64>().ok())
    .filter(|slot| *slot >= WORKERS.first_support_slot)
    .collect();

  slots.sort_unstable();
  slots
}

// The moment a support checkout was last used: the latest change of an assignment of it, else when it was
// recorded.
async fn last_used(ground: &Ground, name: &str, made_at: i64) -> Result<i64, String> {
  let row = one(
    &ground.db,
    r#"SELECT MAX("changed_at") AS "at" FROM "assignments" WHERE "worker_name" = $1"#,
    vec![name.into()],
  )
  .await
  .map_err(|fault| fault.to_string())?;
  let changed = row.and_then(|row| row.try_get::<Option<i64>>("", "at").ok().flatten());

  Ok(changed.map_or(made_at, |at| at.max(made_at)))
}

// Git in a directory, asked nothing on its terminal: what it printed, or why it failed.
async fn git(cwd: &Path, args: &[&str]) -> Result<String, String> {
  let done = tokio::process::Command::new("git")
    .arg("-C")
    .arg(cwd)
    .args(args)
    .env("GIT_TERMINAL_PROMPT", "0")
    .stdin(std::process::Stdio::null())
    .output()
    .await
    .map_err(|why| format!("git: {why}"))?;

  if done.status.success() {
    return Ok(String::from_utf8_lossy(&done.stdout).trim().to_owned());
  }

  Err(String::from_utf8_lossy(&done.stderr).trim().to_owned())
}

// The git directory every worktree of a checkout shares, as an absolute path.
async fn common_dir(cwd: &Path) -> Result<PathBuf, String> {
  git(cwd, &["rev-parse", "--path-format=absolute", "--git-common-dir"])
    .await
    .map(PathBuf::from)
}

// One idle support checkout taken away where nothing holds it and nothing is open in it; whether it went. A folder
// at its path that is no worktree of the base is refused before anything is asked of it.
async fn take_away(ground: &Ground, base: &str, checkout: &Worker) -> Result<bool, Failed> {
  if !is_free(&ground.db, &checkout.name).await.map_err(|refusal| refusal.detail)? {
    return Ok(false);
  }

  let data = &ground.roots.data;
  let Some(_job) = locks::try_hold(&locks::lock_path(data, &checkout.cwd)) else {
    return Ok(false);
  };
  let Some(_agent) = locks::try_hold(&locks::agent_lock_path(data, &super::checkout_key(&checkout.name)))
  else {
    return Ok(false);
  };
  let cwd = PathBuf::from(&checkout.cwd);

  if !checkout.umbrella {
    super::checkouts::clear_disconnected(&checkout.name, &checkout.cwd, base).await?;
  }

  // An umbrella's support checkout is the umbrella's own folder, and only its record goes.
  if checkout.umbrella {
  } else if !Path::new(base).join(".git").exists() {
    if cwd.exists() {
      tokio::fs::remove_dir_all(&cwd)
        .await
        .map_err(|why| format!("{}: {why}", checkout.cwd))?;
    }
  } else if cwd.join(".git").exists() {
    let own = common_dir(&cwd).await?;
    let base_common = common_dir(Path::new(base)).await?;

    if own != base_common || cwd.join(".git").is_dir() {
      return Err(Failed::NotWorktree(format!(
        "its git directory is {}, while the base's is {}",
        own.display(),
        base_common.display()
      )));
    }

    let open = git(&cwd, &["status", "--porcelain"]).await?;

    if !open.is_empty() {
      eprintln!("{}: idle, and kept since something is open in {}", checkout.name, checkout.cwd);

      return Ok(false);
    }

    let (moving, base) = (checkout.clone(), base.to_owned());

    tokio::task::spawn_blocking(move || super::job_trees::take_away(&moving, &base))
      .await
      .map_err(|why| why.to_string())??;
  }

  run(
    &ground.db,
    r#"DELETE FROM "support_checkouts" WHERE "repository" = $1 AND "slot" = $2"#,
    vec![checkout.repository().into(), checkout.support_slot.unwrap_or_default().into()],
  )
  .await
  .map_err(|fault| fault.to_string())?;

  Ok(true)
}

/// One support checkout taken away now, as an item's workspace is cleaned, on the same terms as an idle one: held,
/// locked or holding anything open, it stays. Answers whether it went.
pub async fn take_away_now(ground: &Ground, name: &str) -> Result<bool, String> {
  let Some(checkout) = crate::queue::workers::worker_row(&ground.db, name)
    .await
    .map_err(|refusal| refusal.detail)?
  else {
    return Ok(false);
  };
  let Some(repository) = crate::repositories::named(&ground.db, checkout.repository())
    .await
    .map_err(|fault| fault.to_string())?
  else {
    return Ok(false);
  };

  if !checkout.is_support() || checkout.node.is_some() {
    return Ok(false);
  }

  let base = crate::queue::paths::resolve(&repository.path).to_string_lossy().into_owned();

  take_away(ground, &base, &checkout).await.map_err(|failed| failed.why().to_owned())
}

// A support checkout that could not be taken away told once for each way it fails: said on the error stream and
// owed to the owner's private room with how it is fixed, then kept as told so later passes failing the same way
// say nothing.
async fn tell_failed(
  ground: &Ground,
  base: &str,
  checkout: &Worker,
  failed: &Failed,
) -> Result<(), String> {
  let key = told_key(&checkout.name);
  let kept = settings::get(&ground.db, &key).await.map_err(|refusal| refusal.detail)?;

  if kept.as_deref() == Some(failed.kind()) {
    return Ok(());
  }

  eprintln!(
    "{}: an idle support checkout at {} could not be taken away ({}): {}",
    checkout.name,
    checkout.cwd,
    failed.kind(),
    failed.why()
  );

  let words = match failed {
    Failed::NotWorktree(_) => &JOB_NOTICES.support_cleanup_not_worktree_order,
    Failed::Other(_) => &JOB_NOTICES.support_cleanup_failed_order,
  };
  let order = fill_marks(
    words,
    &[
      ("checkout", &checkout.name),
      ("path", &checkout.cwd),
      ("base", base),
      ("why", failed.why()),
    ],
  );
  let body = crate::watches::availability::owner_instruction(
    CLEANUP_FAILED,
    &key,
    format!("The support checkout {} cannot be taken away", checkout.name),
    order,
    &Orderer::default(),
  );

  outbox::owe(&ground.db, ground.vars(), Notice::instruction(body, Keep::Once)).await?;
  settings::set(&ground.db, &key, failed.kind()).await.map_err(|refusal| refusal.detail)
}

// A failure told for a support checkout let go once the pass settles it, said on the standard output.
async fn settled(ground: &Ground, checkout: &Worker) -> Result<(), String> {
  let key = told_key(&checkout.name);

  if settings::take(&ground.db, &key).await.map_err(|refusal| refusal.detail)?.is_some() {
    println!("{}: its support checkout settles again", checkout.name);
  }

  Ok(())
}

// One repository's pass: its standing worktrees recorded, then its idle ones taken away, each apart.
async fn settle(ground: &Ground, repository: &Repository, now: i64, pass: &mut Pass) -> Result<(), String> {
  let base = Worker::base(repository);
  let base_path = crate::queue::paths::resolve(&repository.path);
  let fault = |fault: store::Fault| fault.to_string();

  for slot in standing_slots(&base_path) {
    let wrote = run(
      &ground.db,
      r#"INSERT INTO "support_checkouts" ("repository", "slot", "made_at") VALUES ($1, $2, $3)
         ON CONFLICT DO NOTHING"#,
      vec![repository.name.clone().into(), slot.into(), now.into()],
    )
    .await
    .map_err(fault)?;

    if wrote > 0 {
      pass.recorded.push(support_worker(&base, slot, None).name);
    }
  }

  let idle_ms = WORKERS.support_idle_hours * 3_600_000;
  let rows = all(
    &ground.db,
    r#"SELECT "slot", "made_at", "path" FROM "support_checkouts" WHERE "repository" = $1 ORDER BY "slot""#,
    vec![repository.name.clone().into()],
  )
  .await
  .map_err(fault)?;

  for row in rows {
    let slot: i64 = row.try_get("", "slot").map_err(|why| why.to_string())?;
    let made_at: i64 = row.try_get("", "made_at").map_err(|why| why.to_string())?;
    let path: Option<String> = row.try_get("", "path").map_err(|why| why.to_string())?;
    let checkout = support_worker(&base, slot, path.as_deref());

    if let Err(why) = super::checkouts::clear_after_job(ground, &checkout.name).await {
      eprintln!("{}: what its last job left was not cleared: {why}", checkout.name);
    }

    if now - last_used(ground, &checkout.name, made_at).await? < idle_ms {
      continue;
    }

    let base = base_path.to_string_lossy();

    match take_away(ground, &base, &checkout).await {
      Ok(gone) => {
        settled(ground, &checkout).await?;

        if gone {
          pass.removed.push(checkout.name);
        }
      }
      Err(failed) => {
        tell_failed(ground, &base, &checkout, &failed).await?;
        pass.failed.push(checkout.name);
      }
    }
  }

  Ok(())
}

/// One pass over every repository whose base stands on this machine, at `now`.
pub async fn pass(ground: &Ground, now: i64) -> Result<Pass, String> {
  let mut pass = Pass::default();

  for repository in repositories::every(&ground.db).await.map_err(|fault| fault.to_string())? {
    if !repository.grows() {
      continue;
    }

    if let Err(why) = settle(ground, &repository, now, &mut pass).await {
      eprintln!("{}: its support checkouts were not settled: {why}", repository.name);
    }
  }

  for name in &pass.removed {
    println!("{name}: an idle support checkout taken away");
  }

  Ok(pass)
}
