//! One send put into an agent's standing Claude Code program and read back out of its record
//! (docs/agent-control.md, 「The order for putting in one send and waiting for it to end」). A run that is
//! nobody's standing session takes its send the same way in a pane of its own, opened for the send and
//! closed with it: nothing of it outlives the send, so nothing is waited out, stood again or interrupted,
//! and what it cost is read off the account line its program writes as it ends.
//!
//! The order is the measured one and every step of it is there for a reason. The program is stood
//! first, because a run told its work on the command line cannot be told a second thing; it is waited
//! for until it is ready, because a prompt pushed at an agent that is not ready is refused; the prompt
//! goes in without a wait attached, because a wait would hold the call for the whole of the send; and
//! the send is over when the agent has been seen working and has stopped, because the idle it starts
//! in looks exactly like the idle it ends in. What replaces a print-mode stream is the record the
//! program writes for itself, named on the way in, and the status line's readings either side of the
//! send; nothing is scraped off the screen, and a screen is kept only as evidence.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::Duration;

use chrono::{FixedOffset, TimeZone};
use harness_providers::claude_code::ClaudeCode;
use herdr::{Fault, Herdr, RUN_TOKEN, TOO_LARGE};
use policy::door_words::DOOR_WORDS;
use policy::fill_marks;
use policy::resident_run::RESIDENT_RUN;
use policy::tool_clock::TOOL_CLOCK;
use serde::Serialize;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use super::aside;
use super::background_keep;
use super::confirm::{Asking, Confirmation, Questions};
use super::execution::{Children, Identity, Row, cancelled, publish_envelope};
use super::guard::{send_refusal, socket_refusal};
use super::liveness::{
  Judge, Liveness, Lost, Peer, Phase, Program, Signals, own_peer, program_of_session, signals_of,
  standing_peer,
};
use super::local_take::LocalTake;
use super::looks::{
  GoneConfirm, Look, api_key_keys, folder_trust_keys, is_blocked, pane_listed, plugin_offer_keys, prompt,
  prompt_with_lead, screen_of, send_keys, status_of,
};
use super::node_take::{NodeTake, Take};
use super::place_run::{
  HookRecord, ProgramLogin, begin_run, end_run, foreground_rests, hand_run, hooks_file, last_stop_tasks,
  latest_failure, note_pushed, program_drawn, push_run, read_hooks, read_run, run_variables,
  status_after_send, status_file,
};
use super::record::{
  COST_STATE, ChildReader, ModelSpend, Notices, Owed, Reply, ReplyWindow, RoundState, Tail, answer_written,
  answered_since, at_round_end, background_going, command_closing_since, command_words, compacted_since,
  duration_ends, ended_on_error, last_activity, prompted_since, read_round, read_send, rests_on_error,
  send_closed_since, send_coming, send_ended_since, send_error, sends_owed, shells_left, status_figures,
  taken_in, word_written_down, words_handed_over,
};
use super::stand::{
  Interrupt, end_program, interrupt_program, person_send_done, stand_resident, stood_again,
};
use super::tool_clock::{RestCall, RestClock};
use super::word_timing::{self, WordTiming};
use crate::control::claude_accounts;
use crate::lines::place::{Place, resident_of};
use crate::now_ms;
use crate::places::Ground;
use crate::places::home::{Home, METADATA_SOURCE, short_title};
use crate::places::trust::{Trust, approve_key, config_file, trust_folder};
use crate::worker_session::fold::FOLD_WORD;

/// What the typed lead says about the words pasted after it, where the caller says nothing else: a
/// job's and an upkeep send's are the owner's own words.
pub fn pasted_lead() -> String {
  RESIDENT_RUN.pasted_lead.clone()
}

// The work key a pushed word's guard names: the job worker's.
const JOB_WORK_KEY: &str = "job-worker";

/// The paces a send keeps, as the shared policy declares them; a test shortens them. None of them ends
/// the send or a wait in it: each says when to look again.
#[derive(Clone, Debug)]
pub struct Timings {
  /// How often the agent is asked what it is doing.
  pub poll: Duration,
  /// How long a question just answered may still stand on the screen before it is answered again.
  pub redraw: Duration,
  /// How long after the words went in, and between presses after that, `enter` is pressed again while
  /// the prompt is not seen submitted.
  pub submit: Duration,
  pub gone: GoneConfirm,
}

impl Default for Timings {
  fn default() -> Self {
    let declared = &*RESIDENT_RUN;

    Self {
      poll: Duration::from_millis(declared.poll_ms),
      redraw: Duration::from_millis(declared.redraw_ms),
      submit: Duration::from_millis(declared.submit_ms),
      gone: GoneConfirm::default(),
    }
  }
}

/// Where a send is put: the program standing in an agent's place, which outlives the send, or a pane of
/// the run's own, opened for the send in a workspace of its own on the herdr given and closed with it, for
/// a run that is nobody's standing session (docs/agent-control.md, 「One standing pane per agent」).
#[derive(Clone, Debug)]
pub enum Seat {
  Standing(Home),
  /// The herdr the pane is opened on, and the place the program's hooks write into where its line holds
  /// the send's end (docs/agent-control.md, 「What a resident send reads」): the door reads the failure a
  /// send ended on from there, as it does from a standing program's place.
  Own(Herdr, Option<PathBuf>),
}

impl Seat {
  /// The herdr the send's pane is on.
  pub fn herdr(&self) -> &Herdr {
    match self {
      Self::Standing(home) => &home.herdr,
      Self::Own(herdr, _) => herdr,
    }
  }
}

/// What a word put into a working send is, as the typed lead it goes in behind says it (docs/agent-control.md,
/// 「Words put into a working send are kept in the record」).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Put {
  /// A notice of agency's own, which asks for no work of its own.
  Notice,
  /// Words that add to the work under way.
  Joined,
}

impl Put {
  /// The lead the word goes in behind: none for a chat's, whose words are lines of the chat page's own.
  pub fn lead(self, on_chat: bool) -> &'static str {
    match self {
      _ if on_chat => "",
      Self::Notice => &RESIDENT_RUN.notice_lead,
      Self::Joined => &RESIDENT_RUN.joined_lead,
    }
  }
}

/// One send as its caller names it.
#[derive(Clone, Debug)]
pub struct ResidentRun {
  /// The run's name, which its place names it by and its execution row is a child of.
  pub name: String,
  /// What the send is, for a person watching herdr.
  pub title: String,
  /// Where the send is put.
  pub seat: Seat,
  pub cwd: String,
  /// The command the program is stood on where it must be started for this send.
  pub command: Vec<String>,
  pub env: BTreeMap<String, String>,
  pub prompt: String,
  /// The session the command opens or resumes, whose record the send is read out of.
  pub session: String,
  pub identity: Identity,
  /// The line the send runs on, whose session token the program is handed.
  pub line: String,
  /// The provider the send goes out on, for its execution row.
  pub provider: String,
  /// What is typed before the words pasted after it: a job's and an upkeep send's vouch for the words,
  /// and a room's round names nothing, since its words are pasted behind the head line alone.
  pub lead: String,
  /// Whether the run trusts the directory it works in, which a caller says of its place.
  pub trusts_folder: bool,
  /// Whether what the send starts in a standing program is the run's, taken down at its end
  /// (docs/run-groups.md, 「A run in a standing program」), which its caller says: a worker's and a co-work
  /// branch checkout's sends are, a supervisor's own are not. A pane of the send's own ends whatever the
  /// run started either way.
  pub ends_what_it_starts: bool,
  /// How long the send goes before its caller's overtime policy is asked about it; none for a send
  /// whose caller asks nothing. The clock ends nothing by itself.
  pub clock: Option<Duration>,
  /// How the program's working send is cut short.
  pub interrupt: Interrupt,
  pub timings: Timings,
}

/// What became of a word said to a send that was already going: `Delivered`, the run has it; `Waiting`,
/// the one refusal that is not a fault — the run sits on a question a person has to answer, and asking
/// again in the same send meets the same refusal; `Refused`, anything else, and the words stay unsent.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AsideOutcome {
  Delivered,
  Waiting,
  Refused,
}

/// What a send past its clock tells its caller: when it started, its clock, and the last thing its
/// record says it did.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Overrun {
  pub started_at: i64,
  pub bound_ms: i64,
  pub last_activity_at: Option<i64>,
  pub last_activity: Option<String>,
}

/// What a caller answers a send past its clock. Only `Cut` ends the send, as the caller's own stop of it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Overtime {
  /// The caller asks nothing at the clock: the send goes on, and is asked nothing again.
  NotAsked,
  /// The caller stops the send.
  Cut,
  /// Go on, and ask again at this moment.
  AskAgainAt(i64),
  /// The one asked could not answer: the send goes on, asked again once the clock's length has passed.
  Failed(String),
}

/// What a send's caller is told while the send runs and may say into it: the words it still has for
/// the working send, what became of them, what to do at the clock, and the notes a log would keep.
/// Every method has the answer a caller with nothing to say gives.
pub trait Watch {
  /// The execution row the send runs under, once it is open: the name a stop of the send is aimed at.
  fn opened(&mut self, _execution: &str) -> impl Future<Output = ()> + Send {
    async {}
  }

  /// Words to say to the send while it works, asked on every look at a working program.
  fn words(&mut self) -> impl Future<Output = Option<String>> + Send {
    async { None }
  }

  /// What became of the words last handed over.
  fn said(&mut self, _outcome: AsideOutcome) -> impl Future<Output = ()> + Send {
    async {}
  }

  /// A background task's notice that never went into a send of the round: agency's own words were put into the
  /// resting program to take it up, and the caller that tells anyone tells whoever ordered the work.
  fn notice_woken(&mut self, _stood: &RoundStanding) -> impl Future<Output = ()> + Send {
    async {}
  }

  /// The program wrote nothing after such a wake, and its session is ended: the caller that tells anyone tells
  /// whoever ordered the work again.
  fn notice_killed(&mut self, _stood: &RoundStanding) -> impl Future<Output = ()> + Send {
    async {}
  }

  /// Asked each time the send's clock passes.
  fn overtime(&mut self, _asked: &Overrun) -> impl Future<Output = Overtime> + Send {
    async { Overtime::NotAsked }
  }

  /// A line for whoever reads the run afterwards: a screen kept as evidence, or what the send did.
  fn note(&mut self, _text: &str) -> impl Future<Output = ()> + Send {
    async {}
  }

  /// What the call clock said of a tool call, as its sentence and its note, for whoever reads the run
  /// afterwards: a caller that keeps a log keeps the note's fields beside the sentence; any other takes the
  /// sentence as a note.
  fn clock(
    &mut self,
    sentence: &str,
    _note: &super::tool_clock::ClockNote,
  ) -> impl Future<Output = ()> + Send {
    self.note(sentence)
  }

  /// Whether a question the program stops on is put to this caller rather than left for a person.
  fn puts_questions(&self) -> bool {
    false
  }

  /// A question the program stopped on in the middle of the send, put to the caller, which answers while
  /// the send is watched on; none where it puts nothing to anybody, and the question stands for a person.
  fn confirm(&mut self, _asked: &Confirmation) -> impl Future<Output = Option<Asking>> + Send {
    async { None }
  }

  /// What the record gained since it was last handed over, from the moment the prompt was seen taken:
  /// every line as the program wrote it, for a run log to read as it reads a stream.
  fn record(&mut self, _lines: &[String]) -> impl Future<Output = ()> + Send {
    async {}
  }

  /// Whether the caller has been told to stop the run, asked on every look at it: a run told so is stopped
  /// as a cancellation over its names stops it.
  fn stopping(&mut self) -> bool {
    false
  }

  /// Whether a stop or a move cuts this send at once with the surface's interrupt, rather than asking it
  /// to write its handoff and end: a job's send is cut at once, working or resting, and no other send is.
  fn cuts_on_stop(&self) -> bool {
    false
  }

  /// The clock the send's tool calls are held to, where its caller keeps one: a job's send and a role
  /// session's send do, and no other send does.
  fn tool_clock(&self) -> Option<super::tool_clock::ToolClock> {
    None
  }

  /// The longest the send may go before it is cut and its caller told, where its caller keeps such a bound.
  fn send_clock(&self) -> Option<Duration> {
    None
  }

  /// A tool call gone silent and idle, or one whose ask stands, handed to the caller's overtime policy on
  /// each read: the caller that asks opens an ask on it, or reads the verdict on the ask it opened. A caller
  /// that asks nothing leaves the call running and is not asked about it again.
  fn silent_call(
    &mut self,
    _call: &super::tool_clock::SilentCall,
  ) -> impl Future<Output = super::tool_clock::CallVerdict> + Send {
    async { super::tool_clock::CallVerdict::NotAsked }
  }

  /// Whether a tool call waits on the job's own question, still waiting for its answer: asked before the call
  /// is stopped for its stall, which would end the wait and withdraw the question. A caller whose run asks
  /// no question says it does not.
  fn waits_on_question(&mut self, _call: &str) -> impl Future<Output = bool> + Send {
    async { false }
  }

  /// A call asked about has ended, or with none the send has: the asks on it close as ended.
  fn call_ended(&mut self, _call: Option<&str>) -> impl Future<Output = ()> + Send {
    async {}
  }

  /// The numbers the send's stall is judged by where its tool calls are held to a clock: the policy's.
  fn stall_clock(&self) -> super::stall::StallClock {
    super::stall::StallClock::policy()
  }

  /// What became of the send's progress as its call clock read it: a stall past the stall span, or a move after
  /// one. A caller that tells nobody of it lets it pass; one that does lets its notice go as the send ends.
  fn stalled(&mut self, _change: &super::stall::StallChange) -> impl Future<Output = ()> + Send {
    async {}
  }

  /// A background command the round rests on whose own log keeps reporting failures while it goes, told before
  /// that run has ended: the caller that tells anyone tells whoever ordered the work.
  fn run_failing(&mut self, _one: &super::tool_clock::FailingCommand) -> impl Future<Output = ()> + Send {
    async {}
  }

  /// A shell command of the send that came to its end, in the send or while its round rested on it: the caller
  /// that keeps a job's checks keeps it, and answers the mark its check put where the same check failed again over
  /// checkouts that did not change, for the send to be told.
  fn run_finished(
    &mut self,
    _run: &super::tool_clock::FinishedRun,
  ) -> impl Future<Output = Option<crate::job_listener::Marked>> + Send {
    async { None }
  }

  /// The alike-call run an earlier send of the caller's job left, so the clock counts on from it across the
  /// job's sends and its restarts; none where the caller keeps no job.
  fn carried_calls(&self) -> impl Future<Output = Option<super::stall::CallRun>> + Send {
    async { None }
  }

  /// The send's clock leaves its alike-call run behind for the job's next send.
  fn leave_calls(&mut self, _run: &super::stall::CallRun) -> impl Future<Output = ()> + Send {
    async {}
  }

  /// A run of alike calls the words did not break has reached the stop count: the caller marks its job
  /// stopped for the loop with the reason its end tells, where it keeps one; none where the send is only
  /// stopped.
  fn looped(&mut self, _count: usize) -> impl Future<Output = Option<String>> + Send {
    async { None }
  }

  /// A call that held no process of its own did not take its cut within the grace: the reason a caller
  /// marks its job stopped by, where it keeps one; none where the send is only stopped.
  fn held_by_processless_call(
    &mut self,
    _tool: &str,
    _seconds: u64,
  ) -> impl Future<Output = Option<String>> + Send {
    async { None }
  }

  /// The job the send is of, none where it is no job's: a job's send that ends with shells of its round still
  /// running keeps them past it (docs/run-groups.md, 「A job's background work kept past its end」).
  fn job(&self) -> Option<i64> {
    None
  }

  /// What the send waits for before its program is put to work, as it begins, and none as it clears: a program on
  /// a node that has stood past its notice without taking the send (docs/work-nodes.md, 「When a node drops」).
  fn waiting(&mut self, _waiting: Option<agent_session::Waiting>) -> impl Future<Output = ()> + Send {
    async {}
  }
}

// The caller asked whether a call due for its stall waits on the job's own question.
struct CallerQuestion<'w, W>(&'w mut W);

impl<W: Watch> super::tool_clock::QuestionWait for CallerQuestion<'_, W> {
  fn waits_on_question(&mut self, call: &str) -> impl Future<Output = bool> + Send {
    self.0.waits_on_question(call)
  }
}

/// A caller with nothing to say and nothing to keep.
pub struct Quiet;

impl Watch for Quiet {}

/// What one send came to.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(tag = "outcome", rename_all = "lowercase")]
pub enum Ending {
  /// The ordinary ending.
  Answered { reply: Box<Reply>, records: usize },
  /// The program is asking a person something and nothing was delivered.
  Blocked { screen: String },
  /// The program would not get past the folder-trust question, trusted and stood up again.
  Untrusted {
    screen: String,
    folder: String,
    config: String,
  },
  /// The pane went away under the run: before its program stood ready, so no word of the send went in, where
  /// `unready` says so, and otherwise while the send was running.
  Vanished { screen: String, unready: bool },
  /// The send was cut on its caller's verdict once its clock had passed.
  Overran { screen: String },
  /// The send came back to rest with no answer in its record.
  Silent { screen: String },
  /// The send's last word was the program's own error in the answer's place, or a failed request ended it:
  /// the error, and its kind where the program names one.
  Errored {
    error: String,
    // Read where the send ends, never written out: what an ending is written as stays the same for every
    // reader.
    #[serde(skip)]
    kind: Option<String>,
  },
  /// The prompt never became a send, and why.
  Unsubmitted {
    screen: String,
    // Read where the send ends, never written out, like the error's kind above.
    #[serde(skip)]
    why: String,
  },
  /// Ended from outside: a cancellation stood over this run's name or its root.
  Stopped { screen: String },
  /// The program's process the send was put into is gone, or its place stands another in its stead, and its
  /// record never closed the send (docs/agent-control.md, 「Telling that a send's program is gone」).
  #[serde(rename = "program-lost")]
  ProgramLost {
    screen: String,
    // Read where the send ends, never written out, like the error's kind above.
    #[serde(skip)]
    why: String,
  },
  /// No program can be named for the send, its pane shows none, and nothing the program writes moved
  /// between two looks: the other end is gone.
  #[serde(rename = "silent-peer")]
  SilentPeer {
    screen: String,
    #[serde(skip)]
    why: String,
  },
}

