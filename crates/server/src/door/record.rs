//! What a Claude Code program's own record says about a send (docs/agent-control.md, 「What a resident
//! send reads」, 「The session record and usage are not squeezed out of the screen」).
//!
//! A send is not one line of the record, and a request is not one line either. A send that uses a tool
//! makes a request for the call and another for the answer; a co-worker writes its own lines into the
//! same file marked as a side chain; and the program writes one response as a line per content block —
//! its thinking, its text, its tool call — with the same message id and the whole response's usage
//! repeated on every one of them. So a send's cost is every response it added, each counted once, and
//! its answer is the text of the last response that was not a side chain's.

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

fn stamp_ms(record: &Value) -> Option<i64> {
  record
    .get("timestamp")
    .and_then(Value::as_str)
    .and_then(|at| chrono::DateTime::parse_from_rfc3339(at).ok())
    .map(|at| at.timestamp_millis())
}

/// The line a program writes its running account into, by model, as its session changes or it ends.
pub const COST_STATE: &str = "cost-state";

/// How a line before a reader's floor is kept, by what a reading of the whole record still reads of it:
/// whether the foreground rests and what stands queued ([`rests_apart`], [`ends_on_send_end`],
/// [`send_coming`]) depend on every queue operation, the last line of the conversation and the last send's
/// end, and a send's spend is measured from the last account line before it.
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
}

impl Lasting {
  const KINDS: usize = 3;
}

impl Kept {
  pub fn of(record: &Value) -> Self {
    if is_send_end(record) {
      return Self::Last(Lasting::SendEnd);
    }

    match kind(record) {
      Some("queue-operation") => Self::Mark,
      Some(COST_STATE) => Self::Last(Lasting::Account),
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
pub type AccountWindow = cache_siren::Window;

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
  let context_tokens = last.map(|last| {
    let usage = last.pointer("/message/usage");

    count(usage, "input_tokens")
      + count(usage, "cache_read_input_tokens")
      + count(usage, "cache_creation_input_tokens")
  });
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
/// send's end — is a send's end: nothing was handed to the program or written by it after its last send
/// closed.
pub fn ends_on_send_end(records: &[Value]) -> bool {
  records
    .iter()
    .rev()
    .find(|record| {
      is_send_end(record) || matches!(kind(record), Some("user" | "assistant" | "queue-operation"))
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

/// Whether a call's answer announces a background launch rather than the end of what the call ran.
pub(crate) fn announces_launch(answer: &str) -> bool {
  launch_in(answer).is_some()
}

// A background launch a call's answer announces, and the task it now runs as where the answer names one.
struct Launch<'a> {
  task: Option<&'a str>,
}

// The launch a call's answer announces, read in the words and at the place Claude Code writes it, as this
// repository's reading of that program. A call sent to the background is answered with the launch line alone,
// so that wording counts only as the answer's first line; a shell pushed back after its timeout has its line
// written after the output so far, closing the answer with nothing after it but the program's own notes. An MCP
// tool moved to the background is answered with one line opening on the tool's name, naming its task. The
// same words anywhere else are a command's output quoting them and launch nothing (docs/agent-control.md,
// 「The session record and usage are not squeezed out of the screen」).
fn launch_in(answer: &str) -> Option<Launch<'_>> {
  static OPENING: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
      r#"(?i)\A(?:(?:Command )?running in background with ID:?\s*([A-Za-z0-9_-]+)|\w+ launched in background|Async agent launched|MCP tool "[^"\n]*" (?:is still running after [^.\n]+\. It )?was moved to the background as task ([A-Za-z0-9_-]+))"#,
    )
    .expect("a fixed pattern")
  });
  static MOVED: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?im)^Command [^\n]*moved to the background(?: \(ID:\s*([A-Za-z0-9_-]+)\))?[^\n]*$")
      .expect("a fixed pattern")
  });

  static AGENT: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?m)^agentId:\s*([A-Za-z0-9_-]+)").expect("a fixed pattern"));

  if let Some(found) = OPENING.captures(answer) {
    // A subagent's launch names the task its notices will name on a line of its own; its notices may name
    // that task alone, with no call.
    let task = found
      .get(1)
      .or_else(|| found.get(2))
      .or_else(|| AGENT.captures(answer).and_then(|agent| agent.get(1)));

    return Some(Launch {
      task: task.map(|task| task.as_str()),
    });
  }

  let found = MOVED.captures_iter(answer).last()?;
  let after = &answer[found.get(0).map_or(answer.len(), |line| line.end())..];

  only_program_notes(after).then(|| Launch {
    task: found.get(1).map(|task| task.as_str()),
  })
}

// Whether what follows a launch line holds nothing but what Claude Code itself closes an answer with: blank
// lines, the line saying where the shell's working directory stands, and system reminders.
fn only_program_notes(text: &str) -> bool {
  static REMINDER: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?s)<system-reminder>.*?</system-reminder>").expect("a fixed pattern"));
  static NOTE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\A(?:Session|Shell) cwd ").expect("a fixed pattern"));

  REMINDER
    .replace_all(text, "")
    .lines()
    .map(str::trim)
    .all(|line| line.is_empty() || NOTE.is_match(line))
}

fn notification() -> &'static Regex {
  static PATTERN: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?s)<task-notification>(.*?)</task-notification>").expect("a fixed pattern")
  });

  &PATTERN
}

// Each task notification a line carries, handed over as its body. A notification reaches the record as a
// queued prompt, an attachment or the user line it was taken up as, so every text the line holds is looked
// in; the texts are read where they stand, since a line is read on every look of a send and writing it out
// again to search it would cost its whole size each time.
fn each_notification(record: &Value, found: &mut dyn FnMut(&str)) {
  match record {
    Value::String(text) if text.contains("<task-notification>") => {
      for body in notification().captures_iter(text) {
        found(body.get(1).map_or("", |body| body.as_str()));
      }
    }
    Value::Array(values) => values.iter().for_each(|value| each_notification(value, found)),
    Value::Object(_) if is_request_copy(record) => {}
    Value::Object(fields) => fields.values().for_each(|value| each_notification(value, found)),
    _ => {}
  }
}

