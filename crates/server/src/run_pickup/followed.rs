//! The looks of one followed send, each a step that may end it.

use std::ops::ControlFlow;

use crate::door::looks::Look;
use crate::door::stall::{Progress, StallClock};

use super::watching::{
  RestTold, answered_on_hooks, finished_answer, keep_left, keep_notes, program_look, rest_finished,
  rest_tools, target_of, told_looping, took_words, tool_program,
};
use super::*;

// How a look ends before its last step: the next one is taken at once, or the send is over.
enum Turn {
  Again,
  Over(Came),
}

// What one look reads of the send's program and its round.
struct Seen {
  now: i64,
  looked: Option<Look>,
  // The round off the place's hooks, read only where something of the look reads it.
  round: Option<HookedRound>,
  // The shells of a round waiting on work of its own that still goes, none where no such work goes.
  waits_on: Option<Vec<ShellLeft>>,
}

// What a followed send's looks carry from one to the next.
pub(super) struct Followed<'a> {
  ground: &'a Ground,
  place: &'a Place,
  pane: Option<&'a OwnPane>,
  own: Option<&'a OwnPane>,
  flight: &'a InFlight,
  asks: Option<&'a mut CallAsks>,
  herdr: Option<Herdr>,
  provider: &'a str,
  every: Duration,
  stop_bound_ms: Option<i64>,
  grace_ms: i64,
  grace_cut: String,
  tools: Option<ToolWatch>,
  // The same clock, kept for the commands this round may come to rest on once the send's own calls are all
  // answered (docs/agent-control.md, 「A command the round rests on is held to the same clock」).
  resting: Option<RestClock>,
  stall_clock: StallClock,
  standstill: Option<Standstill>,
  // Since when the calls a send had in hand as it was taken up are counted: a quiet command shows it works only
  // once its processes have been sampled, so none of them is judged by a record line written before that.
  in_hand_since: Option<i64>,
  // The rest rule a send read off its place's hooks is ended by where their stop left its run open.
  rest: RoundRest,
  // Whether the last look found the program resting on work of its own, which the resting clock then judges.
  rests: bool,
  unseen: u32,
  cut: bool,
  stop_seen_at: Option<i64>,
  in_process_cut: Option<InProcessCut>,
  following: Following,
  // Words offered to the run while it goes, as the live door listens for them (docs/sessions.md, 「A restart
  // hands the session over」): every offer it did not take is answered refused as the send's end lets it go.
  listening: Option<aside::Listening>,
  // The program whose process tree the send's calls are read in, and the pane words for it are typed into, both
  // as the latest look found them.
  program: Option<i32>,
  target: Option<String>,
}

// The pane an adopted send is read in, and the one its program runs in.
pub(super) struct Panes<'a> {
  pub(super) pane: Option<&'a OwnPane>,
  pub(super) own: Option<&'a OwnPane>,
}