impl Ending {
  /// The word the ending goes by.
  pub fn word(&self) -> &'static str {
    match self {
      Self::Answered { .. } => "answered",
      Self::Blocked { .. } => "blocked",
      Self::Untrusted { .. } => "untrusted",
      Self::Vanished { .. } => "vanished",
      Self::Overran { .. } => "overran",
      Self::Silent { .. } => "silent",
      Self::Errored { .. } => "errored",
      Self::Unsubmitted { .. } => "unsubmitted",
      Self::Stopped { .. } => "stopped",
      Self::ProgramLost { .. } => "program-lost",
      Self::SilentPeer { .. } => "silent-peer",
    }
  }

  /// What the ending stood on, for the send's liveness row: why it lost its program, the error, why its
  /// words never became a send, or its word.
  pub fn detail(&self) -> String {
    match self {
      Self::ProgramLost { why, .. } | Self::SilentPeer { why, .. } | Self::Unsubmitted { why, .. } => {
        why.clone()
      }
      Self::Errored { error, .. } => error.clone(),
      other => other.word().to_owned(),
    }
  }
}

/// Whether a send's wait is over on an error of its program's: a failed request the program reported through
/// its failure hook ends it at once, whatever herdr reads the pane as; the error the program wrote in the
/// answer's place ends it once the pane is no longer working (docs/agent-control.md, 「Telling that a send's
/// program is gone」).
pub fn over_on_error(working: bool, error_in_record: bool, failure_reported: bool) -> bool {
  failure_reported || (error_in_record && !working)
}

/// Whether a send come back to rest has nothing more to write of its end: the line a send ends with is in its
/// record, the interrupted marker is, or its program reported the failed request that ended it, after which no
/// such line is written (docs/agent-control.md, 「Telling that a send's program is gone」).
pub fn end_written(closed: bool, interrupted: bool, failure_reported: bool) -> bool {
  closed || interrupted || failure_reported
}

/// Whether a round's program at rest may be read as owing no further send once its record stands unchanged
/// between two looks: the record ends on a send's end the round is done with (`at_end`, where the record still
/// names a send coming is not one — see [`at_round_end`]), or the program reported the failed request its
/// latest send ended with.
pub fn rests_on_an_end(at_rest: bool, at_end: bool, failure_reported: bool) -> bool {
  at_rest && (at_end || failure_reported)
}

/// Whether a send's end waits on the rest of its round (docs/agent-control.md, 「What a round owes, read off the
/// record」): a standing program owes every send its round still opens, on words queued or on its background work's
/// notices; a program of the send's own is handed nothing past its prompt, so read with notices joined it owes the
/// sends its own background work opens on its notices — one still standing in its queue, or one taken off it for a
/// send that has written no end line yet — its pane kept until they have ended.
pub fn round_waited(standing: bool, notices: Notices, round: &[Value]) -> bool {
  standing || (notices == Notices::Joined && (background_going(round) || send_coming(round, notices)))
}

/// Where a word goes into a send's program (docs/agent-control.md, 「Words for a running job」): while it works
/// and while it rests, whether or not background work of the round still goes. A program that is gone or stands
/// on a person's answer takes none.
pub fn takes_word(working: bool, at_rest: bool) -> bool {
  working || at_rest
}

/// What a word this look cannot put in is answered with (docs/agent-control.md, 「Words for a running job」):
/// the send stands on a person's answer, or the word is simply kept for the look that can take it.
pub fn standing_outcome(on_a_person: bool) -> AsideOutcome {
  if on_a_person { AsideOutcome::Waiting } else { AsideOutcome::Refused }
}

/// One look of a round whose watch waits on its record (docs/agent-control.md, 「What a round owes, read off
/// the record」), as [`RoundRest`] reads it.
#[derive(Clone, Copy, Debug)]
pub struct RoundLook {
  /// How many lines the record holds: the same on two looks in a row, the program wrote nothing between them.
  pub lines: usize,
  /// Whether the program reads at rest.
  pub at_rest: bool,
  /// Whether the record ends on a send's end the round is done with.
  pub at_end: bool,
  /// Whether the program reported the failed request its latest send ended with, which stands in for that
  /// send's end line.
  pub failure_reported: bool,
  /// Whether background work the round left still goes.
  pub work_going: bool,
  /// Whether the record says a send the round owes is still coming, standing queued or gone off its queue for a
  /// send that has written no end line ([`send_coming`]).
  pub send_coming: bool,
  /// How many looks of such a rest put agency's own words into the program to take its notice up. None where
  /// this wait holds no road to the program.
  pub wake_after: Option<u32>,
  /// How many such looks, counted from the record's last change, end a session that wrote nothing after them.
  pub kill_after: u32,
}

/// What a round's wait is told to do on one look at a program at rest.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RestStep {
  /// Nothing came of the look: the round waits on.
  Waiting,
  /// A notice that never went into a send: agency's own words go into the program to take it up, and whoever
  /// ordered the work is told that this happened.
  Wake,
  /// The program wrote nothing after such a wake: whoever ordered the work is told again and the session is
  /// ended.
  Kill,
  /// The round is over: its record ends on a send's end the round is done with.
  Over,
}

/// How many looks at `every` make up `seconds` of the wait, two at the least.
fn rest_looks(seconds: u64, every: Duration) -> u32 {
  let ms = every.as_millis().max(1) as u64;

  ((seconds * 1_000).div_ceil(ms) as u32).max(2)
}

/// The look at which a program resting on a notice it never took up is woken with agency's own words.
pub fn wake_looks(every: Duration) -> u32 {
  rest_looks(TOOL_CLOCK.round.wake_after_seconds, every)
}

/// The look at which a session that wrote nothing after those words is ended.
pub fn kill_looks(every: Duration) -> u32 {
  rest_looks(TOOL_CLOCK.round.kill_after_seconds, every)
}

fn fill_round(line: &str, owed: &Owed, ended: usize, seconds: u64) -> String {
  let counts = [
    ("queued", owed.queued.to_string()),
    ("owed", owed.owed.to_string()),
    ("ended", ended.to_string()),
    ("seconds", seconds.to_string()),
  ];
  let marks: Vec<(&str, &str)> = counts.iter().map(|(key, value)| (*key, value.as_str())).collect();

  fill_marks(line, &marks)
}

/// What the run log says where a round was read as ended on a send's end, with what the record counted. That
/// line names no seconds of its own, the rest being the record's end rather than a wait cut short.
pub fn rest_end_line(owed: &Owed, ended: usize) -> String {
  fill_round(&DOOR_WORDS.notes.quiet, owed, ended, 0)
}

/// What the run log says where a resting program was woken with agency's own words to take its notice up.
pub fn wake_line(owed: &Owed, ended: usize) -> String {
  fill_round(&TOOL_CLOCK.round.woke, owed, ended, TOOL_CLOCK.round.wake_after_seconds)
}

/// What the run log says where a session was ended for writing nothing after those words.
pub fn kill_line(owed: &Owed, ended: usize) -> String {
  fill_round(&TOOL_CLOCK.round.killed, owed, ended, TOOL_CLOCK.round.kill_after_seconds)
}

/// What a round's wait counted when it came to one of its moments, for whoever is told of it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RoundStanding {
  /// How long the program had rested on a record that wrote nothing new, in seconds.
  pub waited: u64,
  /// The sends its record owed beside the one its program was in.
  pub sends_owed: u64,
  /// The entries standing in its queue.
  pub queued: u64,
}

/// A round's program read at rest, look after look, for the end of a round its count of owed sends would not
/// see (docs/agent-control.md, 「What a round owes, read off the record」). Two rests are read: the count can
/// expect a send none is coming for, so a program resting on an end the round is done with — one whose record
/// names no send still coming — over a record unchanged between two looks and with no background work of its
/// own going has nothing still to come. And a send the record says is coming can fail to come at all: such a
/// rest is woken with agency's own words, and a session that writes nothing after them is ended.
#[derive(Debug, Default)]
pub struct RoundRest {
  rested_at: Option<usize>,
  coming_at: Option<usize>,
  coming_looks: u32,
  woken: bool,
}

impl RoundRest {
  /// One look of the wait.
  pub fn step(&mut self, look: RoundLook) -> RestStep {
    if self.at_send_end(&look) {
      return RestStep::Over;
    }

    self.owed_rest(&look)
  }

  // The rest on a send's end the round is done with: two looks in a row at rest, the record between them
  // unchanged and nothing of the round going.
  fn at_send_end(&mut self, look: &RoundLook) -> bool {
    if look.work_going || !rests_on_an_end(look.at_rest, look.at_end, look.failure_reported) {
      self.rested_at = None;

      return false;
    }

    if self.rested_at == Some(look.lines) {
      return true;
    }

    self.rested_at = Some(look.lines);

    false
  }

  // The rest on a send that never comes: the count holds a notice queued, or one gone off the queue for a send
  // that writes no end line, so no send's end the round is done with stands at the record's end and the rest
  // above cannot speak. Such a rest is woken once with agency's own words, which are written into the record
  // and so start the count again: the silence that follows them is what the second bound waits out.
  fn owed_rest(&mut self, look: &RoundLook) -> RestStep {
    if look.work_going || !look.send_coming || !look.at_rest {
      self.coming_at = None;
      self.coming_looks = 0;
      self.woken = false;

      return RestStep::Waiting;
    }

    if self.coming_at == Some(look.lines) {
      self.coming_looks += 1;
    } else {
      self.coming_at = Some(look.lines);
      self.coming_looks = 1;
    }

    if self.coming_looks >= look.kill_after && (self.woken || look.wake_after.is_none()) {
      return RestStep::Kill;
    }

    if !self.woken && look.wake_after.is_some_and(|after| self.coming_looks >= after) {
      self.woken = true;

      return RestStep::Wake;
    }

    RestStep::Waiting
  }
}

/// How a send ended, for its execution row.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum End {
  Exited,
  Cancelled,
}

impl End {
  fn word(self) -> &'static str {
    match self {
      Self::Exited => "exited",
      Self::Cancelled => "cancelled",
    }
  }
}

/// The first line of a prompt put into a resident program: which run it is, what it is and when it
/// went in, on the deployment's clock (UTC+9).
pub fn run_header(name: &str, title: &str, at: i64) -> String {
  let seoul = FixedOffset::east_opt(9 * 3600).expect("a fixed offset");
  let clock = seoul
    .timestamp_millis_opt(at)
    .single()
    .map_or_else(String::new, |at| at.format("%H:%M").to_string());

  format!("[{name} · {title} · {clock}]")
}

/// A moment as the line grammar shows it: month-day and hour-minute on the deployment's clock (UTC+9).
pub fn line_time(at: i64) -> String {
  let seoul = FixedOffset::east_opt(9 * 3600).expect("a fixed offset");

  seoul
    .timestamp_millis_opt(at)
    .single()
    .map_or_else(String::new, |at| at.format("%m-%d %H:%M").to_string())
}

/// Words put into a chat's working send as the one line the chat page reads, which goes in at `at`: words that
/// stand on several lines are joined into one.
pub fn chat_line(words: &str, at: i64) -> String {
  let one = words
    .lines()
    .map(str::trim)
    .filter(|line| !line.is_empty())
    .collect::<Vec<_>>()
    .join(" ");

  fill_marks(&DOOR_WORDS.chat.line, &[("time", &line_time(at)), ("words", &one)])
}

impl ResidentRun {
  /// Whether the send is the chat line's, whose words the door puts in as lines of the chat page's grammar.
  pub fn on_chat(&self) -> bool {
    self.line == crate::lines::chat::LINE
  }

  /// The words the door puts into this working send: the job's own where the send is no chat's, else the chat's
  /// one line, `chat` standing for the words of the chat's keys.
  pub fn spoken(&self, job: &str, chat: &str) -> String {
    if self.on_chat() { chat_line(chat, now_ms()) } else { job.to_owned() }
  }

  /// Words already worded for this send, in the chat's line where the send is a chat's.
  pub fn wrapped(&self, words: &str) -> String {
    if self.on_chat() { chat_line(words, now_ms()) } else { words.to_owned() }
  }
}

/// The login a program runs under, as its environment names it: the configuration home it reads its
/// login from, and a fingerprint of a token it was handed instead — a digest cut short, from which no
/// token can be made back. A call a program on a node made through its home bridge names the node's login:
/// the configuration home the bridge carried, read as this machine's, and the node the bridge named, whose
/// login alone that names (agency's `docs/usage-windows.md`, 「Where readings come from」).
pub fn program_login(machine_config_dir: &Path, env: &BTreeMap<String, String>) -> ProgramLogin {
  let named = |name: &str| env.get(name).filter(|value| !value.is_empty()).cloned();
  let bridged = named(node_link::bridge::NODE_CONFIG_DIR);
  let node = bridged.as_ref().and_then(|_| named("BMO_NODE"));

  ProgramLogin {
    config_dir: bridged
      .or_else(|| named("CLAUDE_CONFIG_DIR"))
      .unwrap_or_else(|| machine_config_dir.to_string_lossy().into_owned()),
    token: env
      .get("CLAUDE_CODE_OAUTH_TOKEN")
      .filter(|token| !token.trim().is_empty())
      .map(|token| fingerprint(token)),
    node,
  }
}

// The API key a run's environment hands its program, where it hands one: the key of an api-key account, which
// agency put there for the program to use.
fn handed_key(env: &BTreeMap<String, String>) -> Option<&str> {
  env.get("ANTHROPIC_API_KEY").map(|key| key.trim()).filter(|key| !key.is_empty())
}

fn fingerprint(token: &str) -> String {
  format!("{:x}", Sha256::digest(token.trim().as_bytes()))[..16].to_owned()
}

/// The registered account a program's login belongs to: a token account by its token alone, a directory
/// or endpoint account by the configuration home of its own it holds, and where it was handed a token
/// beside it — a program on a work node — only where that token is the account's token for the nodes,
/// kept under the data root named, which an endpoint account has none of. A login a node's bridge named
/// belongs to an account of that node alone.
pub fn account_of_login(
  accounts: &[claude_accounts::Account],
  login: &ProgramLogin,
  data_root: &Path,
) -> Option<String> {
  let held = |path: &Path| std::fs::read_to_string(path).ok().map(|held| fingerprint(&held));

  if let Some(token) = &login.token
    && let Some(account) = accounts.iter().find(|account| {
      account.credential.token_file().is_some_and(|file| held(file).as_ref() == Some(token))
    })
  {
    return Some(account.id.clone());
  }

  let absolute = |path: &Path| std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf());
  let home = absolute(Path::new(&login.config_dir));

  // A home a node's bridge carried is the node's word, so it names that node's login or none: it never reaches a
  // login of this machine's or of another node.
  accounts
    .iter()
    .find(|account| {
      account.credential.own_home().is_some_and(|own| absolute(own) == home)
        && login.node.as_ref().is_none_or(|node| account.node.as_ref() == Some(node))
        && login.token.as_ref().is_none_or(|token| {
          account
            .node_token_file(data_root)
            .is_some_and(|file| held(&file).as_ref() == Some(token))
        })
    })
    .map(|account| account.id.clone())
}

// The answers one wait types to the questions the line answers itself: counted against their bound, and
// paced so a question still on screen a redraw after its answer is answered again.
struct OwnAnswers {
  typed: u32,
  at: Option<tokio::time::Instant>,
  redraw: Duration,
}

impl OwnAnswers {
  fn new(redraw: Duration) -> Self {
    Self {
      typed: 0,
      at: None,
      redraw,
    }
  }

  // Whether a question still standing is past the redraw its last answer was given.
  fn due(&self) -> bool {
    self.at.is_none_or(|at| at.elapsed() >= self.redraw)
  }

  fn left(&self) -> bool {
    self.typed < RESIDENT_RUN.screen_answers
  }
}

// One send's state as it is watched.
struct Door<'a, W: Watch> {
  ground: &'a Ground,
  send: &'a ResidentRun,
  watch: &'a mut W,
  herdr: &'a Herdr,
  // The standing program's place and home; none for a send in a pane of its own.
  standing: Option<(Place, &'a Home)>,
  tail: Tail,
  row: Row,
  children: Children,
  reader: ChildReader,
  observed: usize,
  // Where the record was last handed to the watch, once the prompt was seen taken.
  fed: Option<usize>,
  questions: Questions,
  trust_config: PathBuf,
  // The send's row in the store's liveness table, and the program its words went into: for a standing
  // program the process its place records as they go in, for a pane of the send's own the process whose
  // command line carries the session, once found.
  liveness: Liveness,
  program: Option<Program>,
  judge: Judge,
  // The bound a standing program on a node is held to until it takes the send; none here and once it has.
  node_take: Option<NodeTake>,
  // The bound a program on this machine is held to until it takes the send; none on a node and once it has.
  local_take: Option<LocalTake>,
  // How the send's rounds read the sends its program opens on its own, as its line declares.
  notices: Notices,
  // When the run's window opens, clock ticks since boot: once its program stands, after any person's send
  // in it was waited out.
  began: u64,
  // Where the send's own lines begin in the record, once its prompt goes in.
  sent_from: Option<usize>,
  // The words put in to be read at once that the record does not show taken yet.
  timed: Vec<WordTiming>,
}

// What the wait for a program to be told something came to: ready, as a look read it with the screen it kept, or
// its program on a node past its bound, and why the send ends.
enum Rest {
  Ready(Look, String),
  Overdue(String),
}

