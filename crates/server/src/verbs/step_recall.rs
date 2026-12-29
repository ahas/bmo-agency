//! The step recall (docs/agent-control.md, 「The step recall」): at each submitted prompt and after each tool call a
//! hook reads the situation the step stands in and asks the brain for what it calls up that the session was not
//! handed yet; it hands the program nothing where nothing new comes or the brain cannot be asked in time. In a
//! live talk's place no hook waits for that ask: it is read behind, and waited on only for the rules of a room
//! or a person the session is first told of, which the talk's opening prompt leaves to be read behind too. A talk
//! said aloud asks for its people beside the memories (`named_people`), which are matched against its words with
//! no wait. What a hook hands stays under the program's limit (`hook_text`): the brain is asked for no more than
//! the room left.

use std::collections::BTreeMap;
use std::io::Write as _;
use std::path::{Component, Path, PathBuf};
use std::sync::LazyLock;
use std::time::Duration;

use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tokio::process::Command;

use super::agent_status::as_written;
use super::behind::{self, Left, Read, session_of};
use super::handed;
use super::hook_text::{self, HookText};
use super::named_people::{self, Heard, Listed, OPENING_CHARS, Told};
use super::pc_news;
use super::session_key::{self, stand};
use super::talk_guard;
use super::tool_brief::{READ_SECONDS, printed, session_name, situation_of, tool_named};
use crate::command_reading::shell::{program_of, split, unquoted};
use crate::door::place_run::read_run;
use crate::door::record::{is_notice, read_at};
use crate::door::talk_times::{self, HookTime};
use crate::lines::token::TOKEN_VARIABLE;
use crate::places::{file_variable, token_or_file};
use crate::supervisor_run::own_rooms::live_place_room;
use policy::door_words::DOOR_WORDS;

/// The line the memories a step calls up are handed under.
pub const HEAD: &str = "Memories this step calls up:";

const READ_BOUND: Duration = Duration::from_secs(READ_SECONDS);

// Names, in milliseconds, another bound for the rules a live talk's prompt waits on.
const RULES_BOUND_VARIABLE: &str = "BMO_RULES_BOUND_MS";

// How often a prompt looks whether the rules read behind are in.
const RULING_LOOK: Duration = Duration::from_millis(20);

/// A read cut by its bound, or failed.
#[derive(Debug)]
pub(super) struct Cut;

/// How long a read nobody waits for may take before it is given up and counted as cut.
pub const BEHIND_SECONDS: u64 = 30;

// The most characters of a step's words the brain is asked by.
const WORDS_CHARS: usize = 4_000;

// The commands of a shell line that only set the ground for the one that does its work.
const PREPARING: [&str; 5] = ["cd", "exec", "export", "set", "source"];

const NOTICE_CONCEPT: &str = "background work finished";

/// The file under the data root a line is added to for each step recall that was cut or failed, taken by the
/// recall watch.
pub const CUT_FILE: &str = "agency/recall-cuts";

/// The file under the data root the same lines are added to with their characters, which nothing removes.
pub const LOST_FILE: &str = "agency/recall-lost";

// Under this much room left, the brain is asked for a whole hook's worth, which waits for the next one.
const LEAST_ROOM: usize = 1_000;

// Beside the opening's entries, what the line breaks and the separator before them may take.
const PEOPLE_BREAKS: usize = 200;

// What the brain's tools say of a run with no brain to read.
const NO_BRAIN: [&str; 3] = ["has no brain", "works for no chat agent", "the call names no agent"];

/// Whether a refused call of `tool` says there is nothing to read, which is no failure: the tool host's for a
/// session that does not hold the tool, and the brain's tool's for a run with no brain.
pub(super) fn nothing_to_ask(said: &str, tool: &str) -> bool {
  said.contains(&format!("Tool {tool} not found")) || NO_BRAIN.iter().any(|words| said.contains(words))
}

static ITEM: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)\bitem #(\d+)").expect("an item pattern"));
static CHECKOUT: LazyLock<Regex> =
  LazyLock::new(|| Regex::new(r"checkout of `([^`\s]+)`").expect("a checkout pattern"));
// A chat line's head (the receiver's docs/messages.md, 「The line grammar」).
static CHAT_LINE: LazyLock<Regex> = LazyLock::new(|| {
  Regex::new(r"(?m)^\[chat:([^\]\s]+)\](?:\[voice\])?\[user:([^\]\s]+)\]").expect("a chat line pattern")
});

