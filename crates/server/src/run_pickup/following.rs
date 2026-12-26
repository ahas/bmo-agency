//! A run taken up again followed by what it says.

use super::*;

// Why a send no record names ended.
pub(super) const LOST: &str =
  "agency restarted while the send went, and no record its program keeps names it";

// Why a send of no job the pickup could not read ended: its program may still be working, with nothing
// waiting on it.
pub(super) const UNREAD: &str =
  "agency restarted and could not read where the send stood, so nothing waits on its end";

/// The ending of a job's send let go at the server's start for its job to be launched again: the end its repeated
/// send is answered with is no end of the job's, and `continues` names the session its program worked in.
pub const LET_GO: &str = "let-go";

// Why a send whose program went away while it was attached to ended.
pub(super) const GONE: &str =
  "the pane program went away while the send was picked up after agency restarted";

// What a picked-up send's log says where it begins to follow the send, and where it cannot.
const FOLLOWS: &str = "The send was picked up again after agency restarted. Its log follows it from here.";

const CANNOT_FOLLOW: &str = "The send was picked up again after agency restarted, and its log cannot follow it: \
                             the record its program writes holds nothing this process can read.";

pub(super) const NOTED: &str = "The send was picked up again after agency restarted.";

// Whether the line saying where the log stands with a picked-up send is written yet.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Said {
  Nothing,
  Follows,
  Cannot,
}

/// A picked-up send's record read into its run log while the send goes on (docs/sessions.md, 「A restart
/// hands the session over」): what the process before this one filed is passed over, and each look files
/// what the record gained since, so a screen following the log follows the send rather than standing at the
/// line the restart left. Where no record this process can read names the send, the log says so instead.
pub(super) struct Following {
  pub(super) log: RunLog,
  source: String,
  // A Claude Code pane's transcript, read as it grows, how many of its lines are filed, and where the send's
  // own lines begin in it.
  pub(super) tail: Option<Tail>,
  fed: usize,
  pub(super) begins: usize,
  // The moment the send's lines begin at, how often the reader had read its record from the start when they
  // were last found, and whether the reader is armed on the transcript a place's hooks name.
  since: i64,
  restarts: u64,
  hooked: bool,
  calls: HookCalls,
  // The words put in to be read at once that the record does not show taken yet.
  pub(super) timed: Vec<WordTiming>,
  // What the round's lines said when last read, and what they were read at.
  round: Option<(RoundAt, RoundRead)>,
  // A dsh pane's record, and how many of the send's progress and answer lines are filed.
  place: Option<PathBuf>,
  place_fed: usize,
  said: Said,
  // The windows of a send on a token account, kept as it is followed.
  pub(super) readings: TokenReadings,
}

impl Following {
  /// The writer of a picked-up send's lines, armed on the record this look names where one names it.
  pub(super) async fn of(
    ground: &Ground,
    flight: &InFlight,
    place: &Place,
    pane: Option<&OwnPane>,
  ) -> Self {
    let mut following = Self {
      log: RunLog::new(Target {
        agent: flight.agent.clone(),
        kind: AgentKind::of_job_or(flight.job, AgentKind::Unnamed),
        run: flight.run.clone(),
        chat_id: flight.chat_id,
        job_id: flight.job,
      }),
      source: String::new(),
      tail: None,
      fed: 0,
      begins: 0,
      since: 0,
      restarts: 0,
      hooked: false,
      calls: HookCalls::default(),
      timed: vec![],
      round: None,
      place: None,
      place_fed: 0,
      said: Said::Nothing,
      readings: TokenReadings::new(place.path.clone(), None, flight.started_at),
    };

    following.arm(ground, flight, place, pane).await;

    following
  }

