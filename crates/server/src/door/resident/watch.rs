//! What a resident run is watched by: the watch a caller gives and the one that says nothing.

use super::*;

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

  /// Where the time of a live talk's words went, as the run log keeps it; a caller that keeps no log lets it
  /// pass.
  fn timed(&mut self, _line: &str) -> impl Future<Output = ()> + Send {
    async {}
  }

  /// What the call clock said of a tool call, as its sentence and its note, for whoever reads the run
  /// afterwards: a caller that keeps a log keeps the note's fields beside the sentence; any other takes the
  /// sentence as a note.
  fn clock(
    &mut self,
    sentence: &str,
    _note: &crate::door::tool_clock::ClockNote,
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

  /// Whether a send that makes no progress for its stall clock's span is ended as stalled: a role session's
  /// send no job holds, and no other.
  fn ends_stalled(&self) -> bool {
    false
  }

  /// The clock the send's tool calls are held to, where its caller keeps one: a job's send and a role
  /// session's send do, and no other send does.
  fn tool_clock(&self) -> Option<crate::door::tool_clock::ToolClock> {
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
    _call: &crate::door::tool_clock::SilentCall,
  ) -> impl Future<Output = crate::door::tool_clock::CallVerdict> + Send {
    async { crate::door::tool_clock::CallVerdict::NotAsked }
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
  fn stall_clock(&self) -> crate::door::stall::StallClock {
    crate::door::stall::StallClock::policy()
  }

  /// The count a program on this machine is held to before it takes the send: the policy's.
  fn local_take(&self) -> LocalTake {
    LocalTake::of_policy()
  }

  /// What became of the send's progress as its call clock read it: a stall past the stall span, or a move after
  /// one. A caller that tells nobody of it lets it pass; one that does lets its notice go as the send ends.
  fn stalled(&mut self, _change: &crate::door::stall::StallChange) -> impl Future<Output = ()> + Send {
    async {}
  }

  /// A background command the round rests on whose own log keeps reporting failures while it goes, told before
  /// that run has ended: the caller that tells anyone tells whoever ordered the work.
  fn run_failing(
    &mut self,
    _one: &crate::door::tool_clock::FailingCommand,
  ) -> impl Future<Output = ()> + Send {
    async {}
  }

  /// A shell command of the send that came to its end, in the send or while its round rested on it: the caller
  /// that keeps a job's checks keeps it, and answers the mark its check put where the same check failed again over
  /// checkouts that did not change, for the send to be told.
  fn run_finished(
    &mut self,
    _run: &crate::door::tool_clock::FinishedRun,
  ) -> impl Future<Output = Option<crate::job_listener::Marked>> + Send {
    async { None }
  }

  /// The alike-call run an earlier send of the caller's job left, so the clock counts on from it across the
  /// job's sends and its restarts; none where the caller keeps no job.
  fn carried_calls(&self) -> impl Future<Output = Option<crate::door::stall::CallRun>> + Send {
    async { None }
  }

  /// The send's clock leaves its alike-call run behind for the job's next send.
  fn leave_calls(&mut self, _run: &crate::door::stall::CallRun) -> impl Future<Output = ()> + Send {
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
pub(super) struct CallerQuestion<'w, W>(pub(super) &'w mut W);

impl<W: Watch> crate::door::tool_clock::QuestionWait for CallerQuestion<'_, W> {
  fn waits_on_question(&mut self, call: &str) -> impl Future<Output = bool> + Send {
    self.0.waits_on_question(call)
  }
}

/// A caller with nothing to say and nothing to keep.
pub struct Quiet;

impl Watch for Quiet {}