fn tagged(body: &str, pattern: &Regex) -> Option<String> {
  pattern
    .captures(body)
    .and_then(|found| found.get(1))
    .map(|found| found.as_str().to_owned())
}

fn call_tag() -> &'static Regex {
  static PATTERN: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"<tool-use-id>([^<]+)</tool-use-id>").expect("a fixed pattern"));

  &PATTERN
}

fn status_tag() -> &'static Regex {
  static PATTERN: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"<status>([^<]+)</status>").expect("a fixed pattern"));

  &PATTERN
}

fn tag(name: &str) -> Regex {
  Regex::new(&format!(r"(?s)<{name}>(.*?)</{name}>")).expect("a fixed pattern")
}

/// What a background task's notice says, as Claude Code writes the notice it hands the program: the task,
/// the call that launched it, the status it ended on, its one-line summary, what it handed back and the file
/// its whole output stands in. A notice saying a task was resumed names no status.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, serde::Deserialize)]
pub struct TaskNotice {
  pub task: String,
  pub call: Option<String>,
  pub status: Option<String>,
  pub summary: Option<String>,
  pub result: Option<String>,
  pub output: Option<String>,
}

impl TaskNotice {
  /// Whether the notice ends its task: it names the status the task ended on. A notice that the task was
  /// resumed names none.
  pub fn ended(&self) -> bool {
    self.status.is_some()
  }
}

/// Every notice a session record's line carries that names the status its task ended on, however the line
/// carries it: a queued prompt, an attachment or the user line it was taken up as.
pub fn ended_notices(record: &Value) -> Vec<TaskNotice> {
  let mut found = vec![];

  each_notification(record, &mut |body| {
    if let Some(notice) =
      task_notice(&format!("{NOTICE_MARK}{body}</task-notification>")).filter(TaskNotice::ended)
    {
      found.push(notice);
    }
  });

  found
}

/// Whether a line of a session record may carry a notice, read before the line is parsed.
pub fn may_hold_notice(line: &str) -> bool {
  line.contains(NOTICE_MARK)
}

/// Whether a prompt is a background task's notice the program hands itself.
pub fn is_notice(prompt: &str) -> bool {
  prompt.trim_start().starts_with(NOTICE_MARK)
}

/// The notice a prompt carries, or none where it is no notice or names no task. The notice is the program's
/// own wording, read here as this repository's reading of that program.
pub fn task_notice(prompt: &str) -> Option<TaskNotice> {
  static TAGS: LazyLock<[Regex; 6]> =
    LazyLock::new(|| ["task-id", "tool-use-id", "status", "summary", "result", "output-file"].map(tag));

  if !is_notice(prompt) {
    return None;
  }

  let body = notification()
    .captures(prompt)
    .and_then(|found| found.get(1))
    .map_or(prompt, |body| body.as_str());
  let read = |at: usize| {
    tagged(body, &TAGS[at])
      .map(|text| text.trim().to_owned())
      .filter(|text| !text.is_empty())
  };

  Some(TaskNotice {
    task: read(0)?,
    call: read(1),
    status: read(2),
    summary: read(3),
    result: read(4),
    output: read(5),
  })
}

// The work a send walked away from. Background work is launched by a call answered at once, with a
// line saying it now runs in the background, and ends later in a task notification naming the call
// and the status it ended with; so what was still going is a launch this send made with no ending
// after it, and a Claude Workflow is one it walked away from unless its ending said it ran to the end.
// A call that never got an answer was cut off in the middle, which is the same state. Only this send's
// own launches count.
fn left_going(records: &[Value], from: usize) -> (Vec<LiveTask>, Vec<RunWorkflow>) {
  let send = records.get(from..).unwrap_or_default();
  let mut asked: IndexMap<String, &Value> = IndexMap::new();
  let mut answers: HashMap<String, String> = HashMap::new();
  let mut calls = CallsByTask::default();
  let mut endings: HashMap<String, String> = HashMap::new();

  for record in send {
    for block in blocks_of(record) {
      if text_of(block, "type") == Some("tool_use")
        && let Some(id) = text_of(block, "id")
      {
        asked.insert(id.to_owned(), block);
      }

      if text_of(block, "type") == Some("tool_result")
        && let Some(id) = text_of(block, "tool_use_id")
      {
        let answer = result_text(block);

        calls.launched(id, &answer);
        answers.insert(id.to_owned(), answer);
      }
    }

    each_notification(record, &mut |body| {
      if let (Some(call), Some(status)) = (calls.named(body), tagged(body, status_tag())) {
        if waits_on_own_work(body) {
          endings.remove(&call);
        } else {
          endings.insert(call, status);
        }
      }
    });
  }

  let mut live = vec![];
  let mut workflows = vec![];

  for (id, block) in asked {
    let answer = answers.get(&id);
    let launched = answer.is_some_and(|answer| launch_in(answer).is_some());
    let name = text_of(block, "name");

    if name == Some("Workflow") {
      if answer.is_none() || launched {
        workflows.push(RunWorkflow {
          name: workflow_name(block),
          status: endings.get(&id).cloned(),
          call: id,
        });
      }

      continue;
    }

    let branch = matches!(name, Some("Task" | "Agent"));

    if (branch && answer.is_none()) || (launched && !endings.contains_key(&id)) {
      live.push(LiveTask {
        description: task_description(block),
        id,
      });
    }
  }

  (live, workflows)
}