  // Arms the reader on the record this look names, where one names it and no reader stands yet.
  async fn arm(&mut self, ground: &Ground, flight: &InFlight, place: &Place, pane: Option<&OwnPane>) {
    if self.tail.is_some() || self.place.is_some() {
      return;
    }

    if let Some(pane) = pane {
      self.source = CLAUDE_CODE.to_owned();

      let read = reading(ground, flight, &pane.transcript, pane.started_at, false).await;

      self.armed(read, pane.started_at, false);

      return;
    }

    let (_, records) = record_of(&place.path);

    if let Some(span) = span_named(&records, &flight.run) {
      self.source = provider_named(&records[span]).unwrap_or_default();
      self.place = Some(place.path.clone());
      self.place_fed = filed(ground, flight).await;

      return;
    }

    // A Claude Code pane in a place keeps its send in the session's transcript its hooks name, not in the
    // place's own record.
    if let Some((transcript, since)) = claude_place(place, flight) {
      self.source = CLAUDE_CODE.to_owned();

      let read = reading(ground, flight, &transcript, since, true).await;

      self.armed(read, since, true);
    }
  }

  fn armed(&mut self, (tail, fed, begins): (Tail, usize, usize), since: i64, hooked: bool) {
    self.restarts = tail.restarts();
    self.tail = Some(tail);
    self.fed = fed;
    self.begins = begins;
    self.since = since;
    self.hooked = hooked;
    self.round = None;
    // Their places are lines of the record left behind.
    self.timed.clear();
  }

  // One look at the record the reader is armed on, each held word judged against what it read.
  pub(super) fn look(&mut self) {
    self.read_on();

    if let Some(tail) = &self.tail {
      word_timing::note_taken(&mut self.timed, tail.lines());
    }
  }

  // The send's beginning found again wherever the record was read again from its start.
  fn read_on(&mut self) {
    let Some(tail) = &mut self.tail else { return };

    tail.look();

    if tail.restarts() == self.restarts {
      return;
    }

    let begins = Spots::of(tail.path(), self.since, None).begins;

    if begins != self.begins {
      let mut again = Tail::from_line(tail.path(), begins.min(self.fed));

      if self.hooked {
        again = again.stamped_from(self.since);
      }

      again.look();
      *tail = again;
      self.begins = begins;
    }

    self.restarts = tail.restarts();
    self.round = None;
  }

  // The lines of the send the reader holds, as its last look read them.
  pub(super) fn send_lines(&self) -> &[Value] {
    self.tail.as_ref().and_then(|tail| tail.lines().get(self.begins..)).unwrap_or_default()
  }

  // Whether the reader is armed on the transcript a place's hooks name now.
  fn reads(&self, transcript: Option<&Path>) -> bool {
    self.hooked && transcript.is_some() && self.tail.as_ref().map(Tail::path) == transcript
  }

  // Turns a reader armed off a place's hooks to the transcript they name now, what the one it leaves still
  // holds unfiled filed first.
  pub(super) async fn follow_hooks(&mut self, ground: &Ground, flight: &InFlight, place: &Place) {
    if !self.hooked {
      return;
    }

    let Some(run) = run_of(place, flight) else { return };
    let calls = self.calls.since(place, run.started_at);
    let Some(transcript) = named_transcript(place, &calls).1 else { return };

    if self.reads(Some(&transcript)) {
      return;
    }

    self.file(ground, flight).await;

    let read = reading(ground, flight, &transcript, run.started_at, true).await;

    self.armed(read, run.started_at, true);
  }

  // Where the send stands off its place's record or hooks, the lines of a closed run read off the reader where
  // it is armed on the transcript the hooks name.
  pub(super) fn standing_in_place(&mut self, place: &Place, flight: &InFlight) -> Standing {
    if !self.hooked {
      return standing(place, flight);
    }

    standing_with(place, flight, || {
      let Some(run) = run_of(place, flight) else {
        return Standing::Lost;
      };
      let calls = self.calls.since(place, run.started_at);
      let closed_at = match closed_on_hooks(&run, &calls) {
        Ok(closed_at) => closed_at,
        Err(standing) => return standing,
      };
      let (session, transcript) = named_transcript(place, &calls);

      if !self.reads(transcript.as_deref()) {
        return standing_on_hooks(place, flight);
      }

      self.look();

      ended_on_hooks(place, &calls, closed_at, self.send_lines(), &session)
    })
  }