// A chat line's whole head, every bracket run up to its words.
static LINE_HEAD: LazyLock<Regex> =
  LazyLock::new(|| Regex::new(r"(?m)^\[chat:[^\]\s]+\](?:\[[^\]\n]*\])*: ?").expect("a line head pattern"));

/// What a step is about, as a subject of the brain.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
pub struct Subject {
  #[serde(rename = "type")]
  pub kind: String,
  pub key: String,
}

// What a session keeps between its steps: what its words named, the words it last asked by and how far its
// record was read for queued words.
#[derive(Debug, Default, Deserialize, Serialize)]
struct Kept {
  subjects: Vec<Subject>,
  words: String,
  record_at: Option<u64>,
  // The session key the words were asked under, empty where their ask failed.
  #[serde(default)]
  words_key: String,
  #[serde(default)]
  ruled: Ruled,
  #[serde(default)]
  told: Told,
}

// The rooms and people whose rules a live talk's session was handed, under the key it held them by.
#[derive(Debug, Default, Deserialize, Serialize)]
struct Ruled {
  key: String,
  subjects: Vec<Subject>,
}

fn kept_file(place: &Path, session: &str) -> PathBuf {
  place.join("step-recall").join(format!("{}.json", session_name(session)))
}

fn kept(file: &Path) -> Kept {
  std::fs::read_to_string(file)
    .ok()
    .and_then(|text| serde_json::from_str(&text).ok())
    .unwrap_or_default()
}

fn add(subjects: &mut Vec<Subject>, kind: &str, key: &str) {
  let subject = Subject {
    kind: kind.to_owned(),
    key: key.to_owned(),
  };

  if !subjects.contains(&subject) {
    subjects.push(subject);
  }
}

// Keeps what the words name, each kind in place of what was kept of it.
fn keep_named(subjects: &mut Vec<Subject>, words: &str) {
  for (kind, pattern, group) in [
    ("item", &*ITEM, 1),
    ("repository", &*CHECKOUT, 1),
    ("room", &*CHAT_LINE, 1),
    ("person", &*CHAT_LINE, 2),
  ] {
    let keys: Vec<&str> = pattern
      .captures_iter(words)
      .filter_map(|found| found.get(group))
      .map(|key| key.as_str())
      .collect();

    if !keys.is_empty() {
      subjects.retain(|subject| subject.kind != kind);

      for key in keys {
        add(subjects, kind, key);
      }
    }
  }
}

fn record_of(payload: &Value) -> Option<&Path> {
  payload.get("transcript_path").and_then(Value::as_str).map(Path::new)
}

// The words queued into the session record since it was last read, none of them a task's notice. A working
// program takes them in with no submit hook, so only its record says they came.
fn queued_words(kept: &mut Kept, payload: &Value) -> Option<String> {
  let mut record = std::fs::File::open(record_of(payload)?).ok()?;
  let length = record.metadata().ok()?.len();
  let Some(from) = kept.record_at else {
    kept.record_at = Some(length);
    return None;
  };
  let bytes = read_at(&mut record, from, length.saturating_sub(from));
  // A line still being written waits for the next read.
  let whole = bytes.iter().rposition(|byte| *byte == b'\n').map_or(0, |end| end + 1);

  kept.record_at = Some(from + whole as u64);

  let words: Vec<String> = bytes[..whole]
    .split(|byte| *byte == b'\n')
    .filter_map(|line| serde_json::from_slice::<Value>(line).ok())
    .filter(|line| line["type"] == "queue-operation" && line["operation"] == "enqueue")
    .filter_map(|line| line["content"].as_str().map(str::to_owned))
    .filter(|content| !is_notice(content))
    .collect();

  (!words.is_empty()).then(|| words.join("\n"))
}

// The words as the brain is handed them: no value shaped as a secret, and no more than the bound.
fn bounded(words: &str) -> String {
  bmo_secret_shapes::redact_shapes(words, "[redacted]", |_| true)
    .text
    .trim()
    .chars()
    .take(WORDS_CHARS)
    .collect()
}

fn keep(file: &Path, kept: &Kept) {
  if let (Some(folder), Ok(text)) = (file.parent(), serde_json::to_string(kept)) {
    let _ = std::fs::create_dir_all(folder);
    let _ = std::fs::write(file, text);
  }
}

