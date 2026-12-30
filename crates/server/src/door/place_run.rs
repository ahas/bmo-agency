//! What an agent's place holds of the sends put into its resident program (docs/agent-control.md,
//! 「What a resident send reads」, 「Runs and sessions in one pane」). The program writes into it through
//! the status-line command and the hooks its settings name — one line per call in `status.jsonl` and
//! `hooks.jsonl` — and the door writes one thing, the run it is putting in, in `run.json`, with marks
//! beside it while it is handing that run a word (`handed`) and while a word it typed is not yet in the
//! program's record (`pushing`), so the line at the foot of the program's screen can say what is going on,
//! a hook can tell the bot's send from a person's and no end closes a run a word is still on its way to.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::Duration;

use policy::background_work::BACKGROUND_WORK;
use policy::resident_run::RESIDENT_RUN;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::door::record_secrets::{Readings, Tally};
use crate::lines::place::{FAILURE_KIND, PLACE_VARIABLE, Place, is_run_variable};
use crate::run_groups::StandingRun;
use crate::verbs::agent_status::as_written;

pub fn run_file(place: &Path) -> PathBuf {
  place.join("run.json")
}

pub fn handed_file(place: &Path) -> PathBuf {
  place.join("handed")
}

pub fn pushing_file(place: &Path) -> PathBuf {
  place.join("pushing")
}

pub fn pushed_file(place: &Path) -> PathBuf {
  place.join("pushed.json")
}

/// The run standing in the place: the one the bot put in last, or a person's send, which has no name of
/// the bot's.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlaceRun {
  pub name: Option<String>,
  pub title: Option<String>,
  pub person: bool,
  pub started_at: i64,
  pub ended_at: Option<i64>,
  /// The run's own variables, which a program standing across many runs cannot carry in its own
  /// environment.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub env: Option<BTreeMap<String, String>>,
}

pub fn read_run(place: &Path) -> Option<PlaceRun> {
  serde_json::from_slice(&std::fs::read(run_file(place)).ok()?).ok()
}

/// Whether the place's run is still the one a standing run stands in, the bot's and not ended.
pub fn goes_on(standing: &StandingRun) -> bool {
  read_run(Path::new(&standing.place))
    .is_some_and(|run| !run.person && run.ended_at.is_none() && run.started_at == standing.began_at)
}

fn write_run(place: &Path, run: &PlaceRun) -> std::io::Result<()> {
  std::fs::create_dir_all(place)?;

  let mut temporary = run_file(place).into_os_string();

  temporary.push(format!(".{}", std::process::id()));

  let mut bytes = serde_json::to_vec(run).map_err(std::io::Error::other)?;

  bytes.push(b'\n');
  std::fs::write(&temporary, bytes)?;
  std::fs::rename(&temporary, run_file(place))
}

/// The bot names the run it is about to put in before it puts it in, so the prompt the program takes is
/// already the bot's by the time its hook asks whose it is.
pub fn begin_run(
  place: &Path,
  name: &str,
  title: &str,
  at: i64,
  env: BTreeMap<String, String>,
) -> std::io::Result<()> {
  push_run(place, false);
  write_run(
    place,
    &PlaceRun {
      name: Some(name.to_owned()),
      title: Some(title.to_owned()),
      person: false,
      started_at: at,
      ended_at: None,
      env: Some(env),
    },
  )
}

/// The bot closes its run once it has read the send's end — the only close an interrupted send gets,
/// since an Escape fires no hook.
pub fn end_run(place: &Path, at: i64) -> std::io::Result<()> {
  push_run(place, false);

  match read_run(place) {
    Some(run) if run.ended_at.is_none() => write_run(
      place,
      &PlaceRun {
        ended_at: Some(at),
        ..run
      },
    ),
    _ => Ok(()),
  }
}

/// The bot marks its run as handed a word just before typing it into the program, and takes the mark
/// back where it does not type it after all: the word can land after the send's end has closed the
/// run, and its submit is the bot's all the same. The next submit takes the mark away; a person's send
/// is never marked. The mark is a file of its own, so the bot never writes the run while a hook may be
/// writing its end.
pub fn hand_run(place: &Path, handing: bool) {
  mark_bot_run(place, &handed_file(place), handing);
}

/// The bot marks its run as pushing a word from before the keys go until the program's record holds it: the
/// program can run the send's end hook before it has written the word down, and that end closes no run while
/// the mark is fresh.
pub fn push_run(place: &Path, pushing: bool) {
  mark_bot_run(place, &pushing_file(place), pushing);
}

/// The room messages the words pushed into a run carry, in the order they went in, under the run's name.
#[derive(Default, Serialize, Deserialize)]
struct Pushed {
  run: String,
  messages: Vec<i64>,
}

