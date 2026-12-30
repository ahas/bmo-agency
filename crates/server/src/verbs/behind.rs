//! The reads a live talk's hooks do not wait for (docs/agent-control.md, 「A live talk's hooks wait for no read」):
//! a hook hands one to a process of its own that outlives it, which leaves what it read in the place, and the
//! next hook of the session hands the program what fits of everything left there, each once. A hook's own piece
//! that does not fit is left there too, and so are the pieces of a tool brief, which are handed by their rank,
//! and screen news, which goes ahead of all of them.

use std::collections::BTreeMap;
use std::io::{self, Write as _};
use std::os::unix::process::CommandExt as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use agent_host::disk::publish_bytes;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::hook_text::{Brief, HookText, Rank};
use super::pc_news;
use super::session_key;
use super::step_recall::{self, BEHIND_SECONDS};
use super::tool_brief::{self, session_name};
use crate::door::talk_times::{self, HookTime};
use crate::lines::place::STATUS_VERB;

/// The kind of call the verb is told it answers as the process a read goes on in.
pub const KIND: &str = "behind";

/// What is handed on to be read: the brain's ask for a step, its ask for the rules of who a session is first told
/// of, the call whose tool is to be briefed, or the screen news.
#[derive(Debug, Deserialize, Serialize)]
pub enum Read {
  Recall(Value),
  Rules(Value),
  Brief(Value),
  News,
}

#[derive(Debug, Deserialize, Serialize)]
struct Job {
  session: String,
  read: Read,
}

/// A piece left for a later hook: its words, for memories the session key the brain marked them handed under,
/// which a compaction renews, and the name of the ask that answered them, and for a piece of a tool brief which
/// one it is, and whether it is screen news.
#[derive(Debug, Deserialize, Serialize)]
pub struct Left {
  pub key: Option<String>,
  #[serde(default)]
  pub hand_key: Option<String>,
  pub text: String,
  #[serde(default)]
  pub brief: Option<Brief>,
  #[serde(default)]
  pub news: bool,
}

/// The session a hook's call speaks of, as its files are named.
pub fn session_of(payload: &Value) -> &str {
  payload.get("session_id").and_then(Value::as_str).unwrap_or("session")
}

/// Whose pile a call takes from: the session's, or a subagent's own.
pub(super) fn recipient(payload: &Value) -> String {
  let session = session_of(payload);

  match payload.get("agent_id").and_then(Value::as_str) {
    Some(agent) => format!("{session}-{agent}"),
    None => session.to_owned(),
  }
}

fn pile(place: &Path, session: &str) -> PathBuf {
  place.join("step-recall").join(format!("{}.answers", session_name(session)))
}

/// Hands a read to a process of `binary`, in a group of its own and holding none of the hook's streams, so
/// neither the hook nor the program that runs it waits on it.
pub fn spawn(binary: &Path, place: &Path, env: &BTreeMap<String, String>, session: &str, read: Read) {
  let rules = matches!(read, Read::Rules(_));

  // Marked before the process is up, so the next prompt finds the read begun.
  if rules {
    ruling_started(place, session);
  }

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
      let input = serde_json::to_vec(&job).map_err(io::Error::other)?;

      child.stdin.take().map_or(Ok(()), |mut stdin| stdin.write_all(&input))
    });

  if let Err(why) = started {
    eprintln!("agent-status: the read was not started: {why}");

    if rules {
      ruling_ended(place, session, env, false);
    }
  }
}

/// Stands while the rules of a session's room and people are being read.
pub fn ruling_file(place: &Path, session: &str) -> PathBuf {
  place.join("step-recall").join(format!("{}.ruling", session_name(session)))
}

pub(super) fn ruling_started(place: &Path, session: &str) {
  let file = ruling_file(place, session);
  let written = file
    .parent()
    .map_or(Ok(()), std::fs::create_dir_all)
    .and_then(|()| std::fs::write(&file, ""));

  if let Err(why) = written {
    eprintln!("agent-status: {}: {why}", file.display());
  }
}

// Rules that were not read are asked again by the next prompt, which waits for them itself. A read answered past
// the bound its prompts wait is left as a cut; one that failed was left so as it failed.
fn ruling_ended(place: &Path, session: &str, env: &BTreeMap<String, String>, answered: bool) {
  let mark = ruling_file(place, session);

  if !answered {
    step_recall::forget_told(place, session, false);
  } else if std::fs::metadata(&mark)
    .and_then(|mark| mark.modified())
    .is_ok_and(|since| since.elapsed().unwrap_or_default() >= step_recall::rules_bound(env))
  {
    step_recall::left_cut(env, "late", 0);
  }

  let _ = std::fs::remove_file(mark);
}