impl<'a> Followed<'a> {
  pub(super) async fn taken_up(
    ground: &'a Ground,
    place: &'a Place,
    panes: Panes<'a>,
    flight: &'a InFlight,
    clock: ToolClock,
    asks: Option<&'a mut CallAsks>,
  ) -> Self {
    let Panes { pane, own } = panes;
    let clocked = holds_call_clock(flight);
    let stop_bound_ms = clocked.then_some(clock.stop_bound_ms);
    let grace_ms = clock.in_process_grace_ms;
    let grace_cut = clock.in_process_grace_cut.clone();
    // The alike-call run the job's send left before the restart, so the loop watch counts on from where it
    // stood rather than from nothing.
    let carried = match flight.job {
      Some(job) => settings::get(&ground.db, &crate::job_run::claude::send::job_clock_key(job))
        .await
        .ok()
        .flatten()
        .as_deref()
        .and_then(CallRun::read),
      None => None,
    };
    let progress = Progress::taken_up_carried(StallClock::policy(), carried);
    let tools = clocked.then(|| ToolWatch::stalling(clock.clone(), progress));
    let resting = clocked.then(|| RestClock::taken_up(clock, StallClock::policy()));
    let following = Following::of(ground, flight, place, pane).await;
    let provider = pane
      .map(|pane| pane.provider.as_str())
      .filter(|provider| !provider.is_empty())
      .unwrap_or(CLAUDE_CODE);
    let listening = takes_words_mid_send(provider).then(|| aside::listen(&flight.run));

    own_rows(ground, &flight.run).await;

    Self {
      ground,
      place,
      pane,
      own,
      flight,
      asks,
      herdr: ground.herdr_at(place),
      provider,
      every: Duration::from_millis(RESIDENT_RUN.inbox_poll_ms),
      stop_bound_ms,
      grace_ms,
      grace_cut,
      tools,
      resting,
      stall_clock: StallClock::policy(),
      standstill: ends_stalled(flight).then(Standstill::default),
      in_hand_since: None,
      rest: RoundRest::default(),
      rests: false,
      unseen: 0,
      cut: false,
      stop_seen_at: None,
      in_process_cut: None,
      following,
      listening,
      program: None,
      target: None,
    }
  }

  // Looks on until the send is over, and hands its end back.
  pub(super) async fn follow(mut self) {
    loop {
      if let ControlFlow::Break(Turn::Over(came)) = self.look().await {
        return end_followed(self.ground, self.place, self.own, self.flight, &mut self.following, came)
          .await;
      }
    }
  }

  async fn look(&mut self) -> ControlFlow<Turn> {
    let now = now_ms();

    self.read_standing().await?;
    self.watch_calls(now).await?;
    self.cut_past_grace(now).await?;

    let mut seen = self.see(now).await;

    self.tell_stall(&seen).await;
    self.close_error_menu(&seen).await?;
    self.cut_over_bound(&seen).await?;
    self.end_standing_still(&seen).await?;

    // Whether a word went in on this look, after which what was read of the round is from before it.
    let handed = self.take_offered(&seen).await;

    self.heed_stop(&seen).await?;

    // What a word just put in was read before is stale.
    if handed {
      return self.wait().await;
    }

    self.judge_resting(&mut seen).await;

    // A pane of its own has no round of its place for the rest rule below to end.
    if self.pane.is_some() {
      return self.wait().await;
    }

    self.end_on_rest_rule(&seen).await?;
    self.end_program_gone().await?;
    between_looks(self.listening.as_ref(), self.every).await;

    ControlFlow::Continue(())
  }

  async fn wait(&self) -> ControlFlow<Turn> {
    between_looks(self.listening.as_ref(), self.every).await;

    ControlFlow::Break(Turn::Again)
  }

  async fn feed(&mut self) {
    self.following.feed(self.ground, self.flight, self.place, self.pane).await;
  }

  async fn note(&mut self, line: &str) {
    println!("{line}");
    self.following.log.write(&self.ground.db, Line::note(line)).await;
  }

  async fn interrupt_surface(&self) {
    surface_interrupt(self.ground, self.herdr.as_ref(), &self.flight.run, self.own).await;
  }

  // The send's record read on, and its end where the program's writes already show it over or gone.
  async fn read_standing(&mut self) -> ControlFlow<Turn> {
    self.following.readings.look_if_due(self.ground).await;

    if self.pane.is_none() {
      self.following.follow_hooks(self.ground, self.flight, self.place).await;
    }

    let standing = match self.pane {
      Some(pane) => self.following.standing_in(pane),
      None => self.following.standing_in_place(self.place, self.flight),
    };
    let came = match standing {
      Standing::Ended(came) => Some(came),
      Standing::Lost => Some(Came::Lost(LOST.to_owned())),
      Standing::Gone => Some(Came::Lost(GONE.to_owned())),
      Standing::Going => None,
    };

    self.feed().await;

    match came {
      Some(came) => ControlFlow::Break(Turn::Over(came)),
      None => ControlFlow::Continue(()),
    }
  }

