//! What a Claude Code program's own record says about a send (docs/agent-control.md, 「What a resident
//! send reads」, 「The session record and usage are not squeezed out of the screen」).
//!
//! A send is not one line of the record, and a request is not one line either. A send that uses a tool
//! makes a request for the call and another for the answer; a co-worker writes its own lines into the
//! same file marked as a side chain; and the program writes one response as a line per content block —
//! its thinking, its text, its tool call — with the same message id and the whole response's usage
//! repeated on every one of them. So a send's cost is every response it added, each counted once, and
//! its answer is the text of the last response that was not a side chain's.

mod background;
mod rounds;

pub use background::*;
pub use rounds::*;

use std::collections::{HashMap, HashSet};
use std::io::{Read, Seek, SeekFrom};
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use agent_session::{Opened, SpannedAnswer};
use indexmap::IndexMap;
use policy::door_words::DOOR_WORDS;
use policy::resident_run::RESIDENT_RUN;
use policy::tool_clock::TOOL_CLOCK;
use regex::Regex;
use serde::Serialize;
use serde_json::Value;

use crate::events::Event;
use crate::run_ledger::added;

/// The provider every reading here is filed under.
pub const CLAUDE_CODE: &str = "claude-code";

// How many bytes before the point a record was read to are kept, to know the file under it is still
// the one they came from.
const SEAM_BYTES: u64 = 64;

/// A session's record read as it grows (docs/agent-control.md, 「A session record is read within a
/// bound」). A send in a pane is watched by looking at its record several times a second, and a
/// session's record runs to tens of megabytes, so the lines already parsed are kept and each look reads
/// only the bytes written since the last whole line it took, and hands back the lines it holds without
/// copying them. What a look answers is what parsing the whole file would: every line that is JSON, in
/// order, a line that is not passed over, and a last line still being written counted only where it
/// already parses. The kept lines are thrown away and the file read again from its start wherever it is
/// not the file they came from: another file under the path, a file shorter than what was taken, or
/// bytes before the point taken that no longer read as they did.
///
/// A record's lines are numbered from its start, but its owner reads nothing before its floor again. A
/// line before the floor stands as null unless a reading of the whole record still turns on it
/// ([`Kept`]), so a look holds the lines from the floor on and a few small lines before it. A line as it
/// was written is held only until its owner has filed it.
#[derive(Debug)]
pub struct Tail {
  path: PathBuf,
  ino: u64,
  offset: u64,
  seam: Vec<u8>,
  records: Vec<Value>,
  // Each record line as it was written, for a reader that keeps its own order of keys; empty once
  // forgotten.
  raw: Vec<String>,
  // How many of the lines came from whole lines of the file; a line after them is the last line still
  // being written, read again by the next look.
  whole: usize,
  floor: usize,
  raw_floor: usize,
  // Where the floor stands whenever the record is read again from its start.
  start: usize,
  // The moment from which a line from `start` on is read at all; one stamped before it, or not at all,
  // stands as null.
  since: Option<i64>,
  // How many times the record was read again from its start.
  restarts: u64,
  // Whether the floor is set to the end of what the first look reads.
  floor_at_end: bool,
  // The line before the floor kept of each kind only the last of which is read.
  last_kept: [Option<usize>; Lasting::KINDS],
}

/// What a [`Tail`] holds whole: the lines it holds parsed, the nulls before its floor not counted, and
/// the bytes of the lines as written it holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Held {
  pub records: usize,
  pub raw_bytes: usize,
}

impl Tail {
  /// A reader of the whole record: its floor stands at its start until its owner raises it.
  pub fn new(path: impl Into<PathBuf>) -> Self {
    Self {
      path: path.into(),
      ino: 0,
      offset: 0,
      seam: vec![],
      records: vec![],
      raw: vec![],
      whole: 0,
      floor: 0,
      raw_floor: 0,
      start: 0,
      since: None,
      restarts: 0,
      floor_at_end: false,
      last_kept: [None; Lasting::KINDS],
    }
  }

  /// A reader of what the record gains from now: its first look sets the floor after every whole line
  /// already written, so the lines before it are never held.
  pub fn at_end(path: impl Into<PathBuf>) -> Self {
    Self {
      floor_at_end: true,
      ..Self::new(path)
    }
  }

  /// A reader whose floor stands at line `at` from its first look, so the lines before it are let go as
  /// they are parsed rather than once the whole record has been.
  pub fn from_line(path: impl Into<PathBuf>, at: usize) -> Self {
    Self {
      start: at,
      ..Self::new(path)
    }
  }

  /// A reader that reads, from the line its floor first stood at, only the lines stamped at or after
  /// `since`: every other stands as null, its line as written kept.
  pub fn stamped_from(self, since: i64) -> Self {
    Self {
      since: Some(since),
      ..self
    }
  }

  pub fn path(&self) -> &Path {
    &self.path
  }

  /// What the reader's lines were last read from, which differs wherever they may have: how often the
  /// record was read again from its start, how far its whole lines reach and how many lines there are.
  pub fn revision(&self) -> (u64, u64, usize) {
    (self.restarts, self.offset, self.records.len())
  }

  /// How often the record was read again from its start.
  pub fn restarts(&self) -> u64 {
    self.restarts
  }