impl<W: Watch> Door<'_, W> {
  // The standing program's place whose run ends what it started: a place here, of a send whose caller
  // says so. A place on a node runs its processes there, out of this machine's reach.
  fn ends_here(&self) -> Option<&Place> {
    self
      .standing
      .as_ref()
      .map(|(place, _)| place)
      .filter(|place| self.send.ends_what_it_starts && place.node().is_none())
  }

  // Whether the send is a job's whose round left a shell running, so that keeping it ends the program.
  fn leaves_shells(&mut self) -> bool {
    let Some(from) = self.sent_from else { return false };

    self.watch.job().is_some() && !shells_left(self.tail.look().get(from..).unwrap_or_default()).is_empty()
  }

  // A job's send ending with shells of its round still running keeps them, before anything ends its program
  // (docs/run-groups.md, 「A job's background work kept past its end」). A place on a node runs them out of
  // reach.
  async fn keep_shells(&mut self) {
    let (Some(job), Some(from)) = (self.watch.job(), self.sent_from) else { return };

    if self.standing.as_ref().is_some_and(|(place, _)| place.node().is_some()) {
      return;
    }

    // A pane of the send's own finds its program here where no look found it yet.
    let _ = self.peer();
    let Some(program) = self.program.clone() else { return };
    let execution = self.row.id().to_owned();
    let leaving = background_keep::Leaving {
      job,
      run: &self.send.name,
      execution: &execution,
      cwd: &self.send.cwd,
    };
    let round = self.tail.look().get(from..).unwrap_or_default();

    background_keep::keep_shells(&self.ground.roots.data, leaving, &program, round).await;
  }

  // The run put into the standing program recorded as its words go in, so the sweep takes it down where
  // this door never sees its end (docs/run-groups.md, 「A run in a standing program」).
  fn keep_standing_run(&self, began_at: i64) {
    let Some(place) = self.ends_here() else { return };
    let Some(program) = place.running().and_then(|running| match running.birth {
      Some(birth) => Some(agent_host::identity::ProcessIdentity {
        pid: running.pid,
        birth,
      }),
      None => agent_host::identity::ProcessIdentity::of(running.pid),
    }) else {
      return;
    };
    let kept = crate::run_groups::keep_standing_run(
      &self.ground.roots.data,
      self.row.id(),
      &self.send.name,
      &self.send.cwd,
      program,
      crate::run_groups::StandingRun::new(&place.path, self.began, began_at),
    );

    if let Err(why) = kept {
      eprintln!("{}: the run's record: {why}", self.send.name);
    }
  }

  // What can be said of the send's program now: a pane of the send's own looks for its process until it
  // finds it.
  fn peer(&mut self) -> Peer {
    if let Some((place, _)) = &self.standing {
      return standing_peer(place, self.program.as_ref());
    }

    if self.program.is_none() {
      self.program = program_of_session(&self.send.session);
      self.liveness.program(self.program.as_ref());
    }

    own_peer(self.program.as_ref())
  }

  // The place whose status-line and hook records the door reads beside the session's: the standing
  // program's place, or the place a pane of the send's own was stood with its hooks on, where its line
  // holds the send's end.
  fn hook_place(&self) -> Option<&Path> {
    match (&self.standing, &self.send.seat) {
      (Some((place, _)), _) => Some(place.path.as_path()),
      (None, Seat::Own(_, place)) => place.as_deref(),
      (None, Seat::Standing(_)) => None,
    }
  }

  // The program's own signals now: its record's length, and its place's status-line calls and hook events.
  fn signals(&mut self) -> Signals {
    let signals = signals_of(self.tail.path(), self.hook_place());

    self.liveness.signals(&signals);
    signals
  }

  // A look's reading of herdr kept on the send's row, written where something in it changed.
  async fn looked(&mut self, look: &Look) {
    self.liveness.herdr(look);
    self.liveness.write(&self.ground.db).await;
  }

  // The program standing in the place named as the one the send's words go into.
  fn name_standing(&mut self) {
    if let Some((place, _)) = &self.standing {
      self.program = place.program_alive().map(|running| Program {
        pid: running.pid,
        birth: running.birth,
      });
      self.liveness.program(self.program.as_ref());
    }
  }

  // The send ended on what a look observed and the record does not say, its screen kept as evidence.
  async fn lost(&mut self, pane: &str, lost: Lost, herdr: &str) -> Ending {
    let why = match (lost, &self.program) {
      (Lost::Program, Some(program)) => {
        let instead = self
          .standing
          .as_ref()
          .and_then(|(place, _)| place.running())
          .filter(|running| running.pid != program.pid && running.pid > 0)
          .map(|running| format!(", and its place stands program {} in its stead", running.pid))
          .unwrap_or_default();

        format!(
          "{}: the program {} the send was put into is gone{instead}, and its record never closed the send",
          lost.word(),
          program.pid
        )
      }
      (Lost::Program, None) => format!("{}: the send's program is gone", lost.word()),
      (Lost::SilentPeer, _) => format!(
        "{}: no program can be named for the send, herdr reads its pane {herdr}, and nothing its program writes moved between two looks",
        lost.word()
      ),
    };
    let shown = self.screen(pane).await;
    let screen = self.kept_screen(&why, shown).await;

    match lost {
      Lost::Program => Ending::ProgramLost { screen, why },
      Lost::SilentPeer => Ending::SilentPeer { screen, why },
    }
  }

  fn lines(&mut self) -> &[Value] {
    self.tail.look()
  }

  // The bound a program is held to before it takes the send, looked at once. On a node: the send's waiting told, its
  // log and agency's written, as the notice passes, and why the send ends once the bound has. Here: why the send
  // ends once the record has gained no line for the bound. None within the bound and once the words are taken.
  async fn take_overdue(&mut self) -> Option<String> {
    if let Some(take) = self.local_take.as_mut() {
      let lines = self.tail.count();
      let why = take.look(lines, tokio::time::Instant::now())?;

      eprintln!("{}: {why}", self.send.name);
      self.watch.note(&why).await;

      return Some(why);
    }

    let take = self.node_take.as_mut()?;
    let node = take.node().to_owned();
    let heard = crate::watches::links::link_heard(&self.ground.roots.data, &node);
    let refused = crate::watches::links::link_refused(&self.ground.roots.data, &node);
    let refused = refused.first().map(|(port, why)| (*port, why.as_str()));

    match take.look(heard, refused, tokio::time::Instant::now()) {
      Take::Within => None,
      Take::Cleared => {
        self.watch.waiting(None).await;

        None
      }
      Take::Notice { reason, stood } => {
        eprintln!("{}: {reason}", self.send.name);
        self.watch.note(&reason).await;
        self
          .watch
          .waiting(Some(agent_session::Waiting {
            kind: agent_session::WaitKind::NodeProgram,
            service: node,
            reason,
            since: now_ms() - stood.as_millis() as i64,
          }))
          .await;

        None
      }
      Take::Unlistened(why) => {
        eprintln!("{}: {why}", self.send.name);
        self.watch.note(&why).await;

        Some(why)
      }
      Take::Overdue(why) => {
        eprintln!("{}: {why}", self.send.name);
        self.watch.note(&why).await;

        Some(why)
      }
    }
  }

  // The send's words taken, or the send ended: no bound reads the program any more, and a waiting told is cleared.
  async fn take_settled(&mut self) {
    self.local_take = None;

    if self.node_take.take().is_some_and(|take| take.noticed()) {
      self.watch.waiting(None).await;
    }
  }

  // The send ended on its program's bound: the program ended, so the next send stands a new one, and the words that
  // never became a send said so.
  async fn take_cut(&mut self, pane: &str, why: String) -> Ending {
    // What the program stood at, read before it is ended: a login is marked waiting for its person only where the
    // screen asks for one.
    if self.node_take.is_some() {
      let stood_at = self.screen(pane).await;

      if crate::keepalive::logins::asks_for_login(&stood_at) {
        crate::keepalive::logins::node_program_stood(self.ground, &self.send.env).await;
      }
    }

    self.interrupt(pane, &Interrupt::EndProgram).await;
    self.take_settled().await;

    let shown = self.screen(pane).await;
    let screen = self.kept_screen(&why, shown).await;

    Ending::Unsubmitted { screen, why }
  }

  async fn cancelled(&self) -> bool {
    let names = [self.send.name.as_str(), self.row.id(), self.row.root()];

    cancelled(&self.ground.db, &names).await.unwrap_or(false)
  }

  // Whether an interrupt asked the send cut in a stop's place, taken back as it is read (docs/agent-control.md,
  // 「An interrupt ends no job's session」).
  async fn cut_asked(&self) -> bool {
    let names = [self.send.name.as_str(), self.row.id(), self.row.root()];

    crate::queue::stops::take_run_cut(&self.ground.db, &names).await
  }

  // What a launch asks first, each time: not cancelled, and the guard's word.
  async fn check_launch(&self) -> Result<(), String> {
    if self.cancelled().await {
      return Err("execution cancelled".to_owned());
    }

    match send_refusal(&self.ground.db, &self.ground.machine(), "pane", &self.send.env).await {
      Some(why) => Err(why),
      None => Ok(()),
    }
  }

  async fn save(&self) {
    if let Err(why) = self.row.save(&self.ground.db).await {
      eprintln!(
        "{}: the execution row ({}): {why}",
        self.send.name,
        self.row.text("state").unwrap_or("")
      );
    }
  }

  // The row closed with how the send ended: the envelope first, so a collector killed before the
  // archive's write still leaves the cause behind.
  async fn close(&mut self, state: &str) {
    publish_envelope(&self.ground.roots.data, self.row.id(), Some(state));
    self.row.set("state", json!(state));
    self.row.set("endedAt", json!(now_ms()));
    self.save().await;
  }

  // What the record's account line written after `from` says the run spent, written as the program of a
  // pane closed ends: waited for until it comes, herdr says the pane is gone or the resident send's bound on
  // the reading after a send has passed, and read once more then, empty where it never came; none at all
  // where a stop stood over the run meanwhile, which ends the send stopped.
  async fn account_line(&mut self, pane: &str, from: usize) -> Option<Option<Vec<ModelSpend>>> {
    let written = |records: &[Value]| {
      records
        .iter()
        .skip(from)
        .any(|record| record.get("type").and_then(Value::as_str) == Some(COST_STATE))
    };
    let by = tokio::time::Instant::now() + self.ground.status_after();

    loop {
      let records = self.lines();

      if written(records) {
        return Some(spend_since(records, from));
      }

      if self.cancelled().await {
        return None;
      }

      // herdr saying the pane is gone, or the program's own process gone, is the program done writing.
      if pane_listed(self.herdr, pane).await == Some(false)
        || matches!(own_peer(self.program.as_ref()), Peer::Gone(_))
        || tokio::time::Instant::now() >= by
      {
        let records = self.lines();

        return Some(written(records).then(|| spend_since(records, from)).flatten());
      }

      tokio::time::sleep(Duration::from_millis(100)).await;
    }
  }

  async fn finish_children(&mut self) {
    let row = self.row.clone();

    if let Err(why) = self.children.finish(&self.ground.db, &row).await {
      eprintln!("{}: the child runs' rows: {why}", self.send.name);
    }
  }

  // The row of a send whose own pane its collector has closed: one whose prompt never went in did not
  // launch; one whose pane herdr says is gone ended the way the send read it; one herdr still holds, or
  // does not answer about, may still be working, so it stays open and unknown.
  async fn settle_own(&mut self, pane: &str, attempted: bool, ending: End) {
    if !attempted {
      self.close("launch-error").await;
      return;
    }

    if pane_listed(self.herdr, pane).await == Some(false) {
      self.close(ending.word()).await;
    } else {
      self.row.set("state", json!("unknown"));
      self.save().await;
    }
  }

  async fn kept_screen(&mut self, why: &str, screen: String) -> String {
    let text = if screen.is_empty() { why.to_owned() } else { format!("{why}\n\n{screen}") };

    self.watch.note(&text).await;
    screen
  }

  async fn screen(&self, pane: &str) -> String {
    screen_of(self.herdr, pane).await
  }

  async fn record_children(&mut self) {
    let records = self.tail.look();

    for record in records.iter().skip(self.observed) {
      let said = {
        let children = &self.children;

        self.reader.read(record, |id| children.known(id))
      };

      for evidence in said {
        if let Err(why) = self.children.update(&self.ground.db, &self.row, &evidence).await {
          eprintln!("{}: a child run's row: {why}", self.send.name);
        }
      }
    }

    self.observed = records.len();
    self.feed().await;
  }

  // What the record gained handed to the watch, once the send is under way.
  async fn feed(&mut self) {
    let Some(at) = self.fed else {
      return;
    };
    self.tail.look();

    let lines = self.tail.raw();

    if lines.len() > at {
      self.watch.record(&lines[at..]).await;
    }

    let fed = lines.len().max(at);

    self.fed = Some(fed);
    self.tail.forget_raw_before(fed);
  }

  // A run that trusts its folder has the folder written as trusted, in the file its own login reads,
  // before any program comes up in it, so the question never stands; a run handed an API key has the key
  // written there as one to use, so the question whether to use it never stands either.
  async fn trust_here(&mut self) {
    // A standing program whose login is handed to the agent host that starts it is readied there, as the user it
    // runs as: on an account's isolation node, another user whose home the server cannot write in.
    if matches!(self.send.seat, Seat::Standing(_))
      && crate::lines::place::login_file_of(&self.send.env).is_some()
    {
      return;
    }

    self.approve_key_here().await;

    if !self.send.trusts_folder {
      return;
    }

    let config = self.trust_config.display().to_string();
    let cwd = self.send.cwd.clone();
    // The write may wait on the CLI's lock, so it runs apart from the threads that carry the server's calls
    // (docs/agent-control.md, 「A first interactive run stops at the trust-this-folder check」).
    let trust = if Path::new(&cwd).is_absolute() {
      let (file, folder) = (self.trust_config.clone(), cwd.clone());

      tokio::task::spawn_blocking(move || trust_folder(&file, &folder))
        .await
        .unwrap_or(Trust::Unreadable)
    } else {
      Trust::Unreadable
    };

    match trust {
      Trust::Trusted => {}
      Trust::Written => {
        self
          .watch
          .note(&fill_marks(
            &DOOR_WORDS.notes.trust_written,
            &[("config", &config.to_string()), ("cwd", &cwd.to_string())],
          ))
          .await;
      }
      Trust::NoConfigDir | Trust::Unreadable => {
        let word = match trust {
          Trust::NoConfigDir => "no-config-dir".to_owned(),
          _ if Path::new(&cwd).is_absolute() => "unreadable".to_owned(),
          _ => format!("Error: folder trust is kept by absolute path, not {cwd}"),
        };

        self
          .watch
          .note(&fill_marks(
            &DOOR_WORDS.notes.trust_unwritten,
            &[("config", &config.to_string()), ("cwd", &cwd.to_string()), ("why", &word.to_string())],
          ))
          .await;
      }
    }
  }

  // The API key the run is handed written as one to use in the file its own login reads, where it is handed
  // one (docs/agent-control.md, 「A run on an api-key account stops at the custom API key question」).
  async fn approve_key_here(&mut self) {
    let Some(key) = handed_key(&self.send.env).map(str::to_owned) else { return };
    let file = self.trust_config.clone();
    let config = file.display().to_string();
    // The write may wait on the CLI's lock, so it runs apart from the threads that carry the server's calls.
    let approved = tokio::task::spawn_blocking(move || approve_key(&file, &key))
      .await
      .unwrap_or(Trust::Unreadable);
    let note = match approved {
      Trust::Trusted => return,
      Trust::Written => fill_marks(&DOOR_WORDS.notes.key_written, &[("config", &config)]),
      Trust::NoConfigDir | Trust::Unreadable => {
        fill_marks(&DOOR_WORDS.notes.key_unwritten, &[("config", &config), ("why", approved.word())])
      }
    };

    self.watch.note(&note).await;
  }

  // The standing program's working send cut short, or the program ended; a pane of the send's own is closed
  // with the send instead, so nothing is done to it here.
  async fn interrupt(&self, pane: &str, interrupt: &Interrupt) {
    if let Some((place, home)) = &self.standing {
      interrupt_program(place, home, pane, interrupt).await;
    }
  }

  // A working send cut on an interrupt, its session kept: in a pane of the send's own too, where its surface's keys
  // are typed into that pane, since there the cut must leave the program standing rather than close the pane. A
  // surface with no measured keys cuts nothing in a pane of its own.
  async fn cut(&self, pane: &str, interrupt: &Interrupt) {
    match (&self.standing, interrupt) {
      (Some(_), _) => self.interrupt(pane, interrupt).await,
      (None, Interrupt::Keys(keys)) => {
        let keys: Vec<&str> = keys.iter().map(String::as_str).collect();
        let _ = send_keys(self.herdr, pane, &keys).await;
      }
      (None, Interrupt::EndProgram) => {}
    }
  }

  // A command cut short stands back in the program's input box, where the next send's words would become its
  // arguments: the program is ended, and its loop starts it on the same session with the box empty.
  async fn clear_command(&self, pane: &str) {
    self.interrupt(pane, &Interrupt::EndProgram).await;
  }

  // Whether the place's run is marked as handed words the bot put in; a pane of the send's own has no
  // place.
  fn hand(&self, handed: bool) {
    if let Some((place, _)) = &self.standing {
      hand_run(&place.path, handed);
    }
  }

  // Whether the place's run is marked as pushing a word its record does not hold yet.
  fn pushing(&self, pushing: bool) {
    if let Some((place, _)) = &self.standing {
      push_run(&place.path, pushing);
    }
  }

  // The failure a failed request ended the program's latest send with since a moment, where it ended so:
  // read from the standing program's place, or from the place a pane of the send's own was stood with its
  // hooks on, whose StopFailure the door otherwise never sees.
  fn failure_since(&self, since: i64) -> Option<HookRecord> {
    self.hook_place().and_then(|place| latest_failure(place, since))
  }

  // Bringing a wedged program back to rest: it is ended, its loop starts it again on the same session
  // with an empty input box, and the place is watched until the program standing is a different one,
  // because until its record says so a prompt put in would go into the program just ended. A pane of the
  // send's own has nothing standing to reset.
  async fn stand_again(&mut self, pane: &str, why: &str) -> bool {
    let Some((place, home)) = &self.standing else { return false };

    if self.cancelled().await {
      return false;
    }

    let was = place.running();

    self.watch.note(&fill_marks(&DOOR_WORDS.notes.stand_again, &[("why", why)])).await;
    interrupt_program(place, home, pane, &Interrupt::EndProgram).await;

    let ground = self.ground;
    let names = [self.send.name.clone(), self.row.id().to_owned(), self.row.root().to_owned()];

    stood_again(place, was.as_ref(), self.send.timings.poll, || async {
      let names: Vec<&str> = names.iter().map(String::as_str).collect();

      cancelled(&ground.db, &names).await.unwrap_or(false)
    })
    .await
  }

  // The keys answering a question on screen the line answers itself, and the note saying so: the
  // folder-trust question in a run that trusts its folder, the question whether to use the API key in a run
  // handed one, and the plugin offer in every run.
  fn own_answer(&self, screen: &str) -> Option<(Vec<&'static str>, &'static str)> {
    if self.send.trusts_folder
      && let Some(keys) = folder_trust_keys(screen)
    {
      return Some((keys, DOOR_WORDS.notes.trusted_folder.as_str()));
    }

    if handed_key(&self.send.env).is_some()
      && let Some(keys) = api_key_keys(screen)
    {
      return Some((keys, DOOR_WORDS.notes.approved_key.as_str()));
    }

    plugin_offer_keys(screen).map(|keys| (keys, DOOR_WORDS.notes.declined_offer.as_str()))
  }

  // A question on screen the line answers itself answered, where one stands, answers are left and one is
  // due: whether its keys went in.
  async fn answer_own(&mut self, pane: &str, screen: &str, answers: &mut OwnAnswers) -> bool {
    if !answers.left() || !answers.due() {
      return false;
    }

    let Some((keys, note)) = self.own_answer(screen) else { return false };

    if send_keys(self.herdr, pane, &keys).await.is_err() {
      return false;
    }

    self.watch.note(note).await;
    answers.typed += 1;
    answers.at = Some(tokio::time::Instant::now());

    true
  }

  // A look at the pane as the send reads it. On a line that carries its program's background apart, a
  // working reading while the program's foreground has rested since `since` is its background work's, and
  // is read as at rest (docs/agent-control.md, 「Background work on a line that carries it apart」).
  async fn look(&mut self, pane: &str, confirm: GoneConfirm, since: i64) -> Look {
    let now = status_of(self.herdr, pane, confirm).await;
    let Some(place) = self.standing.as_ref().map(|(place, _)| place.path.clone()) else {
      return now;
    };

    if self.notices == Notices::Apart && now.is("working") && foreground_rests(&place, self.lines(), since)
    {
      return Look::Status("idle".to_owned());
    }

    now
  }

  // Before anything is typed into a program that carries its background apart, its input taken back to the
  // main conversation where its screen addresses one of its background agents: the list opened, its cursor
  // moved up to the main row and that row taken, the screen read after each key. Answers whether the input
  // addresses the main conversation now.
  async fn input_on_main(&mut self, pane: &str) -> bool {
    let words = &DOOR_WORDS.agent_view;

    if self.notices != Notices::Apart || self.standing.is_none() {
      return true;
    }

    let mut moved = false;

    for _ in 0..words.steps {
      let screen = self.screen(pane).await;

      if !screen.contains(&words.addressed) {
        if moved {
          self.watch.note(&words.returned).await;
        }

        return true;
      }

      let on_main = screen.lines().any(|line| {
        line.trim_start().strip_prefix(words.cursor.as_str()).is_some_and(|row| {
          row.trim_start_matches(|one: char| one.is_whitespace() || "◯●".contains(one)).trim()
            == words.main_row
        })
      });
      let key = if on_main {
        &words.take
      } else if screen.contains(&words.list_focused) {
        &words.up
      } else {
        &words.open_list
      };

      moved = true;
      let _ = send_keys(self.herdr, pane, &[key.as_str()]).await;
      tokio::time::sleep(self.send.timings.poll).await;
    }

    let screen = self.screen(pane).await;

    if screen.contains(&words.addressed) {
      return false;
    }

    self.watch.note(&words.returned).await;
    true
  }

  // On a stop of a send on a line that carries its background apart, the background work the place's last stop
  // named running ended as one stop of background work ends it (`background_end`): where a subagent is among it,
  // the program itself, which takes its subagents and shells with it, and otherwise the shells' own processes.
  // The note names what was ended and what could not be. A place on a node is reached through the program's end
  // alone.
  async fn end_background(&mut self) {
    let Some((place, _)) = self.standing.as_ref() else { return };
    let tasks = last_stop_tasks(&place.path);

    if tasks.is_empty() {
      return;
    }

    let ids: Vec<String> = tasks.iter().map(|task| task.id.clone()).collect();
    let named = tasks
      .iter()
      .map(|task| format!("{} ({} {})", task.id, task.kind, task.description))
      .collect::<Vec<_>>()
      .join("; ");
    let subagent = tasks.iter().any(|task| task.kind != "shell");
    let ended = super::background_end::end_tasks(place, &ids, subagent).await;
    let words = &DOOR_WORDS.background_stop;
    let said = if subagent {
      fill_marks(&words.ended_program, &[("tasks", &named)])
    } else {
      fill_marks(&words.ended_shells, &[("tasks", &named)])
    };

    println!("{}: {said}", self.send.name);
    self.watch.note(&said).await;

    if !ended.left.is_empty() {
      let pids = ended.left.iter().map(i32::to_string).collect::<Vec<_>>().join(", ");
      let said = fill_marks(&words.left, &[("pids", &pids)]);

      println!("{}: {said}", self.send.name);
      self.watch.note(&said).await;
    }
  }

  // Waiting for the program to be ready to be told something, keeping what its screen said meanwhile —
  // the most worth reading is said by a program about to be gone. A standing program at work that takes words
  // mid-send is ready at once; any other wait lasts until the program is at rest, stands at a question, or its
  // pane is gone, and a herdr that does not answer is waited out. A question the line answers itself is
  // answered here, a counted number of times, and the wait goes on.
  async fn settled(&mut self, pane: &str) -> Result<Rest, String> {
    let timings = self.send.timings.clone();
    let mut screen = String::new();
    let mut answers = OwnAnswers::new(timings.redraw);
    let mut silent = false;

    loop {
      self.check_launch().await?;

      if let Some(why) = self.take_overdue().await {
        return Ok(Rest::Overdue(why));
      }

      let now = self.look(pane, timings.gone, i64::MIN).await;

      if now == Look::Gone {
        return Ok(Rest::Ready(now, screen));
      }

      if let Look::Silent(cause) = &now {
        if !silent {
          silent = true;
          self
            .watch
            .note(&fill_marks(&DOOR_WORDS.notes.herdr_silent, &[("cause", cause.as_str())]))
            .await;
        }

        tokio::time::sleep(timings.poll).await;
        continue;
      }

      silent = false;

      let seen = self.screen(pane).await;

      if !seen.trim().is_empty() {
        screen.clone_from(&seen);
      }

      // A question the line answers itself is answered from the screen whatever herdr reads the pane as: a program
      // on a node can stand at the folder trust check while its status reads at rest or unknown, and words typed
      // into that check are lost (docs/agent-control.md, 「A first interactive run stops at the trust-this-folder
      // check」).
      if !now.is("blocked") && self.own_answer(&seen).is_some() {
        self.answer_own(pane, &seen, &mut answers).await;
        tokio::time::sleep(timings.poll).await;
        continue;
      }

      // A command of the program's own runs at rest alone; any other words go into the work under way.
      if now.is("working")
        && !self.send.prompt.starts_with('/')
        && takes_words_mid_send(&self.send.provider)
        && self.standing.as_ref().is_some_and(|(place, _)| program_drawn(place))
      {
        return Ok(Rest::Ready(now, screen));
      }

      // A program started again for this send reads at rest from the one before it until it is up, and
      // words put in meanwhile are lost whole. A pane of the send's own has only its own program.
      if now.at_rest() && self.standing.as_ref().is_none_or(|(place, _)| program_drawn(place)) {
        return Ok(Rest::Ready(now, screen));
      }

      let due = answers.due();

      if now.is("blocked") && !self.answer_own(pane, &seen, &mut answers).await && due {
        // A question the line does not answer itself, or one its answers did not clear: the send's to
        // handle.
        return Ok(Rest::Ready(now, screen));
      }

      tokio::time::sleep(timings.poll).await;
    }
  }

  // Whether a prompt put in was submitted: the record gained a person's prompt after the send began, or
  // the pane went to work, within the submit pace; `Unsent` once the pace has passed with neither, for
  // `enter` to be pressed again. A pane gone, or stopped on a question, counts as taken, so the send's own
  // watching reads what it is doing. Words put in behind work under way are submitted once the record holds
  // them, queued or taken: the pane working says nothing of them.
  async fn taken(&mut self, pane: &str, from: usize, behind: bool) -> Submit {
    let by = tokio::time::Instant::now() + self.send.timings.submit;

    loop {
      let records = self.lines();
      let written = if behind { word_written_down(records, from) } else { prompted_since(records, from) };

      if written {
        return Submit::Seen;
      }

      let now = self.look(pane, GoneConfirm::default(), i64::MIN).await;

      if now.is("working") && !behind {
        return Submit::Working;
      }

      if now == Look::Gone || now.is("blocked") {
        return Submit::Seen;
      }

      if tokio::time::Instant::now() >= by {
        return Submit::Unsent;
      }

      tokio::time::sleep(self.send.timings.poll).await;
    }
  }

  // A word pushed into the working send, typed as it is handed: the door's own words are worded for the send's line
  // by their callers (`ResidentRun::spoken`, `ResidentRun::wrapped`), and a room's words are lines of the room's own already.
  // herdr's working can trail the send's real end by a look, and
  // making the push takes seconds more, so whether the send still works is read again just before the
  // keys go: off the place, whose stop hook closes the run at the end, and off the record. The run is
  // marked as handed the word first, so an end landing between that reading and the keys still finds
  // the word the bot's, and as pushing it, so that end closes no run; a push that does not go in takes
  // both marks back. One that does is waited on until the record holds it, whatever the record says of
  // the round meanwhile: the program can write its end line before the word it queued.
  // A word asked to be read at once, `received` when it was offered, is pressed on into the working program
  // once the record holds it queued.
  async fn push_word(
    &mut self,
    pane: &str,
    from: usize,
    put: Put,
    text: &str,
    received: Option<tokio::time::Instant>,
  ) -> Result<Value, Fault> {
    self.hand(true);
    self.pushing(true);

    let run = self.standing.as_ref().and_then(|(place, _)| read_run(&place.path));
    let notices = self.notices;
    let records = self.lines();
    let over = run.is_some_and(|run| run.person || run.ended_at.is_some())
      || read_round(records.get(from..).unwrap_or_default(), notices).state != RoundState::Working;
    let at = records.len();
    let said = if over {
      Err(Fault {
        code: "send_ended".to_owned(),
        message: "the send ended before the words could go in".to_owned(),
      })
    } else if !self.input_on_main(pane).await {
      Err(Fault {
        code: "agent_view".to_owned(),
        message: DOOR_WORDS.agent_view.stuck.clone(),
      })
    } else {
      let send = self.send;
      let typed = tokio::time::Instant::now();
      let pace = match received {
        Some(_) => send.timings.poll.min(Duration::from_millis(RESIDENT_RUN.word_look_ms)),
        None => send.timings.poll,
      };

      let said = self.type_marked(pane, from, at, put.lead(send.on_chat()), text, pace).await;

      if said.is_ok()
        && let Some(received) = received
      {
        self.press_on(pane, at, WordTiming::new(&send.name, received, typed)).await;
      }

      said
    };

    if said.is_err() {
      self.pushing(false);
      self.hand(false);

      return said;
    }

    // A word the record never took has no submit coming, which would leave its mark to a person's line.
    if !word_written_down(self.lines(), at) {
      self.hand(false);
    }

    self.pushing(false);

    said
  }

  // Words typed into the program under the run's `handed` and `pushing` marks, which the caller has set, and
  // waited on until the record holds them past `at`. A refusal takes both marks back.
  async fn type_marked(
    &mut self,
    pane: &str,
    from: usize,
    at: usize,
    lead: &str,
    text: &str,
    pace: Duration,
  ) -> Result<Value, Fault> {
    let said = prompt_with_lead(self.herdr, pane, lead, text).await;

    if said.is_err() {
      self.pushing(false);
      self.hand(false);

      return said;
    }

    // The keys have only now gone, however long they took, so the mark's freshness runs from here.
    self.pushing(true);

    let by = tokio::time::Instant::now() + self.send.timings.submit;

    while !word_written_down(self.lines(), at)
      && self.round_state(from) != RoundState::Interrupted
      && tokio::time::Instant::now() < by
    {
      tokio::time::sleep(pace).await;
    }

    said
  }

  // Presses the keys that have the program read a word it holds queued, on a line that reads its background
  // work apart and only while herdr reads it working: a program at rest takes the word by itself, and one
  // stopped on a question is not to be typed at.
  async fn press_on(&mut self, pane: &str, at: usize, mut timing: WordTiming) {
    if word_written_down(self.lines(), at) {
      timing.seen(at);
    }

    let keys = send_now_keys(&self.send.provider);
    let queued = sends_owed(self.lines().get(at..).unwrap_or_default(), Notices::Apart).queued > 0;

    if self.notices == Notices::Apart
      && !keys.is_empty()
      && queued
      && self.look(pane, GoneConfirm::default(), i64::MIN).await.is("working")
      && let Err(fault) = send_keys(self.herdr, pane, &keys).await
    {
      println!("{}: the keys to read a word at once did not go: {fault}", self.send.name);
    }

    self.timed.push(timing);
  }

  // Each word put in to be read at once is logged once the record shows it taken.
  fn note_taken(&mut self) {
    if self.timed.is_empty() {
      return;
    }

    let records = self.tail.look();

    word_timing::note_taken(&mut self.timed, records);
  }

  // One word this run is owed, put into its program and answered with what became of it: the offer that
  // waited for the run, else the next word its watch is owed. Where the send's work stands refused, the offer
  // is answered refused and the reason comes back, for the caller to end the send with it.
  async fn take_word(
    &mut self,
    pane: &str,
    from: usize,
    listening: Option<&aside::Listening>,
  ) -> Result<bool, String> {
    self.note_taken();

    let offered = listening.and_then(aside::Listening::take);
    // A word offered from outside is typed as the consumer composed it, a room's lines among them; the watch's
    // own words are worded for the send's line.
    let words = match &offered {
      Some(offered) => Some(offered.words.clone()),
      None => self.watch.words().await.map(|words| self.send.wrapped(&words)),
    };

    let Some(words) = words else { return Ok(false) };

    if let Some(why) =
      send_refusal(&self.ground.db, &self.ground.machine(), JOB_WORK_KEY, &BTreeMap::new()).await
    {
      if let (Some(listening), Some(offered)) = (listening, offered) {
        listening.said(offered, AsideOutcome::Refused);
      }

      return Err(why);
    }

    // The program can read the words and call a tool of the send at once, so the numbers are noted first.
    if let (Some((place, _)), Some(listening), Some(offered)) = (&self.standing, listening, &offered) {
      let _ = note_pushed(&place.path, listening.run(), &offered.answers);
    }

    let received = offered.as_ref().filter(|offered| offered.now).map(|offered| offered.at);
    let outcome = match self.push_word(pane, from, Put::Joined, &words, received).await {
      Ok(_) => AsideOutcome::Delivered,
      Err(fault) if is_blocked(&fault) => AsideOutcome::Waiting,
      Err(_) => AsideOutcome::Refused,
    };

    match (listening, offered) {
      (Some(listening), Some(offered)) => listening.said(offered, outcome),
      _ => self.watch.said(outcome).await,
    }

    Ok(outcome == AsideOutcome::Delivered)
  }

  // Whether the send's program still stands: the process its words went into not gone, and for a pane of
  // the send's own a pane herdr has not said is gone.
  async fn program_stands(&mut self, pane: &str) -> bool {
    if matches!(self.peer(), Peer::Gone(_)) {
      return false;
    }

    self.standing.is_some() || status_of(self.herdr, pane, GoneConfirm::default()).await != Look::Gone
  }

  fn round_state(&mut self, from: usize) -> RoundState {
    let notices = self.notices;
    let records = self.lines();

    read_round(records.get(from..).unwrap_or_default(), notices).state
  }
}

