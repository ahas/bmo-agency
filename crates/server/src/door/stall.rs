//! A send's progress kept as one moment (docs/agent-control.md, 「A run's tool calls are held to a clock」, a job's
//! send that makes no progress). The call clock judges one call at a time; this keeps, across every call and the
//! record between them, the last moment the send moved, and says once when it has stood still for the stall span
//! and again when it moves after that.
//!
//! Each read hands it what the clock saw: the record's new lines, a call's output grown with its last line, the
//! processor time a call's tree burned since the read before. A line alike one of the last few of its source,
//! every run of digits taken as one, is no progress, so a wait that keeps saying it still waits and a poll made
//! again and again with the same answer leave the moment where it was. It reads no file and no process itself:
//! the clock reads them, and every moment is handed in.

use std::collections::{HashMap, VecDeque};
use std::hash::{DefaultHasher, Hash as _, Hasher as _};

use policy::tool_clock::TOOL_CLOCK;
use serde_json::Value;

/// How many calls begun and unanswered the clock keeps its answers against at most: a send's parallel
/// calls, with room; beyond it the oldest wait for the next send's reads.
const PENDING_CALLS: usize = 64;
// How many of a job's latest call-and-answer pairs the alike count reads: a loop cycling through several calls
// repeats each of them within it, while a call a long job makes now and then, answered alike, does not.
const RECENT_PAIRS: usize = 60;

/// The numbers a send's stall is judged by.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StallClock {
  /// How long the send may make no progress before it is told.
  pub after_ms: i64,
  /// How long a send that is ended for standing still may make no progress while its program rests.
  pub end_at_rest_ms: i64,
  /// The same while its program works or waits on its own background work.
  pub end_working_ms: i64,
  /// The share of one processor, in percent, above which a tree's processor time is progress.
  pub idle_cpu_percent: u64,
  /// How many last lines of a source a new one is compared with.
  pub recent: usize,
  /// How many last lines of what a call waits on are told.
  pub lines: usize,
  /// How many characters of a call's command and of each line are told.
  pub chars: usize,
}

impl StallClock {
  /// The numbers the policy names.
  pub fn policy() -> Self {
    let stall = &TOOL_CLOCK.stall;

    let ms = |seconds: u64| i64::try_from(seconds).unwrap_or(i64::MAX / 1_000).saturating_mul(1_000);

    Self {
      after_ms: ms(stall.after_seconds),
      end_at_rest_ms: ms(stall.end_at_rest_seconds),
      end_working_ms: ms(stall.end_working_seconds),
      idle_cpu_percent: TOOL_CLOCK.call.silent.idle_cpu_percent,
      recent: stall.recent,
      lines: stall.lines,
      chars: stall.chars,
    }
  }
}

/// How long a send that is ended for standing still has stood, followed look by look.
#[derive(Clone, Debug, Default)]
pub struct Standstill {
  // Since when its program has rested or stood on a question with no work of its own going.
  rested_since: Option<i64>,
}

impl Standstill {
  /// Why a send that last moved at `moved_at` is ended as stalled at this look, `working` where its program
  /// works or waits on background work of its own; none while it has time left, or where nothing of it has been
  /// read. The span at rest counts from the later of its last move and its coming to rest, and the span at
  /// work from its last move however its looks changed between.
  pub fn ended(
    &mut self,
    clock: &StallClock,
    moved_at: Option<i64>,
    now: i64,
    working: bool,
  ) -> Option<String> {
    if working {
      self.rested_since = None;
    }

    let rested_since = (!working).then(|| *self.rested_since.get_or_insert(now));
    let moved_at = moved_at?;
    let over_working = now.saturating_sub(moved_at) >= clock.end_working_ms;
    let over_at_rest =
      rested_since.is_some_and(|since| now.saturating_sub(since.max(moved_at)) >= clock.end_at_rest_ms);

    (over_working || over_at_rest).then(|| {
      let minutes = (now.saturating_sub(moved_at) / 60_000).to_string();

      policy::fill_marks(&TOOL_CLOCK.stall.end_why, &[("minutes", &minutes)])
    })
  }
}

/// One running call a stalled send waits on: its tool and command, and the last lines of what it waits on.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Waits {
  pub tool: String,
  pub lines: Vec<String>,
  /// What the resting round's watch knows of a command the round waits on, none for a call the send works.
  pub resting: Option<RestingWait>,
}

