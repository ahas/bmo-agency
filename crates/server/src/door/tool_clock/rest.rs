//! A command the round rests on, held to the same clock as a call the send is working (docs/agent-control.md,
//! 「A command the round rests on is held to the same clock」). A send that ends its answer while a shell of its
//! own still runs leaves the round waiting: the program rests, the record writes nothing, and the call clock's
//! own reads stand idle, since they read the calls a record holds open and a background command's call was
//! answered the moment it moved. So this reads what the round waits on — the shells its record left running,
//! each found in the program's tree by the output file the program writes for it — and holds it to the same two
//! readings: a command that writes no output and burns under the idle share across the silent window is asked
//! about, and a round that makes no progress for the stall span is told as stalled.
//!
//! Two readings of the working clock stand aside here. A command is never cut for its stall or its silence:
//! nothing at rest is cut by a clock, and only a verdict on its ask stops its processes, with words put into
//! the resting program. And a command that holds a socket listened on — a dev server or a stand-in the job
//! merely keeps up — is asked about by nobody, however still it stands: its stillness is what keeping it up
//! looks like, and the stall telling is where the orderer learns the round has not moved.
//!
//! What moves the round's progress is read the same way as for a working send: the command's own output grown
//! with a new last line, its tree burning over the idle share, and, where the command waits on the job's own
//! work in the background, that work's file grown or the process writing it burning. A wait on work that still
//! moves is therefore left alone, exactly as a wait in the foreground is. One reading is the rest's own: a run that
//! takes a turn at the machine (`[stall] turn_runs`) is progress for as long as it is alive, since it may print
//! nothing new while it queues.

use super::Proc;
use std::collections::{BTreeMap, HashSet, VecDeque};

use std::path::Path;

use policy::tool_clock::TOOL_CLOCK;
use serde_json::{Value, json};

use super::super::stall::{StallChange, StallClock};
use super::{
  Answered, Call, CallVerdict, ClockEvent, ClockNote, FinishedRun, LogRead, Progress, SHELL, SilentCall,
  ToolClock, ToolUse, awaited_work, cpu_read, holds_listener, idle_percent, made_progress, on_output,
  read_activity, scan, work_progress,
};
use crate::run_waits::LogFacts;
use crate::worker_session::warmth;

/// One command a resting round waits on, as its record names it: the task the program runs it under, the
/// command it runs, and the moment the call that moved it into the background was made, none where the
/// record names no moment.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RestCall {
  pub task: String,
  pub command: String,
  pub description: Option<String>,
  pub started_at: Option<i64>,
}

impl RestCall {
  /// Where the command stands in the clock, beside the calls of the record it shares a program with: no record
  /// holds its call open, so it is keyed by the task the program named it under.
  pub fn id(&self) -> String {
    format!("rest/{}", self.task)
  }

  /// The command as the clock reads a call: its tool, and its command line as the call's own input.
  fn as_use(&self) -> ToolUse {
    ToolUse {
      id: self.id(),
      name: SHELL.to_owned(),
      input: json!({ "command": self.command }),
      started_at: self.started_at,
    }
  }
}

/// One command a resting round waits on whose own log keeps reporting failures, held for its telling before
/// that run has ended: the task, the command, how long it has run, and what its log says.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FailingCommand {
  pub task: String,
  pub command: String,
  pub minutes: i64,
  pub log: LogRead,
}

/// The round's background commands, held to the call clock while its program rests on them. The ask, its
/// verdict and the round's progress stand in the same reads a working send's calls are kept by, so a command is
/// asked about in the same words and a stall is told once in the same notice.
#[derive(Debug)]
pub struct RestClock {
  // The working clock's own state, held for these commands alone: its call map, its silent queue, the asks to
  // close and the round's progress as one moment.
  watch: super::Watch,
  // The commands whose failures have been told already, so one rest tells each of them once, and those waiting
  // to be carried out.
  told: HashSet<String>,
  failing: VecDeque<FailingCommand>,
  // The commands whose runs came to their end while the round rested, to hand to the caller's record of the
  // job's checks.
  finished: VecDeque<FinishedRun>,
  // The tasks whose processes the last reading of the tree found.
  standing: HashSet<String>,
  warmed: Warmed,
}