  // The send's tool calls held to their clock, and the job stopped where a loop of them was not broken.
  async fn watch_calls(&mut self, now: i64) -> ControlFlow<Turn> {
    if (!self.rests || self.standstill.is_some())
      && let (Some(watch), Some(tail)) = (self.tools.as_mut(), self.following.tail.as_ref())
    {
      watch.subagent_records(tail.path(), now);
    }

    self.following.look();

    // The calls are read off the send's own lines, since the reader keeps a place for every line before them.
    let records = self.following.tail.as_ref().and_then(|tail| tail.lines().get(self.following.begins..));
    let program = tool_program(self.place, self.own);

    self.program = program;

    if let (Some(watch), Some(records)) = (self.tools.as_mut(), records) {
      let asks = self.asks.as_deref_mut();

      watch_tools(self.ground, self.flight, records, program, watch, asks, &mut self.following.log, now)
        .await;
    }

    self.target = target_of(self.place, self.own);
    self.cut_in_process().await;
    self.ask_of_silent_calls(now).await;
    self.keep_call_run().await;

    let looped = self.tell_repeats().await;

    self.tell_finished_runs().await;

    match looped {
      Some(looped) => self.stop_looped(looped).await,
      None => ControlFlow::Continue(()),
    }
  }

  // A call with no process of its own is cut by words put into the working send, as the door cuts one: the
  // program ends the waiting call on them and hands the model a failed result. A program that does not take them
  // is ended at the cut's grace.
  async fn cut_in_process(&mut self) {
    while let Some(cut) = self.tools.as_mut().and_then(ToolWatch::take_in_process_cut) {
      let said = format!("{}: the call {} was cut, its words put into the send", self.flight.run, cut.tool);

      self.note(&said).await;

      if takes_words_mid_send(self.provider) {
        self.notice(&cut.words).await;
      } else {
        self.interrupt_surface().await;
      }

      if self.in_process_cut.is_none() {
        self.in_process_cut = Some(cut);
      }
    }

    if self.tools.as_mut().is_some_and(|watch| !watch.in_process_cut_still()) {
      self.in_process_cut = None;
    }
  }

  // Words put into the send's program as a notice, where a pane for them answers.
  async fn notice(&self, words: &str) {
    if let (Some(herdr), Some(target)) = (self.herdr.as_ref(), self.target.as_deref()) {
      let lead = Put::Notice.lead(self.flight.on_chat());
      let _ = prompt_with_lead(herdr, target, lead, &self.flight.wrapped(words)).await;
    }
  }

  // A call gone silent and idle is asked about as the door asks about one, and only a cut on it stops the call,
  // with words put into the send.
  async fn ask_of_silent_calls(&mut self, now: i64) {
    while let Some(silent) = self.tools.as_mut().and_then(ToolWatch::take_silent) {
      let verdict = match self.asks.as_deref_mut() {
        Some(asks) => asks.hear(&self.ground.db, &self.ground.events, &silent).await,
        None => CallVerdict::NotAsked,
      };
      let Some(watch) = self.tools.as_mut() else { return };
      let answered = watch.answer(&self.flight.run, &silent.id, verdict, now).await;

      keep_notes(self.ground, &answered.lines, &mut self.following.log).await;

      if let Some(words) = answered.words
        && takes_words_mid_send(self.provider)
      {
        self.notice(&words).await;
      }
    }

    for ended in self.tools.as_mut().map(ToolWatch::take_closed_asks).unwrap_or_default() {
      if let Some(asks) = self.asks.as_deref_mut() {
        asks.ended(&self.ground.db, &self.ground.events, Some(&ended)).await;
      }
    }
  }

  // The alike-call run goes back to its job whenever a pair moved it, so a later send or a further restart
  // counts on from it.
  async fn keep_call_run(&mut self) {
    if let Some(run) = self.tools.as_mut().and_then(ToolWatch::take_call_run)
      && let Some(job) = self.flight.job
      && let Some(words) = run.words()
      && let Err(why) =
        settings::set(&self.ground.db, &crate::job_run::claude::send::job_clock_key(job), &words).await
    {
      eprintln!("{}: the job's alike-call run was not kept: {}", self.flight.run, why.detail);
    }
  }

