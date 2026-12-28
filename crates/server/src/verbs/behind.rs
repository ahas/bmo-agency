//! The reads a live talk's hooks do not wait for (docs/agent-control.md, 「A live talk's hooks wait for no read」):
//! a hook hands one to a process of its own that outlives it, which leaves what it read in the place, and the
//! next hook of the session hands the program what fits of everything left there, each once. A hook's own piece
//! that does not fit is left there too.

use std::collections::BTreeMap;
use std::io::Write as _;
use std::os::unix::process::CommandExt as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use agent_host::disk::publish_bytes;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::hook_text::HookText;
use super::session_key;
use super::step_recall::{self, BEHIND_SECONDS};
use super::tool_brief::{self, session_name};
use crate::door::talk_times::{self, HookTime};
use crate::lines::place::STATUS_VERB;

/// The kind of call the verb is told it answers as the process a read goes on in.
pub const KIND: &str = "behind";

/// What a hook hands on to be read: the brain's ask for a step, or the call whose tool is to be briefed.
#[derive(Debug, Deserialize, Serialize)]
pub enum Read {
  Recall(Value),
  Brief(Value),
}

#[derive(Debug, Deserialize, Serialize)]
struct Job {
  session: String,
  read: Read,
}

/// A piece left for a later hook: its words, and for memories the session key the brain marked them handed
/// under, which a compaction renews, and the name of the ask that answered them.
#[derive(Debug, Deserialize, Serialize)]
pub struct Left {
  pub key: Option<String>,
  #[serde(default)]
  pub hand_key: Option<String>,
  pub text: String,
}

/// The session a hook's call speaks of, as its files are named.
pub fn session_of(payload: &Value) -> &str {
  payload.get("session_id").and_then(Value::as_str).unwrap_or("session")
}

fn pile(place: &Path, session: &str) -> PathBuf {
  place.join("step-recall").join(format!("{}.answers", session_name(session)))
}

/// Hands a read to a process of `binary`, in a group of its own and holding none of the hook's streams, so
/// neither the hook nor the program that runs it waits on it.
pub fn spawn(binary: &Path, place: &Path, env: &BTreeMap<String, String>, session: &str, read: Read) {
  let job = Job {
    session: session.to_owned(),
    read,
  };
  let started = Command::new(binary)
    .args([STATUS_VERB, KIND, "--place"])
    .arg(place)
    .env_clear()
    .envs(env)
    .stdin(Stdio::piped())
    .stdout(Stdio::null())
    .stderr(Stdio::null())
    .process_group(0)
    .spawn()
    .and_then(|mut child| {
      let input = serde_json::to_vec(&job).map_err(std::io::Error::other)?;

      child.stdin.take().map_or(Ok(()), |mut stdin| stdin.write_all(&input))
    });

  if let Err(why) = started {
    eprintln!("agent-status: the read was not started: {why}");
  }
}

/// Leaves a piece in the place for the session's next hook.
pub fn leave(place: &Path, session: &str, left: &Left) {
  let folder = pile(place, session);
  let at = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or(Duration::ZERO).as_nanos();
  let file = folder.join(format!("{at:020}-{}.json", std::process::id()));
  let written = std::fs::create_dir_all(&folder)
    .and_then(|()| serde_json::to_vec(left).map_err(std::io::Error::other))
    .and_then(|bytes| publish_bytes(&file, &bytes));

  if let Err(why) = written {
    eprintln!("agent-status: {}: {why}", file.display());
  }
}

/// Adds to `context` what was left in the place and fits, in the order it was left, each handed to one caller
/// alone; the rest stays. Memories read under a key the session no longer holds are dropped, since the brain
/// reads them again.
pub fn collect(place: &Path, payload: &Value, context: &mut HookText) {
  let session = session_of(payload);
  let Ok(entries) = std::fs::read_dir(pile(place, session)) else {
    return;
  };
  let mut files: Vec<PathBuf> = entries
    .flatten()
    .map(|entry| entry.path())
    .filter(|path| path.extension().is_some_and(|extension| extension == "json"))
    .collect();
  let key = session_key::current(place, session);

  files.sort();

  for file in files {
    let left = std::fs::read(&file).ok().and_then(|bytes| serde_json::from_slice::<Left>(&bytes).ok());
    let due = left.filter(|left| left.key.as_ref().is_none_or(|held| *held == key));

    if due.as_ref().is_some_and(|left| !context.takes(&left.text)) {
      continue;
    }

    let claimed = file.with_extension(format!("taken-{}", std::process::id()));

    // Renaming is the claim: of two hooks at once only one finds the file.
    if std::fs::rename(&file, &claimed).is_err() {
      continue;
    }

    let _ = std::fs::remove_file(&claimed);

    if let Some(left) = due {
      let _ = context.push_memories(left.text, left.hand_key);
    }
  }
}

/// The process a read goes on in: the read handed on `input` done and what it gave left in the place.
pub async fn run(place: &Path, input: &str, env: &BTreeMap<String, String>) {
  let Ok(job) = serde_json::from_str::<Job>(input) else {
    eprintln!("agent-status: the read handed on did not read");
    return;
  };

  match job.read {
    Read::Recall(ask) => {
      let began = crate::now_ms();
      // Read before the call, which the brain marks under whatever key stands as it is made.
      let key = session_key::current(place, &job.session);
      let hand_key = step_recall::hand_key_of(&ask);
      let read = step_recall::recalled(ask, env, Duration::from_secs(BEHIND_SECONDS)).await;

      talk_times::note(place, &HookTime::new(talk_times::BEHIND, began));

      // The people are kept whether or not a memory came with them.
      match read {
        Ok(read) => {
          if let Some(text) = step_recall::taken(place, &job.session, read) {
            leave(
              place,
              &job.session,
              &Left {
                key: Some(key),
                hand_key,
                text,
              },
            );
          }
        }
        Err(_) => step_recall::unanswered(place, &job.session, hand_key.as_deref(), &key),
      }
    }
    Read::Brief(payload) => {
      if let Some(text) = tool_brief::text(place, &payload).await {
        let left = Left {
          key: None,
          hand_key: None,
          text,
        };

        leave(place, &job.session, &left);
      }

      tool_brief::release(place, &payload);
    }
  }
}