// What this rest has been put to keep its cache: the commands it was counted over, how many times, and the answer
// the last one followed, so one cooling answer is followed once.
#[derive(Debug, Default)]
struct Warmed {
  tasks: HashSet<String>,
  times: u32,
  after: i64,
}

// The program's process tree as one look scanned it.
struct Tree {
  procs: Vec<Proc>,
  program: i32,
  // Whether the program stands at a question of its own.
  blocked: bool,
  now: i64,
}

impl RestClock {
  /// A rest read over a round whose stall the send's own clock may already have told: the first movement then
  /// is said as a move after a stall, so the standing notice is let go and nothing is told twice. `stall` is the
  /// span the round's progress is judged by, the same its caller holds its working calls to.
  pub fn taken_up(clock: ToolClock, stall: StallClock) -> Self {
    Self {
      watch: super::Watch::stalling(clock, Progress::taken_up(stall)),
      told: HashSet::new(),
      failing: VecDeque::new(),
      finished: VecDeque::new(),
      standing: HashSet::new(),
      warmed: Warmed::default(),
    }
  }

  /// Those of `calls` whose processes the last look found: a record names a command until its notice comes,
  /// though its processes may be gone.
  pub fn standing(&self, calls: &[RestCall]) -> Vec<RestCall> {
    calls.iter().filter(|call| self.standing.contains(&call.task)).cloned().collect()
  }

  /// The words to put into the resting program to keep its cache while `calls` still run, none where its last
  /// answer in `records` is not about to cool or this rest has had its count of them. A rest on none of the
  /// commands counted over is a new one.
  pub fn keep_warm(
    &mut self,
    provider: &str,
    calls: &[RestCall],
    records: &[Value],
    now: i64,
  ) -> Option<&'static str> {
    if calls.is_empty() {
      return None;
    }

    let answered = warmth::cooling(provider, records, now)?;

    if !calls.iter().any(|call| self.warmed.tasks.contains(&call.task)) {
      self.warmed.times = 0;
    }

    self.warmed.tasks = calls.iter().map(|call| call.task.clone()).collect();

    if answered == self.warmed.after || self.warmed.times >= TOOL_CLOCK.round.keep_warm_times {
      return None;
    }

    self.warmed.after = answered;
    self.warmed.times += 1;