  // What the send came to off its place's hooks and the transcript they name, its program's error standing for
  // the end its hooks have not closed.
  pub(super) fn came_in_place(&mut self, place: &Place, flight: &InFlight) -> Option<Came> {
    let run = run_of(place, flight)?;
    let calls = self.calls.since(place, run.started_at);
    let (session, transcript) = named_transcript(place, &calls);
    let failure = failure_among(&calls).map(HookRecord::failure);
    let notices = notices_of(place);

    if self.reads(transcript.as_deref()) {
      self.look();

      return Some(came_of(self.send_lines(), &session, failure, notices));
    }

    let (lines, session, _) = hooks_round(place, &calls, run.started_at);

    Some(came_of(&lines, &session, failure, notices))
  }

  // The round the send stands in off its place's hooks, its lines read off the reader where it is armed on the
  // transcript they name, and judged again only where they changed.
  pub(super) fn round_in_place(&mut self, place: &Place, flight: &InFlight) -> Option<HookedRound> {
    if self.tail.is_none() {
      return hooked_round(place, flight);
    }

    let run = open_run(place, flight)?;
    let calls = self.calls.since(place, run.started_at);
    // A pane of its own is read off the record its program writes, any other off the one the hooks name.
    let transcript = if self.hooked {
      named_transcript(place, &calls).1
    } else {
      self.tail.as_ref().map(|tail| tail.path().to_owned())
    };

    if self.hooked && !self.reads(transcript.as_deref()) {
      return hooked_round(place, flight);
    }

    self.look();

    let notices = notices_of(place);
    let at = (self.tail.as_ref()?.revision(), notices);
    let read = match &self.round {
      Some((held, read)) if *held == at => read.clone(),
      _ => {
        let read = RoundRead::of(self.send_lines(), notices);

        self.round = Some((at, read.clone()));
        read
      }
    };

    Some(HookedRound {
      started_at: run.started_at,
      transcript,
      notices,
      failed: failure_among(&calls).is_some(),
      read,
    })
  }

  /// Files what the send's record gained since the last look, saying once where the log stands with it.
  pub(super) async fn feed(
    &mut self,
    ground: &Ground,
    flight: &InFlight,
    place: &Place,
    pane: Option<&OwnPane>,
  ) {
    self.arm(ground, flight, place, pane).await;

    // The hooks can name another transcript between a look's start and here, where a send's end is read.
    if pane.is_none() {
      self.follow_hooks(ground, flight, place).await;
    }

    let armed = self.tail.is_some() || self.place.is_some();
    let say = match (armed, self.said) {
      (true, Said::Nothing | Said::Cannot) => Some((FOLLOWS, Said::Follows)),
      (false, Said::Nothing) => Some((CANNOT_FOLLOW, Said::Cannot)),
      _ => None,
    };

    if let Some((line, said)) = say {
      self.log.write(&ground.db, Line::note(line)).await;
      self.said = said;
    }

    if self.tail.is_some() {
      self.file(ground, flight).await;
      self.look();

      // What the send has written so far answers the output read under its own run.
      if let Some(tail) = &self.tail {
        shown(ground, flight, answer_since(tail.lines(), self.begins));
      }

      return;
    }

    let Some(path) = &self.place else { return };
    let (written, records) = record_of(path);
    let Some(span) = span_named(&records, &flight.run) else { return };

    shown(ground, flight, read_run_on(&records[span.clone()], "", &self.source).2.text);

    let mut seen = 0usize;
    let mut fresh = vec![];

    for (line, record) in written[span.clone()].iter().zip(&records[span]) {
      if matches!(record.get("kind").and_then(Value::as_str), Some("progress" | "answer")) {
        if seen >= self.place_fed {
          fresh.push(line.clone());
        }

        seen += 1;
      }
    }

    if !fresh.is_empty() {
      self.log.feed(&ground.db, &fresh, &self.source).await;
      self.place_fed += fresh.len();
    }
  }
}

impl Following {
  // Files the lines the reader's record gained, as they were written.
  async fn file(&mut self, ground: &Ground, flight: &InFlight) {
    self.look();

    let Some(tail) = &mut self.tail else { return };

    // A record replaced under the reader is read again from where its newest filed line stands.
    if tail.lines().len() < self.fed {
      let newest = newest_source(ground, flight).await;

      self.fed = Spots::of(tail.path(), i64::MAX, newest.as_deref()).resumed.unwrap_or(0);
    }

    let raw = tail.raw();

    if raw.len() > self.fed {
      self.log.feed(&ground.db, &raw[self.fed..], &self.source).await;
      self.fed = raw.len();
    }

    // The reader holds the send's lines from its beginning, and the lines as written until they are filed.
    tail.forget_before(self.begins.min(self.fed));
    tail.forget_raw_before(self.fed);
  }