/// A command a resting round waits on, as its reader must check it: how long it has run, and the log its output
/// really reaches with the moment that grew, its last lines and what the runner counted (`LogRead`).
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RestingWait {
  pub minutes: i64,
  pub log: Option<super::tool_clock::runlog::LogRead>,
}

/// A send that has made no progress since `since`, told at `at`, and the calls it waits on, none where the
/// model's own send is what stands.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Stalled {
  pub since: i64,
  pub at: i64,
  pub waits: Vec<Waits>,
}

/// What became of a send's progress: it stalled, or it moved again after a stall was told.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum StallChange {
  Stalled(Stalled),
  Resumed,
}

/// The key two lines are alike by: the line with every run of digits taken as one and its spaces flattened.
pub fn alike(text: &str) -> u64 {
  let mut hasher = DefaultHasher::new();
  let mut digits = false;

  for word in text.split_whitespace() {
    for one in word.chars() {
      if one.is_ascii_digit() {
        if !digits {
          '#'.hash(&mut hasher);
        }

        digits = true;
      } else {
        digits = false;
        one.hash(&mut hasher);
      }
    }

    digits = false;
    ' '.hash(&mut hasher);
  }

  hasher.finish()
}

// The last few lines of one source, by their keys.
#[derive(Clone, Debug, Default)]
struct Recent(VecDeque<u64>);

impl Recent {
  // Whether the line is unlike every one kept, kept now as the newest either way.
  fn new_line(&mut self, key: u64, size: usize) -> bool {
    let new = !self.0.contains(&key);

    self.0.retain(|kept| *kept != key);
    self.0.push_back(key);

    while self.0.len() > size.max(1) {
      self.0.pop_front();
    }

    new
  }
}

/// Where a job's alike-call run stood when a send of it last ended, kept by its caller so the count goes on
/// across the job's sends and restarts (docs/agent-control.md, 「A call made again and again is told in the
/// send」). Its two keys are the clock's own hashes, held as text between sends of a job.
#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct CallRun {
  /// The key of the last call of the run, as text; none before the first pair.
  pub call: Option<String>,
  /// The key of the answer that last came to it, as text.
  pub answer: Option<String>,
  /// How many alike pairs in a row the run holds so far.
  pub repeats: usize,
  /// Whether the run's tell and stop were already said, so a later session of the same job says each
  /// once and not again for the same crossing.
  #[serde(default)]
  pub told_say: bool,
  #[serde(default)]
  pub told_stop: bool,
  /// The job's latest call-and-answer pairs, the most recent last, so a loop cycling through several calls
  /// counts each of them whatever stands between.
  #[serde(default)]
  pub pairs: Vec<(String, String)>,
}

impl CallRun {
  /// The run's words, as its caller keeps them between sends: JSON, or none where nothing has been read.
  pub fn words(&self) -> Option<String> {
    (self.repeats > 0 || self.call.is_some()).then(|| serde_json::to_string(self).unwrap_or_default())
  }

  /// The run its caller's words carry, none where they name none or read as none.
  pub fn read(words: &str) -> Option<Self> {
    serde_json::from_str(words).ok()
  }
}

// The key's text form: a hash as the caller may hold it across sends.
fn keyed(key: u64) -> String {
  key.to_string()
}

// A key read back, none where its text is not one.
fn unkeyed(text: Option<&String>) -> Option<u64> {
  text.and_then(|text| text.parse().ok())
}

/// A send's progress over its reads.
#[derive(Debug)]
pub struct Progress {
  clock: StallClock,
  // The last moment the send moved; none before the first read of its record.
  moved_at: Option<i64>,
  // How many lines of the record have been read.
  read: usize,
  said: Recent,
  wrote: HashMap<String, Recent>,
  sizes: HashMap<String, u64>,
  told: bool,
  // Whether a stall may stand told from before this watch began, so its first progress withdraws it.
  maybe_told: bool,
  changes: VecDeque<StallChange>,
  // The last tool call and its answer, how many times in a row they came alike, and the runs to tell.
  last_call: Option<u64>,
  last_answer: Option<u64>,
  // The calls begun and not yet answered, by the id that ties each answer to its call: a program that
  // makes several calls at once answers them in its own order, and each answer is counted against its
  // own call, never against whichever one was written last.
  pending: VecDeque<(String, u64)>,
  repeats: usize,
  repeated: VecDeque<usize>,
  // Whether this run's tell and stop have been said: once each, however far one read leaves the count —
  // a watch carried or taken up reads a whole record at once and can cross a threshold between reads.
  told_say: bool,
  told_stop: bool,
  // The alike-call run as its caller last took it; asked again only once a pair has changed it.
  kept: Option<CallRun>,
  // The job's latest call-and-answer pairs, the most recent last.
  pairs: VecDeque<(u64, u64)>,
}