/// Whether a subagent, a workflow or an MCP tool the record launched in the background is still going: launched by a call
/// answered at once with the line saying it now runs in the background, and no notice after it of its task or
/// that call with the status it ended on. Its notice opens a send of the program's own once it ends, which a
/// round read with notices joined owes (docs/agent-control.md, 「What a round owes, read off the record」). A
/// shell put in the background is none of them: [`shells_left`] reads those.
pub fn branches_going(records: &[Value]) -> bool {
  let mut launched: Vec<String> = vec![];
  let mut calls = CallsByTask::default();
  let mut ended: HashSet<String> = HashSet::new();
  let mut branches: HashSet<String> = HashSet::new();

  for record in records {
    for block in blocks_of(record) {
      // A task the program stopped itself may end with no notice.
      if text_of(block, "type") == Some("tool_use")
        && text_of(block, "name") == Some("TaskStop")
        && let Some(task) = block.get("input").and_then(|input| text_of(input, "task_id"))
        && let Some(call) = calls.0.get(task.trim())
      {
        ended.insert(call.clone());
      }

      if text_of(block, "type") == Some("tool_use")
        && let Some(id) = text_of(block, "id")
        && let Some(name) = text_of(block, "name")
        && (matches!(name, "Task" | "Agent" | "Workflow") || name.starts_with("mcp__"))
      {
        branches.insert(id.to_owned());
      }

      if text_of(block, "type") == Some("tool_result")
        && let Some(id) = text_of(block, "tool_use_id")
        && branches.contains(id)
        && calls.launched(id, &result_text(block))
      {
        launched.push(id.to_owned());
      }
    }

    // The latest notice of a call says where it stands: a subagent that stopped while work of its own still
    // runs says so and notices again once that work is done.
    each_notification(record, &mut |body| {
      if let Some(call) = calls.named(body) {
        if waits_on_own_work(body) {
          ended.remove(&call);
        } else {
          ended.insert(call);
        }
      }
    });
  }

  launched.iter().any(|id| !ended.contains(id))
}

// The calls a record launched in the background, by the task each launch named, so that a notice finds its
// launch by its task: a resumed subagent's notice names the call that resumed it, and one of a subagent that
// stopped with work of its own may name no call, as Claude Code writes them.
#[derive(Default)]
struct CallsByTask(HashMap<String, String>);

impl CallsByTask {
  // Reads a call's answer, keeping the task the launch it announces names; whether it announces one.
  fn launched(&mut self, call: &str, answer: &str) -> bool {
    let Some(launch) = launch_in(answer) else {
      return false;
    };

    if let Some(task) = launch.task {
      self.0.insert(task.to_owned(), call.to_owned());
    }

    true
  }

  // The call a notice's body belongs to: the one that launched its task, else the one it names.
  fn named(&self, body: &str) -> Option<String> {
    static TASK: LazyLock<Regex> = LazyLock::new(|| tag("task-id"));

    tagged(body, &TASK)
      .and_then(|task| self.0.get(task.trim()).cloned())
      .or_else(|| tagged(body, call_tag()))
  }
}

// Whether a notice says its subagent stopped while background work of its own still runs, in the words Claude
// Code writes that notice with: the subagent notices again once that work is done.
fn waits_on_own_work(body: &str) -> bool {
  static WAITING: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?is)<summary>[^<]*is waiting on its own background work[^<]*</summary>")
      .expect("a fixed pattern")
  });

  WAITING.is_match(body)
}

/// Whether any work the record put in the background still goes, a subagent, a workflow or a shell: each one's
/// notice opens a send of the program's own once it ends, which a round read with notices joined owes, so the
/// round is not over while one goes (docs/agent-control.md, 「Words that arrive while a send is working」).
pub fn background_going(records: &[Value]) -> bool {
  branches_going(records) || !shells_left(records).is_empty()
}

/// A shell a record put in its program's background that no notice has ended yet: the task the program named
/// it, its command and when it was called, none where the record names no moment.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ShellLeft {
  pub task: String,
  pub command: String,
  pub description: Option<String>,
  pub at: Option<i64>,
}

/// The shells a record put in the background and no notice in it ended, read as a subagent's own record holds
/// them: a shell call answered at once with the task it now runs as, and a notice naming that task with the
/// status it ended on, or the program's own stop of that task, which may end it with no notice.
pub fn shells_left(records: &[Value]) -> Vec<ShellLeft> {
  static TASK: LazyLock<Regex> = LazyLock::new(|| tag("task-id"));
  let mut called: HashMap<String, (String, Option<String>, Option<i64>)> = HashMap::new();
  let mut launched: IndexMap<String, ShellLeft> = IndexMap::new();
  let mut ended: std::collections::HashSet<String> = std::collections::HashSet::new();

  for record in records {
    let at = text_of(record, "timestamp")
      .and_then(|stamp| chrono::DateTime::parse_from_rfc3339(stamp).ok())
      .map(|stamp| stamp.timestamp_millis());

    for block in blocks_of(record) {
      if text_of(block, "type") == Some("tool_use")
        && text_of(block, "name") == Some("Bash")
        && let (Some(id), Some(command)) =
          (text_of(block, "id"), block.get("input").and_then(|input| text_of(input, "command")))
      {
        let described = block
          .get("input")
          .and_then(|input| text_of(input, "description"))
          .map(str::trim)
          .filter(|said| !said.is_empty())
          .map(str::to_owned);

        called.insert(id.to_owned(), (command.to_owned(), described, at));
      }

      if text_of(block, "type") == Some("tool_use")
        && matches!(text_of(block, "name"), Some("TaskStop" | "KillShell" | "KillBash"))
        && let Some(task) = block.get("input").and_then(|input| {
          text_of(input, "task_id")
            .or_else(|| text_of(input, "shell_id"))
            .or_else(|| text_of(input, "bash_id"))
        })
      {
        ended.insert(task.trim().to_owned());
      }

      if text_of(block, "type") == Some("tool_result")
        && let Some((command, description, at)) =
          text_of(block, "tool_use_id").and_then(|id| called.get(id))
        && let answer = result_text(block)
        && let Some(task) = launch_in(&answer).and_then(|launch| launch.task)
      {
        let task = task.to_owned();

        launched.insert(
          task.clone(),
          ShellLeft {
            task,
            command: command.clone(),
            description: description.clone(),
            at: *at,
          },
        );
      }
    }

    each_notification(record, &mut |body| {
      if let (Some(task), Some(_)) = (tagged(body, &TASK), tagged(body, status_tag())) {
        ended.insert(task.trim().to_owned());
      }
    });
  }

  launched.into_values().filter(|shell| !ended.contains(&shell.task)).collect()
}