  // Where the send in a pane of its own stands, read off the lines its reader holds rather than the transcript
  // parsed again; the transcript is read whole only where no reader is armed on it.
  pub(super) fn standing_in(&mut self, pane: &OwnPane) -> Standing {
    self.look();

    match self.tail {
      Some(_) => standing_in_lines(pane, self.send_lines()),
      None => standing_in_pane(pane),
    }
  }
}

// What a picked-up send has written so far, shown to the output read under its own run.
fn shown(ground: &Ground, flight: &InFlight, text: String) {
  ground.outputs.shown(&SessionId(flight.session.clone()), text);
}

// One whole transcript read at a time by the pickup: every send in flight is picked up at once at start,
// several of them on the supervisor's one long transcript, and each is read through twice, a line at a time,
// before its reader holds only the lines from where the send begins.
static WHOLE_READS: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(1);

// A transcript read from the line the run's log last took out of it, else from the send's beginning: the
// transcript as it stands now, holding only the lines from where either begins, how many of its lines are
// filed, and where the send's lines begin.
async fn reading(
  ground: &Ground,
  flight: &InFlight,
  transcript: &Path,
  since: i64,
  stamped: bool,
) -> (Tail, usize, usize) {
  let newest = newest_source(ground, flight).await;
  let _one = WHOLE_READS.acquire().await;
  let spots = Spots::of(transcript, since, newest.as_deref());
  let fed = spots.resumed.unwrap_or(spots.begins).min(spots.count);
  let mut tail = Tail::from_line(transcript, spots.begins.min(fed));

  if stamped {
    tail = tail.stamped_from(since);
  }

  tail.look();

  (tail, fed, spots.begins)
}

// Where a picked-up send's lines stand in its transcript, read a line at a time so no more than one line is
// held while the whole is read.
struct Spots {
  // The first line stamped at or after the send began, else the end.
  begins: usize,
  // The line after the newest one the run's log filed, by the id that line carried; none where the
  // transcript no longer names it.
  resumed: Option<usize>,
  count: usize,
}

impl Spots {
  fn of(transcript: &Path, since: i64, newest: Option<&str>) -> Self {
    let mut begins = None;
    let mut resumed = None;
    let mut count = 0;

    crate::door::record::each_line(transcript, |at, record| {
      if begins.is_none() && stamped_since(&record, since) {
        begins = Some(at);
      }

      if newest.is_some_and(|newest| names_source(&record, newest)) {
        resumed = Some(at + 1);
      }

      count = at + 1;
    });

    Self {
      begins: begins.unwrap_or(count),
      resumed,
      count,
    }
  }
}

// The newest line of the run's log that came out of its program's record, by the id the record carried: where
// a transcript's lines are filed again, they begin after the record that id names.
async fn newest_source(ground: &Ground, flight: &InFlight) -> Option<String> {
  one(
    &ground.db,
    r#"SELECT "source_id" FROM "agent_log"
       WHERE "agent" = $1 AND "run" = $2 AND "source_id" IS NOT NULL
       ORDER BY "id" DESC LIMIT 1"#,
    vec![flight.agent.clone().into(), flight.run.clone().into()],
  )
  .await
  .ok()
  .flatten()
  .and_then(|row| row.try_get::<Option<String>>("", "source_id").ok().flatten())
}

// Whether a record is the one a filed line came from, by the id it carried.
fn names_source(record: &Value, newest: &str) -> bool {
  record.pointer("/message/id").and_then(Value::as_str) == Some(newest)
    || record.get("uuid").and_then(Value::as_str) == Some(newest)
}

// The transcript a Claude Code pane in a place writes its send into, and when that run began, where the
// place's run is the send's and its hooks name the session's transcript.
fn claude_place(place: &Place, flight: &InFlight) -> Option<(PathBuf, i64)> {
  let run = run_of(place, flight)?;
  let hooks = read_hooks(&place.path, run.started_at);

  Some((named_transcript(place, &hooks).1?, run.started_at))
}