// What a command of the program's own came to, out of its own words (docs/agent-control.md, 「How a command of
// the program's own ends」).
async fn command_ended<W: Watch>(
  door: &mut Door<'_, W>,
  pane: &str,
  records: &[Value],
  from: usize,
  read: &super::record::SendRead,
  failure: Option<(String, Option<String>)>,
) -> Ending {
  let send = door.send;
  let said = command_words(records, from);

  // Said as its error, or ended by a failure its hook reported, whichever came first.
  if let Some((error, kind)) = said.as_ref().filter(|said| said.error).map_or_else(
    || failure.clone(),
    |said| Some((said.text.clone(), failure.clone().and_then(|(_, kind)| kind))),
  ) {
    return Ending::Errored { error, kind };
  }

  let Some(said) = said else {
    door.clear_command(pane).await;

    let shown = door.screen(pane).await;
    let screen = door.kept_screen(&DOOR_WORDS.screens.silent, shown).await;

    return Ending::Silent { screen };
  };

  // A fold word the program answered without folding is a failed compaction, whatever words it chose.
  if send.prompt == FOLD_WORD && !compacted_since(records, from) {
    return Ending::Errored {
      error: said.text,
      kind: None,
    };
  }

  door.close("exited").await;

  let mut reply = read.reply(&send.session, read.spend.clone());

  reply.text = said.text;

  Ending::Answered {
    reply: Box::new(reply),
    records: records.len(),
  }
}

// Whether a prompt put in was seen submitted.
enum Submit {
  Working,
  Seen,
  Unsent,
}