  /// Every JSON line of the record now, in order, each line before the floor that no reading of the
  /// whole record turns on standing as null; nothing where there is no file.
  pub fn look(&mut self) -> &[Value] {
    // A record not written yet holds nothing before the end the first look reads.
    let Ok(mut file) = std::fs::File::open(&self.path) else {
      self.restart(0);
      self.floor_at_end = false;

      return &self.records;
    };
    let Ok(meta) = file.metadata() else {
      self.floor_at_end = false;

      return &self.records;
    };
    let intact = self.ino == meta.ino()
      && meta.len() >= self.offset
      && read_at(&mut file, self.offset - self.seam.len() as u64, self.seam.len() as u64) == self.seam;

    if !intact {
      self.restart(meta.ino());
    }

    // The last line read unfinished is read again with whatever has been written after it.
    self.records.truncate(self.whole);
    self.raw.truncate(self.whole);

    let fresh = read_at(&mut file, self.offset, meta.len() - self.offset);
    let end = fresh.iter().rposition(|byte| *byte == b'\n');

    if let Some(end) = end {
      if self.floor_at_end {
        self.floor = usize::MAX;
        self.raw_floor = usize::MAX;
      }

      self.take(&String::from_utf8_lossy(&fresh[..=end]));
      self.offset += end as u64 + 1;
      self.seam = read_at(&mut file, self.offset.saturating_sub(SEAM_BYTES), SEAM_BYTES.min(self.offset));
    }

    self.whole = self.records.len();

    if std::mem::take(&mut self.floor_at_end) {
      self.floor = self.whole;
      self.raw_floor = self.whole;
    }

    // A last line with no newline yet is taken only where it already reads whole.
    self.take(&String::from_utf8_lossy(&fresh[end.map_or(0, |end| end + 1)..]));

    &self.records
  }

  /// The lines the last look handed back, as it handed them, with no new reading of the record.
  pub fn lines(&self) -> &[Value] {
    &self.records
  }

  /// The record's lines as they were written, as the last look read them: one for each line it
  /// handed back, empty for one before the floor or already filed.
  pub fn raw(&self) -> &[String] {
    &self.raw
  }

  /// How many lines the record holds now.
  pub fn count(&mut self) -> usize {
    self.look().len()
  }

  /// Raises the floor to `at`: the owner reads no line before it again. Each such line is let go as
  /// [`Tail`] says, and so is its line as written. A floor never comes down, and never passes the last
  /// line still being written.
  pub fn forget_before(&mut self, at: usize) {
    let at = at.min(self.whole);

    self.forget_raw_before(at);

    while self.floor < at {
      self.settle(self.floor);
      self.floor += 1;
    }
  }

  /// Lets go of the lines as written before `at`, once the owner has filed them.
  pub fn forget_raw_before(&mut self, at: usize) {
    let at = at.min(self.whole);

    while self.raw_floor < at {
      self.raw[self.raw_floor] = String::new();
      self.raw_floor += 1;
    }
  }

  /// What the reader holds whole now.
  pub fn held(&self) -> Held {
    Held {
      records: self.records.iter().filter(|record| !record.is_null()).count(),
      raw_bytes: self.raw.iter().map(String::len).sum(),
    }
  }

  fn take(&mut self, text: &str) {
    for line in text.split('\n') {
      let trimmed = line.trim();

      if trimmed.is_empty() {
        continue;
      }

      let Ok(record) = serde_json::from_str::<Value>(trimmed) else { continue };
      let at = self.records.len();
      let unread = at >= self.start && self.since.is_some_and(|since| !stamped_since(&record, since));

      self.records.push(if unread { Value::Null } else { record });
      self.raw.push(if at < self.raw_floor { String::new() } else { trimmed.to_owned() });

      if at < self.floor {
        self.settle(at);
      }
    }
  }

  // A line before the floor: kept where a reading of the whole record turns on it, else let go.
  fn settle(&mut self, at: usize) {
    match Kept::of(&self.records[at]) {
      Kept::Mark => self.records[at] = queue_mark(&self.records[at]),
      Kept::Last(kind) => {
        if let Some(before) = self.last_kept[kind as usize].replace(at)
          && before != at
        {
          self.records[before] = Value::Null;
        }
      }
      Kept::Not => self.records[at] = Value::Null,
    }
  }

  fn restart(&mut self, ino: u64) {
    self.ino = ino;
    self.restarts += 1;
    self.offset = 0;
    self.seam.clear();
    self.records.clear();
    self.raw.clear();
    self.whole = 0;
    self.floor = self.start;
    self.raw_floor = self.start;
    self.last_kept = [None; Lasting::KINDS];
  }
}

/// Whether a record was stamped at or after a moment.
pub fn stamped_since(record: &Value, since: i64) -> bool {
  stamp_ms(record).is_some_and(|at| at >= since)
}

pub(super) fn stamp_ms(record: &Value) -> Option<i64> {
  record
    .get("timestamp")
    .and_then(Value::as_str)
    .and_then(|at| chrono::DateTime::parse_from_rfc3339(at).ok())
    .map(|at| at.timestamp_millis())
}

/// Whether a line is the model's answer to a request of the main conversation: the program's own lines, an API
/// error's among them, and a subagent's answers warm nothing of the conversation's cache.
pub fn model_answered(record: &Value) -> bool {
  kind(record) == Some("assistant")
    && record.get("requestId").is_some()
    && !is_true(record, "isSidechain")
    && !is_true(record, "isApiErrorMessage")
    && record.pointer("/message/model").and_then(Value::as_str) != Some("<synthetic>")
}