// Whether the session's words name a room or a person whose rules it was not handed, each marked as handed.
fn newly_ruled(place: &Path, payload: &Value) -> bool {
  let file = kept_file(place, session_of(payload));
  let mut kept = kept(&file);
  let key = session_key::current(place, session_of(payload));

  if kept.ruled.key != key {
    kept.ruled = Ruled {
      key,
      subjects: Vec::new(),
    };
  }

  let new: Vec<Subject> = kept
    .subjects
    .iter()
    .filter(|subject| matches!(subject.kind.as_str(), "room" | "person"))
    .filter(|subject| !kept.ruled.subjects.contains(subject))
    .cloned()
    .collect();

  if new.is_empty() {
    return false;
  }

  kept.ruled.subjects.extend(new);
  keep(&file, &kept);

  true
}

/// What a session was told by a context that did not arrive is forgotten: the rules it was marked as handed, and
/// the people where the context held them.
pub(super) fn forget_told(place: &Path, session: &str, people: bool) {
  let file = kept_file(place, session);
  let mut kept = kept(&file);

  kept.ruled = Ruled::default();

  if people {
    kept.told = Told::default();
  }

  keep(&file, &kept);
}

/// An ask that was cut or failed: its words are asked again, and the marks it may have left are taken back.
pub(super) fn unanswered(place: &Path, session: &str, hand_key: Option<&str>, key: &str) {
  let file = kept_file(place, session);
  let mut kept = kept(&file);

  kept.words_key.clear();
  keep(&file, &kept);

  if let Some(hand_key) = hand_key {
    handed::missed(place, session, hand_key, key);
  }
}

// Stands while the brain holds back rows of the session for want of room.
fn more_file(place: &Path, session: &str) -> PathBuf {
  place.join("step-recall").join(format!("{}.more", session_name(session)))
}

// The moment of words and what they say: a chat line's without its head, as a message.
fn said_in(words: &str) -> (&'static str, String) {
  let moment = if LINE_HEAD.is_match(words) { "message" } else { "step" };

  (moment, bounded(&LINE_HEAD.replace_all(words, "")))
}

// The brain's ask for a step, its words kept as the last asked under the session's key; none where it has no
// words, or those of the last under the same key with no rows held back. The kept words hold a chat line's head,
// so the same words of another message are asked anew.
fn asked(file: &Path, key: String, mut kept: Kept, words: &str, concepts: Vec<String>) -> Option<Value> {
  let (moment, said) = said_in(words);
  let whole = bounded(words);
  let more = file.with_extension("more");
  let fresh = !said.is_empty() && (whole != kept.words || key != kept.words_key || more.exists());

  if fresh {
    kept.words = whole;
    kept.words_key = key;
    let _ = std::fs::remove_file(more);
  }

  keep(file, &kept);

  fresh.then(|| {
    json!({
      "words": said, "subjects": kept.subjects, "concepts": concepts, "step": true, "moment": moment,
    })
  })
}

/// The brain's ask for a submitted prompt. The items, the checkouts and the chat lines' rooms and senders it
/// names are kept for the session, each kind in place of what was kept of it; where no repository is named or
/// kept, `origin`, the working directory's, is taken. The record as it stands is marked read.
pub fn asked_at_prompt(place: &Path, payload: &Value, origin: Option<&str>) -> Option<Value> {
  let prompt = payload.get("prompt").and_then(Value::as_str)?;
  let file = kept_file(place, session_of(payload));
  let mut kept = kept(&file);

  keep_named(&mut kept.subjects, prompt);

  // A live talk's own room, which its opening words do not name.
  if let Some(room) = place.file_name().and_then(|name| name.to_str()).and_then(live_place_room)
    && !kept.subjects.iter().any(|subject| subject.kind == "room")
  {
    add(&mut kept.subjects, "room", room);
  }

  if let Some(origin) = origin
    && !kept.subjects.iter().any(|subject| subject.kind == "repository")
  {
    add(&mut kept.subjects, "repository", origin);
  }

  kept.record_at = record_of(payload)
    .and_then(|record| std::fs::metadata(record).ok())
    .map(|record| record.len());

  let concepts = is_notice(prompt).then(|| NOTICE_CONCEPT.to_owned());

  asked(
    &file,
    session_key::current(place, session_of(payload)),
    kept,
    prompt,
    concepts.into_iter().collect(),
  )
}

// The program and the first word it is given, of the first command of a shell line that does its work.
fn command_words(line: &str) -> Option<String> {
  split(line)
    .commands
    .iter()
    .filter_map(|command| program_of(&command.words))
    .find(|run| !PREPARING.contains(&run.program.as_str()))
    .map(|run| {
      std::iter::once(run.program.clone())
        .chain(run.args.iter().map(|arg| unquoted(arg)).filter(|arg| !arg.starts_with('-')))
        .take(2)
        .collect::<Vec<_>>()
        .join(" ")
    })
}