/// The bot notes the numbers of the room messages a word it is about to type into its run carries, in a file of
/// its own so it never writes the run while a hook may be writing its end. A note under another run's name
/// starts over, and a number already noted is not noted twice.
pub fn note_pushed(place: &Path, run: &str, messages: &[i64]) -> std::io::Result<()> {
  if messages.is_empty() {
    return Ok(());
  }

  let mut pushed = read_pushed(place).filter(|pushed| pushed.run == run).unwrap_or_default();

  pushed.run = run.to_owned();

  for message in messages {
    if !pushed.messages.contains(message) {
      pushed.messages.push(*message);
    }
  }

  std::fs::create_dir_all(place)?;

  let mut temporary = pushed_file(place).into_os_string();

  temporary.push(format!(".{}", std::process::id()));

  let mut bytes = serde_json::to_vec(&pushed).map_err(std::io::Error::other)?;

  bytes.push(b'\n');
  std::fs::write(&temporary, bytes)?;
  std::fs::rename(&temporary, pushed_file(place))
}

/// The numbers of the room messages pushed into the named run, in the order they went in; none where the note
/// stands under another run's name or the place has none.
pub fn pushed_messages(place: &Path, run: &str) -> Vec<i64> {
  read_pushed(place)
    .filter(|pushed| pushed.run == run)
    .map(|pushed| pushed.messages)
    .unwrap_or_default()
}

fn read_pushed(place: &Path) -> Option<Pushed> {
  serde_json::from_slice(&std::fs::read(pushed_file(place)).ok()?).ok()
}

/// Whether a word typed into the bot's run is still on its way into the record at a moment. A mark older
/// than the wait it covers is one its door never took back, and holds nothing open.
pub fn push_pending(place: &Path, at: i64) -> bool {
  std::fs::read_to_string(pushing_file(place))
    .ok()
    .and_then(|marked| marked.trim().parse::<i64>().ok())
    .is_some_and(|marked| at - marked < RESIDENT_RUN.submit_ms as i64)
}

// A mark beside the run, stamped with the moment it was made; a person's send is never marked. The mark is
// replaced whole, so a hook reading it beside the write finds the old stamp or the new one.
fn mark_bot_run(place: &Path, mark: &Path, marked: bool) {
  if !marked {
    let _ = std::fs::remove_file(mark);

    return;
  }

  if read_run(place).is_none_or(|run| run.person) {
    return;
  }

  let mut temporary = mark.as_os_str().to_owned();

  temporary.push(format!(".{}", std::process::id()));

  if std::fs::write(&temporary, format!("{}\n", crate::now_ms())).is_ok() {
    let _ = std::fs::rename(&temporary, mark);
  }
}

/// How far out of their stamps' order two of a place's lines can land: each is stamped as its call arrives
/// and appended at once, so only calls arriving together cross, by moments, never by this much.
pub const CROSSED_MS: i64 = 60_000;

/// A stamped line of a place's record.
trait Stamped {
  fn at(&self) -> i64;
}

/// A place's record read back from its end, newest line first, one line at a time: the records only
/// grow, and a reader takes only as many lines as it asks for. A line that does not parse is passed over,
/// and a file that cannot be read has none.
fn records_back<T: for<'de> Deserialize<'de>>(path: &Path) -> impl Iterator<Item = T> {
  std::fs::File::open(path)
    .ok()
    .map(rev_lines::RawRevLines::new)
    .into_iter()
    .flatten()
    .map_while(Result::ok)
    .filter_map(|line| serde_json::from_slice(&line).ok())
}

/// A place's records stamped at or after `since`, oldest first, read back from the end no further than
/// a crossing's while before it.
fn records_since<T: for<'de> Deserialize<'de> + Stamped>(path: &Path, since: i64) -> Vec<T> {
  let mut records: Vec<T> = records_back(path)
    .take_while(|record: &T| record.at() >= since.saturating_sub(CROSSED_MS))
    .filter(|record| record.at() >= since)
    .collect();

  records.reverse();
  records
}

/// The newest status reading of the place stamped at or before `at`.
pub fn status_at(place: &Path, at: i64) -> Option<StatusRecord> {
  records_back(&status_file(place)).find(|record: &StatusRecord| record.at <= at)
}

/// The newest status reading of the session named, or of any, stamped at or after `since`.
pub fn status_newest_since(place: &Path, since: i64, session: Option<&str>) -> Option<StatusRecord> {
  records_back(&status_file(place))
    .take_while(|record: &StatusRecord| record.at >= since.saturating_sub(CROSSED_MS))
    .find(|record| record.at >= since && record.of_session(session))
}

/// The login of the program that made a status reading, as its own environment named it: the
/// configuration home it reads its login from, and a fingerprint of the token it was handed instead; and,
/// for a program on a node whose reading came over that node's home bridge, the node, whose login alone the
/// reading may count to.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProgramLogin {
  pub config_dir: String,
  pub token: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub node: Option<String>,
  /// The id of the account the program was started on, none where its environment names none.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub account: Option<String>,
}

/// One call the program made to its status-line command.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct StatusRecord {
  pub at: i64,
  #[serde(default)]
  pub payload: Value,
  #[serde(default)]
  pub login: Option<ProgramLogin>,
}

/// One call of the program's hooks: a send's `stop`, the `failure` a failed request ended a send with, a
/// prompt's `submit`, a session's `start`, and a `held` stop the hook answered with a block, on which the
/// program went on in the same send.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct HookRecord {
  pub at: i64,
  pub kind: String,
  #[serde(default)]
  pub payload: Value,
}

/// Whether a hook call of this kind ends a send.
pub fn ends_send(kind: &str) -> bool {
  kind == "stop" || kind == FAILURE_KIND
}