fn result_text(block: &Value) -> String {
  match block.get("content") {
    Some(Value::String(text)) => text.clone(),
    Some(Value::Array(parts)) => parts.iter().map(|part| text_of(part, "text").unwrap_or("")).collect(),
    _ => String::new(),
  }
}

fn task_description(block: &Value) -> String {
  let input = block.get("input");
  let said = input.and_then(|input| text_of(input, "description")).filter(|said| !said.is_empty());
  let role = input.and_then(|input| text_of(input, "subagent_type"));

  said.or(role).or_else(|| text_of(block, "name")).unwrap_or("").to_owned()
}

// What a Claude Workflow was launched as: the script names itself in the block every one of them opens
// with, and a script that named itself some other way is reported by its call's own name.
fn workflow_name(block: &Value) -> String {
  static NAMED: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"name:\s*['"`]([^'"`]+)['"`]"#).expect("a fixed pattern"));
  let input = block.get("input");
  let script = input.and_then(|input| text_of(input, "script"));

  match script {
    Some(script) => NAMED.captures(script).and_then(|found| found.get(1)).map_or_else(
      || input.and_then(|input| text_of(input, "name")).unwrap_or("").to_owned(),
      |name| name.as_str().to_owned(),
    ),
    None => input.and_then(|input| text_of(input, "name")).unwrap_or("").to_owned(),
  }
}

const INTERRUPTED_MARK: &str = "[Request interrupted by user";
// How the program opens a line of its own that tells the model a background task has moved.
const NOTICE_MARK: &str = "<task-notification>";

fn spoken_text(record: &Value) -> String {
  match record.pointer("/message/content") {
    Some(Value::String(text)) => text.clone(),
    Some(Value::Array(blocks)) => blocks
      .iter()
      .map(|block| {
        if text_of(block, "type") == Some("text") {
          text_of(block, "text").unwrap_or("")
        } else {
          ""
        }
      })
      .collect(),
    _ => String::new(),
  }
}

// Whether a line is words handed to the program — the round's prompt or words pushed into it — rather
// than a tool's answer, the program's own bookkeeping, a background task's notice or an interruption. Words
// the program took inside a send of its own are written as an attachment rather than a user line.
fn handed_words(record: &Value) -> bool {
  if is_true(record, "isSidechain") || is_true(record, "isMeta") {
    return false;
  }

  let spoken = match kind(record) {
    Some("user") => spoken_text(record),
    Some("attachment") => match absorbed_words(record) {
      Some(words) => words.to_owned(),
      None => return false,
    },
    _ => return false,
  };
  let text = spoken.trim_start();

  !text.is_empty() && !text.starts_with(NOTICE_MARK) && !text.starts_with(INTERRUPTED_MARK)
}

// The words of a queued prompt the program took mid-send.
fn absorbed_words(record: &Value) -> Option<&str> {
  let attachment = record.get("attachment")?;

  (text_of(attachment, "type") == Some("queued_command")
    && text_of(attachment, "commandMode") == Some("prompt"))
  .then(|| attachment.get("prompt").and_then(Value::as_str))
  .flatten()
}

/// Where the program first took words handed over at or after `from`, as a send's own first line or inside
/// one; a word still standing in its queue is not taken yet.
pub fn taken_in(records: &[Value], from: usize) -> Option<usize> {
  records
    .get(from..)?
    .iter()
    .position(|record| !is_true(record, "isCompactSummary") && handed_words(record))
    .map(|at| at + from)
}

// Whether a line is a send's own first line: the words handed over that opened the send, or the background
// task's notice the program took up as a send of its own. A tool's answer, the program's own bookkeeping and an
// interruption begin nothing. Where a taking off the queue opened a send, this line is the record's mark that
// the send has begun, so a later taking off goes to a send after it.
fn opens_send(record: &Value) -> bool {
  if kind(record) != Some("user") || is_true(record, "isSidechain") || is_true(record, "isMeta") {
    return false;
  }

  let text = spoken_text(record);
  let text = text.trim_start();

  !text.is_empty() && !text.starts_with(INTERRUPTED_MARK)
}

/// How a round reads the sends its program opens on its own, on a background task's finished notice
/// (docs/agent-control.md, 「The round's answer」, 「Background work on a line that carries it apart」).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Notices {
  /// The round that launched the work waits for its notice's send and adds that send's answer to its own: a
  /// job's send, and a send of every line that does not carry its background apart.
  Joined,
  /// A notice's send is no round's: the round owes it nothing, waits for none and takes nothing from it, and
  /// a notice still queued is not words the round handed over.
  Apart,
}

impl Notices {
  /// How a send of the line reads notices, as the line declares it.
  pub fn of_line(line: &str) -> Self {
    if policy::run_lines::RUN_LINES.background_apart(line) {
      Self::Apart
    } else {
      Self::Joined
    }
  }
}

