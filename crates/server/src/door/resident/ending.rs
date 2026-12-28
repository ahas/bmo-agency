//! How a round ends, rests and is written down as it goes.

use std::time::Instant;

use super::*;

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
  /// It made no progress for the span its caller ends a send at, and was interrupted.
  Stalled {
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
      Self::Stalled { .. } => "stalled",
      Self::Stopped { .. } => "stopped",
      Self::ProgramLost { .. } => "program-lost",
      Self::SilentPeer { .. } => "silent-peer",
    }
  }

  /// What the ending stood on, for the send's liveness row: why it lost its program, the error, why its
  /// words never became a send, or its word.
  pub fn detail(&self) -> String {
    match self {
      Self::ProgramLost { why, .. }
      | Self::SilentPeer { why, .. }
      | Self::Unsubmitted { why, .. }
      | Self::Stalled { why, .. } => why.clone(),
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
  /// How many looks at rest over an unchanged record, with nothing going or coming, end a round whose record
  /// never came to the send's end. None where this wait holds no other word that the send ended.
  pub unwritten_after: Option<u32>,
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
  /// The round is over: its record ends on a send's end the round is done with, or was waited for in vain.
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

/// The look at which a record still short of a send's end its program reported is waited for no longer.
pub fn unwritten_looks(every: Duration) -> u32 {
  rest_looks(RESIDENT_RUN.hooks_end_wait_ms.div_ceil(1_000), every)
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
/// rest is woken with agency's own words, and a session that writes nothing after them is ended. A record
/// that may never reach the machine reading it is waited for no longer than the look's bound.
#[derive(Debug, Default)]
pub struct RoundRest {
  rested_at: Option<usize>,
  coming_at: Option<usize>,
  coming_looks: u32,
  woken: bool,
  unwritten_at: Option<usize>,
  unwritten_looks: u32,
}

impl RoundRest {
  /// One look of the wait.
  pub fn step(&mut self, look: RoundLook) -> RestStep {
    if self.at_send_end(&look) || self.unwritten(&look) {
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

  // The rest on a record that never comes to its end: as many looks in a row as the bound, at rest, the record
  // unchanged and nothing of the round going or coming.
  fn unwritten(&mut self, look: &RoundLook) -> bool {
    let resting = look.at_rest && !look.work_going && !look.send_coming;
    let Some(after) = look.unwritten_after.filter(|_| resting) else {
      self.unwritten_at = None;

      return false;
    };

    if self.unwritten_at == Some(look.lines) {
      self.unwritten_looks += 1;
    } else {
      self.unwritten_at = Some(look.lines);
      self.unwritten_looks = 1;
    }

    self.unwritten_looks >= after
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

/// Which looks of a wait may confirm what an earlier one saw: those `apart` or more after the last that did.
#[derive(Debug)]
pub struct Spaced {
  apart: Duration,
  last: Option<Instant>,
}

impl Spaced {
  pub fn new(apart: Duration) -> Self {
    Self { apart, last: None }
  }

  /// Whether the look at `now` is one.
  pub fn due(&mut self, now: Instant) -> bool {
    let due = self.last.is_none_or(|last| now.duration_since(last) >= self.apart);

    if due {
      self.last = Some(now);
    }

    due
  }
}

/// How a send ended, for its execution row.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum End {
  Exited,
  Cancelled,
}

impl End {
  pub(super) fn word(self) -> &'static str {
    match self {
      Self::Exited => "exited",
      Self::Cancelled => "cancelled",
    }
  }
}