/// When the model last answered the main conversation of a record, none where it never did.
pub fn last_answered_ms(path: &Path) -> Option<i64> {
  let mut last = None;

  each_line(path, |_, record| {
    if model_answered(&record) {
      last = stamp_ms(&record).or(last);
    }
  });

  last
}

/// What the requests of a record's main conversation carried: the tokens of the first and of the last, and when
/// the last was answered.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Carried {
  pub first_tokens: i64,
  pub last_tokens: i64,
  pub last_answered_ms: i64,
}

/// What a record's requests carried, none where the model never answered its main conversation.
pub fn carried(path: &Path) -> Option<Carried> {
  let mut held: Option<Carried> = None;

  each_line(path, |_, record| {
    if let Some(at) = stamp_ms(&record).filter(|_| model_answered(&record)) {
      let tokens = request_tokens(&record);

      held = Some(Carried {
        first_tokens: held.map_or(tokens, |held| held.first_tokens),
        last_tokens: tokens,
        last_answered_ms: at,
      });
    }
  });

  held
}

// What the request a line answers carried: its input, whether read from the cache, written to it or neither.
fn request_tokens(answer: &Value) -> i64 {
  let usage = answer.pointer("/message/usage");

  count(usage, "input_tokens")
    + count(usage, "cache_read_input_tokens")
    + count(usage, "cache_creation_input_tokens")
}

/// The line a program writes its running account into, by model, as its session changes or it ends.
pub const COST_STATE: &str = "cost-state";

/// How a line before a reader's floor is kept, by what a reading of the whole record still reads of it:
/// whether the foreground rests and what stands queued ([`rests_apart`], [`ends_on_send_end`],
/// [`send_coming`]) depend on every queue operation, the last line of the conversation, the last turn's
/// first line and the last send's end, and a send's spend is measured from the last account line before it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kept {
  /// Every such line, as its mark alone: a queue operation's operation, whether what it queued is a
  /// background task's notice and the task that notice names, the notice's own words let go, since a long
  /// session queues thousands of them and the task is what keeps one notice of a task queued once.
  Mark,
  Last(Lasting),
  Not,
}

/// A kind of line of which only the last before a reader's floor is kept.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lasting {
  /// A prompt, an answer, or a tool's call or answer.
  Talk,
  SendEnd,
  Account,
  /// A turn's first line, which says a word taken off the queue has been taken up.
  Opening,
}

impl Lasting {
  const KINDS: usize = 4;
}

impl Kept {
  pub fn of(record: &Value) -> Self {
    if is_send_end(record) {
      return Self::Last(Lasting::SendEnd);
    }

    match kind(record) {
      Some("queue-operation") => Self::Mark,
      Some(COST_STATE) => Self::Last(Lasting::Account),
      _ if rounds::begins_turn(record) => Self::Last(Lasting::Opening),
      Some("user" | "assistant") => Self::Last(Lasting::Talk),
      _ => Self::Not,
    }
  }
}

/// Every JSON line of a record, in order, handed over one at a time with its number among them as a
/// [`Tail`] numbers them; nothing where there is no file. A record runs to tens of megabytes, so it is read
/// a line at a time and no line is held past its send here.
pub fn each_line(path: &Path, mut seen: impl FnMut(usize, Value)) {
  use std::io::BufRead as _;

  let Ok(file) = std::fs::File::open(path) else { return };
  let mut reader = std::io::BufReader::new(file);
  let mut line = Vec::new();
  let mut at = 0;

  loop {
    line.clear();

    if !matches!(reader.read_until(b'\n', &mut line), Ok(read) if read > 0) {
      return;
    }

    let text = String::from_utf8_lossy(&line);
    let trimmed = text.trim();

    if trimmed.is_empty() {
      continue;
    }

    if let Ok(record) = serde_json::from_str::<Value>(trimmed) {
      seen(at, record);
      at += 1;
    }
  }
}

/// Every JSON line a record holds from the byte `from` on, each under the byte it begins at; a `from` inside
/// a line passes that line over, and nothing where there is no file or it ends before `from`.
pub fn lines_since(path: &Path, from: u64) -> Vec<(u64, Value)> {
  let Ok(mut file) = std::fs::File::open(path) else { return Vec::new() };
  let length = file.metadata().map_or(0, |meta| meta.len().saturating_sub(from));
  let mut at = from;

  read_at(&mut file, from, length)
    .split_inclusive(|byte| *byte == b'\n')
    .filter_map(|line| {
      let begins = at;

      at += line.len() as u64;
      serde_json::from_slice(line).ok().map(|record| (begins, record))
    })
    .collect()
}

pub(crate) fn read_at(file: &mut std::fs::File, from: u64, length: u64) -> Vec<u8> {
  let mut bytes = Vec::with_capacity(length as usize);

  if file.seek(SeekFrom::Start(from)).is_ok() {
    let _ = file.take(length).read_to_end(&mut bytes);
  }

  bytes
}

fn text_of<'a>(record: &'a Value, key: &str) -> Option<&'a str> {
  record.get(key).and_then(Value::as_str)
}

fn is_true(record: &Value, key: &str) -> bool {
  record.get(key) == Some(&Value::Bool(true))
}

fn kind(record: &Value) -> Option<&str> {
  text_of(record, "type")
}