/// What a round of the program still has coming, out of the record it wrote since the round went in
/// (docs/agent-control.md, 「Words that arrive while a send is working」): the words it was handed and
/// has not yet taken, and the sends the round owes — the one it opened with, one more for every taking
/// off of the queue that opened a send, and one more for every send whose first words handed over came
/// straight in as a prompt. Words that waited together are taken off together and answered in one send,
/// which the send's own first line tells apart from a send opened on its own taking off. A word taken
/// inside a send is removed rather than taken off, and opens nothing; words pulled back into the input
/// leave nothing queued. A word pushed after the send had ended is never queued: the program takes it
/// straight as a prompt, so words handed over that open a send nothing was taken off the queue for owe a
/// send of their own. Read with notices apart, a queued notice is no word handed over and one taken off the
/// queue owes the round nothing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Owed {
  pub queued: u64,
  pub owed: u64,
  /// How much of what stands queued is a background task's notice rather than words handed over, whatever
  /// reading the counts are taken for.
  pub queued_notices: u64,
  /// How many sends a taking off of a queue that held one in opened. A taking off owes a send, not every
  /// entry: entries that went off together before the send the first of them opened had begun are answered in
  /// one send. A taking off after that line opens a send of its own, though no end line stands between the
  /// two, since the program takes the next entries off its queue while the send before them still works. A
  /// taking off the reading saw no line queue is in none of them: it opens no send, which is what a record
  /// read from part of its way through holds. `owed` counts the same sends, beside the ones words handed
  /// over opened straight as a prompt.
  pub take_off_sends: u64,
}

/// One entry standing in the program's queue.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Entry {
  /// Words handed over and not yet taken.
  Word,
  /// A background task's notice not yet taken, under the task it names where its line names one.
  Notice(Option<String>),
}

impl Entry {
  fn notice(&self) -> bool {
    matches!(self, Self::Notice(_))
  }

  /// Whether a removal of `asked` takes this entry off the queue: the notice of the same task, and where
  /// either side names no task, any notice; words for words.
  fn taken_off_by(&self, asked: &Self) -> bool {
    match (self, asked) {
      (Self::Notice(held), Self::Notice(asked)) => {
        let (held, asked) = (held.as_deref(), asked.as_deref());

        held.is_none() || asked.is_none() || held == asked
      }
      (Self::Word, Self::Word) => true,
      _ => false,
    }
  }

  /// The place a notice of this task already holds in the queue, which the notice the program queues now
  /// stands in: one notice of a task is kept, however many times the program queues it.
  fn held_at(queue: &[Self], asked: &Self) -> Option<usize> {
    match asked {
      Self::Notice(Some(task)) => queue
        .iter()
        .position(|held| matches!(held, Self::Notice(held) if held.as_deref() == Some(task.as_str()))),
      _ => None,
    }
  }
}

pub fn sends_owed(records: &[Value], notices: Notices) -> Owed {
  // What stands queued, in order: the queue is taken off from its front.
  let mut queue: std::collections::VecDeque<Entry> = std::collections::VecDeque::new();
  // The sends the round owes beside the one it opened with: those a taking off of the queue opened, and those
  // words handed over opened by coming straight in as a prompt.
  let mut take_off_sends: u64 = 0;
  let mut prompt_sends: u64 = 0;
  // Whether a taking off since the last end line opened a send that has written no end line yet, and whether
  // the send it opened has begun — its own first line written. Entries gone off before that line are answered
  // in the one send the first of them opened; a taking off after it goes to a send of its own, since the
  // program takes the next entries off its queue while the send before them still works and answers them in
  // the send after it, so two takings off stand between one pair of end lines and owe two sends.
  let mut opened = false;
  let mut begun = false;
  // Right after an end line, until the next words handed over: whether the send that follows was
  // already counted by what was taken off the queue before the end.
  let mut after_end: Option<bool> = None;
  // The notices whose own line went into the main conversation since the last end line, by the task each
  // names: a notice gone off the queue at rest opens a send only where its line stands among them.
  let mut notice_lines: Vec<Entry> = Vec::new();

  for record in records {
    if is_send_end(record) {
      after_end = Some(opened);
      opened = false;
      begun = false;
      notice_lines.clear();
      continue;
    }

    if let Some(line) = notice_line(record) {
      notice_lines.push(line);
    }

    // The record's mark that the send a taking off opened has begun. It is written down here, before the
    // accounting of the line, because the send a taking off opened most often begins on words handed over,
    // which the accounting below passes over as already counted.
    if opened && !begun && opens_send(record) {
      begun = true;
    }

    if let Some(counted) = after_end
      && handed_words(record)
    {
      if !counted && !opened {
        prompt_sends += 1;
      }

      after_end = None;
      continue;
    }

    if kind(record) != Some("queue-operation") {
      continue;
    }

    let entry = queued_entry(record);

    match text_of(record, "operation") {
      Some("enqueue") => match Entry::held_at(queue.make_contiguous(), &entry) {
        Some(held) => queue[held] = entry,
        None => queue.push_back(entry),
      },
      Some("remove") => {
        // The front goes where the record names nothing the queue holds: a removal read before the line it
        // removed is how a reader armed partway through a record sees one.
        let at = queue
          .iter()
          .position(|held| held.taken_off_by(&entry))
          .or_else(|| (!queue.is_empty()).then_some(0));
        let gone = at.and_then(|at| queue.remove(at));

        // A background task's notice the program took off its queue while it rests opened the send that notice
        // woke: its own line went in ahead of this one, and the round owes and waits for that send as it owes one
        // a taking off opened. Read with notices apart a notice opens no send of the round; a notice gone off
        // while the round's own send still works is answered inside it and opens none, which is what `opened`
        // holds here. The notice's line stands before this one, so the send it opened has begun. A removal at
        // rest whose notice wrote no line of its own since the last end opened nothing: a subagent's background
        // work goes off the main queue that way, and counting it would leave the round owing a send that never
        // comes, its job ended for silence after its last send had ended.
        if notices == Notices::Joined
          && after_end.is_some()
          && !opened
          && gone.as_ref().is_some_and(Entry::notice)
          && notice_lines.iter().any(|line| line.taken_off_by(&entry))
        {
          opened = true;
          begun = true;
          take_off_sends += 1;
        }
      }
      Some("popAll") => queue.clear(),
      Some("dequeue") => {
        let taken = queue.pop_front();
        let notice_taken = taken.as_ref().is_some_and(Entry::notice);

        // Read apart, a notice's taking off owes the round nothing, and it opens no send of its counting.
        if notices == Notices::Apart && notice_taken {
          continue;
        }

        // A taking off of an entry the record never showed queued opens no send, which is what a record read
        // from part of its way through holds: the round is not left owing a send none is coming for.
        if taken.is_some() && (!opened || begun) {
          opened = true;
          begun = false;
          take_off_sends += 1;
        }
      }
      _ => {}
    }
  }

  let queued_notices = queue.iter().filter(|entry| entry.notice()).count() as u64;
  let queued = match notices {
    Notices::Joined => queue.len() as u64,
    Notices::Apart => queue.len() as u64 - queued_notices,
  };

  Owed {
    queued,
    owed: 1 + take_off_sends + prompt_sends,
    queued_notices,
    take_off_sends,
  }
}