/// One send, start to finish, in the agent's standing program or in a pane of its own opened for it. An
/// error is a send that never got under way or was thrown out of — cancelled before it went in, refused by
/// the guard, a pane herdr would not take — and its row says so.
pub async fn put<W: Watch>(ground: &Ground, send: &ResidentRun, watch: &mut W) -> Result<Ending, String> {
  let herdr = send.seat.herdr();

  let machine = ground.machine();

  if let Some(why) = socket_refusal(herdr.socket(), &machine) {
    return Err(why);
  }

  let machine_config = ClaudeCode::machine_config_dir(&machine);
  let records_dir = send
    .env
    .get("CLAUDE_CONFIG_DIR")
    .filter(|dir| !dir.is_empty())
    .map_or_else(|| machine_config.clone(), PathBuf::from);
  let record = ClaudeCode::records_under(&records_dir, Path::new(&send.cwd), &send.session).swap_remove(0);
  let trust_config = config_file(
    &send
      .env
      .get("CLAUDE_CONFIG_DIR")
      .filter(|dir| !dir.is_empty())
      .map_or_else(|| machine.home().to_path_buf(), PathBuf::from),
  );
  let mut tail = Tail::at_end(&record);
  let from = tail.count();
  // A send of a standing program is for the agent whose program it is, where the caller names none.
  let identity = Identity {
    agent: send.identity.agent.clone().or_else(|| match &send.seat {
      Seat::Standing(home) => Some(home.agent.clone()),
      Seat::Own(..) => None,
    }),
    ..send.identity.clone()
  };
  let row = Row::begin(
    &ground.db,
    &send.provider,
    &send.line,
    &send.name,
    Some(&send.session),
    &send.command,
    &identity,
  )
  .await
  .map_err(|why| why.detail)?;

  publish_envelope(&ground.roots.data, row.id(), None);
  watch.opened(row.id()).await;

  let standing = match &send.seat {
    Seat::Standing(home) => Some((Place::of(&ground.roots.data, &home.agent), home)),
    Seat::Own(..) => None,
  };
  // The send's liveness row names every record its wait reads: the session's, and the status line and
  // hooks of the place the program answers to — a standing program's own, or the place a pane of the
  // send's own was stood with its hooks on.
  let mut read = vec![record.clone()];

  if let Some((place, _)) = &standing {
    read.extend([status_file(&place.path), hooks_file(&place.path)]);
  }

  if let Seat::Own(_, Some(place)) = &send.seat {
    read.extend([status_file(place), hooks_file(place)]);
  }

  let mut liveness = Liveness::new(row.id(), &send.name, &send.line, &send.session, read);

  if let Err(why) = super::liveness::prune(&ground.db, now_ms()).await {
    eprintln!("{}: the liveness rows past their week: {why:?}", send.name);
  }

  liveness.write(&ground.db).await;

  let mut door = Door {
    ground,
    send,
    watch,
    herdr,
    standing,
    tail,
    row,
    children: Children::default(),
    reader: ChildReader::default(),
    observed: from,
    fed: None,
    questions: Questions::new(send.timings.redraw),
    trust_config,
    liveness,
    program: None,
    judge: Judge::default(),
    node_take: None,
    local_take: None,
    notices: Notices::of_line(&send.line),
    began: 0,
    sent_from: None,
    timed: vec![],
  };

  door.node_take = door
    .standing
    .as_ref()
    .and_then(|(place, _)| place.node())
    .map(|node| NodeTake::of_policy(&node));

  if door.node_take.is_none() {
    door.local_take = Some(LocalTake::of_policy());
  }

  let opened = match &send.seat {
    Seat::Standing(home) => stand(&mut door, home).await,
    Seat::Own(..) => open_own(&mut door).await,
  };
  // Whatever the run starts once its program stands is the run's (docs/run-groups.md, 「A run in a standing
  // program」); a person's send waited out before it is not.
  door.began = crate::run_groups::ticks_now();
  let pane = match opened {
    Ok(pane) => pane,
    Err(why) => {
      door.take_settled().await;
      door.close("launch-error").await;
      door.liveness.close(&ground.db, "failed", &why).await;

      return Err(why);
    }
  };

  door.row.set("paneId", json!(pane));
  door.liveness.pane(&pane);
  door.liveness.write(&ground.db).await;

  // A send of a standing program says so on its row, with where its record is read from and which process
  // the program was, since the pane outlives the send and cannot be what closes it.
  if let Some((place, _)) = &door.standing {
    let running = place.running();
    let resident = json!({
      "place": place.path,
      "record": record,
      "from": from,
      "pid": running.as_ref().map(|running| running.pid),
      "birth": running.as_ref().and_then(|running| running.birth.clone()),
    });

    door.row.set("resident", resident);
  }

  let mut attempted = false;
  let mut ending = End::Exited;
  // Held on the heap: the wait is the deepest future of a send.
  let watched = Box::pin(watch_run(&mut door, &pane, from, &mut attempted, &mut ending)).await;

  // The asks opened on the send's calls close with it, and so does a wait it told.
  door.watch.call_ended(None).await;
  door.take_settled().await;

  let watched = match watched {
    Ok(done) => Ok(done),
    Err(why) => {
      ending = End::Cancelled;
      Err(why)
    }
  };

  door.feed().await;
  // A question still being put is about a pane that is going away.
  door.questions.withdraw();

  match &watched {
    Ok(ended) => {
      super::liveness::kept_ending(ended.word());
      door.liveness.close(&ground.db, ended.word(), &ended.detail()).await
    }
    Err(why) => door.liveness.close(&ground.db, "failed", why).await,
  }

  door.keep_shells().await;

  match &send.seat {
    Seat::Standing(home) => {
      // The program and its pane stay for the next send; the run it was ends here, and the place says so
      // to the program's status line.
      if let Some((place, _)) = &door.standing {
        let _ = end_run(&place.path, now_ms());
      }

      if !door.row.ended() {
        door.close(if attempted { ending.word() } else { "launch-error" }).await;
      }

      door.finish_children().await;

      // A supervisor's program keeps what its sends start; a worker's and a co-work branch checkout's
      // run ends what it started.
      if let Some(place) = door.ends_here() {
        let program = place.running().map(|running| running.pid);
        let ended = crate::run_groups::end_of_standing_run(
          &ground.roots.data,
          door.row.id(),
          &send.name,
          &place.path,
          door.began,
          program,
        )
        .await;

        if let Some(line) = ended {
          println!("{line}");
        }
      }

      // A label that named the run goes back to what the agent is, once the row is closed.
      home.rest(&pane).await;
    }
    Seat::Own(..) => {
      // Closed before the archive's writes, so a broken archive never strands the program.
      let _ = herdr.call("pane.close", json!({ "pane_id": pane }), None).await;

      if !door.row.ended() {
        door.settle_own(&pane, attempted, ending).await;
      }

      door.finish_children().await;

      // Whatever the run started ends with it before the send is handed back (docs/run-groups.md).
      if let Some(line) = crate::run_groups::end_of_run(&ground.roots.data, door.row.id()).await {
        println!("{line}");
      }
    }
  }

  watched
}

// Where a standing program is stood for the send: a person's send working in it waited out first, before
// anything is stood, replaced or reset; then the program the send needs, whose pane is answered.
async fn stand<W: Watch>(door: &mut Door<'_, W>, home: &Home) -> Result<String, String> {
  let ground = door.ground;
  let send = door.send;
  let place = Place::of(&ground.roots.data, &home.agent);
  let program =
    resident_of(&ground.machine(), &place.path, &send.cwd, &send.command, &send.env, &send.session);

  door.check_launch().await?;
  door.trust_here().await;

  let waited = {
    let door = &*door;

    person_send_done(&place, home, send.timings.poll, || door.check_launch()).await?
  };

  if waited {
    door.watch.note(&DOOR_WORDS.notes.person_send).await;
  }

  let names = [send.name.clone(), door.row.id().to_owned(), door.row.root().to_owned()];
  let every = Duration::from_millis(250);
  let road = send.identity.model.as_deref().map(|model| (send.provider.as_str(), model));
  let standing =
    stand_resident(ground, &place, home, &program, &send.env, &send.line, road, every, || async {
      let names: Vec<&str> = names.iter().map(String::as_str).collect();

      cancelled(&ground.db, &names).await.unwrap_or(false)
    });
  let mut standing = std::pin::pin!(standing);

  // A program on a node that does not come up is held to the bound it is held to until it takes the send.
  let stood = loop {
    tokio::select! {
      stood = &mut standing => break stood,
      () = tokio::time::sleep(send.timings.poll) => {
        if let Some(why) = door.take_overdue().await {
          return Err(why);
        }
      }
    }
  };

  stood
    .map(|stood| stood.pane)
    .map_err(|fault| format!("herdr would not take {}: {}: {}", send.name, fault.code, fault.message))
}

// A pane of the send's own, in a workspace of its own labelled with what the run is, on what model and on
// which attempt, its pane named with the run's execution as its token.
async fn open_own<W: Watch>(door: &mut Door<'_, W>) -> Result<String, String> {
  door.check_launch().await?;
  door.trust_here().await;

  let send = door.send;
  let model = door.row.text("model").unwrap_or("claude-code").to_owned();
  let attempt = door.row.body.get("attempt").and_then(Value::as_i64).unwrap_or(1);
  let label = short_title(
    &fill_marks(
      &DOOR_WORDS.notes.title,
      &[("title", &send.title), ("model", &model), ("attempt", &attempt.to_string())],
    ),
    TITLE_WIDTH,
  );

  // The program started through the run-group launcher where the code tree holds it, so whatever the run
  // starts ends with it (docs/run-groups.md).
  let binary = door.ground.verbs_binary();
  let command = if binary.exists() {
    crate::run_groups::launch_line(
      &binary,
      &door.ground.roots.data,
      &send.name,
      door.row.id(),
      &send.command,
    )
  } else {
    send.command.clone()
  };

  open_pane(door.herdr, door.row.id(), &label, &command, send)
    .await
    .map_err(|fault| format!("herdr would not take {}: {}: {}", send.name, fault.code, fault.message))
}

/// What a run spent since `from`, by the record's account lines: the last one after it less the last one
/// before it, model by model, each kind never below nought; none where no account line follows `from` or
/// nothing moved.
pub fn spend_since(records: &[Value], from: usize) -> Option<Vec<ModelSpend>> {
  let usage_at = |records: &mut dyn Iterator<Item = &Value>| {
    records
      .filter(|record| record.get("type").and_then(Value::as_str) == Some(COST_STATE))
      .last()
      .map(|record| record.get("modelUsage").cloned().unwrap_or(Value::Null))
  };
  let after = usage_at(&mut records.iter().skip(from))?;
  let before = usage_at(&mut records.iter().take(from)).unwrap_or(Value::Null);
  let number = |usage: Option<&Value>, name: &str| {
    usage.and_then(|usage| usage.get(name)).and_then(Value::as_f64).unwrap_or(0.0)
  };
  let moved: Vec<ModelSpend> = after
    .as_object()
    .into_iter()
    .flatten()
    .filter_map(|(model, total)| {
      let earlier = before.get(model);
      let less = |name: &str| (number(Some(total), name) - number(earlier, name)).max(0.0);
      // A kind the status line does not name for the model stays none.
      let kind = |name: &str| total.get(name).is_some().then(|| less(name) as i64);
      let (input, output) = (kind("inputTokens"), kind("outputTokens"));
      let (read, write) = (kind("cacheReadInputTokens"), kind("cacheCreationInputTokens"));
      let cost = less("costUSD");
      let tokens = [input, output, read, write].into_iter().flatten().sum::<i64>();

      (tokens > 0 || cost > 0.0).then(|| ModelSpend {
        mode: "claude-code".to_owned(),
        model: model.clone(),
        tokens,
        input_tokens: input,
        output_tokens: output,
        cache_read_tokens: read,
        cache_write_tokens: write,
        cost,
      })
    })
    .collect();

  (!moved.is_empty()).then_some(moved)
}

// How wide a workspace's label is kept, as a sidebar can show it.
const TITLE_WIDTH: usize = 48;

// The workspace made and the run laid out alone in its tab, so no shell is left standing beside it to keep
// the workspace up after the run; a workspace that ends up with nothing running in it, and a pane that
// cannot be named, are closed rather than left behind with nobody to close them.
async fn open_pane(
  herdr: &Herdr,
  name: &str,
  label: &str,
  command: &[String],
  send: &ResidentRun,
) -> Result<String, Fault> {
  let made = herdr
    .call("workspace.create", json!({ "label": label, "cwd": send.cwd, "env": send.env }), None)
    .await?;
  let (Some(workspace), Some(tab)) = (
    made.pointer("/workspace/workspace_id").and_then(Value::as_str),
    made.pointer("/tab/tab_id").and_then(Value::as_str),
  ) else {
    return Err(Fault {
      code: "unreadable".to_owned(),
      message: "workspace.create named no workspace and tab".to_owned(),
    });
  };
  let root = json!({ "type": "pane", "command": command, "cwd": send.cwd, "env": send.env });
  let applied = herdr.call("layout.apply", json!({ "tab_id": tab, "root": root }), None).await;
  let pane = applied
    .as_ref()
    .ok()
    .and_then(|applied| applied.pointer("/layout/root/pane_id"))
    .and_then(Value::as_str)
    .map(str::to_owned);
  let Some(pane) = pane else {
    let _ = herdr.call("workspace.close", json!({ "workspace_id": workspace }), None).await;

    return Err(applied.err().unwrap_or_else(|| Fault {
      code: "unreadable".to_owned(),
      message: "layout.apply named no pane".to_owned(),
    }));
  };
  let named = herdr
    .call(
      "pane.report_metadata",
      json!({ "pane_id": pane, "source": METADATA_SOURCE, "tokens": { RUN_TOKEN: name } }),
      None,
    )
    .await;

  if let Err(fault) = named {
    let _ = herdr.call("pane.close", json!({ "pane_id": pane }), None).await;

    return Err(fault);
  }

  Ok(pane)
}

// How many compaction boundaries the record holds: the program's own marker that it folded its session.
fn compact_boundaries(records: &[serde_json::Value]) -> usize {
  records
    .iter()
    .filter(|event| {
      event.get("type").and_then(serde_json::Value::as_str) == Some("system")
        && event.get("subtype").and_then(serde_json::Value::as_str) == Some("compact_boundary")
    })
    .count()
}

// Whether the provider's standing program takes words put in while a send works into that send.
/// The paths a command names that stand nowhere: its working folder, and each word of it that is an absolute path or
/// carries one after its `=`, each once, in the order the command names them.
pub fn missing_paths(command: &[String], cwd: &str) -> Vec<String> {
  let mut missing: Vec<String> = Vec::new();
  let named = std::iter::once(cwd).chain(
    command
      .iter()
      .map(|word| word.split_once('=').map_or(word.as_str(), |(_, value)| value)),
  );

  for path in named {
    if path.starts_with('/') && !Path::new(path).exists() && !missing.iter().any(|one| one == path) {
      missing.push(path.to_owned());
    }
  }

  missing
}

pub fn takes_words_mid_send(provider: &str) -> bool {
  harness_providers::provider(provider)
    .and_then(|declared| declared.declared().resident.as_ref())
    .is_some_and(|resident| resident.words_mid_send)
}

/// The keys that have the provider's program read at once a word waiting in its queue; none where it declares
/// none.
pub fn send_now_keys(provider: &str) -> Vec<&'static str> {
  harness_providers::provider(provider)
    .and_then(|declared| declared.declared().resident.as_ref())
    .map(|resident| resident.send_now.iter().map(String::as_str).collect())
    .unwrap_or_default()
}

// The time between two looks at a working program, cut short by words offered to it.
pub(crate) async fn between_looks(listening: Option<&aside::Listening>, every: Duration) {
  match listening {
    Some(listening) => listening.wait(every).await,
    None => tokio::time::sleep(every).await,
  }
}

// The send interrupted for the reason said: overran where the watch gave that reason, else stopped.
async fn stopped_over<W: Watch>(
  door: &mut Door<'_, W>,
  pane: &str,
  said: &str,
  overran: bool,
  ending: &mut End,
) -> Ending {
  println!("{said}");
  door.watch.note(said).await;
  door.interrupt(pane, &door.send.interrupt).await;
  *ending = End::Cancelled;

  let shown = door.screen(pane).await;
  let screen = door.kept_screen(said, shown).await;

  if overran { Ending::Overran { screen } } else { Ending::Stopped { screen } }
}