// The top two folders of a file under the working directory, or the two nearest one outside it.
fn folders_of(path: &str, cwd: Option<&str>) -> Option<String> {
  let folder = Path::new(path).parent()?;
  let inside = cwd.and_then(|cwd| folder.strip_prefix(cwd).ok());
  let names: Vec<&str> = inside
    .unwrap_or(folder)
    .components()
    .filter_map(|part| match part {
      Component::Normal(name) => name.to_str(),
      _ => None,
    })
    .collect();
  let skipped = if inside.is_some() { 0 } else { names.len().saturating_sub(2) };
  let folders = names.into_iter().skip(skipped).take(2).collect::<Vec<_>>().join(" ");

  (!folders.is_empty()).then_some(folders)
}

// The first line of a failed call's error that says more than the status it exited with.
fn error_line(error: &str) -> Option<&str> {
  let mut lines = error.lines().map(str::trim).filter(|line| !line.is_empty());
  let first = lines.next()?;

  if first.starts_with("Exit code ") {
    Some(lines.next().unwrap_or(first))
  } else {
    Some(first)
  }
}

// Whether a line among the words is a part said in a live talk, as its head says.
fn said_live(words: &str) -> bool {
  LINE_HEAD.find_iter(words).any(|head| head.as_str().contains("[live]"))
}

// Adds what of the people kept in the place is due to the session, against the chat lines among `words`, marked
// as told only where it fits; nothing where they were read for another room than its words are in now.
fn people_due(place: &Path, payload: &Value, words: Option<&str>, context: &mut HookText) {
  let session = session_of(payload);
  let Some(listed) = Listed::read(place, session) else {
    return;
  };
  let file = kept_file(place, session_of(payload));
  let mut kept = kept(&file);

  if Heard::of(&kept.subjects).as_ref() != Some(&listed.heard) {
    return;
  }

  let key = session_key::current(place, session);

  kept.told.under(key);

  // Names are matched in what chat lines say alone, never in what a send carries beside them.
  let said: Vec<_> = words
    .into_iter()
    .flat_map(str::lines)
    .filter(|line| LINE_HEAD.is_match(line))
    .map(|line| LINE_HEAD.replace(line, ""))
    .collect();
  let due = listed.hand(&mut kept.told, Some(&said.join("\n")));

  if due.is_none_or(|due| context.push_people(due).is_ok()) {
    keep(&file, &kept);
  }
}

/// The brain's ask after a tool call: the words queued into the session record since it was last read, with what
/// they name; where none came, the tool and its short input values, a shell command's first two words, a file's
/// folders and a failure's first line, about what the session's words named. None for a subagent's call, whose
/// context is its own, or for an interrupted one.
pub fn asked_after_call(place: &Path, payload: &Value) -> Option<Value> {
  after_call_asks(place, payload).0
}

// The ask after a call, and the queued words where the call's step is theirs.
fn after_call_asks(place: &Path, payload: &Value) -> (Option<Value>, Option<String>) {
  if payload.get("agent_id").is_some() || payload.get("is_interrupt").and_then(Value::as_bool) == Some(true)
  {
    return (None, None);
  }

  let file = kept_file(place, session_of(payload));
  let key = session_key::current(place, session_of(payload));
  let mut kept = kept(&file);

  if let Some(queued) = queued_words(&mut kept, payload) {
    keep_named(&mut kept.subjects, &queued);

    return (asked(&file, key, kept, &queued, Vec::new()), Some(queued));
  }

  (asked_by_call(&file, key, kept, payload), None)
}

// The ask by the call itself.
fn asked_by_call(file: &Path, key: String, kept: Kept, payload: &Value) -> Option<Value> {
  let tool =
    tool_named(payload).or_else(|| payload.get("tool_name").and_then(Value::as_str).map(str::to_owned))?;
  let mut payload = payload.clone();

  if let Some(command) = payload.pointer_mut("/tool_input/command")
    && let Some(written) = command.as_str().map(|line| as_written(line).trim_start().to_owned())
  {
    *command = Value::from(written);
  }

  let text = |pointer: &str| payload.pointer(pointer).and_then(Value::as_str);
  let command = text("/tool_input/command").and_then(command_words);
  let folders = ["/tool_input/file_path", "/tool_input/path", "/tool_input/notebook_path"]
    .into_iter()
    .find_map(text)
    .and_then(|path| folders_of(path, text("/cwd")));
  let mut words = vec![situation_of(&tool, &payload)];

  words.extend(command.clone());
  words.extend(folders);
  words.extend(text("/error").and_then(error_line).map(str::to_owned));

  asked(file, key, kept, &words.join(" "), command.into_iter().collect())
}