  // A run of alike tool calls is told in the send itself, where its provider takes words mid-send
  // (docs/agent-control.md, 「A call made again and again is told in the send」). Answers the count of a run past
  // the stop count, which the words did not break.
  async fn tell_repeats(&mut self) -> Option<(i64, usize)> {
    while let Some(count) = self.tools.as_mut().and_then(ToolWatch::take_repeated) {
      if count >= policy::tool_clock::TOOL_CLOCK.stall.repeat_stop
        && let Some(job) = self.flight.job
      {
        return Some((job, count));
      }

      if takes_words_mid_send(self.provider) && self.herdr.is_some() && self.target.is_some() {
        let words = fill_marks(&TOOL_CLOCK.stall.repeat_words, &[("count", &count.to_string())]);

        self.notice(&words).await;

        println!("{}: {count} alike tool calls in a row told in its send", self.flight.run);
      }
    }

    None
  }

  // A check that came to its end is kept with the state of the job's checkouts, and its send is told where it
  // failed again over checkouts nobody changed.
  async fn tell_finished_runs(&mut self) {
    while let Some(done) = self.tools.as_mut().and_then(|watch| watch.take_finished()) {
      let told = job_listener::tell(self.ground, self.flight.job, Moment::RunFinished(done)).await;

      if let Some(looping) = told {
        told_looping(
          self.ground,
          self.herdr.as_ref(),
          self.flight,
          &mut self.following.log,
          self.provider,
          self.target.as_deref(),
          &looping,
        )
        .await;
      }
    }
  }

  // Past the stop count the loop ends the job's send and stops the job.
  async fn stop_looped(&mut self, (job, count): (i64, usize)) -> ControlFlow<Turn> {
    let why =
      fill_marks(&policy::tool_clock::TOOL_CLOCK.stall.repeat_stop_why, &[("count", &count.to_string())]);

    if let Err(refused) = crate::queue::stops::mark_job_stopped(&self.ground.db, job, &why).await {
      eprintln!("{}: job {job} was not marked stopped for its loop: {}", self.flight.run, refused.detail);
    }

    job_listener::tell(self.ground, Some(job), Moment::Looped).await;

    self.note_of_run(&why).await;
    let _ = settings::forget(&self.ground.db, &crate::job_run::claude::send::job_clock_key(job)).await;
    self.interrupt_surface().await;
    self.feed().await;

    ControlFlow::Break(Turn::Over(Came::Failed(why)))
  }

  async fn cut_past_grace(&mut self, now: i64) -> ControlFlow<Turn> {
    let Some(cut) = &self.in_process_cut else { return ControlFlow::Continue(()) };
    let still = self.tools.as_ref().is_some_and(|watch| watch.in_process_cut_still());

    if !still || now - cut.at < self.grace_ms {
      return ControlFlow::Continue(());
    }

    let why = fill_marks(&self.grace_cut, &[("tool", &cut.tool), ("seconds", &cut.seconds.to_string())]);

    if let Some(job) = self.flight.job
      && let Err(refused) = crate::queue::stops::mark_job_stopped(&self.ground.db, job, &why).await
    {
      eprintln!(
        "{}: job {job} was not marked stopped at a cut call's grace: {}",
        self.flight.run, refused.detail
      );
    }

    self.note_of_run(&why).await;
    self.interrupt_surface().await;
    self.feed().await;

    ControlFlow::Break(Turn::Over(Came::Failed(why)))
  }