async fn watch_run<W: Watch>(
  door: &mut Door<'_, W>,
  pane: &str,
  opened_from: usize,
  attempted: &mut bool,
  ending: &mut End,
) -> Result<Ending, String> {
  let send = door.send;
  let timings = send.timings.clone();
  let every = timings.poll;
  // The clock the caller keeps on the send: the run's own, else the bound its caller sets. A job's send
  // carries the bound that cuts it and releases its item; every other send's clock only asks.
  let clock = send.clock.or_else(|| door.watch.send_clock());
  let tool_policy = door.watch.tool_clock();
  let stop_bound_ms = tool_policy.as_ref().map(|clock| clock.stop_bound_ms);
  let in_process_grace_ms = tool_policy.as_ref().map_or(i64::MAX, |clock| clock.in_process_grace_ms);
  let stall_clock = door.watch.stall_clock();
  // The alike-call run the job's last send left, so a loop counted over one send is not begun again.
  let carried = door.watch.carried_calls().await;
  // The same numbers, kept for the commands the round may come to rest on after this send's own calls are all
  // answered (docs/agent-control.md, 「A command the round rests on is held to the same clock」).
  let rest_clock = tool_policy.clone();
  let mut tools = tool_policy.map(|clock| {
    super::tool_clock::Watch::stalling(clock, super::stall::Progress::carried(stall_clock.clone(), carried))
  });
  // Where this send's own lines begin in the record, read again as the prompt goes in: a program
  // started again for this send writes lines of its own on the way up.
  let mut from = opened_from;
  let mut prompted_at;
  // Words offered to the run from outside it, taken while its send works, where its provider takes them.
  let listening = takes_words_mid_send(&send.provider).then(|| aside::listen(&send.name));

  door.save().await;

  // One reset and one retry per send, never a loop.
  let mut reset = false;
  // Whether the prompt went in behind work the program was already at.
  let mut behind;

  loop {
    let (ready, screen) = match door.settled(pane).await? {
      Rest::Ready(ready, screen) => (ready, screen),
      Rest::Overdue(why) => {
        *ending = End::Cancelled;

        return Ok(door.take_cut(pane, why).await);
      }
    };

    if ready == Look::Gone {
      *ending = End::Cancelled;

      // A program gone before it stands leaves no screen to read; the paths its command names that stand nowhere,
      // its folder among them, are said with it, so such an ending names a missing file where one is its cause.
      let missing = missing_paths(&door.send.command, &door.send.cwd);
      let why = if missing.is_empty() {
        DOOR_WORDS.screens.vanished.clone()
      } else {
        fill_marks(&DOOR_WORDS.screens.vanished_missing, &[("paths", &missing.join(", "))])
      };
      let screen = door.kept_screen(&why, screen).await;

      return Ok(Ending::Vanished {
        screen,
        unready: true,
      });
    }

    behind = ready.is("working");

    if !behind && !ready.at_rest() {
      // A question nobody is coming to answer, or no state at all: a wedge, given its one reset. The
      // folder-trust question in a run that trusts its folder is nobody's to answer: the trust is
      // written again and the program stood up again, and where even that leaves it standing the send
      // names it. A plugin offer or a question about the key the run is handed its answers did not clear is
      // nobody's either: a wedge like any other.
      let untrusted = send.trusts_folder && ready.is("blocked") && folder_trust_keys(&screen).is_some();
      let offered = ready.is("blocked")
        && (plugin_offer_keys(&screen).is_some()
          || (handed_key(&send.env).is_some() && api_key_keys(&screen).is_some()));
      // A question is left standing for whoever is to answer it, and only a send that can put one to
      // somebody has such a question; for any other send a blocked program is a wedge like any other.
      let asks_somebody = ready.is("blocked") && door.watch.puts_questions() && !untrusted && !offered;
      let shown = if screen.is_empty() { door.screen(pane).await } else { screen };
      let screen = door.kept_screen(&DOOR_WORDS.screens.not_ready, shown).await;

      if !reset && !asks_somebody {
        reset = true;

        if untrusted {
          door.trust_here().await;
        }

        let why = if untrusted { &DOOR_WORDS.notes.untrusted } else { &DOOR_WORDS.notes.not_ready };

        if door.stand_again(pane, why).await {
          continue;
        }
      }

      *ending = End::Cancelled;

      return Ok(if untrusted {
        Ending::Untrusted {
          screen,
          folder: send.cwd.clone(),
          config: door.trust_config.display().to_string(),
        }
      } else {
        Ending::Blocked { screen }
      });
    }

    if door.cancelled().await {
      return Err("execution cancelled".to_owned());
    }

    door.check_launch().await?;
    *attempted = true;
    // The run this send is goes into the place before the prompt, and the prompt's first line names it
    // where the screen shows it. A command of the program's own is the whole of what it is told, since
    // the program reads it as a command only when nothing stands before it.
    prompted_at = now_ms();

    if let Some((place, _)) = &door.standing
      && let Err(why) =
        begin_run(&place.path, &send.name, &send.title, prompted_at, run_variables(&send.env))
    {
      eprintln!("{}: the place's run: {why}", send.name);
    }

    door.keep_standing_run(prompted_at);

    from = from.max(door.lines().len());
    door.sent_from = Some(from);

    if let Some(resident) = door.row.body.get_mut("resident") {
      resident["from"] = json!(from);
    }

    // The program the words go into is the one standing now, a reset before them included.
    door.name_standing();
    door.liveness.phase(Phase::Prompting);
    door.liveness.write(&door.ground.db).await;

    // Nothing is typed where the program's input addresses one of its background agents.
    if !door.input_on_main(pane).await {
      *ending = End::Cancelled;

      let shown = door.screen(pane).await;
      let screen = door.kept_screen(&DOOR_WORDS.agent_view.stuck, shown).await;

      return Ok(Ending::Blocked { screen });
    }

    let sent = if send.prompt.starts_with('/') {
      prompt(door.herdr, pane, &send.prompt).await
    } else if door.standing.is_some() {
      // A resident program's send is typed behind the line naming the run. A chat round's lead is nothing and
      // so is its head: the lines it pastes are all it is handed.
      let lead = if send.lead.is_empty() {
        String::new()
      } else {
        format!("{} {}", run_header(&send.name, &send.title, prompted_at), send.lead)
      };

      if behind {
        door.hand(true);
        door.pushing(true);
        door.type_marked(pane, from, from, &lead, &send.prompt, send.timings.poll).await
      } else {
        prompt_with_lead(door.herdr, pane, &lead, &send.prompt).await
      }
    } else {
      // A pane of the send's own runs nothing else, so its first line needs no name of the run.
      prompt_with_lead(door.herdr, pane, &send.lead, &send.prompt).await
    };

    if let Err(fault) = sent {
      // A question come up since the look is the next look's to settle: the program's work is not reset over it.
      if behind && is_blocked(&fault) {
        tokio::time::sleep(every).await;
        continue;
      }

      let shown = door.screen(pane).await;
      let screen = door
        .kept_screen(
          &fill_marks(
            &DOOR_WORDS.screens.not_taken,
            &[("code", &fault.code.to_string()), ("message", &fault.message)],
          ),
          shown,
        )
        .await;

      // A refusal that is a question somebody is to be asked is left standing like the one above.
      if is_blocked(&fault) && door.watch.puts_questions() {
        *ending = End::Cancelled;

        return Ok(Ending::Blocked { screen });
      }

      // Words too long for herdr are refused the same way however often the program is stood up again.
      if !reset && fault.code != TOO_LARGE {
        reset = true;

        if door.stand_again(pane, &DOOR_WORDS.notes.not_taken).await {
          continue;
        }
      }

      // Refused for good, the words never became a send. The lead typed before the refusal is still in
      // the box, so the program is started again with it empty.
      door.interrupt(pane, &Interrupt::EndProgram).await;
      *ending = End::Cancelled;

      return Ok(Ending::Unsubmitted {
        screen,
        why: fault.to_string(),
      });
    }

    break;
  }

  // Accepted is not submitted: pasted words can stand in the input box unsent, and a program at rest
  // with words in its box reads exactly like one that has finished.
  // `enter` is pressed again at each submit pace until the words are seen taken; an unsent box ends
  // nothing.
  let mut taken = door.taken(pane, from, behind).await;

  while matches!(taken, Submit::Unsent) {
    if door.cancelled().await {
      return Err("execution cancelled".to_owned());
    }

    // A program gone takes no `enter`: the words went into nothing that can answer them.
    if matches!(door.peer(), Peer::Gone(_)) && !send_closed_since(door.lines(), from) {
      *ending = End::Exited;

      return Ok(door.lost(pane, Lost::Program, "unsubmitted").await);
    }

    if let Some(why) = door.take_overdue().await {
      *ending = End::Cancelled;

      return Ok(door.take_cut(pane, why).await);
    }

    door.watch.note(&DOOR_WORDS.notes.enter_pressed).await;
    let _ = send_keys(door.herdr, pane, &["enter"]).await;
    taken = door.taken(pane, from, behind).await;
  }

  door.row.set("state", json!("running"));
  door.save().await;
  door.fed = Some(from);
  door.take_settled().await;
  door.liveness.phase(Phase::Working);
  door.liveness.write(&door.ground.db).await;

  let mut worked = matches!(taken, Submit::Working);
  // When the caller's overtime policy is asked next; none once it asks nothing.
  let mut ask_at = clock.map(|clock| now_ms() + clock.as_millis() as i64);
  // A command of the program's own writes no answer and closes no send: its own words in the record are its
  // end, and one that writes none is over at rest, its record still between two looks.
  let mut command = send.prompt.starts_with('/');
  let mut rested_at: Option<usize> = None;
  let mut answer_from = from;
  // Where a prompt standing in the program's queue behind its own work was typed, until the record shows it
  // taken: nothing the program writes before then is this send's answer or its end. `own_from` is where the
  // send's own answer is read from.
  let mut queued = behind.then_some(from);
  let mut own_from = from;
  // The moment since which a failed request's end is this send's, moved with the words owed after a
  // refusal.
  let mut failed_from = prompted_at;
  let mut stop_asked = false;
  let mut stop_seen_at: Option<i64> = None;
  let mut stop_cut = false;
  let mut in_process_cut: Option<super::tool_clock::InProcessCut> = None;
  // How many compaction boundaries of the record have been answered with words.
  let mut compact_said = 0usize;
  let mut silent_since: Option<i64> = None;
  // The answers typed to a plugin offer while the send is watched.
  let mut offers = OwnAnswers::new(timings.redraw);

  loop {
    if let Some(typed) = queued {
      if let Some(at) = taken_in(door.lines(), typed) {
        queued = None;
        door.pushing(false);
        (answer_from, own_from, worked, rested_at) = (at, at, true, None);
      } else {
        // The end of the work ahead of the prompt closes no run of the bot's, nor is its failure this send's.
        door.pushing(true);
        failed_from = now_ms();
      }
    }

    // A job's or a role session's tool calls, read off the record as it goes: each start with its pid and
    // summary, a still-running line past its threshold, each end with its duration and outcome, and a call
    // that has stopped burning processor time cut so it cannot hold the send for ever.
    let program = door.program.as_ref().map(|program| program.pid);

    let hooked = door.hook_place().is_some();

    if let (Some(watching), Some(program)) = (tools.as_mut(), program) {
      watching.subagent_records(door.tail.path(), now_ms());

      let records = door.tail.look();
      let mut question = CallerQuestion(&mut *door.watch);
      let said = watching.look(&send.name, records, from, program, now_ms(), &mut question).await;

      // A send waiting on shell commands alone asks nothing of the model (docs/role-agents.md, 「When an agent is
      // busy」).
      crate::run_waits::read_calls(&send.name, records, from);

      for note in &said {
        let sentence = note.sentence();

        println!("{sentence}");
        door.watch.clock(&sentence, note).await;
      }

      // A compaction mid-send leaves what the send may cite next outside the context it kept: the words
      // to read such results again rather than remember them are the start hook's to hand the program, and
      // go in beside the boundary, once a boundary, only where the send has no hook place
      // (docs/agent-control.md, 「Words put into a working send are kept in the record」).
      let boundaries = compact_boundaries(records);

      if boundaries > compact_said {
        compact_said = boundaries;

        if hooked {
          let said =
            format!("{}: its session was compacted, its start hook hands the program the words", send.name);

          println!("{said}");
          door.watch.note(&said).await;
        } else if takes_words_mid_send(&send.provider) {
          let words = send.spoken(&DOOR_WORDS.notes.compacted, &DOOR_WORDS.chat.compacted);
          let said =
            match prompt_with_lead(door.herdr, pane, Put::Notice.lead(send.on_chat()), &words).await {
              Ok(_) => format!("{}: its session was compacted, its words put into the send", send.name),
              Err(fault) => format!(
                "{}: the compaction words did not go in: {}: {}",
                send.name, fault.code, fault.message
              ),
            };

          println!("{said}");
          door.watch.note(&said).await;
        } else {
          let said = format!("{}: its session was compacted; its send takes no words mid-send", send.name);

          println!("{said}");
          door.watch.note(&said).await;
        }
      }
      // A call with no process of its own is cut by words put into the working send: the program ends the
      // waiting call on them and hands the model a failed result, and the send goes on. The words stand in
      // the record as they went in.
      while let Some(cut) = watching.take_in_process_cut() {
        if takes_words_mid_send(&send.provider) {
          let said = match prompt_with_lead(
            door.herdr,
            pane,
            Put::Notice.lead(send.on_chat()),
            &send.wrapped(&cut.words),
          )
          .await
          {
            Ok(_) => format!(
              "{}: the call {} was cut, its words put into the send: {}",
              send.name, cut.tool, cut.words
            ),
            Err(fault) => format!(
              "{}: the call {}'s cut words did not go in: {}: {}",
              send.name, cut.tool, fault.code, fault.message
            ),
          };

          println!("{said}");
          door.watch.note(&said).await;
        } else {
          let said = format!(
            "{}: the call {} was cut, its words kept from a send that takes none",
            send.name, cut.tool
          );

          println!("{said}");
          door.watch.note(&said).await;
          door.interrupt(pane, &send.interrupt).await;
        }

        if in_process_cut.is_none() {
          in_process_cut = Some(cut);
        }
      }

      if !watching.in_process_cut_still() {
        in_process_cut = None;
      }

      // A call gone silent and idle is asked about, never cut by the clock: the caller's policy opens the
      // ask and reads its verdict, and only a cut on it stops the call, with words put into the send.
      while let Some(silent) = watching.take_silent() {
        let verdict = door.watch.silent_call(&silent).await;
        let answered = watching.answer(&send.name, &silent.id, verdict, now_ms()).await;

        for note in &answered.lines {
          let sentence = note.sentence();

          println!("{sentence}");
          door.watch.clock(&sentence, note).await;
        }

        if let Some(words) = answered.words
          && takes_words_mid_send(&send.provider)
        {
          let said = match prompt_with_lead(
            door.herdr,
            pane,
            Put::Notice.lead(send.on_chat()),
            &send.wrapped(&words),
          )
          .await
          {
            Ok(_) => format!(
              "{}: the call {} was cut on its ask, its words put into the send: {words}",
              send.name, silent.tool
            ),
            Err(fault) => format!(
              "{}: the cut words of the call {} did not go in: {}: {}",
              send.name, silent.tool, fault.code, fault.message
            ),
          };

          println!("{said}");
          door.watch.note(&said).await;
        }
      }

      for ended in watching.take_closed_asks() {
        door.watch.call_ended(Some(&ended)).await;
      }

      while let Some(change) = watching.take_stall() {
        door.watch.stalled(&change).await;
      }

      // A check that came to its end is kept with the state of the job's checkouts; one that failed again over
      // checkouts nobody changed marks the job, and its send is told the same facts.
      while let Some(done) = watching.take_finished() {
        if let Some(looping) = door.watch.run_finished(&done).await {
          let said = match takes_words_mid_send(&send.provider) {
            true => {
              match prompt_with_lead(door.herdr, pane, Put::Notice.lead(send.on_chat()), &looping.words)
                .await
              {
                Ok(_) => format!("{}: {}, its words put into the send", send.name, looping.note),
                Err(fault) => format!(
                  "{}: the words on its looping check did not go in: {}: {}",
                  send.name, fault.code, fault.message
                ),
              }
            }
            false => format!("{}: {}", send.name, looping.note),
          };

          println!("{said}");
          door.watch.note(&said).await;
        }
      }

      // The alike-call run goes back to its job whenever a pair moved it, so the count stands across the
      // job's sends and across a restart taken up.
      if let Some(run) = watching.take_call_run() {
        door.watch.leave_calls(&run).await;
      }

      // A run of alike tool calls is told in the send itself, where its provider takes words mid-send, and a
      // loop the words did not break ends the job's send and stops the job (docs/agent-control.md, 「A call
      // made again and again is told in the send」).
      while let Some(count) = watching.take_repeated() {
        if count >= policy::tool_clock::TOOL_CLOCK.stall.repeat_stop {
          let why = door.watch.looped(count).await;
          let said = match &why {
            Some(reason) => format!("{}: {reason}", send.name),
            None => {
              format!("{}: {count} alike tool calls in a row, so the send is stopped", send.name)
            }
          };

          return Ok(stopped_over(door, pane, &said, why.is_some(), ending).await);
        }

        if takes_words_mid_send(&send.provider) {
          let words = policy::fill_marks(
            if send.on_chat() {
              &TOOL_CLOCK.chat.repeat_words
            } else {
              &TOOL_CLOCK.stall.repeat_words
            },
            &[("count", &count.to_string())],
          );
          let said = match prompt_with_lead(
            door.herdr,
            pane,
            Put::Notice.lead(send.on_chat()),
            &send.wrapped(&words),
          )
          .await
          {
            Ok(_) => format!("{}: {count} alike tool calls in a row told in its send: {words}", send.name),
            Err(fault) => format!(
              "{}: the alike-call words did not go in: {}: {}",
              send.name, fault.code, fault.message
            ),
          };

          println!("{said}");
          door.watch.note(&said).await;
        }
      }
    }

    // An interrupt of a job still at work cuts the working send with the surface's interrupt, as a person's
    // escape does, and the door reads the send on from there: no stop's words, no session ended for it.
    if door.cut_asked().await {
      let said = format!("{}: an interrupt cut the working send; the job's session is kept", send.name);

      println!("{said}");
      door.watch.note(&said).await;
      door.cut(pane, &send.interrupt).await;
    }

    // Stopped from outside while the send was running. A job's send and a chat round are cut short at once;
    // a role session's send is asked to end its work and waited on until it has. A pane of the send's own is
    // closed with the send, which ends its program.
    if door.watch.stopping() || door.cancelled().await {
      let now = now_ms();
      let seen = *stop_seen_at.get_or_insert(now);
      let asks_first = !send.on_chat() && !door.watch.cuts_on_stop();

      // A call blocked on a read or a write cannot take the stop's words; its processes are cut so the
      // words are read at the next boundary. A call still burning processor time is left to the bound.
      if !stop_cut {
        let program = door.program.as_ref().map(|program| program.pid);

        if let (Some(watching), Some(program)) = (tools.as_mut(), program) {
          stop_cut = true;

          let records = door.lines();
          let said = watching.cut_for_stop(&send.name, records, from, program, now).await;

          for note in &said {
            let sentence = note.sentence();

            println!("{sentence}");
            door.watch.clock(&sentence, note).await;
          }
        }
      }

      // Past the stop's bound the send is ended by the surface's interrupt, whatever the program is
      // doing: an item and the queue behind it are not held by a send that will not end.
      if stop_bound_ms.is_some_and(|bound| now - seen >= bound) {
        let said =
          format!("{}: the stop was not ended within its bound, so the send is interrupted", send.name);

        println!("{said}");
        door.watch.note(&said).await;
        door.interrupt(pane, &send.interrupt).await;
        *ending = End::Cancelled;

        let shown = door.screen(pane).await;
        let screen = door.kept_screen(&DOOR_WORDS.screens.stopped, shown).await;

        return Ok(Ending::Stopped { screen });
      }

      if door.standing.is_some() && !stop_asked {
        stop_asked = true;

        if asks_first {
          if let Some(why) =
            send_refusal(&door.ground.db, &door.ground.machine(), JOB_WORK_KEY, &send.env).await
          {
            return Err(why);
          }

          let _ = prompt_with_lead(
            door.herdr,
            pane,
            Put::Joined.lead(send.on_chat()),
            &send.spoken(&policy::run_stop::RUN_STOP.instruction, &DOOR_WORDS.chat.stop),
          )
          .await;
          tokio::time::sleep(every).await;
          continue;
        }
      }

      if stop_asked {
        let standing = door.look(pane, GoneConfirm::default(), prompted_at).await;

        // A job told to stop ends its send itself; a herdr that does not answer has not said it has.
        if asks_first && (standing.is("working") || matches!(standing, Look::Silent(_))) {
          tokio::time::sleep(every).await;
          continue;
        }

        if standing.is("working") {
          door.interrupt(pane, &send.interrupt).await;

          // The row closes as a stop on the interrupted marker the program writes, looked for until it
          // is written or the program reads at rest or gone.
          while door.round_state(from) == RoundState::Working
            && door.look(pane, GoneConfirm::default(), prompted_at).await.is("working")
          {
            tokio::time::sleep(every).await;
          }

          if command {
            door.clear_command(pane).await;
          }
        }
      }

      *ending = End::Cancelled;

      let shown = door.screen(pane).await;
      let screen = door.kept_screen(&DOOR_WORDS.screens.stopped, shown).await;

      // What the program left running in its own background ends with the stop on a line that carries it
      // apart.
      if door.notices == Notices::Apart {
        door.end_background().await;
      }

      return Ok(Ending::Stopped { screen });
    }

    // A call cut with no process of its own whose words the program did not take within its grace: the
    // send is ended there, so a program that cannot take the words does not hold its item to its bound.
    if let Some(cut) = &in_process_cut
      && tools.as_ref().is_some_and(|watching| watching.in_process_cut_still())
      && now_ms() - cut.at >= in_process_grace_ms
    {
      let why = door.watch.held_by_processless_call(&cut.tool, cut.seconds).await;
      let said = match &why {
        Some(reason) => format!("{}: {reason}", send.name),
        None => format!(
          "{}: the call {} did not take its cut within {}s, so the send is stopped",
          send.name,
          cut.tool,
          in_process_grace_ms / 1_000
        ),
      };

      return Ok(stopped_over(door, pane, &said, why.is_some(), ending).await);
    }

    // Past its clock the caller's policy is asked, and only its verdict cuts the send.
    if let (Some(at), Some(clock)) = (ask_at, clock)
      && now_ms() >= at
    {
      let activity = last_activity(door.lines(), from);
      let asked = Overrun {
        started_at: prompted_at,
        bound_ms: clock.as_millis() as i64,
        last_activity_at: activity.at,
        last_activity: activity.what,
      };

      match door.watch.overtime(&asked).await {
        Overtime::AskAgainAt(again) => ask_at = Some(again.max(now_ms() + 1)),
        Overtime::NotAsked => ask_at = None,
        Overtime::Failed(why) => {
          door
            .watch
            .note(&fill_marks(&DOOR_WORDS.notes.overrun_unasked, &[("why", &why.to_string())]))
            .await;
          ask_at = Some(now_ms() + clock.as_millis() as i64);
        }
        Overtime::Cut => {
          door.interrupt(pane, &send.interrupt).await;
          *ending = End::Cancelled;

          let shown = door.screen(pane).await;
          let screen = door.kept_screen(&DOOR_WORDS.screens.overran, shown).await;

          return Ok(Ending::Overran { screen });
        }
      }
    }

    // The program is read before herdr, so a program gone ends the send while herdr does not answer as
    // well; a record that closed the send meanwhile is read as it stands.
    let signals = door.signals();
    let peer = door.peer();
    let closed = queued.is_none()
      && ({
        let records = door.lines();

        send_closed_since(records, answer_from)
          || ended_on_error(records, answer_from)
          || rests_on_error(records, answer_from)
          || (command && command_words(records, answer_from).is_some())
      } || door.failure_since(failed_from).is_some());

    if matches!(peer, Peer::Gone(_)) {
      if closed {
        break;
      }

      *ending = End::Exited;

      return Ok(door.lost(pane, Lost::Program, "").await);
    }

    let now = door.look(pane, timings.gone, prompted_at).await;

    door.looked(&now).await;

    if now == Look::Gone {
      // Gone mid-send, as herdr has said look after look: somebody closing it.
      *ending = End::Cancelled;

      return Ok(Ending::Vanished {
        screen: "the pane went away while the send was running".to_owned(),
        unready: false,
      });
    }

    // herdr said nothing either way: the record is read on and herdr asked again, however long the
    // silence lasts; it ends nothing.
    if let Look::Silent(cause) = &now {
      if silent_since.is_none() {
        door
          .watch
          .note(&fill_marks(&DOOR_WORDS.notes.herdr_silent, &[("cause", &cause.to_string())]))
          .await;
        silent_since = Some(now_ms());
      }

      tokio::time::sleep(every).await;
      continue;
    }

    // The silence's end is written as its start was.
    if let Some(since) = silent_since.take() {
      door
        .watch
        .note(&fill_marks(
          &DOOR_WORDS.notes.herdr_back,
          &[
            ("seconds", &((now_ms() - since) as f64 / 1000.0).round().to_string()),
            ("state", now.word()),
          ],
        ))
        .await;
    }

    door.record_children().await;

    if now.is("working") && queued.is_none() {
      worked = true;
    }

    // No program to name while the pane shows none, and nothing it writes moved since the look before:
    // the other end is gone.
    if let Some(lost) = door.judge.look(&peer, closed, &now, &signals) {
      *ending = End::Cancelled;

      return Ok(door.lost(pane, lost, now.word()).await);
    }

    // Over where the program ended the send on its own error, whatever the pane shows: a full window leaves
    // the program standing at its own choice of what to do next, which nobody is coming to answer and one
    // of whose answers spends usage credits, so it is closed with the keys the provider cuts a send
    // with — on Claude Code its 「stop and wait」 — and the program stands at rest for the next send.
    // It is read before any question the pane holds is put to anybody, since this one is no question of
    // the send's, and before any word is pushed in: a failure the program reported is its own word that
    // the send is over, however herdr still reads the pane, and a word pushed after it would open a send of
    // the program's own that hides it.
    if queued.is_none()
      && over_on_error(
        now.is("working"),
        ended_on_error(door.lines(), answer_from) || rests_on_error(door.lines(), answer_from),
        door.failure_since(failed_from).is_some(),
      )
    {
      if now.is("blocked") {
        door.watch.note(&DOOR_WORDS.notes.error_menu).await;
        door.interrupt(pane, &send.interrupt).await;
      }

      break;
    }

    // The plugin offer is no question of the send's: it is declined from the screen ahead of any question
    // put to a person, and the watching waits for its answer to clear it. One its answers did not clear
    // is left to the questions.
    if now.is("blocked") && offers.left() {
      let seen = door.screen(pane).await;

      if plugin_offer_keys(&seen).is_some() {
        door.answer_own(pane, &seen, &mut offers).await;
        tokio::time::sleep(every).await;
        continue;
      }
    }

    door.questions.look(door.herdr, pane, &now, door.watch).await;

    if let Some(typed) = queued {
      let records = door.lines();
      let waiting = sends_owed(records.get(typed..).unwrap_or_default(), Notices::Apart).queued > 0;
      let at_rest = now.at_rest() && !waiting;

      // A prompt gone from the queue of a resting program without being taken is never answered.
      if at_rest && rested_at == Some(records.len()) {
        own_from = records.len();
        answer_from = own_from;
        door.pushing(false);
        break;
      }

      rested_at = at_rest.then_some(records.len());

      if takes_word(now.is("working"), now.at_rest()) {
        door.take_word(pane, from, listening.as_ref()).await?;
        door.pushing(true);
      } else if let Some(listening) = &listening {
        listening.answer_standing(standing_outcome(now.is("blocked")));
      }

      between_looks(listening.as_ref(), every).await;
      continue;
    }

    // Words led by a slash the program took for a prompt answer as any prompt does, and are read as one.
    command = command && !answered_since(door.lines(), answer_from);

    if command {
      let records = door.lines();

      if command_words(records, answer_from).is_some() {
        break;
      }

      if now.at_rest() && (worked || command_closing_since(records, answer_from)) {
        if rested_at == Some(records.len()) {
          break;
        }

        rested_at = Some(records.len());
      } else {
        rested_at = None;
      }

      tokio::time::sleep(every).await;
      continue;
    }

    // Words owed after a refusal the screen could not carry go in once the run is back at rest, and the
    // send goes on: what it does with them is still this send's work.
    if now.at_rest()
      && let Some(owed) = door.questions.owed()
    {
      door.check_launch().await?;
      door.hand(true);

      let owed = if send.on_chat() {
        fill_marks(&DOOR_WORDS.chat.refused, &[("what", &owed)])
      } else {
        owed
      };
      let told =
        prompt_with_lead(door.herdr, pane, Put::Joined.lead(send.on_chat()), &send.wrapped(&owed)).await;

      door.questions.paid();

      if told.is_err() {
        door.hand(false);
      } else {
        answer_from = door.lines().len();
        failed_from = now_ms();
        worked = false;
        tokio::time::sleep(every).await;
        continue;
      }
    }

    // Over when it has come back to rest having done something: seen at work, or with an answer in the
    // record written after this send began, which the idle before the prompt cannot have.
    if now.at_rest() && (worked || answered_since(door.lines(), answer_from)) {
      break;
    }

    // Back at rest never seen working and with no answer: over once the record closes a send after the
    // prompt.
    if now.at_rest() && !worked && send_closed_since(door.lines(), answer_from) {
      break;
    }

    // Only while it is working: a word pushed at an agent that has not started is one the send's own
    // prompt has not reached yet. Where the program has come to rest its round's own wait takes the word,
    // below.
    if now.is("working") {
      door.take_word(pane, from, listening.as_ref()).await?;
    } else if worked {
      // The send started and this look cannot put the word in: answer whoever said it now, not at the send's
      // end. Before the send started the offer stands, for the look that reads the program working.
      if let Some(listening) = &listening {
        listening.answer_standing(standing_outcome(now.is("blocked")));
      }
    }

    between_looks(listening.as_ref(), every).await;
  }

  // At rest is not over: the program's screen can come to rest before the answer of a send of a second or
  // two has reached its record, and the record's closing line comes after the last of the answer's words.
  // So a send seen at work, or one that answered, is over once that line is written, waited for until it
  // is; one a person interrupted writes the interrupted marker instead, one a failed request ended is over on
  // its program's failure hook, which no such line follows, and a send stopped meanwhile, one
  // whose pane herdr says is gone, or one whose program is gone, is read as it stands. No program to name,
  // a pane showing none and nothing it writes moving between two looks is the other end gone. Where
  // nothing of an answer was written, a program gone or a silent peer is the send's ending.
  let mut lost_after_rest: Option<(Lost, String)> = None;

  if !command && (worked || answered_since(door.lines(), answer_from)) {
    loop {
      if end_written(
        send_closed_since(door.lines(), answer_from),
        door.round_state(answer_from) == RoundState::Interrupted,
        door.failure_since(failed_from).is_some(),
      ) || door.cancelled().await
      {
        break;
      }

      let signals = door.signals();
      let peer = door.peer();

      if matches!(peer, Peer::Gone(_)) {
        lost_after_rest = Some((Lost::Program, String::new()));
        break;
      }

      let now = door.look(pane, GoneConfirm::default(), prompted_at).await;

      door.looked(&now).await;

      if now == Look::Gone {
        break;
      }

      // A program at rest on its own error writes no closing line after it.
      if !now.is("working") && rests_on_error(door.lines(), answer_from) {
        break;
      }

      if let Some(lost) = door.judge.look(&peer, false, &now, &signals) {
        lost_after_rest = Some((lost, now.word().to_owned()));
        break;
      }

      // A program a word cut into can read at rest for a look before it works on.
      if now.is("working") {
        door.take_word(pane, from, listening.as_ref()).await?;
      }

      between_looks(listening.as_ref(), every).await;
    }
  }

  if let Some((lost, herdr)) = lost_after_rest
    && !answered_since(door.lines(), answer_from)
    && !send_closed_since(door.lines(), answer_from)
    && !ended_on_error(door.lines(), answer_from)
    && !rests_on_error(door.lines(), answer_from)
    && door.failure_since(failed_from).is_none()
  {
    *ending = if lost == Lost::Program { End::Exited } else { End::Cancelled };

    return Ok(door.lost(pane, lost, &herdr).await);
  }

  // The program holds on to what it was handed and takes it as a send of its own once the send it was
  // in has ended, so the round is over only once nothing it was handed is still queued and every send
  // it owes has written its end. The count can expect a send none is coming for, so a program reading at
  // rest on two looks in a row, its record unchanged between them and ending on a send's end the round is
  // done with, has nothing still to come, and the wait ends there and says what the count still expected —
  // unless a send is still coming on the record's own terms: a background task's notice standing queued or
  // taken off it for a send that has written no end line, or a subagent or workflow the round launched that
  // still goes. A program of the send's own is handed nothing past its prompt, so it waits only on its
  // background work and the notices it opens.
  // Where a stop woke a resting program for a send of its own, the record's length at the moment the stop's
  // words went in: the handoff is read from there, never from an answer written before them.
  let mut stop_from: Option<usize> = None;

  if round_waited(door.standing.is_some(), door.notices, door.lines().get(from..).unwrap_or_default())
    && answered_since(door.lines(), own_from)
  {
    let mut rest = RoundRest::default();
    let wake_after = Some(wake_looks(every));
    let kill_after = kill_looks(every);
    // The same call clock the send's working calls were held to, kept over the commands this round rests on.
    let mut resting = rest_clock.map(|clock| RestClock::taken_up(clock, stall_clock.clone()));

    loop {
      let notices = door.notices;
      let program = door.program.as_ref().map(|program| program.pid);
      let (working, count, at_end, coming, owed, ended, going, shells) = {
        let records = door.lines();
        let round = records.get(from..).unwrap_or_default();
        let going = notices == Notices::Joined && background_going(round);

        // A program a notice woke runs commands of its own while the round still rests on its work.
        crate::run_waits::read_calls(&send.name, records, from);

        // The commands of the round's own that still go, read off its record, and its last output read into
        // the resting clock so the stall spans count from the send's last line.
        if let (true, Some(resting)) = (going, resting.as_mut()) {
          resting.note_records(records, from, now_ms());
        }

        (
          read_round(round, notices).state == RoundState::Working,
          records.len(),
          at_round_end(round, notices),
          send_coming(round, notices),
          sends_owed(round, notices),
          duration_ends(round),
          going,
          if going { rest_shells(round) } else { vec![] },
        )
      };

      // The round is over once its last send wrote its end — or once it stands on the program's own error,
      // which the program ends without writing a closing line at all, as on a full window. The menu a full
      // window leaves standing is closed here as for the send itself, before any word could go into it.
      let errored = rests_on_error(door.lines(), answer_from);

      if !working && !errored {
        break;
      }

      if errored {
        let now = door.look(pane, GoneConfirm::default(), prompted_at).await;

        // A look herdr did not answer says nothing of a menu, so the next one is waited for.
        if !matches!(now, Look::Silent(_))
          && over_on_error(now.is("working"), true, door.failure_since(failed_from).is_some())
        {
          if now.is("blocked") {
            door.watch.note(&DOOR_WORDS.notes.error_menu).await;
            door.interrupt(pane, &send.interrupt).await;
          }

          break;
        }
      }

      // An interrupt that came while a job still at work rests on its round has no send to cut: it is told to
      // the run log and the program is left resting on its notices, its session kept.
      if door.cut_asked().await {
        let said =
          format!("{}: an interrupt came while the job rests on its round; its session is kept", send.name);

        println!("{said}");
        door.watch.note(&said).await;
      }

      // A stop that came while the program rests on background work of its round is no end of the round: for
      // a caller that asks its send, the stop's words go into the program for one send of its own, whose
      // answer is what the job's handoff is written from (docs/sessions.md, 「The handoff a job's session
      // leaves」). A caller that cuts its send on a stop ends it stopped here at once, with no send woken. The
      // working loop's stop path stands behind this wait, so a stop seen here would otherwise end the send
      // with no send having read it.
      if door.watch.stopping() || door.cancelled().await {
        // A word standing for this run is answered as kept rather than put in beside the stop's: the stop's
        // send ends this round, and the word belongs to the send after it.
        if let Some(listening) = &listening {
          listening.answer_standing(standing_outcome(false));
        }

        *ending = End::Cancelled;

        if door.watch.cuts_on_stop() {
          let shown = door.screen(pane).await;
          let screen = door.kept_screen(&DOOR_WORDS.screens.stopped, shown).await;

          if door.notices == Notices::Apart {
            door.end_background().await;
          }

          return Ok(Ending::Stopped { screen });
        }

        let woke = stop_while_resting(door, pane, from, send, stop_bound_ms, prompted_at, every).await;

        let Some(at) = woke else {
          let shown = door.screen(pane).await;
          let screen = door.kept_screen(&DOOR_WORDS.screens.stopped, shown).await;

          return Ok(Ending::Stopped { screen });
        };

        stop_from = Some(at);

        break;
      }

      let now = door.look(pane, GoneConfirm::default(), prompted_at).await;

      // A program gone owes nothing more.
      if now == Look::Gone || !door.program_stands(pane).await {
        break;
      }

      // A program resting while the round waits only for its own background work is no work of its agent's: the
      // job stands resting, and its agent may take another (docs/role-agents.md, 「When an agent is
      // busy」).
      crate::run_waits::park(&door.send.name, going && now.at_rest());

      // A word goes into a resting program at once, as into a working one: this send still holds the round, and a
      // word that asks a job to stop the run it waits on comes too late after that run has ended. The round goes
      // on counting its background work as before.
      if !errored && takes_word(now.is("working"), now.at_rest()) {
        // What this look read of the record is from before the word, so the rest is judged on a fresh one.
        if door.take_word(pane, from, listening.as_ref()).await? {
          continue;
        }
      } else if let Some(listening) = &listening {
        listening.answer_standing(standing_outcome(now.is("blocked")));
      }

      // What the round rests on is watched by the same rules as a call the send works: a command that writes
      // nothing and stands idle across the silent window opens the same ask on its orderer, and a round that
      // makes no progress for the stall span is told as stalled. Nothing is cut here but what a verdict cuts,
      // whose words go into the resting program (docs/agent-control.md, 「A command the round rests on is held
      // to the same clock」). A program standing at a question of its own is told as stalled by the same span, and
      // nothing is typed into it: no ask, cut or telling that puts words into the program is read there.
      if now.is("blocked")
        && let (Some(resting), Some(program)) = (resting.as_mut(), program)
      {
        resting.note_records(door.lines(), from, now_ms());
        rest_look(door, &send.name, program, &shells, resting).await;

        while let Some(change) = resting.take_stall() {
          door.watch.stalled(&change).await;
        }
      } else if going
        && now.at_rest()
        && let (Some(resting), Some(program)) = (resting.as_mut(), program)
      {
        rest_watch(door, pane, &send.name, from, program, &shells, resting).await;
      } else if let Some(resting) = resting.as_mut() {
        // A command that ended while the program woke, or with nothing of the round going, is over: it is
        // handed over now, since no later rest may come to look.
        resting.retire(&shells, now_ms());
        rest_finished(door, pane, &send.name, from, resting).await;
      }

      // A subagent or workflow the round launched writes into a record of its own while it goes, and a shell it
      // left running in the background writes nothing at all, so the program's resting over an unchanged record
      // says nothing of either: its notice is still to come and wakes the program in this round. A notice that
      // never goes into a send at all is not waited out for ever: the program is woken with agency's own words
      // and told of, and a session that stays silent after them is ended.
      let step = rest.step(RoundLook {
        lines: count,
        at_rest: now.at_rest(),
        at_end,
        failure_reported: door.failure_since(failed_from).is_some(),
        work_going: going,
        send_coming: coming,
        wake_after,
        kill_after,
      });

      match step {
        RestStep::Waiting => {}
        RestStep::Over => {
          door.watch.note(&rest_end_line(&owed, ended)).await;
          break;
        }
        RestStep::Wake => {
          let woke = wake_line(&owed, ended);
          let wake = door.send.spoken(&TOOL_CLOCK.round.wake_words, &TOOL_CLOCK.chat.wake_words);
          let went_in = match door.push_word(pane, from, Put::Joined, &wake, None).await {
            Ok(_) => {
              let said = format!("{}: {woke}", send.name);

              println!("{said}");
              door.watch.note(&said).await;
              true
            }
            Err(fault) => {
              let said = format!(
                "{}: the notice's wake words did not go in: {}: {}",
                send.name, fault.code, fault.message
              );

              println!("{said}");
              door.watch.note(&said).await;
              false
            }
          };

          if went_in {
            door
              .watch
              .notice_woken(&RoundStanding {
                waited: TOOL_CLOCK.round.wake_after_seconds,
                sends_owed: owed.owed,
                queued: owed.queued,
              })
              .await;
          }
        }
        RestStep::Kill => {
          let said = format!("{}: {}", send.name, kill_line(&owed, ended));

          println!("{said}");
          door.watch.note(&said).await;
          door
            .watch
            .notice_killed(&RoundStanding {
              waited: TOOL_CLOCK.round.kill_after_seconds,
              sends_owed: owed.owed,
              queued: owed.queued,
            })
            .await;

          // The session itself is ended: its program would not take the notice up, and its send is handed
          // back as one that did not end rather than held for ever.
          door.keep_shells().await;

          if let Some((place, _)) = door.standing.as_ref() {
            end_program(place).await;
          }

          *ending = End::Cancelled;

          let shown = door.screen(pane).await;
          let screen = door.kept_screen(&said, shown).await;

          return Ok(Ending::Stopped { screen });
        }
      }

      between_looks(listening.as_ref(), every).await;
    }

    // The round is over: whatever it still rested on has come to its end, and is handed over.
    if let Some(resting) = resting.as_mut() {
      resting.retire(&[], now_ms());
      rest_finished(door, pane, &send.name, from, resting).await;
    }
  }

  // The round is read to its end, so no word of it is still to arrive, and a mark left by a word whose
  // submit never came would take the next person's line for the bot's.
  door.hand(false);
  crate::run_waits::released(&door.send.name);

  // The send's lines as they stand at its end, read across the waits below: the reader holds them from the
  // send's beginning, so this is the one copy a send makes of them.
  let records = door.lines().to_vec();
  let answered = answered_since(&records, own_from);
  let read = read_send(&records, from);
  let failure = door.failure_since(failed_from).map(|failure| failure.failure());

  if command {
    return Ok(command_ended(door, pane, &records, from, &read, failure).await);
  }

  // The failure the program reported stands unless a send of the round wrote its end after an answer: the steps
  // the send took before its failed request reach the record, with the error, only after the hook reported it.
  if let Some((error, kind)) = send_error(&read, answer_written(&records, own_from), failure) {
    if answered {
      door.record_children().await;
    }

    crate::keepalive::logins::node_token_refused(door.ground, &send.env, &error).await;

    return Ok(Ending::Errored { error, kind });
  }

  if !answered {
    let shown = door.screen(pane).await;
    let screen = door.kept_screen(&DOOR_WORDS.screens.silent, shown).await;

    return Ok(Ending::Silent { screen });
  }

  door.record_children().await;

  // Where a stop woke the resting program for a send of its own, that send's answer is handed over at once,
  // read from the stop's words alone: the price a send's end is followed by is not waited on, since the stop
  // told the program to exit and a handoff is worth more than the line that prices the send (docs/sessions.md,
  // 「The handoff a job's session leaves」). The send's row still closes as the stop that woke it.
  if let Some(at) = stop_from {
    let round = read_round(records.get(at..).unwrap_or_default(), door.notices);

    // A stop's send that wrote no answer is a send that ended with no answer: its handoff is written from the
    // run log, and the answer the round holds from before the stop's words never stands in for it.
    if round.text.is_empty() {
      return Ok(stopped_after_end(door, pane, ending).await);
    }

    let mut reply = read.reply(&send.session, read.spend.clone());

    reply.text = round.text;
    reply.answers = round.answers;

    if door.standing.is_none() {
      let _ = door.herdr.call("pane.close", json!({ "pane_id": pane }), None).await;
    }

    door.close(ending.word()).await;

    return Ok(Ending::Answered {
      reply: Box::new(reply),
      records: records.len(),
    });
  }

  let accounts = claude_accounts::accounts(&door.ground.db).await.unwrap_or_default();
  let machine_config = ClaudeCode::machine_config_dir(&door.ground.machine());
  let login = program_login(&machine_config, &send.env);
  // A program of the send's own that is killed for the shells it keeps writes no account line, so its send is
  // priced while it stands, as a standing program's is.
  let keeping = door.standing.is_none() && door.leaves_shells();
  let priced_at = match &door.standing {
    Some((place, _)) => Some(place.path.clone()),
    None => door.hook_place().filter(|_| keeping).map(Path::to_path_buf),
  };
  let Some(place) = priced_at else {
    // What a program of the send's own cost it writes as it ends, so its pane is closed first and the
    // record watched for that line; a run whose account never comes keeps what its own lines say, with no
    // price.
    door.keep_shells().await;
    let _ = door.herdr.call("pane.close", json!({ "pane_id": pane }), None).await;

    let Some(spend) = door.account_line(pane, records.len()).await else {
      return Ok(stopped_after_end(door, pane, ending).await);
    };

    door.close("exited").await;

    let mut reply = read.reply(&send.session, spend.unwrap_or_else(|| read.spend.clone()));

    reply.account = account_of_login(&accounts, &login, &door.ground.roots.data);

    return Ok(Ending::Answered {
      reply: Box::new(reply),
      records: records.len(),
    });
  };

  // The program still stands, so what the send cost is its status line's running total after the send less
  // the total before it, with the account's windows beside it; a reading that does not come keeps what
  // the record says, with no price. The send ended where its Stop hook says.
  let hooked = read_hooks(&place, prompted_at)
    .iter()
    .rev()
    .find(|hook| hook.ends_send())
    .map(|hook| hook.at);
  // An interrupt runs no Stop hook, so a send it cut ended with its record's last line.
  let ended = if keeping { hooked.max(last_activity(&records, from).at) } else { hooked };
  let stopped_at = ended.unwrap_or_else(now_ms);
  let asked: &Door<'_, W> = door;
  let standing = asked.standing.as_ref().map(|(standing, _)| standing);
  let bound = door.ground.status_after();
  let around = status_after_send(
    &place,
    prompted_at,
    stopped_at,
    Some(&send.session),
    every,
    bound,
    || match standing {
      Some(standing) => standing.program_alive().is_some(),
      None => matches!(own_peer(asked.program.as_ref()), Peer::Alive(_)),
    },
    || asked.cancelled(),
  )
  .await;
  // A stop that came while the reading was waited on ends the send stopped, as one that came while it worked does.
  let Some(around) = around else {
    return Ok(stopped_after_end(door, pane, ending).await);
  };
  // The windows are the login's that made the reading, named by the reading itself; a reading that
  // names no registered login is written under nobody.
  let data = &door.ground.roots.data;
  let wrote = around.login.as_ref().and_then(|login| account_of_login(&accounts, login, data));
  let figures = status_figures(around.before.as_ref(), around.after.as_ref());
  let spend = match figures.money {
    // A program killed after its send writes no split by model, so there the whole price is the answering
    // model's.
    Some(money) if read.spend.len() == 1 || keeping => {
      let mut spend = read.spend.clone();
      let answering =
        spend.iter().position(|row| Some(&row.model) == read.model.as_ref()).unwrap_or_default();

      if let Some(row) = spend.get_mut(answering) {
        row.cost = money;
      }

      spend
    }
    _ => read.spend.clone(),
  };
  // The round is read whole from the send's beginning: where its answer went in beside a background notice the
  // program took up itself, the answer of that notice's send belongs to this send's answer too
  // (docs/agent-control.md, 「What a round owes, read off the record」).
  let round = read_round(records.get(own_from..).unwrap_or_default(), door.notices);
  let answered_by = wrote.clone().or_else(|| account_of_login(&accounts, &login, data));

  door.close("exited").await;

  let mut reply = read.reply(&send.session, spend);

  reply.text = if round.text.is_empty() { read_send(&records, own_from).text } else { round.text };
  reply.answers = round.answers;

  if wrote.is_some() {
    reply.session_usage = figures.session_usage.clone();
    reply.windows = figures.windows.iter().cloned().map(ReplyWindow::Status).collect();
  }

  reply.context_ratio = figures.context_ratio;
  reply.account = answered_by;
  reply.context_tokens = figures.context_tokens.or(read.context_tokens);

  Ok(Ending::Answered {
    reply: Box::new(reply),
    records: records.len(),
  })
}