/// The memories a `bmo/brain_recall` answer hands, under their line; none where its block is empty or it reads as
/// no such answer.
pub fn memories_in(printed: &str) -> Option<String> {
  let answer = serde_json::from_str::<Value>(printed).ok()?;
  let block = answer.get("block")?.as_str()?.trim();

  (!block.is_empty()).then(|| format!("{HEAD}\n{block}"))
}

// The repository the working directory's origin names: the last part of its address.
async fn origin_of(cwd: &str) -> Option<String> {
  let address = printed(Command::new("git").args(["-C", cwd, "remote", "get-url", "origin"])).await?;
  let name = address.trim().trim_end_matches('/').rsplit(['/', ':']).next()?.trim_end_matches(".git");

  (!name.is_empty()).then(|| name.to_owned())
}

// The tool host answers a call under the program's session token alone.
pub(super) fn holds_token(env: &BTreeMap<String, String>) -> bool {
  token_or_file(env.get(TOKEN_VARIABLE).cloned(), env.get(&file_variable(TOKEN_VARIABLE)).cloned())
    .is_some()
}

// Leaves the time, the cause and a size alone, never the words asked by or what `bmo` printed.
pub(super) fn left_cut(env: &BTreeMap<String, String>, cause: &str, chars: usize) {
  let now = crate::now_ms();

  append_line(env, CUT_FILE, &format!("{now} {cause}\n"));
  append_line(env, LOST_FILE, &format!("{now} {cause} {chars}\n"));
}

// A line added to a file under the data root the environment names.
pub(super) fn append_line(env: &BTreeMap<String, String>, name: &str, line: &str) {
  let Ok(root) = super::data_root_in(|name| env.get(name).map(std::ffi::OsString::from)) else {
    return;
  };
  let file = root.join(name);

  if let Some(folder) = file.parent() {
    let _ = std::fs::create_dir_all(folder);
  }

  if let Ok(mut kept) = std::fs::OpenOptions::new().create(true).append(true).open(file) {
    let _ = kept.write_all(line.as_bytes());
  }
}

/// What a `bmo/brain_recall` answer gave.
#[derive(Debug, Default)]
pub(super) struct Recalled {
  memories: Option<String>,
  people: Option<Listed>,
  more: bool,
  // The names of the asks the brain recorded taking back.
  returned: Vec<String>,
}

/// The memories of an answer; its people, and whether it held rows back, are kept in the place for the session.
pub(super) fn taken(place: &Path, session: &str, read: Recalled) -> Option<String> {
  if let Some(listed) = read.people {
    listed.keep(place, session);
  }

  handed::returned(place, session, &read.returned);

  if read.more {
    let file = more_file(place, session);
    let written = file
      .parent()
      .map_or(Ok(()), std::fs::create_dir_all)
      .and_then(|()| std::fs::write(&file, ""));

    if let Err(why) = written {
      eprintln!("agent-status: {}: {why}", file.display());
    }
  }

  read.memories
}

// The brain is asked in the hook's own environment, its `bmo` and its token among it. An ask cut by its bound or
// failed is counted and answered as an error; a session with nothing to ask holds no memories.
pub(super) async fn recalled(
  ask: Value,
  env: &BTreeMap<String, String>,
  bound: Duration,
) -> Result<Recalled, Cut> {
  let mut call = Command::new("bmo");

  call
    .args(["use", "bmo/brain_recall", "--json", &ask.to_string()])
    .env_clear()
    .envs(env)
    .kill_on_drop(true);

  let cause = match tokio::time::timeout(bound, call.output()).await {
    Err(_) => "timeout".to_owned(),
    Ok(Err(_)) => "unrun".to_owned(),
    Ok(Ok(output)) if output.status.success() => {
      let printed = String::from_utf8_lossy(&output.stdout);
      let answer = serde_json::from_str::<Value>(&printed).ok();

      let recorded = answer.as_ref().is_some_and(|answer| answer["recorded"] == true);
      let returned = if recorded { Vec::<String>::deserialize(&ask["unreached"]).ok() } else { None };

      return Ok(Recalled {
        memories: memories_in(&printed),
        returned: returned.unwrap_or_default(),
        more: answer.as_ref().is_some_and(|answer| answer["more"] == true),
        people: answer.and_then(|answer| Listed::of(&ask, &answer)),
      });
    }
    Ok(Ok(output)) => {
      let said = String::from_utf8_lossy(&output.stderr);

      if nothing_to_ask(&said, "bmo/brain_recall") {
        return Ok(Recalled::default());
      }

      output.status.to_string()
    }
  };

  left_cut(env, &cause, 0);

  Err(Cut)
}