// The notice a line of the main conversation went in as, under the task it names: the program writes a
// background task's notice it takes up as a user line of its own. A notice a subagent's own work raised goes off
// the main queue too, but never goes into the main conversation as a line, and opens no send there.
fn notice_line(record: &Value) -> Option<Entry> {
  if kind(record) != Some("user") || is_true(record, "isSidechain") {
    return None;
  }

  let spoken = spoken_text(record);

  spoken
    .trim_start()
    .starts_with(NOTICE_MARK)
    .then(|| Entry::Notice(queued_task(&spoken).filter(|task| !task.is_empty())))
}

// Whether a queue operation queued a background task's notice rather than words handed over: the program
// writes the notice it queues whole.
fn holds_notice(record: &Value) -> bool {
  text_of(record, "content").is_some_and(|content| content.trim_start().starts_with(NOTICE_MARK))
}

// What a queue operation put in the program's queue: a background task's notice, under the task it names, or
// the words handed over. The task is all the queue reading asks of a notice and the only part of one taken
// out, since a queue line is read on every look of a send: it comes from the notice where the line still holds
// its words, and from the mark a reader past its floor left, which keeps the task for just this.
fn queued_entry(record: &Value) -> Entry {
  if !holds_notice(record) {
    return Entry::Word;
  }

  let named = text_of(record, "task")
    .map(str::to_owned)
    .or_else(|| queued_task(text_of(record, "content").unwrap_or_default()))
    .filter(|task| !task.is_empty());

  Entry::Notice(named)
}

// The task a queued notice names, which is all the queue reading needs of one.
fn queued_task(content: &str) -> Option<String> {
  static TASK: LazyLock<Regex> = LazyLock::new(|| tag("task-id"));

  TASK.captures(content).map(|found| found[1].to_owned())
}

// A queue operation as a reading of the whole record reads it ([`sends_owed`], [`rests_apart`]): what it did
// to the queue, and for a background task's notice the task it names — the one thing of its words a reader
// past its floor keeps, since the program keeps one notice of a task.
fn queue_mark(record: &Value) -> Value {
  let (content, task) = match queued_entry(record) {
    Entry::Word => ("", Value::Null),
    Entry::Notice(task) => (NOTICE_MARK, task.map_or(Value::Null, Value::String)),
  };

  serde_json::json!({
    "type": "queue-operation",
    "operation": record.get("operation").cloned().unwrap_or(Value::Null),
    "content": content,
    "task": task,
  })
}

/// Whether the record says a send the round owes is still coming that has written no end line
/// (docs/agent-control.md, 「What a round owes, read off the record」): a background task's notice stands
/// queued, which the program takes up as a send of its own no sooner than its own send has ended, or an entry
/// gone off the queue opened a send — a notice, or words handed over — and the end lines the record holds do
/// not reach past the sends opened so far. Entries gone off before the send the first of them opened had begun
/// opened one send, so the count is of entries gone off and not of every entry, and a round that is over holds
/// one end line more than it holds goings off — the send its prompt opened was opened by none of them — while a
/// send a going off opened is going the two stand equal. An entry the record never showed queued opens no send
/// and holds nothing; where a word still stands queued beside it, the count is the one the rest rule passes
/// over. Read with notices apart, a notice is no send the round owes.
pub fn send_coming(records: &[Value], notices: Notices) -> bool {
  let owed = sends_owed(records, notices);
  let ends = records.iter().filter(|record| is_send_end(record)).count() as u64;
  let queued_notice = notices == Notices::Joined && owed.queued_notices > 0;

  queued_notice || (owed.queued == 0 && ends > 0 && ends <= owed.take_off_sends)
}

/// Where the words given went into the record as a send's own first line, at or after `from`: the last such
/// place, which is where the round's answer is read from when a stop asked for a send of its own
/// (docs/sessions.md, 「The handoff a job's session leaves」).
pub fn words_handed_over(records: &[Value], from: usize, said: &str) -> Option<usize> {
  let round = records.get(from..)?;

  round
    .iter()
    .rposition(|record| {
      kind(record) == Some("user") && !is_true(record, "isSidechain") && spoken_text(record).contains(said)
    })
    .map(|at| at + from)
}