// The commands of the round's own that still go, as its record names them: each shell it left running in the
// program's background, with the command it runs and the moment the call moved it there.
fn rest_shells(round: &[Value]) -> Vec<RestCall> {
  shells_left(round)
    .into_iter()
    .map(|shell| RestCall {
      task: shell.task,
      command: shell.command,
      description: shell.description,
      started_at: shell.at,
    })
    .collect()
}

// The commands the round rested on that came to their end, kept with the job's checks; one that failed again over
// checkouts nobody changed marks the job, and the resting program is told the same facts.
async fn rest_finished<W: Watch>(
  door: &mut Door<'_, W>,
  pane: &str,
  name: &str,
  from: usize,
  resting: &mut RestClock,
) {
  while let Some(done) = resting.take_finished() {
    if let Some(looping) = door.watch.run_finished(&done).await {
      let said =
        match door.push_word(pane, from, Put::Notice, &door.send.wrapped(&looping.words), None).await {
          Ok(_) => format!("{name}: {}, its words put into the program", looping.note),
          Err(fault) => format!(
            "{name}: the words on its looping check did not go in: {}: {}",
            fault.code, fault.message
          ),
        };

      println!("{said}");
      door.watch.note(&said).await;
    }
  }
}

// The round's commands and subagents read once by the resting clock, and what it says kept in the run log.
async fn rest_look<W: Watch>(
  door: &mut Door<'_, W>,
  name: &str,
  program: i32,
  calls: &[RestCall],
  resting: &mut RestClock,
) {
  let now = now_ms();
  let record = door.tail.path().to_path_buf();

  resting.note_subagents(&record, now);

  for note in resting.look(name, program, calls, now).await {
    let sentence = note.sentence();

    println!("{sentence}");
    door.watch.clock(&sentence, &note).await;
  }
}