/// Leaves a piece in the place for the next hook of the session, or of the subagent `session` names.
pub fn leave(place: &Path, session: &str, left: &Left) -> io::Result<()> {
  let folder = pile(place, session);
  let at = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or(Duration::ZERO).as_nanos();
  let file = folder.join(format!("{at:020}-{}.json", std::process::id()));

  std::fs::create_dir_all(&folder)
    .and_then(|()| serde_json::to_vec(left).map_err(io::Error::other))
    .and_then(|bytes| publish_bytes(&file, &bytes))
    .map_err(|why| io::Error::new(why.kind(), format!("{}: {why}", file.display())))
}

/// Says on the error stream a piece that could not be left.
pub(super) fn say_unleft(left: io::Result<()>) {
  if let Err(why) = left {
    eprintln!("agent-status: {why}");
  }
}

// What waits in the pile a call takes from, in the order it was left; none of a file that does not read.
fn waiting(place: &Path, recipient: &str) -> Vec<(PathBuf, Option<Left>)> {
  let Ok(entries) = std::fs::read_dir(pile(place, recipient)) else {
    return Vec::new();
  };
  let mut files: Vec<PathBuf> = entries
    .flatten()
    .map(|entry| entry.path())
    .filter(|path| path.extension().is_some_and(|extension| extension == "json"))
    .collect();

  files.sort();
  files
    .into_iter()
    .map(|file| {
      let left = std::fs::read(&file).ok().and_then(|bytes| serde_json::from_slice(&bytes).ok());

      (file, left)
    })
    .collect()
}

// Claims a waiting file. Renaming is the claim: of two hooks at once only one finds the file.
fn claim(file: &Path) -> Option<PathBuf> {
  let claimed = file.with_extension(format!("taken-{}", std::process::id()));

  std::fs::rename(file, &claimed).is_ok().then_some(claimed)
}

// Takes a waiting file out of the pile.
fn take(file: &Path) -> bool {
  claim(file).map(std::fs::remove_file).is_some()
}

/// A piece of a tool brief waiting in a pile.
pub(super) struct Waiting {
  file: PathBuf,
  pub text: String,
  pub brief: Brief,
}

/// The pieces of tool briefs waiting for `recipient`, in the order left.
pub(super) fn waiting_briefs(place: &Path, recipient: &str) -> Vec<Waiting> {
  waiting(place, recipient)
    .into_iter()
    .filter_map(|(file, left)| {
      let left = left?;

      Some(Waiting {
        file,
        text: left.text,
        brief: left.brief?,
      })
    })
    .collect()
}

/// Gives a waiting piece another rank where no hook has taken it, keeping its turn in the pile.
pub(super) fn rank(waiting: &Waiting, rank: Rank) -> io::Result<()> {
  let Some(claimed) = claim(&waiting.file) else {
    return Ok(());
  };
  let left = Left {
    key: None,
    hand_key: None,
    text: waiting.text.clone(),
    brief: Some(Brief {
      rank,
      ..waiting.brief.clone()
    }),
    news: false,
  };
  let written = serde_json::to_vec(&left)
    .map_err(io::Error::other)
    .and_then(|bytes| publish_bytes(&waiting.file, &bytes));

  match written {
    Ok(()) => std::fs::remove_file(claimed),
    Err(why) => std::fs::rename(claimed, &waiting.file).and(Err(why)),
  }
}

/// Leaves screen news for a later hook of the session.
pub(super) fn leave_news(place: &Path, session: &str, text: String) -> io::Result<()> {
  let left = Left {
    key: None,
    hand_key: None,
    text,
    brief: None,
    news: true,
  };

  leave(place, session, &left)
}

fn waiting_news(place: &Path, recipient: &str) -> impl Iterator<Item = (PathBuf, String)> {
  waiting(place, recipient)
    .into_iter()
    .filter_map(|(file, left)| left.filter(|left| left.news).map(|left| (file, left.text)))
}

/// Takes all the screen news waiting for `recipient`, in the order left.
pub(super) fn take_news(place: &Path, recipient: &str) -> Vec<String> {
  waiting_news(place, recipient)
    .filter(|(file, _)| take(file))
    .map(|(_, text)| text)
    .collect()
}