impl Stamped for StatusRecord {
  fn at(&self) -> i64 {
    self.at
  }
}

impl Stamped for HookRecord {
  fn at(&self) -> i64 {
    self.at
  }
}

pub fn status_file(place: &Path) -> PathBuf {
  place.join("status.jsonl")
}

/// The status readings stamped at or after `since`, oldest first.
pub fn read_status(place: &Path, since: i64) -> Vec<StatusRecord> {
  records_since(&status_file(place), since)
}

pub fn hooks_file(place: &Path) -> PathBuf {
  place.join("hooks.jsonl")
}

/// The hook calls stamped at or after `since`, oldest first.
pub fn read_hooks(place: &Path, since: i64) -> Vec<HookRecord> {
  records_since(&hooks_file(place), since)
}

/// What the place's two records hold of a conversation taken out of them, where the conversation is taken:
/// every line of the session named, or every line where none is named. Each call the program made carries
/// its prompt, its answer or its session's title, and the session it was made in; where a session is named,
/// a line naming none, or one that does not read, stays. A program appending as the lines are taken out
/// appends after them.
pub fn forget_records(place: &Path, session: Option<&str>) -> std::io::Result<()> {
  for path in [status_file(place), hooks_file(place)] {
    let removed = match session {
      None => std::fs::OpenOptions::new().write(true).open(&path).and_then(|file| file.set_len(0)),
      Some(session) => forget_session(&path, session),
    };

    removed
      .or_else(|error| if error.kind() == std::io::ErrorKind::NotFound { Ok(()) } else { Err(error) })?;
  }

  Ok(())
}

// One record rewritten without the lines of a session, read a line at a time, since an agent's records grow
// large; left as it is where it holds none.
fn forget_session(path: &Path, session: &str) -> std::io::Result<()> {
  use std::io::{BufRead as _, Write as _};

  let of_session = |line: &str| {
    serde_json::from_str::<Value>(line)
      .ok()
      .is_some_and(|record| record.pointer("/payload/session_id").and_then(Value::as_str) == Some(session))
  };
  let reader = std::io::BufReader::new(std::fs::File::open(path)?);
  let mut temporary = path.as_os_str().to_owned();

  temporary.push(format!(".{}", std::process::id()));

  let temporary = PathBuf::from(temporary);
  let written = (|| {
    let mut kept = std::io::BufWriter::new(std::fs::File::create(&temporary)?);
    let mut dropped = false;

    for line in reader.lines() {
      let line = line?;

      if of_session(&line) {
        dropped = true;
      } else {
        writeln!(kept, "{line}")?;
      }
    }

    kept.flush()?;

    Ok::<bool, std::io::Error>(dropped)
  })();

  match written {
    Ok(true) => std::fs::rename(&temporary, path),
    Ok(false) => std::fs::remove_file(&temporary),
    Err(error) => {
      let _ = std::fs::remove_file(&temporary);

      Err(error)
    }
  }
}

/// A line appended to one of the place's records, every secret in its strings written as `[redacted]` by the
/// process's readings (docs/agent-control.md, 「A record holds no secret」).
pub fn append(path: &Path, record: &Value) -> std::io::Result<()> {
  append_read(path, record, crate::door::record_secrets::process())
}

/// A line appended to one of the place's records, read through `readings` first.
pub fn append_read(path: &Path, record: &Value, readings: &Readings) -> std::io::Result<()> {
  use std::io::Write as _;

  let mut record = record.clone();

  readings.value(&mut record);

  let mut file = std::fs::OpenOptions::new().create(true).append(true).open(path)?;

  file.write_all(format!("{record}\n").as_bytes())
}

/// The place's records that a line is appended to, each read through the readings as it is written.
pub fn record_files(place: &Path) -> [PathBuf; 3] {
  [status_file(place), hooks_file(place), background_file(place)]
}

/// One record written before read through `readings`, a line at a time since an agent's records grow large,
/// and rewritten where a line changed; a line that did not change is kept byte for byte, and a record holding
/// none is left as it is. A line appended while the record is read is read on and written too, and one
/// appended to the old record once it is replaced is appended to the new one. Answers how many lines changed,
/// each run taken out counted into `tally` by its source.
pub fn redact_record(path: &Path, readings: &Readings, tally: &mut Tally) -> std::io::Result<usize> {
  rewrite_record(path, false, &mut |line| redacted_line(line, readings, tally))
}