  async fn see(&mut self, now: i64) -> Seen {
    let looked = program_look(self.herdr.as_ref(), self.place, self.own).await;
    // The round off the place's hooks is read once a look, where anything of this look reads it: the words
    // offered to the send, and on a pane not its own the commands it rests on and its rest rule.
    let round = (self.listening.is_some() || self.pane.is_none())
      .then(|| self.following.round_in_place(self.place, self.flight))
      .flatten();
    // Read off the place's hooks, or off the send's own lines in a pane of its own.
    let waits_on = match self.pane {
      Some(_) => {
        let lines = self.following.send_lines();

        (notices_of(self.place) == Notices::Joined && background_going(lines)).then(|| shells_left(lines))
      }
      None => round
        .as_ref()
        .filter(|round| round.read.work_going)
        .map(|round| round.read.shells.clone()),
    };

    self.rests = waits_on.is_some() && looked.as_ref().is_some_and(|looked| looked.at_rest());

    Seen {
      now,
      looked,
      round,
      waits_on,
    }
  }

  // A job's send standing still is told to its item's orderer as a live send's is; one resting on its own work
  // is judged by the resting clock instead. A look herdr left unanswered does not say which of the two such a
  // round stands in, so the next one is waited for.
  async fn tell_stall(&mut self, seen: &Seen) {
    let unread = seen.waits_on.is_some() && matches!(seen.looked, Some(Look::Silent(_)));

    if unread {
      return;
    }

    let Some(watch) = self.tools.as_mut() else { return };

    // A send ended for standing still keeps its own last move through its rest, which the deadline is read off.
    if self.rests && self.standstill.is_none() {
      watch.hand_to_rest(seen.now);
    }

    while let Some(change) = watch.take_stall() {
      job_listener::tell(self.ground, self.flight.job, Moment::Stall(change)).await;
    }
  }

  // A send over on the program's own error writes no closing line and, on a full window, leaves the program at
  // its own menu, which no notice or background work gets past: it is closed and the send ends here
  // (docs/agent-control.md, 「The order for putting in one send and waiting for it to end」).
  async fn close_error_menu(&mut self, seen: &Seen) -> ControlFlow<Turn> {
    if self.pane.is_some() || !seen.round.as_ref().is_some_and(|round| round.read.rests_on_error) {
      return ControlFlow::Continue(());
    }

    let Some(now) = seen.looked.as_ref().filter(|now| now.at_rest() || now.is("blocked")) else {
      return ControlFlow::Continue(());
    };

    // A job's send being stopped is left to the stop's own step, which closes the menu with the same keys.
    if self.flight.job.is_some()
      && cancelled(&self.ground.db, &[self.flight.run.as_str()]).await.unwrap_or(false)
    {
      return ControlFlow::Continue(());
    }

    if now.is("blocked") {
      self
        .following
        .log
        .write(&self.ground.db, Line::note(&DOOR_WORDS.notes.error_menu))
        .await;
      self.interrupt_surface().await;
    }

    self.feed().await;

    match self.following.came_in_place(self.place, self.flight) {
      Some(came) => ControlFlow::Break(Turn::Over(came)),
      None => ControlFlow::Continue(()),
    }
  }

  // A send past its bound that has not answered is cut, as the door cuts a live one: a job's with its item
  // released, its stop mark written first, so the end of the send reads it and the job ends stopped. Its program
  // is cut short, so it does not go on working a job whose item and queue have been released.
  async fn cut_over_bound(&mut self, seen: &Seen) -> ControlFlow<Turn> {
    let answered = match self.pane {
      Some(_) => answer_written(self.following.send_lines(), 0),
      None => answered_on_hooks(self.place, self.flight, seen.round.as_ref()),
    };

    if self.standstill.is_none()
      && let Some(why) = over_bound(self.ground, self.flight, answered, seen.now).await
    {
      self.interrupt_surface().await;
      self.feed().await;

      return ControlFlow::Break(Turn::Over(Came::Failed(why)));
    }

    ControlFlow::Continue(())
  }