// A line repeating a request's call or answer under no timestamp, at any distance behind what it repeats,
// so none of it is read as conversation.
fn is_request_copy(record: &Value) -> bool {
  kind(record) == Some("api-request-blob")
}

// The content blocks of a record's message.
pub(super) fn blocks_of(record: &Value) -> &[Value] {
  if is_request_copy(record) {
    return &[];
  }

  record.pointer("/message/content").and_then(Value::as_array).map_or(&[], Vec::as_slice)
}

// One kind a request's usage reports, none where it does not report it.
fn reported(usage: Option<&Value>, name: &str) -> Option<i64> {
  usage
    .and_then(|usage| usage.get(name))
    .and_then(|value| value.as_i64().or_else(|| value.as_f64().map(|value| value as i64)))
}

// One kind for a sum where an unreported kind adds nothing.
fn count(usage: Option<&Value>, name: &str) -> i64 {
  reported(usage, name).unwrap_or(0)
}

fn number_of(value: Option<&Value>) -> Option<f64> {
  value.and_then(Value::as_f64).filter(|value| value.is_finite())
}

/// One model's share of what a send spent: `tokens` the kinds it reported together, and each kind none
/// where the model did not report it.
#[derive(Clone, Debug, PartialEq, Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ModelSpend {
  #[serde(default)]
  pub mode: String,
  pub model: String,
  pub tokens: i64,
  #[serde(default)]
  pub input_tokens: Option<i64>,
  #[serde(default)]
  pub output_tokens: Option<i64>,
  #[serde(default)]
  pub cache_read_tokens: Option<i64>,
  #[serde(default)]
  pub cache_write_tokens: Option<i64>,
  #[serde(default)]
  pub cost: f64,
}

/// Background work a send launched and walked away from.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, serde::Deserialize)]
pub struct LiveTask {
  pub id: String,
  pub description: String,
}

/// A Claude Workflow a send launched: the call it went under, what it was launched as, and the word its
/// ending carried, where one was reported.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, serde::Deserialize)]
pub struct RunWorkflow {
  pub call: String,
  pub name: String,
  pub status: Option<String>,
}

/// One of the account's windows as the status line reads it.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UsageWindow {
  pub name: String,
  pub utilization: f64,
  pub resets_at: Option<f64>,
}

/// The account's session window with the weekly one beside it.
#[derive(Clone, Debug, PartialEq, Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionUsage {
  pub utilization: f64,
  pub resets_at: f64,
  pub weekly_utilization: Option<f64>,
  pub weekly_resets_at: Option<f64>,
}

/// A send's answer in the one reply language every road hands back.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Reply {
  pub mode: String,
  pub model: Option<String>,
  pub effort: Option<String>,
  pub text: String,
  pub session_id: Option<String>,
  pub context_ratio: Option<f64>,
  pub context_tokens: Option<i64>,
  pub session_usage: Option<SessionUsage>,
  pub windows: Vec<ReplyWindow>,
  pub spend: Vec<ModelSpend>,
  pub live_tasks: Vec<LiveTask>,
  pub workflows: Vec<RunWorkflow>,
  /// Which registered login answered, where one is known.
  #[serde(skip_serializing_if = "Option::is_none")]
  pub account: Option<String>,
  /// What the last request of the send carried, and every request in order, where the program's record
  /// counts them one by one.
  #[serde(skip_serializing_if = "Option::is_none")]
  pub last_request_usage: Option<RequestUsage>,
  #[serde(skip_serializing_if = "Option::is_none")]
  pub request_usages: Option<Vec<RequestUsage>>,
  /// The answer of each send of the program the round spanned, in order, which `text` was built from;
  /// none where the road reads no such sends.
  #[serde(skip_serializing_if = "Vec::is_empty")]
  pub answers: Vec<SpannedAnswer>,
  /// Whether the program compacted its session while the send ran, as its own record marks it: what the session
  /// was handed before then stands in it as a summary alone (docs/sessions.md, 「Session compaction」).
  #[serde(skip_serializing_if = "std::ops::Not::not")]
  pub compacted: bool,
}

/// One of the account's windows a send came back with: as Claude Code's status line hands it, or as a
/// program that names each window's length and its limit writes it.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(untagged)]
pub enum ReplyWindow {
  Status(UsageWindow),
  Account(AccountWindow),
}

/// One window of an account's limit as a program that names each window's length and its limit writes
/// it, in the shape agency keeps every window in (docs/usage-windows.md): the share of it used, when it
/// resets in epoch seconds, and how long it runs and what its provider calls it where the provider says.
pub type AccountWindow = usage_windows::Window;

impl From<&ReplyWindow> for AccountWindow {
  /// Every window in the one shape it is kept in: the status line's reset rounded to a second, and its
  /// length and limit unnamed.
  fn from(window: &ReplyWindow) -> Self {
    match window {
      ReplyWindow::Status(window) => Self {
        name: window.name.clone(),
        utilization: window.utilization,
        resets_at: window.resets_at.map(|at| at.round() as i64),
        duration_minutes: None,
        limit_name: None,
      },
      ReplyWindow::Account(window) => window.clone(),
    }
  }
}

/// One model a run spent tokens on, under the login it is filed against: empty on a road that holds no
/// logins of agency's.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SpentRow {
  pub account: String,
  #[serde(flatten)]
  pub spend: ModelSpend,
}