/// One record rewritten a line at a time where `change` changes a line, as `redact_record` does it: `change`
/// answers a line as it should stand, its line end kept, or none where it stands as it is. Where `keep_modified`
/// is asked and no line was appended while it was read, the rewritten record keeps the moment the record was
/// last changed, so what judges a record by that moment judges it as before.
pub fn rewrite_record(
  path: &Path,
  keep_modified: bool,
  change: &mut dyn FnMut(&[u8]) -> Option<String>,
) -> std::io::Result<usize> {
  use std::io::{BufRead as _, Write as _};

  let source = std::fs::File::open(path)?;
  let metadata = source.metadata()?;
  let permissions = metadata.permissions();
  let modified = metadata.modified()?;
  let size = metadata.len();
  let mut reader = std::io::BufReader::new(source);
  let mut temporary = path.as_os_str().to_owned();

  temporary.push(format!(".redact.{}", std::process::id()));

  let temporary = PathBuf::from(temporary);
  // Each line read on to the record's end, written as the readings leave it; answers how many changed.
  let mut read_on = |into: &mut dyn std::io::Write| -> std::io::Result<usize> {
    let mut changed = 0;
    let mut line = Vec::new();

    while reader.read_until(b'\n', &mut line)? > 0 {
      match change(&line) {
        Some(changed_line) => {
          into.write_all(changed_line.as_bytes())?;
          changed += 1;
        }
        None => into.write_all(&line)?,
      }

      line.clear();
    }

    Ok(changed)
  };
  let written = (|| {
    let mut kept = std::io::BufWriter::new(std::fs::File::create(&temporary)?);
    let changed = read_on(&mut kept)?;

    if changed > 0 {
      read_on(&mut kept)?;
      kept.flush()?;
      std::fs::set_permissions(&temporary, permissions)?;
    }

    Ok::<usize, std::io::Error>(changed)
  })();

  match written {
    Ok(0) => std::fs::remove_file(&temporary).map(|()| 0),
    Ok(changed) => {
      // Whether the record grew while it was read, so its moment is no longer the one read first.
      let grown = std::fs::metadata(path).map_or(true, |now| now.len() != size);

      std::fs::rename(&temporary, path)?;

      let mut late = Vec::new();
      let late_changed = read_on(&mut late)?;

      if !late.is_empty() {
        std::fs::OpenOptions::new().append(true).open(path)?.write_all(&late)?;
      } else if keep_modified && !grown {
        std::fs::File::options().write(true).open(path)?.set_modified(modified)?;
      }

      Ok(changed + late_changed)
    }
    Err(error) => {
      let _ = std::fs::remove_file(&temporary);

      Err(error)
    }
  }
}

// A record's line as the readings leave it, its line end kept, or none where they change nothing: a line that
// reads as JSON has its strings read, any other line its words.
fn redacted_line(line: &[u8], readings: &Readings, tally: &mut Tally) -> Option<String> {
  let text = std::str::from_utf8(line).ok()?;
  let body = text.strip_suffix('\n').unwrap_or(text);
  let end = &text[body.len()..];

  match serde_json::from_str::<Value>(body) {
    Ok(mut record) => readings.value_tallied(&mut record, tally).then(|| format!("{record}{end}")),
    Err(_) => match readings.text_tallied(body, tally) {
      std::borrow::Cow::Owned(redacted) => Some(format!("{redacted}{end}")),
      std::borrow::Cow::Borrowed(_) => None,
    },
  }
}

/// The lines a Claude Code session's own record, its transcript, holds stamped at or after `since`, oldest
/// first; none where it cannot be read. The transcript is read a line at a time, so what is held is the
/// lines kept and never the whole file.
pub fn transcript_since(transcript: &Path, since: i64) -> Option<Vec<Value>> {
  std::fs::metadata(transcript).ok()?;

  let mut kept = vec![];

  crate::door::record::each_line(transcript, |_, record| {
    if crate::door::record::stamped_since(&record, since) {
      kept.push(record);
    }
  });

  Some(kept)
}

/// The failure the program's latest send since `since` ended with: none where that send ended with a stop,
/// or a prompt came after its end. A background task's notice the program handed itself is no prompt: it
/// bounds nothing, and the failure its send ended on stands under it.
pub fn latest_failure(place: &Path, since: i64) -> Option<HookRecord> {
  failure_among(&read_hooks(place, since)).cloned()
}

/// [`latest_failure`] read off hook calls already in hand, oldest first.
pub fn failure_among(hooks: &[HookRecord]) -> Option<&HookRecord> {
  hooks
    .iter()
    .rev()
    .find(|hook| hook.ends_send() || (hook.kind == "submit" && !notice_submitted(&hook.payload)))
    .filter(|hook| hook.kind == FAILURE_KIND)
}

impl HookRecord {
  /// Whether the call ended a send: a stop, or the failure a failed request ended it with.
  pub fn ends_send(&self) -> bool {
    ends_send(&self.kind)
  }

  /// What a failure says went wrong: the error the program wrote in the answer's place, else its details,
  /// else its kind; and the kind, where it names one.
  pub fn failure(&self) -> (String, Option<String>) {
    let text = |key: &str| {
      self
        .payload
        .get(key)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|text| !text.is_empty())
        .map(str::to_owned)
    };
    let kind = text("error");
    let said = text("last_assistant_message")
      .or_else(|| text("error_details"))
      .or_else(|| kind.clone())
      .unwrap_or_else(|| "the request failed".to_owned());

    (said, kind)
  }
}

/// Whether a submit opens a person's send: no run of the bot's is going in the place, and the bot has
/// handed it no word still to arrive. Asked before the submit is recorded, since recording it opens that
/// send.
pub fn person_submits(place: &Path) -> bool {
  match read_run(place) {
    None => true,
    Some(run) => run.ended_at.is_some() && !handed_file(place).exists(),
  }
}