  async fn end_standing_still(&mut self, seen: &Seen) -> ControlFlow<Turn> {
    let Some(standstill) = self.standstill.as_mut() else {
      return ControlFlow::Continue(());
    };
    let lines = self.following.send_lines();

    // A call on a node, or of a program not found, is read off its record alone.
    if self.program.is_none()
      && let Some(watch) = self.tools.as_mut()
    {
      watch.read(lines, 0, None, seen.now);
    }

    let since = *self.in_hand_since.get_or_insert_with(|| {
      let in_hand = !tool_uses(lines, 0).is_empty() || background_going(lines);

      if in_hand { seen.now } else { 0 }
    });
    let working = seen.waits_on.is_some()
      || seen.looked.as_ref().is_none_or(|now| !now.at_rest() && !now.is("blocked"));
    let moved_at = self
      .tools
      .as_ref()
      .and_then(ToolWatch::moved_at)
      .max(self.resting.as_ref().and_then(RestClock::moved_at))
      .map(|moved_at| moved_at.max(since));
    let Some(why) = standstill.ended(&self.stall_clock, moved_at, seen.now, working) else {
      return ControlFlow::Continue(());
    };

    self.note_of_run(&why).await;
    self.interrupt_surface().await;
    self.feed().await;

    let came = self.finished().unwrap_or(Came::Stalled(why));

    ControlFlow::Break(Turn::Over(came))
  }

  // The line under the run's name in the unit's log, and the words alone in the run's.
  async fn note_of_run(&mut self, why: &str) {
    println!("{}: {why}", self.flight.run);
    self.following.log.write(&self.ground.db, Line::note(why)).await;
  }

  fn finished(&mut self) -> Option<Came> {
    finished_answer(self.place, self.pane, self.flight, &mut self.following)
  }

  // Answers whether an offered word went in.
  async fn take_offered(&mut self, seen: &Seen) -> bool {
    let Some(listening) = &self.listening else { return false };

    took_words(
      self.herdr.as_ref(),
      self.provider,
      self.flight.on_chat(),
      self.place,
      self.own,
      listening,
      seen.looked.as_ref(),
      seen.round.as_ref(),
      &mut self.following,
    )
    .await
  }

  // A stop put to the send, and its bound once it has stood.
  async fn heed_stop(&mut self, seen: &Seen) -> ControlFlow<Turn> {
    if !self.cut && cancelled(&self.ground.db, &[self.flight.run.as_str()]).await.unwrap_or(false) {
      return self.begin_stop(seen).await;
    }

    let (Some(at), Some(bound)) = (self.stop_seen_at, self.stop_bound_ms) else {
      return ControlFlow::Continue(());
    };

    if seen.now - at < bound {
      return ControlFlow::Continue(());
    }

    // Past the stop's bound the surface's own interrupt ends the send, and its end is handed back as a stop. A
    // job's stop mark was already written before the cancellation.
    self.interrupt_surface().await;
    self.feed().await;

    let why = format!(
      "{}: the stop was not ended within its bound, so the send is interrupted",
      self.flight.run
    );

    println!("{why}");

    let finished = if self.flight.job.is_none() { self.finished() } else { None };

    ControlFlow::Break(Turn::Over(finished.unwrap_or(Came::Failed(why))))
  }

  // A job's send is cut at once with the surface's interrupt, as the door cuts it, and handed back without
  // waiting on the program's record, its place and pane ending with the hand-back: with the answer it had
  // finished where the record holds one, stopped otherwise. A kept send of no job is interrupted as its own
  // kind is and waited on.
  async fn begin_stop(&mut self, seen: &Seen) -> ControlFlow<Turn> {
    self.cut = true;
    self.stop_seen_at = Some(seen.now);

    let records = self.following.tail.as_ref().and_then(|tail| tail.lines().get(self.following.begins..));

    if let (Some(watch), Some(records)) = (self.tools.as_mut(), records) {
      let log = &mut self.following.log;

      cut_tools(self.ground, self.flight, records, self.program, watch, log, seen.now).await;
    }

    if self.flight.job.is_none() {
      interrupt(self.ground, self.herdr.as_ref(), &self.flight.run, self.own).await;

      return ControlFlow::Continue(());
    }

    self.interrupt_surface().await;
    self.feed().await;

    let came = self.finished().unwrap_or(Came::Stopped);

    ControlFlow::Break(Turn::Over(came))
  }