/// Whether a send wrote its end at or after `from`: the send that began there is over, whatever else the round
/// still owes. Where a stop asked for one send of its own, that send's end is what its waiter waits for, and a
/// background notice that came after it is no reason to lose the answer the send wrote
/// (docs/sessions.md, 「The handoff a job's session leaves」).
pub fn send_ended_since(records: &[Value], from: usize) -> bool {
  records.get(from..).is_some_and(|rest| rest.iter().any(is_send_end))
}

/// How many sends of the round wrote their `turn_duration` line, as the run log names the count: read
/// narrower than a send's end, which the stop a program writes also marks.
pub fn duration_ends(records: &[Value]) -> usize {
  records
    .iter()
    .filter(|record| kind(record) == Some("system") && text_of(record, "subtype") == Some("turn_duration"))
    .count()
}

/// Whether the record's end is the end of a round read this way, for the rule that ends a wait a count
/// would never finish ([`sends_owed`], [`send_coming`], docs/agent-control.md, 「What a round owes, read off
/// the record」): the last line of the conversation is a send's end, and no send the round owes stands
/// unwritten behind it.
pub fn at_round_end(records: &[Value], notices: Notices) -> bool {
  ends_on_send_end(records) && !send_coming(records, notices)
}

/// Whether the program's foreground is at rest, read off the record alone where a background task of its
/// own keeps its screen reading as working: the last line of the conversation, notices queued or taken up
/// inside a send passed over, is a send's end, and no word handed over still waits in its queue.
pub fn rests_apart(records: &[Value]) -> bool {
  let last = records.iter().rev().find(|record| {
    is_send_end(record)
      || matches!(kind(record), Some("user" | "assistant"))
      || (kind(record) == Some("queue-operation") && !holds_notice(record))
  });

  last.is_some_and(is_send_end) && sends_owed(records, Notices::Apart).queued == 0
}

/// Where a round of the program stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RoundState {
  Working,
  Ended,
  Interrupted,
}

// What one send of a round was opened by, for what its answer does to the round's.
#[derive(Clone, Copy, PartialEq, Eq)]
enum SendOf {
  Handed,
  Program,
  /// A notice of agency's own, and no other word handed over.
  Notice,
}

// The summary a compaction writes stands as a user line, and is nobody's words.
fn send_of(send: &[Value]) -> SendOf {
  let own = |record: &&Value| !is_true(record, "isCompactSummary");
  let mut words = send.iter().filter(own).filter(|record| handed_words(record)).peekable();

  if words.peek().is_none() {
    return SendOf::Program;
  }

  if !words.all(agency_notice) {
    return SendOf::Handed;
  }

  let opener = send.iter().filter(own).find(|record| opens_send(record));

  if opener.is_some_and(agency_notice) { SendOf::Notice } else { SendOf::Program }
}

// Whether words handed over are a notice of agency's own and nothing else, told by their text alone: a job's by
// the lead it went in behind, a chat's by the line and the words it stands in.
fn agency_notice(record: &Value) -> bool {
  let spoken = match absorbed_words(record) {
    Some(words) => words.to_owned(),
    None => spoken_text(record),
  };
  let text = spoken.trim();
  let lead = &RESIDENT_RUN.notice_lead;

  if text.starts_with(lead.as_str()) {
    return [&RESIDENT_RUN.joined_lead, &RESIDENT_RUN.pasted_lead, &RESIDENT_RUN.apart_lead]
      .iter()
      .all(|other| !text.contains(other.as_str()));
  }

  // A chat's words go in with nothing typed before them, so the program's tag around a paste can stand first.
  let mut lines = text
    .lines()
    .filter(|line| !line.starts_with("<pasted_content") && !line.starts_with("</pasted_content"))
    .peekable();

  lines.peek().is_some() && lines.all(chat_notice)
}

fn chat_notice(line: &str) -> bool {
  let chat = &TOOL_CLOCK.chat;
  let notices = [
    &DOOR_WORDS.chat.compacted,
    &chat.in_process_cut,
    &chat.cut,
    &chat.cut_background,
    &chat.repeat_words,
    &chat.failing_words,
  ];

  chat_words(line).is_some_and(|words| {
    notices
      .iter()
      .any(|notice| words.starts_with(notice.split('{').next().unwrap_or_default()))
  })
}

// The words of a line standing in the chat's one-line shape.
fn chat_words(line: &str) -> Option<&str> {
  let (head, rest) = DOOR_WORDS.chat.line.split_once("{time}")?;
  let (between, _) = rest.split_once("{words}")?;

  line.strip_prefix(head)?.split_once(between).map(|(_, words)| words)
}

/// A round of the program read out of what its record gained since it went in: where it stands, and
/// the answer built from its sends — a send opened by words handed over writes the reply again whole and
/// replaces it, a send the program opened on a background task's notice adds to it, or, read with notices
/// apart, is passed over, and a send a notice of agency's own opened adds to the answer before it, or, read
/// with notices apart, is passed over where one stands — with each send's answer it was built from, in order. A round with an
/// error in the answer's place answers nothing.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Round {
  pub state: RoundState,
  pub text: String,
  pub answers: Vec<SpannedAnswer>,
}