/// What a run spent, published for the reader that keeps usage (docs/api.md, 「Events」): the agent it is
/// filed under, the run it came from where one is named, when in epoch seconds, and each model it spent
/// tokens on. Agency keeps no usage rows.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UsageSpent {
  pub agent: String,
  pub run: Option<String>,
  pub at: i64,
  pub rows: Vec<SpentRow>,
}

impl Event for UsageSpent {
  const NAME: &'static str = "usage.changed";
}

impl UsageSpent {
  /// What a run spent, each model that spent tokens filed under the login `account_of` names for its
  /// provider; none where it spent nothing.
  pub fn of(
    agent: &str,
    run: Option<&str>,
    at: i64,
    spend: &[ModelSpend],
    account_of: impl Fn(&ModelSpend) -> String,
  ) -> Option<Self> {
    let rows: Vec<SpentRow> = spend
      .iter()
      .filter(|one| one.tokens > 0)
      .map(|one| SpentRow {
        account: account_of(one),
        spend: one.clone(),
      })
      .collect();

    (!rows.is_empty()).then(|| Self {
      agent: agent.to_owned(),
      run: run.map(str::to_owned),
      at,
      rows,
    })
  }
}

/// What one request carried, the fresh input apart from the cache it read and wrote.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RequestUsage {
  pub input_tokens: i64,
  pub cache_read_tokens: i64,
  pub cache_write_tokens: i64,
  pub output_tokens: i64,
}

/// What a send added to the record, read as a reply.
#[derive(Clone, Debug, PartialEq)]
pub struct SendRead {
  pub text: String,
  pub model: Option<String>,
  pub effort: Option<String>,
  pub spend: Vec<ModelSpend>,
  pub context_tokens: Option<i64>,
  /// The program's own error where the send ended on one instead of an answer.
  pub error: Option<String>,
  /// That error's kind as the program names it — `rate_limit`, `server_error` and the rest of its list —
  /// where it names one.
  pub error_kind: Option<String>,
  pub live_tasks: Vec<LiveTask>,
  pub workflows: Vec<RunWorkflow>,
  /// Whether the program wrote its compacted marker within the send.
  pub compacted: bool,
}

impl SendRead {
  /// The reply a send read this way makes, on the session it went in on and with the spend given.
  pub fn reply(&self, session_id: &str, spend: Vec<ModelSpend>) -> Reply {
    Reply {
      mode: CLAUDE_CODE.to_owned(),
      model: self.model.clone(),
      effort: self.effort.clone(),
      text: self.text.clone(),
      session_id: Some(session_id.to_owned()),
      // A record states what one request carried, never a share of a window, so the ratio is left to
      // whoever knows the window.
      context_ratio: None,
      context_tokens: self.context_tokens,
      // The account's windows are nowhere in a record; absent is the truthful answer.
      session_usage: None,
      windows: vec![],
      spend,
      live_tasks: self.live_tasks.clone(),
      workflows: self.workflows.clone(),
      account: None,
      last_request_usage: None,
      request_usages: None,
      answers: Vec::new(),
      compacted: self.compacted,
    }
  }
}

/// The send that begins at `from`: its cost is every response it added, side chains included, because
/// a co-worker's tokens are that run's tokens; its answer is the last response that was not a side
/// chain's. A response is known by its message id, since the lines it was split into all carry it; a
/// line with no id is a response of its own.
pub fn read_send(records: &[Value], from: usize) -> SendRead {
  let send = records.get(from..).unwrap_or_default();
  let assistants: Vec<&Value> = send.iter().filter(|record| kind(record) == Some("assistant")).collect();
  let (last, spoken) = last_answer(send);
  // One entry per response: the last of a response's lines is kept, since it is the one written once
  // the response was whole.
  let mut responses: IndexMap<String, &Value> = IndexMap::new();

  for (at, record) in assistants.iter().enumerate() {
    let key = record
      .pointer("/message/id")
      .and_then(Value::as_str)
      .map_or_else(|| format!("line {at}"), str::to_owned);

    responses.insert(key, record);
  }

  let mut by_model: IndexMap<String, ModelSpend> = IndexMap::new();

  for record in responses.values() {
    let model = record.pointer("/message/model").and_then(Value::as_str).unwrap_or("").to_owned();
    let usage = record.pointer("/message/usage");
    let held = by_model.entry(model.clone()).or_insert_with(|| ModelSpend {
      mode: CLAUDE_CODE.to_owned(),
      model,
      tokens: 0,
      // A kind no response of the model reported stays none.
      input_tokens: None,
      output_tokens: None,
      cache_read_tokens: None,
      cache_write_tokens: None,
      // The record carries the four token counts and no price; a figure nobody reported is left at
      // nothing rather than worked out from a table that would go out of date.
      cost: 0.0,
    });
    let input = reported(usage, "input_tokens");
    let output = reported(usage, "output_tokens");
    let read = reported(usage, "cache_read_input_tokens");
    let write = reported(usage, "cache_creation_input_tokens");

    held.input_tokens = added(held.input_tokens, input);
    held.output_tokens = added(held.output_tokens, output);
    held.cache_read_tokens = added(held.cache_read_tokens, read);
    held.cache_write_tokens = added(held.cache_write_tokens, write);
    held.tokens += [input, output, read, write].into_iter().flatten().sum::<i64>();
  }

  // How much the model was holding on its last request of the send, which the fold's clock is read
  // against: the sum of what that request carried.
  let context_tokens = last.map(|last| request_tokens(last));
  let (live_tasks, workflows) = left_going(records, from);

  SendRead {
    model: last
      .and_then(|last| last.pointer("/message/model"))
      .and_then(Value::as_str)
      .map(str::to_owned),
    effort: last.and_then(|last| text_of(last, "effort")).map(str::to_owned),
    spend: by_model.into_values().filter(|held| !held.model.is_empty()).collect(),
    context_tokens,
    error: last.filter(|last| is_true(last, "isApiErrorMessage")).map(|_| spoken.clone()),
    error_kind: last
      .filter(|last| is_true(last, "isApiErrorMessage"))
      .and_then(|last| text_of(last, "error"))
      .map(str::to_owned),
    text: spoken,
    live_tasks,
    workflows,
    compacted: compacted_since(records, from),
  }
}

