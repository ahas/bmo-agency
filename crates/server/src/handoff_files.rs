//! The handoff a session on an isolation node writes: the send's words name its path on the node, and what
//! was written there is brought back to the path the caller reads (docs/account-isolation.md, 「A room's
//! files on the node」).

use std::path::{Component, Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;

use agent_session::{Scope, SendContext};
use node_link::spec::Spec;
use policy::account_isolation::ACCOUNT_ISOLATION;
use tokio::io::AsyncReadExt;
use tokio::process::Command;

use crate::places::Ground;

/// The folder under the data root the handoffs stand in, each in its session's own folder there.
const HANDOFFS: &str = "handoffs";

/// The most a file brought back holds; a longer one is left on the node.
const MOST_BYTES: usize = 1024 * 1024;

/// The most of a command's complaint kept for the log.
const MOST_COMPLAINT: u64 = 4096;

/// The shell line the account's user readies the path `$1` with: its folder made, and a file left there
/// before the send taken away, so what is read there afterwards was written during it.
const READY_LINE: &str = r#"mkdir -p -- "${1%/*}" && rm -f -- "$1""#;

/// The shell line the account's user reads `$1` with, `$2` the most bytes read: nothing where no regular
/// file stands there.
const READ_LINE: &str = r#"[ ! -f "$1" ] || head -c "$2" -- "$1""#;

/// The files a send's words name on a node and owe back to this machine.
#[derive(Default)]
pub struct Owed {
  run_as: Vec<String>,
  // Each by its path here, fixed before the send goes, and its path on the node.
  files: Vec<(PathBuf, String)>,
}

/// [`named_there`] for a handoff send of a session across rooms or of a room's own; any other send's words
/// stand.
pub async fn before_send(
  ground: &Ground,
  agent: &str,
  scope: &Scope,
  context: &SendContext,
  words: &mut String,
) -> Owed {
  if !context.handoff || context.files.is_empty() || !matches!(scope, Scope::Agent | Scope::OwnRoom(_)) {
    return Owed::default();
  }

  let node = match crate::supervisor_run::run::placed(ground, agent).await {
    Ok(placed) => placed.and_then(|(_, node)| node),
    Err(why) => {
      eprintln!(
        "{agent}: a handoff's file was not named on its node, since the node does not read: {why:?}"
      );
      None
    }
  };
  let (named, owed) = named_there(&ground.roots.data, node.as_deref(), words, &context.files).await;

  *words = named;
  owed
}

/// The words with each handoff file of `files` that does not stand here yet named at its path on the
/// isolation node `node`, that path readied there, and what is owed back. The words stand as they are where
/// no node is named, where its link record under the data root `data` names no node of this machine, and
/// for each file that is no handoff file, that the link would not send or whose path was not readied, which
/// is said.
pub async fn named_there(data: &Path, node: Option<&str>, words: &str, files: &[String]) -> (String, Owed) {
  let mut words = words.to_owned();
  let mut owed = Owed::default();
  let Some(node) = node.filter(|_| !files.is_empty()) else {
    return (words, owed);
  };
  let spec = match Spec::read(&crate::watches::links::spec_file(data, node)) {
    Ok(spec) => spec,
    Err(why) => {
      eprintln!("{node}: a handoff's file was not named there, since its link record does not read: {why}");
      return (words, owed);
    }
  };
  let Some(local) = &spec.local else {
    return (words, owed);
  };

  owed.run_as = local.run_as.clone();

  // The longest first, so a path another begins with is not put in place inside the longer one.
  let mut files: Vec<&String> = files.iter().collect();

  files.sort_by_key(|file| std::cmp::Reverse(file.len()));
  files.dedup();

  for file in files {
    let here = Path::new(file);
    let there = spec.to_node(file);
    let absent =
      matches!(std::fs::symlink_metadata(here), Err(why) if why.kind() == std::io::ErrorKind::NotFound);

    if !absent || !is_handoff(data, here) || !crate::word_files::goes(&spec, here) || there == *file {
      continue;
    }

    match as_user(&owed.run_as, READY_LINE, &[&there]).await {
      Ok(_) => {
        words = words.replace(file.as_str(), &there);
        owed.files.push((here.to_owned(), there));
      }
      Err(why) => eprintln!("{node}: {there} was not readied for a handoff: {why}"),
    }
  }

  (words, owed)
}

// Whether `path` is a handoff file's under the data root `data`: `handoffs/<folder>/<digits>.md`.
fn is_handoff(data: &Path, path: &Path) -> bool {
  let Ok(relative) = path.strip_prefix(data.join(HANDOFFS)) else {
    return false;
  };
  let parts: Vec<Component> = relative.components().collect();
  let [Component::Normal(_), Component::Normal(name)] = parts[..] else {
    return false;
  };

  name
    .to_str()
    .and_then(|name| name.strip_suffix(".md"))
    .is_some_and(|digits| !digits.is_empty() && digits.bytes().all(|one| one.is_ascii_digit()))
}

impl Owed {
  /// Each owed file read on the node by the account's user and written at its path here. One not written
  /// there, empty, unread or past [`MOST_BYTES`] leaves nothing here.
  pub async fn brought(self) {
    for (here, there) in self.files {
      if let Err(why) = bring(&self.run_as, &there, &here).await {
        eprintln!("{there} was not brought back from its node: {why}");
      }
    }
  }
}

async fn bring(run_as: &[String], there: &str, here: &Path) -> Result<(), String> {
  let text = as_user(run_as, READ_LINE, &[there, &(MOST_BYTES + 1).to_string()]).await?;

  if text.is_empty() {
    return Ok(());
  }

  let mut beside = here.as_os_str().to_owned();

  beside.push(".returning");

  std::fs::write(&beside, text)
    .and_then(|()| std::fs::rename(&beside, here))
    .map_err(|why| format!("{}: {why}", here.display()))
}

// What the shell line `line` puts out, run with `values` by the words that run a command as the node's own
// user: at most [`MOST_BYTES`], counted here since the program that writes it is the node's.
async fn as_user(run_as: &[String], line: &str, values: &[&str]) -> Result<Vec<u8>, String> {
  let (program, words) =
    run_as.split_first().ok_or("the link record names no words to run a command under")?;
  let bound = Duration::from_secs(ACCOUNT_ISOLATION.lay_seconds);
  let mut child = Command::new(program)
    .args(words)
    .args(["/bin/sh", "-c", line, "sh"])
    .args(values)
    .stdin(Stdio::null())
    .stdout(Stdio::piped())
    .stderr(Stdio::piped())
    .kill_on_drop(true)
    .spawn()
    .map_err(|why| format!("{program}: {why}"))?;
  let (Some(out), Some(errors)) = (child.stdout.take(), child.stderr.take()) else {
    return Err(format!("{program}: its output is not piped"));
  };
  let ran = async {
    let (mut put, mut complained) = (Vec::new(), Vec::new());
    let mut out = out.take(MOST_BYTES as u64 + 1);
    let mut errors = errors.take(MOST_COMPLAINT);
    let (read, _) = tokio::join!(out.read_to_end(&mut put), errors.read_to_end(&mut complained));

    // Closed before the wait, so a program still writing ends rather than blocks.
    drop((out, errors));
    read.map_err(|why| why.to_string())?;

    if put.len() > MOST_BYTES {
      return Err(format!("it holds more than {MOST_BYTES} bytes"));
    }

    let status = child.wait().await.map_err(|why| why.to_string())?;

    match status.success() {
      true => Ok(put),
      false => Err(format!("{status}: {}", String::from_utf8_lossy(&complained).trim())),
    }
  };

  tokio::time::timeout(bound, ran)
    .await
    .unwrap_or_else(|_| Err(format!("it ran past {} seconds", bound.as_secs())))
}