/// The line a submit hook hands over, or none for one left as it is: an empty line, a slash command, which
/// is the program's own, and a submit naming no session.
pub fn typed_submission(payload: &Value) -> Option<(String, String)> {
  let prompt = payload.get("prompt").and_then(Value::as_str)?;
  let session = payload
    .get("session_id")
    .and_then(Value::as_str)
    .filter(|session| !session.is_empty())?;

  if prompt.trim().is_empty() || prompt.trim_start().starts_with('/') {
    return None;
  }

  Some((prompt.to_owned(), session.to_owned()))
}

/// When the person's send the place's record holds open began, where that send opened on a line a person
/// typed (docs/agent-control.md, 「A person's typed send, read」): the place names a person's send with no end,
/// and the submit that opened it is a line the submit hook hands over, never a slash command nor a background
/// task's notice. A send the bot put in, a word of the bot's taken after its send ended and a person's send
/// already ended answer none. The record alone says nothing of the program still working on it.
pub fn typed_line(place: &Path) -> Option<i64> {
  let run = read_run(place).filter(|run| run.person && run.ended_at.is_none())?;

  read_hooks(place, run.started_at)
    .into_iter()
    .find(|hook| hook.kind == "submit" && hook.at == run.started_at)
    .filter(|hook| typed_submission(&hook.payload).is_some() && !notice_submitted(&hook.payload))
    .map(|_| run.started_at)
}

/// One call of the program's, as its hook or status-line command receives it, kept whole beside the moment
/// it arrived. A prompt submitted while no run of the bot's is going, and no word of the bot's is still to
/// arrive, is a person's send; a submit the bot marked for opens its run again where a send's end had
/// closed it, and takes the mark away. A send's end, a stop or a failure, closes whatever run is going,
/// except a bot's run whose round still owes a send (`keeps_run`) or has a word still on its way into the
/// record (`push_pending`, asked just before the run is written). A status reading carries the login of
/// the program that made it.
pub fn record_call(
  place: &Path,
  kind: &str,
  payload: &Value,
  at: i64,
  keeps_run: bool,
  login: Option<&ProgramLogin>,
) -> std::io::Result<()> {
  std::fs::create_dir_all(place)?;

  if kind == "status" {
    let mut record = serde_json::json!({ "at": at, "payload": payload });

    if let Some(login) = login {
      record["login"] = serde_json::to_value(login).map_err(std::io::Error::other)?;
    }

    return append(&status_file(place), &record);
  }

  append(&hooks_file(place), &serde_json::json!({ "at": at, "kind": kind, "payload": payload }))?;

  // A background task's notice the program handed itself is its own bookkeeping, not a word said to the
  // send: the call is kept and nothing else moves. It opens no person's send, reopens no run of the bot's
  // whose end had closed it, and takes back no mark for a word of the bot's still to arrive.
  if kind == "submit" && notice_submitted(payload) {
    return Ok(());
  }

  let run = read_run(place);

  if kind == "submit" && person_submits(place) {
    write_run(
      place,
      &PlaceRun {
        name: None,
        title: None,
        person: true,
        started_at: at,
        ended_at: None,
        env: None,
      },
    )?;
  } else if kind == "submit"
    && let Some(run) = run.clone().filter(|run| !run.person && run.ended_at.is_some())
  {
    write_run(
      place,
      &PlaceRun {
        ended_at: None,
        ..run
      },
    )?;
  } else if ends_send(kind)
    && let Some(run) =
      run.filter(|run| run.ended_at.is_none() && (run.person || !(keeps_run || push_pending(place, at))))
  {
    write_run(
      place,
      &PlaceRun {
        ended_at: Some(at),
        ..run
      },
    )?;
  }

  if kind == "submit" {
    hand_run(place, false);
  }

  Ok(())
}

/// Whether a submit is the program handing itself a background task's notice.
pub fn notice_submitted(payload: &Value) -> bool {
  payload
    .get("prompt")
    .and_then(Value::as_str)
    .is_some_and(crate::door::record::is_notice)
}

/// The place's last call that bounds a send — a stop, a failure or a submit — read back from the record's
/// end no further than it.
pub fn last_bound(place: &Path) -> Option<HookRecord> {
  records_back::<HookRecord>(&hooks_file(place)).find(|hook| hook.ends_send() || hook.kind == "submit")
}

/// Whether the program's foreground is at rest on a line that carries its background apart, whatever its
/// screen reads (docs/agent-control.md, 「Background work on a line that carries it apart」): the place's last
/// call bounding a send is a send's end stamped at or after `since`, and the session record's own end says
/// the same, no word handed over still queued.
pub fn foreground_rests(place: &Path, records: &[Value], since: i64) -> bool {
  last_bound(place).is_some_and(|hook| hook.ends_send() && hook.at >= since)
    && crate::door::record::rests_apart(records)
}

/// The place's background record: the background work a line that carries it apart launched, and the notices
/// that ended it, one line each.
pub fn background_file(place: &Path) -> PathBuf {
  place.join("background.jsonl")
}

/// One line of the background record.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "event", rename_all = "camelCase")]
pub enum BackgroundLine {
  /// A task a stop named running that the record did not hold yet.
  Launched(Launch),
  /// A notice the program handed itself about a task.
  Notice {
    at: i64,
    #[serde(flatten)]
    notice: crate::door::record::TaskNotice,
  },
  /// A task a stop ended — a stop of the supervisor's send, or a stop of the task itself — written before the
  /// stop ends it.
  Stopped { at: i64, task: String },
}

