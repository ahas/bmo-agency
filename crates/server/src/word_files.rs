//! A send's files laid on the isolation node its program stands on, so its words name a path the program there
//! opens (docs/account-isolation.md, 「A room's files on the node」): each file the caller named, under a root the
//! node's link sends files from and outside its withheld roots, written at the path the link reads it at by the
//! account's own user in the link's sandbox, and the words naming that path in its place.

use std::path::{Component, Path};
use std::process::Stdio;
use std::time::Duration;

use node_link::spec::Spec;
use policy::account_isolation::ACCOUNT_ISOLATION;
use tokio::process::Command;

/// The shell line the account's user writes one file with, `$1` its path on the node: its folder made, the stream
/// written beside it and renamed into place, so the program never meets half a file.
const WRITE_LINE: &str = r#"mkdir -p -- "${1%/*}" && cat > "$1.laying" && mv -f -- "$1.laying" "$1""#;

/// The words with each of `files` laid on `node` named at its path there. The words stand as they are where no node
/// is named, where the node's link record under the data root `data` names no node of this machine, and for each
/// file that may not go or was not laid, which is said.
pub async fn laid(data: &Path, node: Option<&str>, words: &str, files: &[String]) -> String {
  let Some(node) = node.filter(|_| !files.is_empty()) else {
    return words.to_owned();
  };
  let spec = match Spec::read(&crate::watches::links::spec_file(data, node)) {
    Ok(spec) => spec,
    Err(why) => {
      eprintln!("{node}: a send's files were not laid, since its link record does not read: {why}");
      return words.to_owned();
    }
  };
  let Some(local) = &spec.local else {
    return words.to_owned();
  };
  let bound = Duration::from_secs(ACCOUNT_ISOLATION.lay_seconds);
  let mut words = words.to_owned();
  // The longest first, so a path another begins with is not put in place inside the longer one.
  let mut files: Vec<&String> = files.iter().collect();

  files.sort_by_key(|file| std::cmp::Reverse(file.len()));
  files.dedup();

  for file in files {
    match lay(&spec, &local.run_as, file, bound).await {
      Ok(Some(there)) => words = words.replace(file.as_str(), &there),
      Ok(None) => {}
      Err(why) => eprintln!("{node}: {file} was not laid on the node: {why}"),
    }
  }

  words
}

// Where `file` stands laid on the node, written there where it does not already stand at its length; none for a
// file that may not go, and why where writing it failed.
async fn lay(
  spec: &Spec,
  run_as: &[String],
  file: &str,
  bound: Duration,
) -> Result<Option<String>, String> {
  let here = Path::new(file);

  if !goes(spec, here) {
    return Ok(None);
  }

  let Some(length) = std::fs::symlink_metadata(here)
    .ok()
    .filter(|meta| meta.is_file())
    .map(|meta| meta.len())
  else {
    return Ok(None);
  };
  let there = spec.to_node(file);

  // A file no root of the link rewrites already stands where the node reads it.
  if there == file {
    return Ok(None);
  }

  if std::fs::metadata(&there).is_ok_and(|laid| laid.is_file() && laid.len() == length) {
    return Ok(Some(there));
  }

  write(run_as, here, &there, bound).await?;
  Ok(Some(there))
}

// Whether the link would send `path` along with a program that names it: a whole path under one of the roots it
// sends files from and under none of those it withholds.
pub(crate) fn goes(spec: &Spec, path: &Path) -> bool {
  path.is_absolute()
    && path.components().all(|part| matches!(part, Component::RootDir | Component::Normal(_)))
    && spec.follow.iter().any(|root| path.starts_with(root))
    && !spec.withheld.iter().any(|root| path.starts_with(root))
}

// `here` streamed into the words that run a command as the node's own user, which write it at `there`, waited on up
// to `bound`.
async fn write(run_as: &[String], here: &Path, there: &str, bound: Duration) -> Result<(), String> {
  let (program, words) =
    run_as.split_first().ok_or("the link record names no words to run a command under")?;
  let source = std::fs::File::open(here).map_err(|why| format!("{}: {why}", here.display()))?;
  let child = Command::new(program)
    .args(words)
    .args(["/bin/sh", "-c", WRITE_LINE, "sh", there])
    .stdin(Stdio::from(source))
    .stdout(Stdio::null())
    .stderr(Stdio::piped())
    .kill_on_drop(true)
    .spawn()
    .map_err(|why| format!("{program}: {why}"))?;

  match tokio::time::timeout(bound, child.wait_with_output()).await {
    Err(_) => Err(format!("writing it ran past {} seconds", bound.as_secs())),
    Ok(Err(why)) => Err(why.to_string()),
    Ok(Ok(done)) if done.status.success() => Ok(()),
    Ok(Ok(done)) => Err(format!("{}: {}", done.status, String::from_utf8_lossy(&done.stderr).trim())),
  }
}