pub fn read_round(records: &[Value], notices: Notices) -> Round {
  // A round read on every look of a send is read for its answers alone: what else a send's reading
  // gathers, its spend and the work it left going, is read once, at the send's end.
  let errored = last_answer(records).0.is_some_and(|last| is_true(last, "isApiErrorMessage"));
  let Owed { queued, owed, .. } = sends_owed(records, notices);
  let mut ends: u64 = 0;
  let mut last_end: Option<usize> = None;
  let mut last_interrupt: Option<usize> = None;
  let mut answer = String::new();
  let mut answers: Vec<SpannedAnswer> = Vec::new();
  let mut from = 0;

  for (at, record) in records.iter().enumerate() {
    if is_send_end(record) {
      last_end = Some(at);
      ends += 1;

      let send = &records[from..=at];
      let text = answer_since(send, 0);

      if !text.is_empty() {
        let ended_at = stamp_ms(record);

        match (send_of(send), answers.last_mut()) {
          // A notice asks for no answer of its own, so what it drew never takes the place of one before it.
          (SendOf::Notice, Some(before)) => {
            if notices == Notices::Joined {
              answer = format!("{answer}\n\n{text}");
              before.text = format!("{}\n\n{text}", before.text);
              before.ended_at = ended_at;
            }
          }
          // Read with notices apart, a send the program opened on its own is no round's.
          (SendOf::Program, _) if notices == Notices::Apart => {}
          (by, _) => {
            let opened = if by == SendOf::Program { Opened::Program } else { Opened::Handed };

            answer = if answer.is_empty() || opened == Opened::Handed {
              text.clone()
            } else {
              format!("{answer}\n\n{text}")
            };
            answers.push(SpannedAnswer {
              text,
              opened,
              ended_at,
            });
          }
        }
      }

      from = at + 1;
    } else if kind(record) == Some("user") && spoken_text(record).starts_with(INTERRUPTED_MARK) {
      last_interrupt = Some(at);
    }
  }

  let interrupted = match (last_interrupt, last_end) {
    (Some(interrupt), Some(end)) => interrupt > end,
    (Some(_), None) => true,
    _ => false,
  };
  // Read with notices apart, the round is over once the last words it handed over are answered: every word
  // taken, and the send the last of them went into ended. Sends the program opened on its own are not counted.
  // Read with notices joined, it also owes the send each subagent, workflow or shell it put in the background
  // opens on its notice, so it is not over while one of them still goes.
  let ended = !interrupted
    && queued == 0
    && match notices {
      Notices::Joined => ends >= owed && !background_going(records),
      Notices::Apart => records
        .iter()
        .rposition(handed_words)
        .is_some_and(|at| records[at..].iter().any(is_send_end)),
    };

  Round {
    state: if interrupted {
      RoundState::Interrupted
    } else if ended {
      RoundState::Ended
    } else {
      RoundState::Working
    },
    text: if errored { String::new() } else { answer },
    answers: if errored { Vec::new() } else { answers },
  }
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

/// What a line of the record says about a child run: asked for, started, completed, failed or never
/// resolved, with the evidence that said so, and whether its id names a session of its own.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChildEvidence {
  pub id: String,
  pub state: &'static str,
  pub evidence: String,
}

/// Claude Code's own evidence of the child runs a send opens — a tool_use block, the structured result
/// beside a tool's return, the system lines a task writes. Plain tool text, an asynchronous launch's
/// acknowledgement included, is not evidence that a child finished: only a structured result or a task
/// notification says that. A task announces itself under a name of its own, and only the tool return
/// that launched it joins the two, so the pairing is kept for as long as the run lasts.
#[derive(Debug, Default)]
pub struct ChildReader {
  tasks: HashMap<String, String>,
}

impl ChildReader {
  pub fn read(&mut self, event: &Value, known: impl Fn(&str) -> bool) -> Vec<ChildEvidence> {
    let mut said = vec![];
    let evidence = |id: &str, state: &'static str, evidence: &str| ChildEvidence {
      id: id.to_owned(),
      state,
      evidence: evidence.to_owned(),
    };

    for block in blocks_of(event) {
      if text_of(block, "type") == Some("tool_use")
        && let Some(id) = text_of(block, "id")
        && matches!(text_of(block, "name"), Some("Agent" | "Task" | "Workflow"))
      {
        said.push(evidence(id, "requested", "claude.tool_use"));
      }

      let Some(called) =
        text_of(block, "tool_use_id").filter(|_| text_of(block, "type") == Some("tool_result"))
      else {
        continue;
      };

      if !known(called) {
        continue;
      }

      if is_true(block, "is_error") {
        said.push(evidence(called, "failed", "claude.tool_result.is_error"));
      }

      let result = event.get("toolUseResult");
      let status = result.and_then(|result| text_of(result, "status"));

      if result.and_then(|result| text_of(result, "agentId")).is_some() && status == Some("completed") {
        said.push(evidence(called, "completed", "claude.toolUseResult.completed"));
      } else if status == Some("async_launched") {
        said.push(evidence(called, "started", "claude.toolUseResult.async_launched"));

        let task =
          result.and_then(|result| text_of(result, "taskId").or_else(|| text_of(result, "agentId")));

        if let Some(task) = task {
          self.tasks.insert(task.to_owned(), called.to_owned());
        }
      }
    }

    if kind(event) != Some("system") {
      return said;
    }

    let task = text_of(event, "task_id");
    let Some(id) = text_of(event, "tool_use_id")
      .map(str::to_owned)
      .or_else(|| task.and_then(|task| self.tasks.get(task).cloned()))
      .filter(|id| !id.is_empty())
    else {
      return said;
    };

    if !known(&id) && !matches!(text_of(event, "task_type"), Some("local_agent" | "local_workflow")) {
      return said;
    }

    if let Some(task) = task {
      self.tasks.insert(task.to_owned(), id.clone());
    }

    if text_of(event, "subtype") == Some("task_started") {
      said.push(evidence(&id, "started", "claude.task_started"));
    }

    if text_of(event, "subtype") == Some("task_notification") {
      let status = event.get("status");
      let state = match status.and_then(Value::as_str) {
        Some("completed") => "completed",
        Some("failed") => "failed",
        _ => "unresolved",
      };
      let word = match status {
        Some(Value::String(word)) => word.clone(),
        None => "undefined".to_owned(),
        Some(other) => other.to_string(),
      };

      said.push(evidence(&id, state, &format!("claude.task_notification:{word}")));
    }

    said
  }
}