// Bounds an ask's block to what `room` units of a hook's context hold under the memories' line, names the
// answer afresh and hands back the names of the answers that did not arrive.
fn bound(ask: &mut Value, room: usize, place: &Path, session: &str) {
  let room = if room < LEAST_ROOM { hook_text::limit() } else { room };

  ask["max_chars"] = json!(room - hook_text::units(HEAD) - 1);
  ask["hand_key"] = json!(uuid::Uuid::new_v4().to_string());

  let unreached = handed::unreached(place, session);

  if !unreached.is_empty() {
    ask["unreached"] = json!(unreached);
  }
}

// Keeps room for the opening's people from every row but a named room's rules.
fn spare_for_people(ask: &mut Value) {
  if ask["max_chars"].as_u64().is_some_and(|max| max > people_room() as u64) {
    ask["spare_chars"] = json!(people_room());
  }
}

/// The name an ask gives its answer.
pub(super) fn hand_key_of(ask: &Value) -> Option<String> {
  ask["hand_key"].as_str().map(str::to_owned)
}

// What a hook keeps free for the people handed at the opening.
fn people_room() -> usize {
  OPENING_CHARS + hook_text::units(named_people::HEAD) + PEOPLE_BREAKS
}

// Waits for the ask and hands its memories to the hook, or leaves them for the next one where they do not fit.
async fn wait_for(
  place: &Path,
  session: &str,
  ask: Value,
  env: &BTreeMap<String, String>,
  bound: Duration,
  context: &mut HookText,
) -> Result<(), Cut> {
  let key = session_key::current(place, session);
  let hand_key = hand_key_of(&ask);
  let Ok(read) = recalled(ask, env, bound).await else {
    unanswered(place, session, hand_key.as_deref(), &key);

    return Err(Cut);
  };

  if let Some(memories) = taken(place, session, read)
    && let Err(text) = context.push_memories(memories, hand_key.clone())
  {
    let left = Left {
      key: Some(key),
      hand_key,
      text,
      brief: None,
      news: false,
    };

    behind::say_unleft(behind::leave(place, session, &left));
  }

  Ok(())
}

fn ask_at_prompt(place: &Path, payload: &Value, origin: Option<&str>) -> Option<Value> {
  let ask = asked_at_prompt(place, payload, origin)?;

  stand(place, payload);

  Some(ask)
}

async fn origin_at(payload: &Value) -> Option<String> {
  match payload.get("cwd").and_then(Value::as_str) {
    Some(cwd) => origin_of(cwd).await,
    None => None,
  }
}

// The ask for the rules of who the session is first told of, read behind: not a step's ask, so they come with it.
fn ask_rules_behind(ask: &mut Value, place: &Path, session: &str) {
  ask["step"] = Value::Bool(false);
  bound(ask, hook_text::limit(), place, session);
  spare_for_people(ask);
}

// Whether the prompt is a talk's opening instruction, which no message of the room stands behind.
fn opens_talk(place: &Path, prompt: &str) -> bool {
  let last = prompt.lines().rev().find(|line| !line.trim().is_empty());

  last.is_some_and(|line| talk_guard::said(line).starts_with(&DOOR_WORDS.talk_guard.opening))
    && read_run(place)
      .filter(|run| !run.person)
      .and_then(|run| run.env)
      .is_some_and(|env| env.get("BMO_RUN_MESSAGES").is_none_or(String::is_empty))
}

/// How long a live talk's prompt waits on rules at most, and past which their read is late.
pub(super) fn rules_bound(env: &BTreeMap<String, String>) -> Duration {
  let named = env.get(RULES_BOUND_VARIABLE).and_then(|millis| millis.parse().ok());

  named.map_or(READ_BOUND, Duration::from_millis)
}

// Waits out what is left of `bound` of a rules' read begun behind; the milliseconds waited, none where no read
// was under way.
async fn rules_behind(place: &Path, session: &str, bound: Duration) -> Option<i64> {
  let mark = behind::ruling_file(place, session);
  let under_way = || {
    std::fs::metadata(&mark)
      .and_then(|mark| mark.modified())
      .is_ok_and(|since| since.elapsed().unwrap_or_default() < bound)
  };

  if !under_way() {
    return None;
  }

  let began = crate::now_ms();

  while under_way() {
    tokio::time::sleep(RULING_LOOK).await;
  }

  Some(crate::now_ms() - began)
}