// The round's background commands read once, and what came of it carried out: its lines to the log, each
// command due for an ask handed to the caller's overtime policy, the verdict answered, the round's stall told to
// whoever the caller tells, and each command whose own log keeps failing told before its run ends. A cut on an
// ask is the only thing here that ends a command, and the words
// it gives go into the resting program, which takes words while its round waits (docs/agent-control.md,
// 「Words for a running job」).
async fn rest_watch<W: Watch>(
  door: &mut Door<'_, W>,
  pane: &str,
  name: &str,
  from: usize,
  program: i32,
  calls: &[RestCall],
  resting: &mut RestClock,
) {
  rest_look(door, name, program, calls, resting).await;

  while let Some(silent) = resting.take_silent() {
    let now = now_ms();

    let verdict = door.watch.silent_call(&silent).await;
    let answered = resting.answer(name, &silent.id, verdict, now).await;

    for note in &answered.lines {
      let sentence = note.sentence();

      println!("{sentence}");
      door.watch.clock(&sentence, note).await;
    }

    if let Some(words) = answered.words {
      let said = match door.push_word(pane, from, Put::Notice, &door.send.wrapped(&words), None).await {
        Ok(_) => {
          format!("{name}: its background command was cut on its ask, its words put into the program")
        }
        Err(fault) => format!(
          "{name}: the cut words for its background command did not go in: {}: {}",
          fault.code, fault.message
        ),
      };

      println!("{said}");
      door.watch.note(&said).await;
    }
  }

  for ended in resting.take_closed_asks() {
    door.watch.call_ended(Some(&ended)).await;
  }

  while let Some(change) = resting.take_stall() {
    door.watch.stalled(&change).await;
  }

  rest_finished(door, pane, name, from, resting).await;

  while let Some(one) = resting.take_failing() {
    let counts = one.log.counts.unwrap_or_default();
    let lines = resting_lines(&one.log.lines);
    let words = fill_marks(
      if door.send.on_chat() {
        &TOOL_CLOCK.chat.failing_words
      } else {
        &TOOL_CLOCK.round.failing_words
      },
      &[
        ("command", &one.command),
        ("minutes", &one.minutes.max(1).to_string()),
        ("failed", &counts.failed.to_string()),
        ("passed", &counts.passed.to_string()),
        ("log", &one.log.path),
        ("lines", &lines),
      ],
    );

    door.watch.run_failing(&one).await;

    // The command runs on: what the telling is there to stop is the program waiting it out in silence without
    // ever reading what its own log says, so the words go into the resting round with the orderer told.
    let said = match door.push_word(pane, from, Put::Notice, &door.send.wrapped(&words), None).await {
      Ok(_) => format!(
        "{name}: its failing background run was told to its orderer, its words put into the program"
      ),
      Err(fault) => format!(
        "{name}: the words on its failing background command did not go in: {}: {}",
        fault.code, fault.message
      ),
    };

    println!("{said}");
    door.watch.note(&said).await;
  }
}

/// What a resting command's log holds for the words and notices that carry it: its last lines, or the line
/// saying nothing could be read of it.
pub(crate) fn resting_lines(lines: &[String]) -> String {
  match lines.is_empty() {
    true => policy::job_notices::JOB_NOTICES.stalled_no_lines.clone(),
    false => lines.join("\n"),
  }
}

// A job stopped while its program rests on background work of its round: this wait still holds the send, so
// the stop's words go into the program for one send of its own and the program ends its work and writes its
// handoff on them (docs/sessions.md, 「The handoff a job's session leaves」). Where they went in is handed back
// once the send they opened has written its end, which is where the round's answer is read from. None where the
// words could not go in, the program went, or the stop's bound passed: the send is ended stopped then, as a
// stop no send read is.
async fn stop_while_resting<W: Watch>(
  door: &mut Door<'_, W>,
  pane: &str,
  from: usize,
  send: &ResidentRun,
  bound: Option<i64>,
  prompted_at: i64,
  every: Duration,
) -> Option<usize> {
  // The stop may have reached the program already, by the road that asked for the stop: its words then stand
  // in the record as a send's first line, and this wait has only to see that send through. Otherwise the
  // words go in here, once.
  let opened = {
    let records = door.lines();

    words_handed_over(records, from, &policy::run_stop::RUN_STOP.instruction)
  };
  let at = match opened {
    Some(at) => {
      let said = format!(
        "{}: stopped while it rests, so the wait goes on for the send its stop words opened",
        send.name
      );

      println!("{said}");
      door.watch.note(&said).await;

      at
    }
    None => {
      let at = door.lines().len();
      let stop = door.send.spoken(&policy::run_stop::RUN_STOP.instruction, &DOOR_WORDS.chat.stop);
      let went_in = match door.push_word(pane, from, Put::Joined, &stop, None).await {
        Ok(_) => {
          let said = format!(
            "{}: stopped while it rests, so its stop words were put into the program for a send of its own",
            send.name
          );

          println!("{said}");
          door.watch.note(&said).await;
          true
        }
        Err(fault) => {
          let said = format!(
            "{}: the stop words did not go into the resting program: {}: {}",
            send.name, fault.code, fault.message
          );

          println!("{said}");
          door.watch.note(&said).await;
          false
        }
      };

      if !went_in {
        return None;
      }

      at
    }
  };

  let began = now_ms();

  loop {
    // The send those words opened is over once its own end stands in the record. The round may still owe a
    // background notice that came after that send, and that is no reason to lose the handoff just written.
    // Where the words have not gone in yet, nothing has begun that this could wait through.
    let ended = {
      let records = door.lines();
      let went = words_handed_over(records, at, &policy::run_stop::RUN_STOP.instruction);

      went.filter(|went| send_ended_since(records, *went))
    };

    if ended.is_some() {
      return ended;
    }

    let now = door.look(pane, GoneConfirm::default(), prompted_at).await;

    if now == Look::Gone || !door.program_stands(pane).await {
      return None;
    }

    if bound.is_some_and(|bound| now_ms() - began >= bound) {
      let said = format!(
        "{}: the send its stop words opened did not end within the stop's bound, so the send is interrupted",
        send.name
      );

      println!("{said}");
      door.watch.note(&said).await;
      door.interrupt(pane, &send.interrupt).await;

      return None;
    }

    tokio::time::sleep(every).await;
  }
}

// A send its record had closed, ended stopped all the same: a stop stood over its run while the reading of its
// price after its end was waited on, and its caller asked for the send to be over (docs/agent-control.md,
// 「Telling that a send's program is gone」). The program is at rest or gone, so nothing is cut.
async fn stopped_after_end<W: Watch>(door: &mut Door<'_, W>, pane: &str, ending: &mut End) -> Ending {
  *ending = End::Cancelled;

  let shown = door.screen(pane).await;
  let screen = door.kept_screen(&DOOR_WORDS.screens.stopped, shown).await;

  Ending::Stopped { screen }
}
