//! A send's files laid on the isolation node its program stands on, so its words name a path the program there
//! opens (docs/account-isolation.md, 「A room's files on the node」): each file the caller named, under a root the
//! node's link sends files from and outside its withheld roots, written at the path the link reads it at by the
//! account's own user in the link's sandbox, and the words naming that path in its place. One file of this machine
//! is also given a place on such a node by itself, and what the node's program wrote there is read back.

use std::path::{Component, Path};
use std::process::Stdio;
use std::time::Duration;

use agent_session::FileUse;
use node_link::spec::{Local, Spec};
use policy::account_isolation::ACCOUNT_ISOLATION;
use tokio::io::{AsyncRead, AsyncReadExt};
use tokio::process::Command;

/// The shell line the account's user writes one file with, `$1` its path on the node: its folder made, the stream
/// written beside it and renamed into place, so the program never meets half a file.
const WRITE_LINE: &str = r#"mkdir -p -- "${1%/*}" && cat > "$1.laying" && mv -f -- "$1.laying" "$1""#;

/// The shell line readying `$1` to be written: its folder made and nothing left standing at it, so only what is
/// written from now on is read back.
const FOLDER_LINE: &str = r#"mkdir -p -- "${1%/*}" && rm -f -- "$1""#;

/// The shell line reading at most `$2` bytes of the file at `$1`, a regular one alone.
const READ_LINE: &str = r#"[ -f "$1" ] && exec head -c "$2" -- "$1""#;

/// The most of a command's error output kept for the word on why it failed.
const SAID_BYTES: u64 = 4096;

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

/// Where a program on `node` opens `path`, a file of this machine the node's link would send: with `Read` a copy
/// of it written there now, with `Write` its folder made and nothing else, for the program to write it.
pub async fn placed_on(data: &Path, node: &str, path: &str, usage: FileUse) -> Result<String, String> {
  let (spec, local) = linked(data, node)?;
  let there = sent_to(&spec, path)?;

  if usage == FileUse::Read && !std::fs::symlink_metadata(path).is_ok_and(|meta| meta.is_file()) {
    return Err(format!("{path} is no file of this machine"));
  }

  if there == path {
    return Ok(there);
  }

  let bound = Duration::from_secs(ACCOUNT_ISOLATION.lay_seconds);

  match usage {
    FileUse::Read => write(&local.run_as, Path::new(path), &there, bound).await?,
    FileUse::Write => {
      ran(&local.run_as, FOLDER_LINE, &[&there], Stdio::null(), bound, 0).await?;
    }
  }

  Ok(there)
}

/// What a program on `node` wrote where it opens `path`, a file of this machine: read by the node's own user, so
/// nothing that user cannot open comes back, and UTF-8 text no longer than the policy's bound.
pub async fn fetched_from(data: &Path, node: &str, path: &str) -> Result<String, String> {
  let (spec, local) = linked(data, node)?;
  let there = sent_to(&spec, path)?;
  let bound = Duration::from_secs(ACCOUNT_ISOLATION.lay_seconds);
  let most = ACCOUNT_ISOLATION.fetch_bytes;
  let taken = (most + 1).to_string();
  let read = ran(&local.run_as, READ_LINE, &[&there, &taken], Stdio::null(), bound, most)
    .await
    .map_err(|why| format!("{there}: {why}"))?;

  String::from_utf8(read).map_err(|_| format!("{there} is no UTF-8 text"))
}

// The link record of a node of this machine and how a command is run there.
fn linked(data: &Path, node: &str) -> Result<(Spec, Local), String> {
  let spec = Spec::read(&crate::watches::links::spec_file(data, node))
    .map_err(|why| format!("{node}'s link record does not read: {why}"))?;
  let local = spec.local.clone().ok_or_else(|| format!("{node} is no node of this machine"))?;

  Ok((spec, local))
}

// The path on the node of a file the link would send.
fn sent_to(spec: &Spec, path: &str) -> Result<String, String> {
  if !goes(spec, Path::new(path)) {
    return Err(format!("{path} is not one the node's link sends"));
  }

  Ok(spec.to_node(path))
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
fn goes(spec: &Spec, path: &Path) -> bool {
  path.is_absolute()
    && path.components().all(|part| matches!(part, Component::RootDir | Component::Normal(_)))
    && spec.follow.iter().any(|root| path.starts_with(root))
    && !spec.withheld.iter().any(|root| path.starts_with(root))
}

// `here` streamed into the words that run a command as the node's own user, which write it at `there`, waited on up
// to `bound`.
async fn write(run_as: &[String], here: &Path, there: &str, bound: Duration) -> Result<(), String> {
  let source = std::fs::File::open(here).map_err(|why| format!("{}: {why}", here.display()))?;

  ran(run_as, WRITE_LINE, &[there], Stdio::from(source), bound, 0).await?;
  Ok(())
}

// A shell line run as the node's own user with `args` as its `$1` and on, waited on up to `bound`; what it printed
// where it ended well and printed no more than `most` bytes, past which nothing further is taken in.
async fn ran(
  run_as: &[String],
  line: &str,
  args: &[&str],
  input: Stdio,
  bound: Duration,
  most: u64,
) -> Result<Vec<u8>, String> {
  let (program, words) =
    run_as.split_first().ok_or("the link record names no words to run a command under")?;
  let mut child = Command::new(program)
    .args(words)
    .args(["/bin/sh", "-c", line, "sh"])
    .args(args)
    .stdin(input)
    .stdout(Stdio::piped())
    .stderr(Stdio::piped())
    .kill_on_drop(true)
    .spawn()
    .map_err(|why| format!("{program}: {why}"))?;
  let (printed, complained) = (child.stdout.take(), child.stderr.take());
  let done = async {
    let (printed, complained) = tokio::join!(taken(printed, most + 1), taken(complained, SAID_BYTES));
    let status = child.wait().await?;

    Ok::<_, std::io::Error>((status, printed?, complained?))
  };

  match tokio::time::timeout(bound, done).await {
    Err(_) => Err(format!("it ran past {} seconds on the node", bound.as_secs())),
    Ok(Err(why)) => Err(why.to_string()),
    Ok(Ok((_, printed, _))) if printed.len() as u64 > most => Err(format!("longer than {most} bytes")),
    Ok(Ok((status, printed, _))) if status.success() => Ok(printed),
    Ok(Ok((status, _, complained))) => {
      Err(format!("{status}: {}", String::from_utf8_lossy(&complained).trim()))
    }
  }
}

// At most `most` bytes of a pipe, which is closed once they are read.
async fn taken(pipe: Option<impl AsyncRead + Unpin>, most: u64) -> std::io::Result<Vec<u8>> {
  let mut read = Vec::new();

  if let Some(pipe) = pipe {
    pipe.take(most).read_to_end(&mut read).await?;
  }

  Ok(read)
}