/// Asks, while a live talk's new program starts, what the hook of its first prompt `payload` would ask, so the
/// hook finds the read under way or done and does not ask the same again. `env` is the program's own.
pub async fn ahead(place: &Path, payload: &Value, env: BTreeMap<String, String>) {
  if !holds_token(&env) {
    return;
  }

  let origin = origin_at(payload).await;
  let Some(mut ask) = ask_at_prompt(place, payload, origin.as_deref()) else { return };
  let session = session_of(payload).to_owned();

  ask["people"] = Value::Bool(true);

  let read = if newly_ruled(place, payload) {
    ask_rules_behind(&mut ask, place, &session);
    behind::ruling_started(place, &session);
    Read::Rules(ask)
  } else {
    bound(&mut ask, hook_text::limit(), place, &session);
    Read::Recall(ask)
  };
  let place = place.to_path_buf();

  tokio::spawn(async move { behind::done(&place, &session, read, &env).await });
}

/// The memories a submitted prompt calls up, under their line. In a live talk's place, `behind` naming the
/// binary its reads go on in, the prompt waits only for the rules of a room or a person the session is first
/// told of, the talk's opening prompt not even for those, and is handed beside them what earlier reads left. There,
/// and for a line said in a live talk, what is due of its people is handed too. `printed` is the context the hook
/// already adds.
pub async fn at_prompt(
  place: &Path,
  payload: &Value,
  env: &BTreeMap<String, String>,
  behind: Option<&Path>,
  printed: &str,
) -> Option<String> {
  let began = crate::now_ms();
  let mut context = HookText::after(hook_text::units(printed));
  let session = session_of(payload);

  handed::check(place, env, payload, true);

  if payload.get("agent_id").is_none() {
    pc_news::went_on(place, session);
  }

  if holds_token(env) {
    let prompt = payload.get("prompt").and_then(Value::as_str);
    let live = behind.is_some() || prompt.is_some_and(said_live);
    let opening = behind.is_some() && prompt.is_some_and(|prompt| opens_talk(place, prompt));
    let origin = origin_at(payload).await;
    let git_ms = crate::now_ms() - began;
    let rules_bound = rules_bound(env);
    // Waited out before the ask, so rules a failed read left unread are asked for by this prompt.
    let mut recall_ms = match behind {
      Some(_) if !opening => rules_behind(place, session, rules_bound).await,
      _ => None,
    };

    if let Some(mut ask) = ask_at_prompt(place, payload, origin.as_deref()) {
      if live {
        ask["people"] = Value::Bool(true);
      }

      match behind {
        None => {
          bound(&mut ask, context.room(), place, session);

          let _ = wait_for(place, session, ask, env, READ_BOUND, &mut context).await;
        }
        Some(binary) if opening && newly_ruled(place, payload) => {
          ask_rules_behind(&mut ask, place, session);
          behind::spawn(binary, place, env, session, Read::Rules(ask));
        }
        Some(binary) if newly_ruled(place, payload) => {
          // Not a step's ask, so the rules of who is new come with it.
          ask["step"] = Value::Bool(false);

          let asked_at = crate::now_ms();
          // One bound for the prompt: what the read behind took of it is not waited again.
          let spent = Duration::from_millis(u64::try_from(recall_ms.unwrap_or(0)).unwrap_or(0));
          let left = rules_bound.saturating_sub(spent);
          let mut waited = ask.clone();

          bound(&mut waited, context.room(), place, session);
          spare_for_people(&mut waited);

          // Left to be read behind, so a slow brain holds one prompt and not every one.
          if wait_for(place, session, waited, env, left, &mut context).await.is_err() {
            bound(&mut ask, hook_text::limit(), place, session);
            behind::spawn(binary, place, env, session, Read::Recall(ask));
          }

          recall_ms = Some(recall_ms.unwrap_or(0) + crate::now_ms() - asked_at);
        }
        Some(binary) => {
          bound(&mut ask, hook_text::limit(), place, session);
          behind::spawn(binary, place, env, session, Read::Recall(ask));
        }
      }
    }

    behind::collect(place, payload, &mut context);

    if live {
      people_due(place, payload, prompt, &mut context);
    }

    if behind.is_some() {
      let time = HookTime {
        git_ms: Some(git_ms),
        recall_ms,
        ..HookTime::new(talk_times::SUBMIT, began)
      };

      talk_times::note(place, &time);
    }
  } else {
    behind::collect(place, payload, &mut context);
  }

  behind::collect_later(place, payload, &mut context);

  noted(place, payload, printed, context)
}