/// Adds to `context` the screen news left for the caller that fits.
pub(super) fn collect_news(place: &Path, payload: &Value, context: &mut HookText) {
  for (file, text) in waiting_news(place, &recipient(payload)) {
    if context.takes(&text) && take(&file) {
      let _ = context.push_news(text);
    }
  }
}

/// Adds to `context` what was left for the caller and fits, each handed to one caller alone and the rest left:
/// screen news first, then memories and the head of a tool brief in the order left, then what a call needs of its
/// manuals. Memories read under a key the session no longer holds are dropped, since the brain reads them again,
/// and so is a piece that is none of these.
pub fn collect(place: &Path, payload: &Value, context: &mut HookText) {
  let key = session_key::current(place, session_of(payload));
  let mut due = Vec::new();

  for (file, left) in waiting(place, &recipient(payload)) {
    let held = left.filter(|left| match &left.key {
      Some(under) => *under == key,
      None => left.news || left.brief.is_some(),
    });

    match held {
      Some(left) if left.brief.as_ref().is_some_and(|brief| brief.rank == Rank::Later) => {}
      Some(left) => due.push((file, left)),
      None => {
        take(&file);
      }
    }
  }

  // A stable sort keeps the order left within each of the three.
  due.sort_by_key(|(_, left)| {
    (!left.news, left.brief.as_ref().is_some_and(|brief| brief.rank == Rank::Needed))
  });

  for (file, left) in due {
    if !context.takes(&left.text) || !take(&file) {
      continue;
    }

    let _ = match left.brief {
      Some(brief) => context.push_brief(left.text, brief),
      None if left.news => context.push_news(left.text),
      None => context.push_memories(left.text, left.hand_key),
    };
  }
}

/// Adds to `context` the rest of the tool briefs left for the caller, in order and up to the first that does not
/// fit: what a hook takes once everything else it hands is in.
pub fn collect_later(place: &Path, payload: &Value, context: &mut HookText) {
  for (file, left) in waiting(place, &recipient(payload)) {
    let Some(Left {
      text,
      brief: Some(brief),
      ..
    }) = left
    else {
      continue;
    };

    if brief.rank != Rank::Later {
      continue;
    }

    if !context.takes(&text) {
      break;
    }

    if take(&file) {
      let _ = context.push_brief(text, brief);
    }
  }
}

/// The process a read goes on in: the read handed on `input` done and what it gave left in the place.
pub async fn run(place: &Path, input: &str, env: &BTreeMap<String, String>) {
  let Ok(job) = serde_json::from_str::<Job>(input) else {
    eprintln!("agent-status: the read handed on did not read");
    return;
  };

  done(place, &job.session, job.read, env).await;
}

/// Does a read and leaves what it gave in the place.
pub(super) async fn done(place: &Path, session: &str, read: Read, env: &BTreeMap<String, String>) {
  match read {
    Read::Recall(ask) => {
      recall(place, session, ask, env).await;
    }
    Read::Rules(ask) => {
      let answered = recall(place, session, ask, env).await;

      ruling_ended(place, session, env, answered);
    }
    Read::Brief(payload) => {
      if tool_brief::read_and_leave(place, &payload, env).await {
        tool_brief::release(place, &payload);
      }
    }
    Read::News => {
      let bound = Duration::from_secs(BEHIND_SECONDS);

      if let Some(news) = pc_news::read(place, session, env, bound).await
        && !pc_news::is_ended(place, session)
      {
        say_unleft(leave_news(place, session, news));
      }
    }
  }
}

// Whether the brain answered.
async fn recall(place: &Path, session: &str, ask: Value, env: &BTreeMap<String, String>) -> bool {
  let began = crate::now_ms();
  // Read before the call, which the brain marks under whatever key stands as it is made.
  let key = session_key::current(place, session);
  let hand_key = step_recall::hand_key_of(&ask);
  let read = step_recall::recalled(ask, env, Duration::from_secs(BEHIND_SECONDS)).await;

  talk_times::note(place, &HookTime::new(talk_times::BEHIND, began));

  // The people are kept whether or not a memory came with them.
  let Ok(read) = read else {
    step_recall::unanswered(place, session, hand_key.as_deref(), &key);

    return false;
  };

  if let Some(text) = step_recall::taken(place, session, read) {
    let left = Left {
      key: Some(key),
      hand_key,
      text,
      brief: None,
      news: false,
    };

    say_unleft(leave(place, session, &left));
  }

  true
}