/// The answer of the send that begins at `from` as it stands: [`read_send`]'s text, read without the
/// rest of that reading.
pub fn answer_since(records: &[Value], from: usize) -> String {
  last_answer(records.get(from..).unwrap_or_default()).1
}

/// Every text the send that begins at `from` has written, joined as the output of a run going now is.
pub fn written_since(records: &[Value], from: usize) -> String {
  records
    .get(from..)
    .unwrap_or_default()
    .iter()
    .filter(|record| kind(record) == Some("assistant") && !is_true(record, "isSidechain"))
    .flat_map(blocks_of)
    .filter(|block| text_of(block, "type") == Some("text"))
    .filter_map(|block| text_of(block, "text"))
    .collect::<Vec<_>>()
    .join("\n\n")
}

// The last response of the send's own, not a side chain's, and its words: the text of every line that
// response was split into.
fn last_answer(send: &[Value]) -> (Option<&Value>, String) {
  let mine = || {
    send
      .iter()
      .filter(|record| kind(record) == Some("assistant") && !is_true(record, "isSidechain"))
  };
  let Some(last) = mine().next_back() else { return (None, String::new()) };
  let spoken = match last.pointer("/message/id") {
    None => text_blocks(std::iter::once(last)),
    Some(id) => text_blocks(mine().filter(|record| record.pointer("/message/id") == Some(id))),
  };

  (Some(last), spoken)
}

fn text_blocks<'a>(records: impl Iterator<Item = &'a Value>) -> String {
  records
    .flat_map(blocks_of)
    .filter(|block| text_of(block, "type") == Some("text"))
    .filter_map(|block| text_of(block, "text"))
    .collect::<String>()
    .trim()
    .to_owned()
}

/// Whether the record holds an answer of the run's own, not a co-worker's, written at or after `from`.
pub fn answered_since(records: &[Value], from: usize) -> bool {
  records
    .get(from..)
    .unwrap_or_default()
    .iter()
    .any(|record| kind(record) == Some("assistant") && !is_true(record, "isSidechain"))
}

/// Whether a send begun at or after `from` wrote its end after an answer of the run's own: the round then holds a
/// finished send's answer, which a failed request reported after it takes nothing from. An answer the record holds
/// with no end after it is a step of a send still going or one a failed request ended, whose error the program
/// can write to its record only after its hook has reported the failure.
pub fn answer_written(records: &[Value], from: usize) -> bool {
  let round = records.get(from..).unwrap_or_default();

  round.iter().rposition(is_send_end).is_some_and(|end| answered_since(&round[..end], 0))
}

/// Whether the record holds a prompt put in after `from`: a user line of the main conversation
/// carrying words, never one carrying a tool's answer.
pub fn prompted_since(records: &[Value], from: usize) -> bool {
  records.get(from..).unwrap_or_default().iter().any(|record| {
    if kind(record) != Some("user") || is_true(record, "isSidechain") || is_true(record, "isMeta") {
      return false;
    }

    match record.pointer("/message/content") {
      Some(Value::String(_)) => true,
      Some(Value::Array(parts)) => parts.iter().any(|part| text_of(part, "type") == Some("text")),
      _ => false,
    }
  })
}

/// Whether the record holds the line the program writes once a send is over, after `from`.
pub fn send_closed_since(records: &[Value], from: usize) -> bool {
  records.get(from..).unwrap_or_default().iter().any(is_send_end)
}

/// Whether the last line of the conversation in these records — a prompt, an answer, words queued or a
/// send's end, never the summary a compaction writes — is a send's end: nothing was handed to the program or written by it after its last send
/// closed.
pub fn ends_on_send_end(records: &[Value]) -> bool {
  records
    .iter()
    .rev()
    .find(|record| {
      is_send_end(record)
        || (matches!(kind(record), Some("user" | "assistant" | "queue-operation"))
          && !is_true(record, "isCompactSummary"))
    })
    .is_some_and(is_send_end)
}

/// Whether the send begun at `from` is over on the program's own error: the line a send ends with has
/// come, and the last answer before it is an error the program wrote in the answer's place. The program
/// can stand at a question of its own after such an end, which says nothing about the send: the record
/// says it is over.
pub fn ended_on_error(records: &[Value], from: usize) -> bool {
  send_closed_since(records, from)
    && last_answer(records.get(from..).unwrap_or_default())
      .0
      .is_some_and(|last| is_true(last, "isApiErrorMessage"))
}