/// A background task as a stop the program made named it: its id, its kind and its description.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RunningTask {
  pub id: String,
  pub kind: String,
  pub description: String,
}

/// The kind of a stop held with screen news, which counts against no limit of holds.
pub const NEWS_HOLD: &str = "news";

/// The place's last stop: the stop hook's call, or a stop it held.
pub fn last_stop(place: &Path) -> Option<HookRecord> {
  records_back::<HookRecord>(&hooks_file(place))
    .find(|hook| ["stop", "held", NEWS_HOLD].contains(&hook.kind.as_str()))
}

/// The background tasks the place's last stop named running that no notice or stop in its background record has
/// ended since.
pub fn last_stop_tasks(place: &Path) -> Vec<RunningTask> {
  let Some(stop) = last_stop(place) else {
    return vec![];
  };
  let ended: std::collections::HashSet<String> = read_background(place)
    .into_iter()
    .filter_map(|line| match line {
      BackgroundLine::Notice { notice, .. } if notice.ended() => Some(notice.task),
      BackgroundLine::Stopped { task, .. } => Some(task),
      _ => None,
    })
    .collect();
  let text = |task: &Value, key: &str| task_text(task, key).unwrap_or_default();

  stop
    .payload
    .get("background_tasks")
    .and_then(Value::as_array)
    .into_iter()
    .flatten()
    .filter(|task| task.get("status").and_then(Value::as_str) == Some("running"))
    .map(|task| RunningTask {
      id: text(task, "id"),
      kind: text(task, "type"),
      description: text(task, "description"),
    })
    .filter(|task| !task.id.is_empty() && !ended.contains(&task.id))
    .collect()
}

/// The tasks a stop is about to end, written into the background record so their rooms are told of the stop
/// rather than of whatever notice the ending draws from the program.
pub fn write_stopped(place: &Path, tasks: &[String], at: i64) -> std::io::Result<()> {
  for task in tasks {
    let line = BackgroundLine::Stopped {
      at,
      task: task.clone(),
    };

    append(&background_file(place), &serde_json::to_value(line).map_err(std::io::Error::other)?)?;
  }

  Ok(())
}

/// A background task as the stop that first named it running found it, under the run standing in the place.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Launch {
  pub at: i64,
  pub task: String,
  /// `shell`, `subagent`, or whatever else the program names it.
  pub kind: String,
  pub description: String,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub command: Option<String>,
  /// The room the run that launched it was in, and its agent; none for a person's send or a run naming no
  /// room.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub room: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub agent: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub run: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub session: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub transcript: Option<String>,
}

/// Every line of the background record, oldest first; a line that does not read is passed over.
pub fn read_background(place: &Path) -> Vec<BackgroundLine> {
  let Ok(text) = std::fs::read_to_string(background_file(place)) else { return vec![] };

  text.lines().filter_map(|line| serde_json::from_str(line).ok()).collect()
}

/// The tasks a stop names running that the background record does not hold yet, written into it under the run
/// standing in the place: its room and agent where it is a bot's run that names them.
pub fn write_launches(place: &Path, payload: &Value, at: i64) -> std::io::Result<()> {
  let text = task_text;
  let running: Vec<&Value> = payload
    .get("background_tasks")
    .and_then(Value::as_array)
    .into_iter()
    .flatten()
    .filter(|task| task.get("status").and_then(Value::as_str) == Some("running"))
    .collect();

  if running.is_empty() {
    return Ok(());
  }

  let known: std::collections::HashSet<String> = read_background(place)
    .into_iter()
    .filter_map(|line| match line {
      BackgroundLine::Launched(launch) => Some(launch.task),
      _ => None,
    })
    .collect();
  let run = read_run(place).filter(|run| !run.person);
  let variable = |name: &str| run.as_ref().and_then(|run| run.env.as_ref()?.get(name).cloned());
  let room = variable("BMO_RUN_CHAT").filter(|room| !room.is_empty());

  for task in running {
    let Some(id) = text(task, "id").filter(|id| !known.contains(id)) else { continue };
    let launch = Launch {
      at,
      task: id,
      kind: text(task, "type").unwrap_or_default(),
      description: text(task, "description").unwrap_or_default(),
      command: text(task, "command"),
      agent: room.as_ref().and(variable("BMO_RUN_AGENT")),
      room: room.clone(),
      run: room.as_ref().and(run.as_ref().and_then(|run| run.name.clone())),
      session: text(payload, "session_id"),
      transcript: text(payload, "transcript_path"),
    };

    append(
      &background_file(place),
      &serde_json::to_value(BackgroundLine::Launched(launch)).map_err(std::io::Error::other)?,
    )?;
  }

  Ok(())
}