impl Progress {
  pub fn new(clock: StallClock) -> Self {
    Self {
      clock,
      moved_at: None,
      read: 0,
      said: Recent::default(),
      wrote: HashMap::new(),
      sizes: HashMap::new(),
      told: false,
      maybe_told: false,
      changes: VecDeque::new(),
      last_call: None,
      last_answer: None,
      pending: VecDeque::new(),
      repeats: 0,
      repeated: VecDeque::new(),
      told_say: false,
      told_stop: false,
      kept: None,
      pairs: VecDeque::new(),
    }
  }

  /// A watch that carries on the alike-call run an earlier send of the same job left, so a loop of alike
  /// calls spread over the job's sends still reaches its counts. The run it starts on is its caller's own,
  /// so it is offered back only once a pair has moved it.
  pub fn carried(clock: StallClock, run: Option<CallRun>) -> Self {
    match run {
      Some(run) => Self {
        last_call: unkeyed(run.call.as_ref()),
        last_answer: unkeyed(run.answer.as_ref()),
        repeats: run.repeats,
        told_say: run.told_say,
        told_stop: run.told_stop,
        pairs: run
          .pairs
          .iter()
          .filter_map(|(call, answer)| Some((unkeyed(Some(call))?, unkeyed(Some(answer))?)))
          .collect(),
        kept: Some(run),
        ..Self::new(clock)
      },
      None => Self::new(clock),
    }
  }

  /// A watch that takes up a send already going, as after a restart: a stall told before it began may stand, so
  /// the send's first progress is said as a move after one.
  pub fn taken_up(clock: StallClock) -> Self {
    Self {
      maybe_told: true,
      ..Self::new(clock)
    }
  }

  /// A taken-up watch that also carries the alike-call run its job left, as after a restart.
  pub fn taken_up_carried(clock: StallClock, run: Option<CallRun>) -> Self {
    let mut progress = Self::carried(clock, run);

    progress.maybe_told = true;

    progress
  }

  /// The alike-call run as it stands, for its caller to keep between the job's sends.
  pub fn call_run(&self) -> CallRun {
    CallRun {
      call: self.last_call.map(keyed),
      answer: self.last_answer.map(keyed),
      repeats: self.repeats,
      told_say: self.told_say,
      told_stop: self.told_stop,
      pairs: self.pairs.iter().map(|(call, answer)| (keyed(*call), keyed(*answer))).collect(),
    }
  }

  /// The alike-call run, where a pair has changed it since this was last asked.
  pub fn take_call_run(&mut self) -> Option<CallRun> {
    let run = self.call_run();

    (self.kept.as_ref() != Some(&run)).then(|| {
      self.kept = Some(run.clone());

      run
    })
  }

  /// The numbers it judges by.
  pub fn clock(&self) -> &StallClock {
    &self.clock
  }

  /// The last moment the send moved, none before its record was first read.
  pub fn moved_at(&self) -> Option<i64> {
    self.moved_at
  }

  pub(super) fn moved(&mut self, now: i64) {
    self.moved_at = Some(now);

    if self.told || self.maybe_told {
      self.changes.push_back(StallChange::Resumed);
    }

    self.told = false;
    self.maybe_told = false;
  }

  /// The send's program rests on work of its own, which the rest's watch judges from here: a stall not yet
  /// taken is dropped, the span counts from `now`, and the first progress withdraws what the rest may have told.
  pub fn hand_to_rest(&mut self, now: i64) {
    self.changes.retain(|change| *change == StallChange::Resumed);
    // Unset until the record was first read, which must stay the first read.
    self.moved_at = self.moved_at.map(|_| now);
    self.told = false;
    self.maybe_told = true;
  }