/// Whether the send begun at `from` stands on the program's own error with nothing after it: the last line
/// of the conversation is an error the program wrote in the answer's place. A program at rest on such a
/// line has ended the send even where it writes no closing line, as on a full window, where it opens its
/// own choice of what to do next instead. What the program writes beside the conversation — its own
/// bookkeeping, a background task's notice it took up as a line, a tool's answer with no words of anyone's
/// — says nothing after the error: the reading goes back past them to the last word of the conversation.
pub fn rests_on_error(records: &[Value], from: usize) -> bool {
  records
    .get(from..)
    .unwrap_or_default()
    .iter()
    .rev()
    .filter(|record| !is_true(record, "isSidechain"))
    .find_map(|record| match kind(record) {
      Some("assistant") => Some(is_true(record, "isApiErrorMessage")),
      Some("user") if speaks_a_word(record) => Some(false),
      _ => None,
    })
    .unwrap_or(false)
}

// Whether a user line is a word of the conversation rather than what the program wrote beside it: not a
// background task's notice it took up as a line of its own, and not a tool's answer with nothing of
// anyone's beside it.
fn speaks_a_word(record: &Value) -> bool {
  let spoken = spoken_text(record);

  !spoken.trim().is_empty() && !spoken.trim_start().starts_with(NOTICE_MARK)
}

/// The error a send come back to rest ended on, with its kind, out of its reading and the failure its place
/// recorded for it (its words and kind): the program's own error in the answer's place, the kind the
/// place's failure names where the record names none; else, where the record holds no answer yet, the
/// place's failure; none where the send answered.
pub fn send_error(
  read: &SendRead,
  answered: bool,
  failure: Option<(String, Option<String>)>,
) -> Option<(String, Option<String>)> {
  match (&read.error, failure) {
    (Some(error), failure) => {
      Some((error.clone(), read.error_kind.clone().or_else(|| failure.and_then(|(_, kind)| kind))))
    }
    (None, Some(failure)) if !answered => Some(failure),
    _ => None,
  }
}

fn is_send_end(record: &Value) -> bool {
  kind(record) == Some("system") && text_of(record, "subtype") == Some("turn_duration")
}

/// The words a command of the program's own wrote back, and whether it wrote them as its error.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CommandWords {
  pub text: String,
  pub error: bool,
}

static COMMAND_WORDS: LazyLock<Regex> = LazyLock::new(|| {
  Regex::new(r"(?s)^\s*<local-command-(stdout|stderr)>(.*)</local-command-(?:stdout|stderr)>\s*$")
    .expect("a pattern")
});
static COLOURS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\x1b\[[0-9;]*m").expect("a pattern"));

// The words a line of the main conversation holds as plain text: a user line's message, a system line's own.
fn plain_words(record: &Value) -> Option<&str> {
  if is_true(record, "isSidechain") {
    return None;
  }

  match kind(record)? {
    "user" => record.pointer("/message/content")?.as_str(),
    "system" => text_of(record, "content"),
    _ => None,
  }
}

/// What a command of the program's own said back after `from`: the program writes its words once the command
/// is over, on a user or a system line by the outcome (docs/agent-control.md, 「How a command of the program's
/// own ends」).
pub fn command_words(records: &[Value], from: usize) -> Option<CommandWords> {
  records.get(from..).unwrap_or_default().iter().find_map(|record| {
    let said = COMMAND_WORDS.captures(plain_words(record)?)?;

    Some(CommandWords {
      text: COLOURS.replace_all(said[2].trim(), "").into_owned(),
      error: &said[1] == "stderr",
    })
  })
}

/// Whether the program has written the line that opens a command's own lines after `from`, which it does once
/// the command has stopped running, whether or not any words follow.
pub fn command_closing_since(records: &[Value], from: usize) -> bool {
  records
    .get(from..)
    .unwrap_or_default()
    .iter()
    .any(|record| plain_words(record).is_some_and(|said| said.starts_with("<local-command-caveat>")))
}

/// Whether the record holds the compacted marker the fold word leaves, after `from`.
pub fn compacted_since(records: &[Value], from: usize) -> bool {
  records
    .get(from..)
    .unwrap_or_default()
    .iter()
    .any(|record| kind(record) == Some("system") && text_of(record, "subtype") == Some("compact_boundary"))
}

/// Whether the record holds a word pushed at `from`: queued by a working send, or submitted straight as
/// a prompt by a program at rest.
pub fn word_written_down(records: &[Value], from: usize) -> bool {
  prompted_since(records, from)
    || records.get(from..).unwrap_or_default().iter().any(|record| {
      kind(record) == Some("queue-operation") && text_of(record, "operation") == Some("enqueue")
    })
}

/// How long a word stood in the queue before the program took it off, by the record's stamps: from the first
/// enqueue of words, no notice, to the first taking off after it; nothing where it went straight in.
pub fn word_taken_after_ms(records: &[Value]) -> i64 {
  let at = |record: &Value| {
    text_of(record, "timestamp")
      .and_then(|stamp| chrono::DateTime::parse_from_rfc3339(stamp).ok())
      .map(|stamp| stamp.timestamp_millis())
  };
  fn operation(record: &Value) -> Option<&str> {
    (kind(record) == Some("queue-operation"))
      .then(|| text_of(record, "operation"))
      .flatten()
  }

  let mut lines = records.iter();
  let queued = lines.find(|record| {
    operation(record) == Some("enqueue") && !text_of(record, "content").is_some_and(is_notice)
  });
  let taken = lines.find(|record| matches!(operation(record), Some("dequeue" | "remove")));

  match (queued.and_then(at), taken.and_then(at)) {
    (Some(queued), Some(taken)) => taken - queued,
    _ => 0,
  }
}

const ACTIVITY_DETAIL_LIMIT: usize = 160;

/// The last line a send wrote to its record: when it was written, and what it was — the tool a
/// response called with what it was given, words written, thinking, or a tool's answer coming back.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Activity {
  pub at: Option<i64>,
  pub what: Option<String>,
}