/// A submit of a background task's notice on a line that carries its background apart, kept as the program's
/// own send: the call written into the hooks record as any submit is, and the notice into the background
/// record, while the place's run is left as it stands — the notice opens no person's send, reopens no run of
/// the bot's and leaves the bot's mark for a word still to arrive.
pub fn record_notice(place: &Path, payload: &Value, at: i64) -> std::io::Result<()> {
  std::fs::create_dir_all(place)?;
  append(
    &hooks_file(place),
    &serde_json::json!({ "at": at, "kind": "submit", "payload": payload }),
  )?;

  let Some(notice) =
    payload.get("prompt").and_then(Value::as_str).and_then(crate::door::record::task_notice)
  else {
    return Ok(());
  };

  append(
    &background_file(place),
    &serde_json::to_value(BackgroundLine::Notice { at, notice }).map_err(std::io::Error::other)?,
  )
}

/// How many stops in a row a running background task holds: one, the reminder to stop what is no longer needed,
/// after which the send ends and the round waits for the work left running (docs/agent-control.md, 「Background
/// work」).
pub const TASK_HOLDS: usize = 1;

/// How many stops in a row are held before the next one is let through as it stands.
pub const STOP_HOLDS: usize = 3;

/// A stop that may still be held: how many holds it has had, when the bot's run going in the place started,
/// and whether the next hold is the last.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OpenHold {
  pub held: usize,
  pub started_at: i64,
  pub last: bool,
}

/// Whether this stop may still be held: a bot's run going in the place and fewer than `limit` holds since
/// the last stop or prompt. Every hold of a stop counts against the one limit, whatever it was held for, so
/// a send is never held without end.
pub fn open_hold(place: &Path, limit: usize) -> Option<OpenHold> {
  let run = read_run(place).filter(|run| !run.person && run.ended_at.is_none())?;
  let hooks = read_hooks(place, run.started_at);
  let since = hooks
    .iter()
    .rposition(|hook| hook.ends_send() || hook.kind == "submit")
    .map_or(0, |at| at + 1);
  let held = hooks[since..].iter().filter(|hook| hook.kind == "held").count();

  (held < limit).then_some(OpenHold {
    held,
    started_at: run.started_at,
    last: held + 1 >= limit,
  })
}

// A text of a task the program names, as the agent wrote it: a task is described by its command where its call
// named nothing else, and the program holds the command the shell hook rewrote.
fn task_text(task: &Value, key: &str) -> Option<String> {
  task.get(key).and_then(Value::as_str).map(|text| as_written(text).to_owned())
}

/// The session's background tasks a stop found still running, out of what the program handed the hook: each
/// one's id and description.
pub fn running_tasks(payload: &Value) -> Vec<(String, String)> {
  let text = |task: &Value, key: &str| task_text(task, key).unwrap_or_default();

  payload
    .get("background_tasks")
    .and_then(Value::as_array)
    .into_iter()
    .flatten()
    .filter(|task| task.get("status").and_then(Value::as_str) == Some("running"))
    .map(|task| (text(task, "id"), text(task, "description")))
    .collect()
}

/// Why this stop is held rather than taken as the send's end, or nothing: a bot's run going in the place, a
/// task of the session still running, and fewer than `limit` holds since the last stop or prompt
/// (docs/agent-control.md, 「What a resident send reads」).
pub fn stop_hold(place: &Path, payload: &Value, limit: usize) -> Option<String> {
  let tasks = running_tasks(payload);
  let open = open_hold(place, limit)?;

  if tasks.is_empty() {
    return None;
  }

  let named = tasks
    .iter()
    .map(|(id, description)| {
      let description = crate::text::one_line(description);

      if description.is_empty() {
        id.clone()
      } else {
        format!("{id} ({})", crate::text::within(&description, 120))
      }
    })
    .collect::<Vec<_>>()
    .join("; ");

  Some(
    BACKGROUND_WORK
      .words
      .held
      .replace("{n}", &(open.held + 1).to_string())
      .replace("{limit}", &limit.to_string())
      // Last, so nothing inside a description is read as a mark.
      .replace("{tasks}", &named),
  )
}

/// The one line at the foot of the program's screen: what is going and since when, or since when the agent
/// has been resting and which run it last did, on the deployment's clock (UTC+9).
pub fn status_line(run: Option<&PlaceRun>) -> String {
  use policy::door_words::DOOR_WORDS;
  use policy::fill_marks;

  let clock = |at: i64| {
    chrono::DateTime::from_timestamp_millis(at + 9 * 3_600_000)
      .map_or_else(String::new, |at| at.format("%H:%M").to_string())
  };
  let Some(run) = run else { return DOOR_WORDS.status_line.resting.clone() };
  let name = run.name.as_deref().unwrap_or_default();

  match (run.ended_at, run.person) {
    (None, true) => fill_marks(&DOOR_WORDS.status_line.person, &[("at", &clock(run.started_at))]),
    (None, false) => fill_marks(
      &DOOR_WORDS.status_line.running,
      &[
        ("name", name),
        ("title", run.title.as_deref().unwrap_or_default()),
        ("at", &clock(run.started_at)),
      ],
    ),
    (Some(ended), true) => {
      fill_marks(&DOOR_WORDS.status_line.rested_after_person, &[("at", &clock(ended))])
    }
    (Some(ended), false) => {
      fill_marks(&DOOR_WORDS.status_line.rested_after_run, &[("at", &clock(ended)), ("name", name)])
    }
  }
}