  // A round resting on a command of its own holds that command to the same clock as its calls before its own
  // rest rule is read: the ask, the stall telling, and nothing cut but what a verdict cuts (docs/agent-control.md,
  // 「A command the round rests on is held to the same clock」).
  async fn judge_resting(&mut self, seen: &mut Seen) {
    let Some(resting) = self.resting.as_mut() else { return };
    let shells: Vec<RestCall> = seen
      .waits_on
      .take()
      .into_iter()
      .flatten()
      .map(|shell| RestCall {
        task: shell.task,
        command: shell.command,
        description: shell.description,
        started_at: shell.at,
      })
      .collect();
    let target = self.target.as_deref();

    if let (true, Some(program)) = (self.rests, self.program) {
      resting.note_records(self.following.send_lines(), 0, seen.now);

      if let Some(record) = self.following.tail.as_ref().map(Tail::path) {
        resting.note_subagents(record, seen.now);
      }

      let mut told = RestTold {
        herdr: self.herdr.as_ref(),
        asks: self.asks.as_deref_mut(),
        log: &mut self.following.log,
        target,
        provider: self.provider,
        records: self
          .following
          .tail
          .as_ref()
          .and_then(|tail| tail.lines().get(self.following.begins..))
          .unwrap_or_default(),
      };

      rest_tools(self.ground, self.flight, program, &shells, resting, &mut told, seen.now).await;
    } else if self.pane.is_some() || seen.round.is_some() {
      // A command that ended while the program woke, or with nothing of the round going, is handed over now,
      // since no later rest may come to look.
      resting.retire(&shells, seen.now);
      let mut told = RestTold {
        herdr: self.herdr.as_ref(),
        asks: None,
        log: &mut self.following.log,
        target,
        provider: self.provider,
        records: &[],
      };

      rest_finished(self.ground, self.flight, resting, &mut told).await;
    }
  }

  // A round whose count expects a send none is coming for is over on the door's rest rule: the place's run is
  // closed, and the next look reads the send's end from it. A send the record says is still coming holds that
  // rule off, up to its bound.
  async fn end_on_rest_rule(&mut self, seen: &Seen) -> ControlFlow<Turn> {
    let at_rest = seen.looked.as_ref().is_some_and(|now| now.at_rest());
    let Some(ended) =
      hook_round_end(self.place, self.flight, seen.round.as_ref(), at_rest, &mut self.rest, self.every)
    else {
      return ControlFlow::Continue(());
    };
    let said = format!("{}: {}", self.flight.run, ended.line());

    self.note(&said).await;

    // A session that wrote nothing to the notice put to it is ended here, and its send handed back as one that
    // did not end; its orderer is told by that end. The other is the round read as ended: the next look reads
    // the send's end from the run the hooks closed.
    if matches!(ended, HookEnd::Session(_)) {
      keep_left(self.ground, self.flight, self.place, self.own, &mut self.following).await;
      end_program(self.place).await;
      self.feed().await;

      return ControlFlow::Break(Turn::Over(Came::Failed(said)));
    }

    let _ = end_run(&self.place.path, now_ms());

    ControlFlow::Break(Turn::Again)
  }

  // The program gone is the send's end; read so on as many looks in a row as a pane gone is confirmed on, so one
  // read caught between its record's writes does not end a send that goes on.
  async fn end_program_gone(&mut self) -> ControlFlow<Turn> {
    self.unseen = if program_stands(self.place, self.own) { 0 } else { self.unseen + 1 };

    if self.unseen < RESIDENT_RUN.gone_looks {
      return ControlFlow::Continue(());
    }

    self.feed().await;

    let came = self.finished().unwrap_or_else(|| Came::Lost(GONE.to_owned()));

    ControlFlow::Break(Turn::Over(came))
  }
}