pub fn last_activity(records: &[Value], from: usize) -> Activity {
  let Some(last) = records
    .get(from..)
    .unwrap_or_default()
    .iter()
    .rev()
    .find(|record| matches!(kind(record), Some("assistant" | "user")))
  else {
    return Activity {
      at: None,
      what: None,
    };
  };
  let at = text_of(last, "timestamp")
    .and_then(|stamp| chrono::DateTime::parse_from_rfc3339(stamp).ok())
    .map(|stamp| stamp.timestamp_millis());
  let blocks = blocks_of(last);
  let has = |kind: &str| blocks.iter().any(|block| text_of(block, "type") == Some(kind));
  let what =
    if let Some(tool) = blocks.iter().rev().find(|block| text_of(block, "type") == Some("tool_use")) {
      let input = tool.get("input");
      let detail = ["command", "file_path", "path", "description"]
        .iter()
        .find_map(|field| {
          input
            .and_then(|input| input.get(*field))
            .and_then(Value::as_str)
            .filter(|value| !value.is_empty())
        })
        .map_or_else(String::new, |value| {
          let flat = whitespace().replace_all(value, " ");

          format!(" ({})", flat.chars().take(ACTIVITY_DETAIL_LIMIT).collect::<String>())
        });

      Some(format!("called {}{detail}", text_of(tool, "name").unwrap_or("a tool")))
    } else if has("tool_result") {
      Some("a tool's answer came back".to_owned())
    } else if has("text") {
      Some(if kind(last) == Some("assistant") { "wrote words" } else { "was handed words" }.to_owned())
    } else if has("thinking") {
      Some("was thinking".to_owned())
    } else {
      None
    };

  Activity { at, what }
}

fn whitespace() -> &'static Regex {
  static PATTERN: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\s+").expect("a fixed pattern"));

  &PATTERN
}

/// What the two status readings either side of a send say about it: its money — the running total's
/// difference, and nothing where the two are not of one session — and, from the reading after it, the
/// account's windows, the context the model is holding, the model and the session.
#[derive(Clone, Debug, PartialEq)]
pub struct Figures {
  pub money: Option<f64>,
  pub windows: Vec<UsageWindow>,
  pub session_usage: Option<SessionUsage>,
  pub context_ratio: Option<f64>,
  pub context_tokens: Option<i64>,
  pub model: Option<String>,
  pub session_id: Option<String>,
}

pub fn status_figures(before: Option<&Value>, after: Option<&Value>) -> Figures {
  let before = before.filter(|reading| reading.is_object() || reading.is_array());
  let after = after.filter(|reading| reading.is_object() || reading.is_array());
  let same_session = matches!((before, after), (Some(before), Some(after)) if before.get("session_id") == after.get("session_id"));
  let total_before = number_of(before.and_then(|reading| reading.pointer("/cost/total_cost_usd")));
  let total_after = number_of(after.and_then(|reading| reading.pointer("/cost/total_cost_usd")));
  let windows: Vec<UsageWindow> = after
    .and_then(|reading| reading.get("rate_limits"))
    .and_then(Value::as_object)
    .map(|limits| {
      limits
        .iter()
        .filter_map(|(name, window)| {
          number_of(window.get("used_percentage")).map(|used| UsageWindow {
            name: name.clone(),
            utilization: used / 100.0,
            resets_at: number_of(window.get("resets_at")),
          })
        })
        .collect()
    })
    .unwrap_or_default();
  let short = windows.iter().find(|window| window.name == "five_hour");
  let weekly = windows.iter().find(|window| window.name == "seven_day");
  let used = number_of(after.and_then(|reading| reading.pointer("/context_window/used_percentage")));
  // What the model is holding, as the status line counts its last request: everything sent to it,
  // read from the cache or written into it.
  let current = after
    .and_then(|reading| reading.pointer("/context_window/current_usage"))
    .filter(|current| !current.is_null());
  let field = |current: &Value, name: &str| number_of(current.get(name)).unwrap_or(0.0);

  Figures {
    money: match (same_session, total_before, total_after) {
      (true, Some(before), Some(after)) => Some((after - before).max(0.0)),
      _ => None,
    },
    session_usage: short.and_then(|short| {
      short.resets_at.map(|resets_at| SessionUsage {
        utilization: short.utilization,
        resets_at,
        weekly_utilization: weekly.map(|weekly| weekly.utilization),
        weekly_resets_at: weekly.and_then(|weekly| weekly.resets_at),
      })
    }),
    context_ratio: used.map(|used| used / 100.0),
    context_tokens: current.map(|current| {
      (field(current, "input_tokens")
        + field(current, "cache_creation_input_tokens")
        + field(current, "cache_read_input_tokens")) as i64
    }),
    model: after
      .and_then(|reading| reading.pointer("/model/id"))
      .and_then(Value::as_str)
      .map(str::to_owned),
    session_id: after.and_then(|reading| text_of(reading, "session_id")).map(str::to_owned),
    windows,
  }
}