/// The two status readings either side of a send: the last one made before it went in, and the first
/// one stamped after it ended, with the login of the program that made that one. A reading stamped in
/// the millisecond the send ended may have been made before the end — the call as the program came up,
/// or one inside the send — so it is never the one after. Named a session, only that session's
/// readings count: the place is the agent's, not the session's.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct StatusAround {
  pub before: Option<Value>,
  pub after: Option<Value>,
  pub login: Option<ProgramLogin>,
}

/// The readings around a send out of the records given newest first, taking them only until the reading
/// before the send: the first after the send in the record's order is the last of them met going back.
pub fn status_around(
  newest_first: impl IntoIterator<Item = StatusRecord>,
  started_at: i64,
  ended_at: i64,
  session: Option<&str>,
) -> StatusAround {
  let mut before = None;
  let mut after: Option<StatusRecord> = None;

  for record in newest_first.into_iter().filter(|record| record.of_session(session)) {
    if record.at <= started_at {
      before = Some(record.payload);
      break;
    }

    if record.at > ended_at {
      after = Some(record);
    }
  }

  let mut around = StatusAround {
    before,
    ..StatusAround::default()
  };

  around.take_after(after);
  around
}

impl StatusAround {
  fn take_after(&mut self, after: Option<StatusRecord>) {
    self.login = after.as_ref().and_then(|record| record.login.clone());
    self.after = after.map(|record| record.payload);
  }
}

impl StatusRecord {
  // A reading of the session named, or of any where none is.
  fn of_session(&self, session: Option<&str>) -> bool {
    session.is_none_or(|session| self.payload.get("session_id").and_then(Value::as_str) == Some(session))
  }
}

/// The readings either side of a send, waiting for the one after it until it comes, `alive` says the program
/// is gone, `bound` has passed or `stopped` says a stop stands over the run: the program makes that call about a
/// second after the send's end, the reader goes without where the program ended before it or the call never
/// arrives — one made through a node's home bridge while its link was down is lost — and none is answered where
/// the run was stopped meanwhile, which ends the send stopped.
/// The reading before is read once; each later look reads back no further than a crossing's while
/// before the send's end.
#[allow(clippy::too_many_arguments)]
pub async fn status_after_send<Stopped>(
  place: &Path,
  started_at: i64,
  ended_at: i64,
  session: Option<&str>,
  every: Duration,
  bound: Duration,
  alive: impl Fn() -> bool,
  stopped: impl Fn() -> Stopped,
) -> Option<StatusAround>
where
  Stopped: std::future::Future<Output = bool>,
{
  let path = status_file(place);
  let mut around = status_around(records_back(&path), started_at, ended_at, session);
  let by = tokio::time::Instant::now() + bound;

  while around.after.is_none() {
    if stopped().await {
      return None;
    }

    if !alive() || tokio::time::Instant::now() >= by {
      break;
    }

    tokio::time::sleep(every.min(by.saturating_duration_since(tokio::time::Instant::now()))).await;

    let after = records_back(&path)
      .take_while(|record: &StatusRecord| record.at > ended_at.saturating_sub(CROSSED_MS))
      .filter(|record| record.at > ended_at && record.of_session(session))
      .last();

    around.take_after(after);
  }

  Some(around)
}

/// Whether the program standing in the place has drawn itself since its loop started it: a status-line
/// call written at or after that moment, which Claude Code makes once its prompt footer is up. Until
/// then the pane can still read at rest from the program before it, and words put in reach no input
/// box.
pub fn program_drawn(place: &Place) -> bool {
  let Some(running) = place.running() else { return false };
  let since = running.started_at as i64;

  records_back(&status_file(&place.path))
    .take_while(|record: &StatusRecord| record.at >= since.saturating_sub(CROSSED_MS))
    .any(|record| record.at >= since)
}

/// A resident program's own environment: the pane's, without the variables of the run that happened to
/// start it, and with the place it answers to.
pub fn resident_environment(env: &BTreeMap<String, String>, place: &Path) -> BTreeMap<String, String> {
  let mut own: BTreeMap<String, String> = env
    .iter()
    .filter(|(name, _)| !is_run_variable(name))
    .map(|(name, value)| (name.clone(), value.clone()))
    .collect();

  own.insert(PLACE_VARIABLE.to_owned(), place.to_string_lossy().into_owned());
  own
}

/// The run's own variables out of a pane's environment, for the place to hold while the run goes on.
pub fn run_variables(env: &BTreeMap<String, String>) -> BTreeMap<String, String> {
  env
    .iter()
    .filter(|(name, _)| is_run_variable(name))
    .map(|(name, value)| (name.clone(), value.clone()))
    .collect()
}

/// The environment a process works under: its own, or, where it stands in an agent's place, its own
/// without the variables of whatever run started the pane and with those of the run standing in the
/// place now — none for a person's send.
pub fn run_environment(env: &BTreeMap<String, String>) -> BTreeMap<String, String> {
  let Some(place) = env.get(PLACE_VARIABLE).filter(|place| !place.is_empty()) else {
    return env.clone();
  };
  let mut own: BTreeMap<String, String> = env
    .iter()
    .filter(|(name, _)| !is_run_variable(name))
    .map(|(name, value)| (name.clone(), value.clone()))
    .collect();

  if let Some(run) = read_run(Path::new(place)).filter(|run| !run.person) {
    own.extend(run.env.unwrap_or_default());
  }

  own
}