    Some(&TOOL_CLOCK.round.keep_warm_words)
  }

  /// The round's record read at `now`, so its last progress is the moment its last line says rather than the
  /// moment the rest began. A line of a send the resting program opened on a notice is progress and moves the
  /// stall span along with everything else.
  pub fn note_records(&mut self, records: &[Value], from: usize, now: i64) {
    self.watch.progress.records(records, from, now);
  }

  /// The last moment the round moved, none before its record was first read.
  pub fn moved_at(&self) -> Option<i64> {
    self.watch.moved_at()
  }

  /// The subagents' own records beside the round's record read, at most once a look: a subagent the round
  /// launched writes into a record of its own while it goes, and the round's own record says nothing of it, so
  /// one grown is the round's progress and a round waiting on one is not standing still.
  pub fn note_subagents(&mut self, record: &Path, now: i64) {
    self.watch.subagent_records(record, now);
  }

  /// The commands read against the program's tree once, and the round judged with them: what the clock has to
  /// say, as the lines a log keeps. [`RestClock::note_records`] is called with the round's record before this.
  /// `blocked` says the program stands at a question of its own, which no live run under it moves on.
  pub async fn look(
    &mut self,
    name: &str,
    program: i32,
    calls: &[RestCall],
    blocked: bool,
    now: i64,
  ) -> Vec<ClockNote> {
    let uses: Vec<ToolUse> = calls.iter().map(RestCall::as_use).collect();
    // A command whose record names no moment began, as far as the clock can tell, when it first saw it.
    let starts: Vec<i64> = calls
      .iter()
      .map(|handed| {
        handed
          .started_at
          .or_else(|| self.watch.calls.get(&handed.id()).map(|call| call.started_at))
          .unwrap_or(now)
      })
      .collect();

    self.note_rests(name, calls, &starts);
    self.retire(calls, now);
    self.adopt(&uses, calls, &starts, now);

    if now.saturating_sub(self.watch.last_look) < self.watch.clock.look_ms {
      return vec![];
    }

    self.watch.last_look = now;

    let tree = Tree {
      procs: scan(),
      program,
      blocked,
      now,
    };
    let mut lines = vec![];

    self.standing.clear();

    for (used, handed) in uses.iter().zip(calls) {
      self.read_command(name, used, handed, &tree, &mut lines);
    }

    self.note_logs(name, calls);
    self.watch.hand_over_silent(&uses, now);
    self.watch.judge_stall(&uses, now);

    lines
  }

  fn note_rests(&self, name: &str, calls: &[RestCall], starts: &[i64]) {
    // What the round rests on is kept as the record names it, before any gate of this look: a person reading what
    // the job waits on is told each command and from when whether the look reads its log yet or not.
    crate::run_waits::note_rests(
      name,
      calls
        .iter()
        .zip(starts)
        .map(|(handed, &at)| crate::run_waits::RestRun {
          task: handed.task.clone(),
          command: handed.command.clone(),
          description: handed.description.clone(),
          at,
        })
        .collect(),
    );
  }

  // Each command the clock does not hold yet, taken on as a background call.
  fn adopt(&mut self, uses: &[ToolUse], calls: &[RestCall], starts: &[i64], now: i64) {
    for ((used, handed), &started_at) in uses.iter().zip(calls).zip(starts) {
      self.watch.calls.entry(used.id.clone()).or_insert_with(|| Call {
        name: SHELL.to_owned(),
        summary: used.summary(),
        command: Some(handed.command.clone()),
        asked_as: format!("{SHELL} {}", used.summary_of(self.watch.clock.silent.ask_chars))
          .trim_end()
          .to_owned(),
        started_at,
        output_changed_at: started_at,
        last_progress_at: now,
        background: true,
        ..Call::default()
      });
    }
  }

  // One command the round rests on read against the program's tree and its log.
  fn read_command(
    &mut self,
    name: &str,
    used: &ToolUse,
    handed: &RestCall,
    tree: &Tree,
    lines: &mut Vec<ClockNote>,
  ) {
    let &Tree {
      ref procs,
      program,
      blocked,
      now,
    } = tree;
    let Some(call) = self.watch.calls.get_mut(&used.id) else { return };
    let owned = on_output(procs, program, &handed.task);

    // Nothing of the command stands in the tree: its processes have gone and its notice is on its way, and
    // with nothing to read there is nothing to judge.
    if owned.is_empty() {
      return;
    }

    self.standing.insert(handed.task.clone());

    cpu_read(call, &owned, now);
    read_activity(call, &owned, now, self.watch.clock.silent.window_ms);
    made_progress(&mut self.watch.progress, call, now);

    if !blocked && owned.iter().any(|proc| takes_a_turn(&proc.cmdline)) {
      self.watch.progress.moved(now);
    }

    if let Some((path, writer)) = awaited_work(procs, program, &owned, used) {
      call.awaited_at = now;
      work_progress(&mut self.watch.progress, call, procs, &path, writer, now);
      call.work = Some(super::WaitedWork {
        path,
        moved_at: now,
      });
    }

    // A command gone silent and idle is asked whether it is a server before it is handed over: the reading
    // looks at the machine's sockets, so it is made only where an ask would otherwise open.
    if idle_percent(call, now, &self.watch.clock).is_some() {
      call.serves = holds_listener(&call.pids);
    }

    // The log the command's output really reaches, read for what its reader has to check: which of the files
    // its tree writes is the run's own log, when that grew, its last lines, and what the runner counted.
    let (keep, chars) = (self.watch.progress.clock().lines, self.watch.progress.clock().chars);
    let written = call.last_written.clone().or_else(|| call.outputs.keys().next().cloned());

    call.log = call.log_watch.read(&call.pids, written.as_deref(), now, keep, chars);

    // A run whose log keeps reporting failures is told before it ends, once over this rest. A job resting on
    // it reads as a job making progress, since its log grows, and a reader looking only for growth would call
    // such a run healthy.
    let failed = call.log.as_ref().and_then(|log| log.counts).is_some_and(|counts| counts.failed > 0);

    if failed && self.told.insert(handed.task.clone()) {
      self.failing.push_back(FailingCommand {
        task: handed.task.clone(),
        command: handed.command.clone(),
        minutes: (now - call.started_at).max(0) / 60_000,
        log: call.log.clone().unwrap_or_default(),
      });
    }

    if !call.started_said {
      call.started_said = true;
      call.still_said_at = now;
      lines.push(call.note(name, &used.id, Some(now - call.started_at), ClockEvent::Started));
    }
  }

  fn note_logs(&self, name: &str, calls: &[RestCall]) {
    // What each command the round rests on came to in its own log, kept for the read that tells a person what
    // their job waits on. Only the moments and the counts stand there: the log's path is this machine's, and what
    // a reader weighs is how far the run has come and when it last wrote.
    let read: BTreeMap<String, LogFacts> = calls
      .iter()
      .filter_map(|handed| {
        let log = self.watch.calls.get(&handed.id())?.log.as_ref()?;

        Some((
          handed.task.clone(),
          LogFacts {
            wrote_at: log.grew_at,
            passed: log.counts.map(|counts| counts.passed as i64),
            failed: log.counts.map(|counts| counts.failed as i64),
          },
        ))
      })
      .collect();

    crate::run_waits::note_logs(name, read);
  }

  /// The commands the round no longer rests on are over: what stood asked about on each is closed, and each is
  /// handed over as a finished run with what its log counted. Called with the commands the round still rests on,
  /// also where the round no longer rests at all, so a run that ended while the program woke is handed over
  /// then rather than at some later rest.
  pub fn retire(&mut self, calls: &[RestCall], now: i64) {
    self.watch.calls.retain(|id, call| {
      if calls.iter().any(|handed| handed.id() == *id) {
        return true;
      }

      // The command's notice came, or its round is over: whatever stood asked about on it is closed as ended,
      // and what it wrote is no longer read as the round's progress.
      if call.asked {
        self.watch.closed_asks.push(id.clone());
      }

      for path in call.outputs.keys() {
        self.watch.progress.forget(path);
      }

      // What the run counted is read once more as it goes: a runner prints its summary as it ends, after the
      // last look found its processes standing, so the counts the looks kept are those of a run still going.
      if let Some(command) = &call.command {
        let counts = call
          .log_watch
          .last_counts(call.last_written.as_deref(), self.watch.progress.clock().chars)
          .or_else(|| call.log.as_ref().and_then(|log| log.counts));

        self.finished.push_back(FinishedRun {
          command: command.clone(),
          started_at: call.started_at,
          at: now,
          rested: true,
          errored: None,
          counts,
        });
      }

      false
    });
  }

  /// A command gone silent and idle, or one whose ask stands, to hand to the caller's overtime policy; its
  /// answer goes back through [`RestClock::answer`].
  pub fn take_silent(&mut self) -> Option<SilentCall> {
    self.watch.take_silent()
  }

  /// The next command of the round that came to its end while it rested, oldest first.
  pub fn take_finished(&mut self) -> Option<FinishedRun> {
    self.finished.pop_front()
  }

  /// A command whose own log keeps reporting failures, once over this rest, to tell before its run ends.
  pub fn take_failing(&mut self) -> Option<FailingCommand> {
    self.failing.pop_front()
  }

  /// What became of the round's progress since this was last asked: a stall past the span, or a move after one.
  pub fn take_stall(&mut self) -> Option<StallChange> {
    self.watch.take_stall()
  }

  /// The commands whose asks are to close as ended: its notice came, or its round is over.
  pub fn take_closed_asks(&mut self) -> Vec<String> {
    self.watch.take_closed_asks()
  }

  /// The caller's answer on a command handed over: a keep holds it, and a cut stops its processes and gives the
  /// words for the resting program. Nothing else this clock reads ends a command at rest.
  pub async fn answer(&mut self, name: &str, id: &str, verdict: CallVerdict, now: i64) -> Answered {
    self.watch.answer(name, id, verdict, now).await
  }
}

// Whether a command line opens with the words of a run that takes a turn at the machine, its program named by
// its file. Only its opening is read, so a shell whose script merely names such a run is none.
fn takes_a_turn(cmdline: &str) -> bool {
  TOOL_CLOCK.stall.turn_runs.iter().any(|run| {
    let mut words = cmdline.split_whitespace();
    let mut named = run.split_whitespace();
    let program = words.next().and_then(|program| Path::new(program).file_name());

    program.and_then(|program| program.to_str()) == named.next()
      && named.all(|word| words.next() == Some(word))
  })
}