  /// The record read: its lines from `from`, past those already read. A text, a tool call or a tool's result the
  /// model's send wrote is progress where it is unlike the last few. The first read only learns them, and counts
  /// the send's last progress from the time of the last such line, else from now.
  pub fn records(&mut self, records: &[Value], from: usize, now: i64) {
    let first = self.moved_at.is_none();
    // The last line read may have been read while it was still being written, so it is read again.
    let start = from.max(self.read.saturating_sub(1)).min(records.len());
    let mut last_at = None;
    let mut moved = false;

    // The line read again was counted as calls before.
    let fresh = from.max(self.read).min(records.len());

    for (at, record) in records.iter().enumerate().skip(start) {
      for key in said_keys(record) {
        moved |= self.said.new_line(key, self.clock.recent);
        last_at = stamp_of(record).or(last_at);
      }

      if at >= fresh {
        self.count_calls(record, !first);
      }
    }

    self.read = records.len();

    if first {
      self.moved_at = Some(last_at.unwrap_or(now).min(now));
    } else if moved {
      self.moved(now);
    }
  }

  // The tool calls and answers of one record line counted: a call alike the last, answered alike the last, makes
  // a run one longer, and a run reaching the policy's count is told once, where `tells`. Each answer is tied to
  // its own call by the id the program gives both, so calls made side by side pair as they should and a run is
  // not broken by an answer arriving for a call other than the last written.
  fn count_calls(&mut self, record: &Value, tells: bool) {
    for (call, id, key) in call_keys(record) {
      if call {
        self.pending.push_back((id, key));

        while self.pending.len() > PENDING_CALLS {
          self.pending.pop_front();
        }

        continue;
      }

      let Some(at) = self.pending.iter().position(|(held, _)| *held == id) else { continue };
      let Some((_, made)) = self.pending.remove(at) else { continue };

      let alike = self.last_call == Some(made) && self.last_answer == Some(key);

      self.repeats = if alike { self.repeats + 1 } else { 1 };
      self.last_call = Some(made);
      self.last_answer = Some(key);
      // The run moved, so its caller is owed it again.
      self.kept = None;

      // The same call answered the same among the job's latest pairs, so a loop that cycles through several calls
      // reaches the counts as one repeating a single call does.
      let pair = (made, key);

      self.pairs.push_back(pair);

      while self.pairs.len() > RECENT_PAIRS {
        self.pairs.pop_front();
      }

      let spread = self.pairs.iter().filter(|held| **held == pair).count();

      let count = self.repeats.max(spread);

      if !alike && spread < TOOL_CLOCK.stall.repeat_say {
        self.told_say = false;
        self.told_stop = false;
      }

      // Each threshold of a run is said once, whatever count a read left it standing at: a telling read
      // that finds the run past a threshold it has not told tells it there and then.
      if tells && !self.told_say && count >= TOOL_CLOCK.stall.repeat_say {
        self.told_say = true;
        self.repeated.push_back(TOOL_CLOCK.stall.repeat_say);
      }

      if tells && !self.told_stop && count >= TOOL_CLOCK.stall.repeat_stop {
        self.told_stop = true;
        self.repeated.push_back(TOOL_CLOCK.stall.repeat_stop);
      }
    }
  }

  /// The next run of alike calls to tell in the send, by how many it holds.
  pub fn take_repeated(&mut self) -> Option<usize> {
    self.repeated.pop_front()
  }

  /// A source of output read at `size`: a call's output, the file the job's own work writes, a subagent's
  /// record. Grown, it is progress where its last line, where `last_line` reads one, is unlike the last few it
  /// wrote; the first read of a source only learns it. The line is read only where the source is new or grew.
  pub fn output(&mut self, source: &str, size: u64, last_line: impl FnOnce() -> Option<String>, now: i64) {
    let was = self.sizes.insert(source.to_owned(), size);
    let grown = was.is_some_and(|was| size > was);

    if !grown && was.is_some() {
      return;
    }

    let recent = self.clock.recent;
    let new = match last_line() {
      Some(line) => self.wrote.entry(source.to_owned()).or_default().new_line(alike(&line), recent),
      None => true,
    };

    if grown && new {
      self.moved(now);
    }
  }

  /// A source no longer read, forgotten.
  pub fn forget(&mut self, source: &str) {
    self.sizes.remove(source);
    self.wrote.remove(source);
  }