// The hook's context, left to be looked for in the record.
fn noted(place: &Path, payload: &Value, printed: &str, context: HookText) -> Option<String> {
  let marks = context.marks().clone();
  let text = context.text()?;

  handed::note(place, payload, printed, &text, &marks);

  Some(text)
}

/// What the start after a compaction hands behind `printed`: the rules and memories of the room, the people and
/// the words the session last stood on, its context holding none of them now. In a live talk's place, `live`,
/// they are asked as a room newly heard is, with the people.
pub async fn at_compaction(
  place: &Path,
  payload: &Value,
  env: &BTreeMap<String, String>,
  live: bool,
  printed: &str,
) -> Option<String> {
  if !holds_token(env) {
    return None;
  }

  let session = session_of(payload);

  handed::check(place, env, payload, true);

  let file = kept_file(place, session);
  let mut before = kept(&file);

  if let Some(room) = place.file_name().and_then(|name| name.to_str()).and_then(live_place_room)
    && !before.subjects.iter().any(|subject| subject.kind == "room")
  {
    add(&mut before.subjects, "room", room);
    keep(&file, &before);
  }

  if before.words.is_empty() && before.subjects.is_empty() {
    return None;
  }

  let (moment, said) = said_in(&before.words);
  let mut ask = json!({
    "words": said, "subjects": before.subjects, "concepts": [], "step": !live, "moment": moment,
  });
  let mut context = HookText::after(hook_text::units(printed));
  let key = session_key::current(place, session);

  bound(&mut ask, context.room(), place, session);

  if live {
    ask["people"] = Value::Bool(true);
    spare_for_people(&mut ask);
  }

  if wait_for(place, session, ask, env, READ_BOUND, &mut context).await.is_ok() {
    let mut after = kept(&file);

    after.words_key.clone_from(&key);

    if live {
      after.ruled = Ruled {
        key,
        subjects: after
          .subjects
          .iter()
          .filter(|subject| matches!(subject.kind.as_str(), "room" | "person"))
          .cloned()
          .collect(),
      };
    }

    keep(&file, &after);
  }

  if live {
    people_due(place, payload, None, &mut context);
  }

  noted(place, payload, printed, context)
}

/// The hook's JSON answer after a tool call, holding the screen news of a watched PC, the memories the call calls up and what of earlier pieces
/// still fits; in a live talk's place, this call's are read behind it.
pub async fn after_call(
  place: &Path,
  payload: &Value,
  env: &BTreeMap<String, String>,
  behind: Option<&Path>,
  ended: Option<String>,
) -> Option<String> {
  if payload.get("is_interrupt").and_then(Value::as_bool) == Some(true) {
    return None;
  }

  let mut context = HookText::default();

  // The news goes ahead of everything, and a subagent's watching is not the session's.
  if payload.get("agent_id").is_none() {
    pc_news::after_call(place, payload, env, behind, &mut context).await;
  }

  // What ended the session's command goes before the memories, which take the room it leaves.
  if let Some(ended) = ended {
    let _ = context.push(ended);
  }

  // A subagent is handed what was left for it alone, and asks the brain nothing.
  if payload.get("agent_id").is_some() {
    behind::collect(place, payload, &mut context);
    behind::collect_later(place, payload, &mut context);

    return context.text().map(|text| answered_after(payload, &text));
  }

  handed::check(place, env, payload, false);

  if holds_token(env) {
    let (ask, queued) = after_call_asks(place, payload);
    let live = behind.is_some() || queued.as_deref().is_some_and(said_live);
    let session = session_of(payload);

    if let Some(mut ask) = ask {
      stand(place, payload);

      if live && queued.is_some() {
        ask["people"] = Value::Bool(true);
      }

      match behind {
        None => {
          bound(&mut ask, context.room(), place, session);

          let _ = wait_for(place, session, ask, env, READ_BOUND, &mut context).await;
        }
        Some(binary) => {
          bound(&mut ask, hook_text::limit(), place, session);
          behind::spawn(binary, place, env, session, Read::Recall(ask));
        }
      }
    }

    behind::collect(place, payload, &mut context);

    if live {
      people_due(place, payload, queued.as_deref(), &mut context);
    }
  } else {
    behind::collect(place, payload, &mut context);
  }

  behind::collect_later(place, payload, &mut context);

  noted(place, payload, "", context).map(|text| answered_after(payload, &text))
}

fn answered_after(payload: &Value, context: &str) -> String {
  let event = payload.get("hook_event_name").and_then(Value::as_str).unwrap_or("PostToolUse");

  json!({ "hookSpecificOutput": { "hookEventName": event, "additionalContext": context } }).to_string()
}