  /// A tree that burned `burned_ms` of processor time across `span_ms`: progress where that is above the idle
  /// share of one processor.
  pub fn burned(&mut self, burned_ms: i64, span_ms: i64, now: i64) {
    let limit = i64::try_from(self.clock.idle_cpu_percent).unwrap_or(i64::MAX);

    if span_ms > 0 && burned_ms.saturating_mul(100) > limit.saturating_mul(span_ms) {
      self.moved(now);
    }
  }

  /// The send judged at `now`: told once it has made no progress for the stall span, unless `known`, the
  /// supervisor already holding what it waits on. `waits` is read only where it is told.
  pub fn judge(&mut self, now: i64, known: bool, waits: impl FnOnce() -> Vec<Waits>) {
    let Some(since) = self.moved_at else { return };

    if self.told || known || now - since < self.clock.after_ms {
      return;
    }

    self.told = true;
    self.changes.push_back(StallChange::Stalled(Stalled {
      since,
      at: now,
      waits: waits(),
    }));
  }

  /// The next change to tell, oldest first.
  pub fn take(&mut self) -> Option<StallChange> {
    self.changes.pop_front()
  }
}

// The keys of what a record line holds of the model's send: each text, each tool call by its tool and input,
// and each tool's result by what it answered. A thinking block, a line of the program's own and words put into
// the send hold none.
fn said_keys(record: &Value) -> Vec<u64> {
  let kind = record.get("type").and_then(Value::as_str);
  let Some(blocks) = record.pointer("/message/content").and_then(Value::as_array) else {
    return vec![];
  };

  blocks
    .iter()
    .filter_map(|block| match (kind, block.get("type").and_then(Value::as_str)) {
      (Some("assistant"), Some("text")) => block
        .get("text")
        .and_then(Value::as_str)
        .filter(|text| !text.trim().is_empty())
        .map(alike),
      (Some("assistant"), Some("tool_use")) => Some(alike(&format!(
        "{} {}",
        block.get("name").and_then(Value::as_str).unwrap_or_default(),
        what_it_does(block.get("input").unwrap_or(&Value::Null))
      ))),
      (Some("user"), Some("tool_result")) => Some(alike(&match block.get("content") {
        Some(Value::String(text)) => text.clone(),
        Some(other) => other.to_string(),
        None => String::new(),
      })),
      _ => None,
    })
    .collect()
}

// The tool calls and answers a record line holds, in order: true for a call keyed by its tool and what it does,
// false for an answer keyed by what it answered, each with the id that ties an answer to its call. A block
// without the id its kind must carry names nothing and is passed over.
fn call_keys(record: &Value) -> Vec<(bool, String, u64)> {
  let kind = record.get("type").and_then(Value::as_str);
  let Some(blocks) = record.pointer("/message/content").and_then(Value::as_array) else {
    return vec![];
  };

  blocks
    .iter()
    .filter_map(|block| match (kind, block.get("type").and_then(Value::as_str)) {
      (Some("assistant"), Some("tool_use")) => Some((
        true,
        block.get("id").and_then(Value::as_str)?.to_owned(),
        alike(&format!(
          "{} {}",
          block.get("name").and_then(Value::as_str).unwrap_or_default(),
          what_it_does(block.get("input").unwrap_or(&Value::Null))
        )),
      )),
      (Some("user"), Some("tool_result")) => Some((
        false,
        block.get("tool_use_id").and_then(Value::as_str)?.to_owned(),
        alike(&match block.get("content") {
          Some(Value::String(text)) => text.clone(),
          Some(other) => other.to_string(),
          None => String::new(),
        }),
      )),
      _ => None,
    })
    .collect()
}

// A tool call's input less the words it says of itself: a shell call's `description` changes from one try to the
// next while the command stays the same, so the same command made again with new words is no progress.
fn what_it_does(input: &Value) -> Value {
  let mut kept = input.clone();

  if let Some(fields) = kept.as_object_mut() {
    fields.remove("description");
  }

  kept
}

fn stamp_of(record: &Value) -> Option<i64> {
  record
    .get("timestamp")
    .and_then(Value::as_str)
    .and_then(|stamp| chrono::DateTime::parse_from_rfc3339(stamp).ok())
    .map(|stamp| stamp.timestamp_millis())
}
