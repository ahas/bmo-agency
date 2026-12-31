//! A followed run watched to its end: its words, tools, rest and bounds.

use super::*;
use policy::handoff::HANDOFF;

// An adopted send waited on until its end is handed back: read in its place, or in its pane of its own (`pane`),
// its program the one in its pane of its own (`own`) wherever it is read. Its record is read into the run log
// on every look, so the log follows the send as a live one's would. A
// job's send, a role session's and a supervisor's are held to the same tool clock as a door's: a blocked
// call is cut so the send can go on, and a stop cuts it — at once for a job's send, so the stop's words can
// be read for another's. A job's send past its bound is cut and its item released, and a call of a job's
// gone silent and idle is asked about. The asks opened on its calls close with it.
pub async fn waited(
  ground: &Ground,
  place: &Place,
  pane: Option<&OwnPane>,
  own: Option<&OwnPane>,
  flight: &InFlight,
  clock: ToolClock,
) {
  let mut asks = flight
    .job
    .map(|job| CallAsks::new(&flight.run, &flight.agent, job, JobService::of(ground.vars())));

  let watched = Followed::taken_up(ground, place, pane, own.or(pane), flight, clock, asks.as_mut()).await;

  watched.follow().await;

  if let Some(asks) = asks.as_mut() {
    asks.ended(&ground.db, &ground.events, None).await;
  }

  job_listener::tell(ground, flight.job, Moment::Ended).await;
}

// The answer a send's record holds finished, which a cut or a program gone hands back in place of its failure.
// The end the send's standing reads is taken first, the program's answer written to its place among it; else one
// a send wrote its end after, with nothing of its round still going or still to come.
pub(super) fn finished_answer(
  place: &Place,
  pane: Option<&OwnPane>,
  flight: &InFlight,
  following: &mut Following,
) -> Option<Came> {
  let standing = match pane {
    Some(pane) => following.standing_in(pane),
    None => following.standing_in_place(place, flight),
  };

  if let Standing::Ended(came @ Came::Answered(_)) = standing {
    return Some(came);
  }

  following.look();

  let lines = following.send_lines();
  let notices = if pane.is_some() { Notices::Joined } else { notices_of(place) };
  let finished = answer_written(lines, 0)
    && send_closed_since(lines, 0)
    && !send_coming(lines, notices)
    && !(notices == Notices::Joined && background_going(lines));

  if !finished {
    return None;
  }

  let came = match pane {
    Some(pane) => Some(came_of(lines, &pane.session, None, notices)),
    None => following.came_in_place(place, flight),
  };

  came.filter(|came| matches!(came, Came::Answered(_)))
}

// A followed send's end handed back, its running shells kept first.
pub(super) async fn end_followed(
  ground: &Ground,
  place: &Place,
  own: Option<&OwnPane>,
  flight: &InFlight,
  following: &mut Following,
  came: Came,
) {
  keep_left(ground, flight, place, own, following).await;
  // Before the hand back, which rests an account at its limit by the windows kept.
  following.readings.look(ground).await;
  hand_back(ground, place, flight, came, true).await;
}

// A job's send ending with shells of its round still running keeps them, before anything ends its program, as
// the door's does (docs/run-groups.md, 「A job's background work kept past its end」). A place on a node runs
// them out of reach.
pub(super) async fn keep_left(
  ground: &Ground,
  flight: &InFlight,
  place: &Place,
  own: Option<&OwnPane>,
  following: &mut Following,
) {
  let Some(job) = flight.job else { return };
  let in_place = || {
    place.program_alive().filter(|_| place.node().is_none()).map(|running| Program {
      pid: running.pid,
      birth: running.birth,
    })
  };
  let Some(program) = own.and_then(|own| own.program.clone()).or_else(in_place) else {
    return;
  };
  let execution = match own {
    Some(own) => own.execution.clone(),
    None => {
      let rows = open_rows(ground, &flight.run).await;

      rows.first().map_or_else(|| flight.run.clone(), |row| row.id().to_owned())
    }
  };
  let cwd = own
    .and_then(|own| own.cwd.clone())
    .or_else(|| place.program().map(|program| program.command.cwd.to_string_lossy().into_owned()))
    .unwrap_or_default();
  if following.tail.is_none() {
    return;
  }

  following.look();

  let round = following.send_lines();
  let leaving = Leaving {
    job,
    run: &flight.run,
    execution: &execution,
    cwd: &cwd,
  };

  keep_shells(&ground.roots.data, leaving, &program, round).await;
}

// Whether a picked-up send read off its place's hooks has answered: a send of its round wrote its end after an
// answer, or the hooks have closed its run, which they do once the round is over, ahead of the transcript's last
// lines.
pub(super) fn answered_on_hooks(place: &Place, flight: &InFlight, round: Option<&HookedRound>) -> bool {
  match round {
    Some(round) => round.read.answered,
    None => read_run(&place.path)
      .is_some_and(|run| run.name.as_deref() == Some(flight.run.as_str()) && run.ended_at.is_some()),
  }
}

// What the program a picked-up send stands on is doing, as herdr reads its pane once a look; none where no
// herdr or pane answers. Its words and its rest rule both read this one look.
pub(super) async fn program_look(
  herdr: Option<&Herdr>,
  place: &Place,
  pane: Option<&OwnPane>,
) -> Option<crate::door::looks::Look> {
  let (Some(herdr), Some(target)) = (herdr, target_of(place, pane)) else {
    return None;
  };

  let one_look = crate::door::looks::GoneConfirm {
    looks: 1,
    ..Default::default()
  };

  Some(crate::door::looks::status_of(herdr, &target, one_look).await)
}

// The pane words for a picked-up send are typed into: its own pane, else the pane of its place's program.
pub(super) fn target_of(place: &Place, pane: Option<&OwnPane>) -> Option<String> {
  pane
    .and_then(|pane| pane.pane.clone())
    .or_else(|| place.running().and_then(|running| running.pane_id))
}

// The words offered to a picked-up send typed into its program wherever a word goes in — at work or at rest —
// one offer a look, each answered with what became of it.
// An offer this look cannot put in is answered by it, so the speaker waits a look and not the send's end. An
// offer is typed as its speaker composed it, a room's lines among them; only the door's own words are worded for
// the send's line.
#[allow(clippy::too_many_arguments)]
pub(super) async fn took_words(
  herdr: Option<&Herdr>,
  provider: &str,
  on_chat: bool,
  place: &Place,
  pane: Option<&OwnPane>,
  listening: &aside::Listening,
  looked: Option<&crate::door::looks::Look>,
  round: Option<&HookedRound>,
  following: &mut Following,
) -> bool {
  let (Some(herdr), Some(target), Some(looked)) = (herdr, target_of(place, pane), looked) else {
    return false;
  };
  if !crate::door::resident::takes_word(looked.is("working"), looked.at_rest()) {
    listening.answer_standing(crate::door::resident::standing_outcome(looked.is("blocked")));

    return false;
  }

  let Some(offered) = listening.take() else { return false };

  // Only an open run of this send is marked: the place can stand on another's.
  if round.is_some() {
    push_run(&place.path, true);
  }

  // The program can read the words and call a tool of the send at once, so the numbers are noted first.
  let _ = note_pushed(&place.path, listening.run(), &offered.answers);

  let record = round
    .and_then(|round| round.transcript.as_deref())
    .or_else(|| following.tail.as_ref().map(Tail::path));
  let typing = record.map(|record| listening.typing(&offered.answers, record));
  let typed = tokio::time::Instant::now();
  let outcome = match prompt_with_lead(herdr, &target, Put::Joined.lead(on_chat), &offered.words).await {
    Ok(_) => AsideOutcome::Delivered,
    Err(fault) if crate::door::looks::is_blocked(&fault) => AsideOutcome::Waiting,
    Err(_) => AsideOutcome::Refused,
  };

  if let Some(typing) = typing {
    listening.typed(typing, outcome == AsideOutcome::Delivered);
  }

  if let Some(round) = round {
    if matches!(outcome, AsideOutcome::Delivered) {
      // The keys have only now gone, so the mark's freshness runs from here.
      push_run(&place.path, true);

      let pace = if offered.now { RESIDENT_RUN.word_look_ms } else { RESIDENT_RUN.poll_ms };
      let held = written_down(following, round, Duration::from_millis(pace)).await;

      if offered.now && notices_of(place) == Notices::Apart {
        let timing = WordTiming::new(listening.run(), offered.at, typed);

        press_on(herdr, &target, provider, following, held, round, timing).await;
      }
    }

    push_run(&place.path, false);
  }

  let delivered = outcome == AsideOutcome::Delivered;

  listening.said(offered, outcome);

  delivered
}

// Waits, within the submit pace, until the round's transcript holds a word pushed after the lines it was read
// with, so the program's end hook finds either the push's mark or the word. Answers how many lines the reader held
// before the word, where it reads that transcript.
async fn written_down(following: &mut Following, round: &HookedRound, pace: Duration) -> Option<usize> {
  let transcript = round.transcript.as_ref()?;
  let held = following
    .tail
    .as_ref()
    .filter(|tail| tail.path() == transcript)
    .map(|tail| tail.lines().len());
  let by = tokio::time::Instant::now() + Duration::from_millis(RESIDENT_RUN.submit_ms);
  let mut written = || match held {
    Some(from) => {
      following.look();
      following.tail.as_ref().is_some_and(|tail| word_written_down(tail.lines(), from))
    }
    None => transcript_since(transcript, round.started_at)
      .is_some_and(|lines| word_written_down(&lines, round.read.lines)),
  };

  while !written() && tokio::time::Instant::now() < by {
    tokio::time::sleep(pace).await;
  }

  held
}

// As the door does for a send it watches: the keys that have a queued word read go only into a program herdr
// reads working.
async fn press_on(
  herdr: &herdr::Herdr,
  target: &str,
  provider: &str,
  following: &mut Following,
  held: Option<usize>,
  round: &HookedRound,
  mut timing: WordTiming,
) {
  let Some(transcript) = &round.transcript else { return };
  let read = match held {
    Some(_) => None,
    None => transcript_since(transcript, round.started_at),
  };
  let (at, lines) = match (held, &read, &following.tail) {
    (Some(at), _, Some(tail)) => (at, tail.lines()),
    (None, Some(lines), _) => (round.read.lines, lines.as_slice()),
    _ => return,
  };
  let keys = send_now_keys(provider);

  if word_written_down(lines, at) {
    timing.seen(at);
  }

  if !keys.is_empty()
    && sends_owed(lines.get(at..).unwrap_or_default(), Notices::Apart).queued > 0
    && status_of(herdr, target, GoneConfirm::default()).await.is("working")
    && let Err(fault) = send_keys(herdr, target, &keys).await
  {
    println!("the keys to read a word at once did not go: {fault}");
  }

  match read {
    Some(lines) => {
      timing.taken(&lines);
    }
    None => {
      following.timed.push(timing);
      following.look();
    }
  }
}

/// The program whose process tree a picked-up send's calls are read in: the pane's own program where the
/// send went out in a pane of its own, the place's standing program otherwise.
pub(super) fn tool_program(place: &Place, pane: Option<&OwnPane>) -> Option<i32> {
  pane
    .and_then(|pane| pane.program.as_ref())
    .map(|program| program.pid)
    .or_else(|| place.program_alive().map(|running| running.pid))
}

/// A picked-up send's calls watched once, its lines kept as a live send's are: the unit's log and the run's
/// log. `records` is the send program's transcript as it stands, and `asks` the job's, through which a call
/// due for its stall is asked whether it waits on the job's own question.
#[allow(clippy::too_many_arguments)]
pub async fn watch_tools(
  ground: &Ground,
  flight: &InFlight,
  records: &[Value],
  program: Option<i32>,
  watch: &mut ToolWatch,
  asks: Option<&mut CallAsks>,
  log: &mut RunLog,
  now: i64,
) -> Vec<String> {
  let Some(program) = program else { return vec![] };
  let mut question = PickedUpQuestion {
    asks,
    db: &ground.db,
  };
  let notes = watch.look(&flight.run, records, 0, program, now, &mut question).await;

  // A send waiting on shell commands alone asks nothing of the model, on a picked-up send as on a live one
  // (docs/role-agents.md, 「When an agent is busy」).
  crate::run_waits::read_calls(&flight.run, records, 0);

  keep_notes(ground, &notes, log).await
}

/// A stop on a picked-up send: a call that is making no progress is cut so the stop's words can be read at
/// the next boundary.
pub async fn cut_tools(
  ground: &Ground,
  flight: &InFlight,
  records: &[Value],
  program: Option<i32>,
  watch: &mut ToolWatch,
  log: &mut RunLog,
  now: i64,
) -> Vec<String> {
  let Some(program) = program else { return vec![] };
  let notes = watch.cut_for_stop(&flight.run, records, 0, program, now).await;

  keep_notes(ground, &notes, log).await
}

// What a picked-up round's resting commands are answered and told through: the job's asks, the
// log the clock's lines go to, and where words are put when a cut ends a
// command.
pub(super) struct RestTold<'a> {
  pub(super) herdr: Option<&'a Herdr>,
  pub(super) asks: Option<&'a mut CallAsks>,
  pub(super) log: &'a mut RunLog,
  pub(super) target: Option<&'a str>,
  pub(super) provider: &'a str,
  pub(super) records: &'a [Value],
}

// The commands a picked-up round rests on read once, and what came of it carried out as a live round's are
// (docs/agent-control.md, 「A command the round rests on is held to the same clock」). Nothing here ends a
// command but a cut on its ask; the words it gives go into the resting program where its provider takes words
// mid-send, and stand in the log wherever they cannot go.
pub(super) async fn rest_tools(
  ground: &Ground,
  flight: &InFlight,
  program: i32,
  shells: &[RestCall],
  resting: &mut RestClock,
  told: &mut RestTold<'_>,
  now: i64,
) {
  let said = resting.look(&flight.run, program, shells, false, now).await;

  keep_notes(ground, &said, told.log).await;

  while let Some(silent) = resting.take_silent() {
    let verdict = match told.asks.as_deref_mut() {
      Some(asks) => asks.hear(&ground.db, &ground.events, &silent).await,
      None => CallVerdict::NotAsked,
    };
    let answered = resting.answer(&flight.run, &silent.id, verdict, now).await;

    keep_notes(ground, &answered.lines, told.log).await;

    if let Some(words) = answered.words {
      let line = format!("{}: its background command was cut on its ask", flight.run);

      println!("{line}");
      told.log.write(&ground.db, Line::note(&line)).await;

      if takes_words_mid_send(told.provider)
        && let (Some(herdr), Some(target)) = (told.herdr, told.target)
      {
        let _ =
          prompt_with_lead(herdr, target, Put::Notice.lead(flight.on_chat()), &flight.wrapped(&words))
            .await;
      }
    }
  }

  for ended in resting.take_closed_asks() {
    if let Some(asks) = told.asks.as_deref_mut() {
      asks.ended(&ground.db, &ground.events, Some(&ended)).await;
    }
  }

  while let Some(change) = resting.take_stall() {
    job_listener::tell(ground, flight.job, Moment::Stall(change)).await;
  }

  rest_finished(ground, told.herdr, flight, resting, told.log, told.target, told.provider).await;

  let going = resting.standing(shells);

  if !flight.on_chat()
    && takes_words_mid_send(told.provider)
    && let (Some(herdr), Some(target)) = (told.herdr, told.target)
    && let Some(words) = resting.keep_warm(told.provider, &going, told.records, now)
  {
    let line =
      format!("{}: its cache is about to cool while it rests, so a line was put into it", flight.run);

    println!("{line}");
    told.log.write(&ground.db, Line::note(&line)).await;

    let _ = prompt_with_lead(herdr, target, Put::Notice.lead(false), words).await;
  }

  while let Some(one) = resting.take_failing() {
    let counts = one.log.counts.unwrap_or_default();
    let words = fill_marks(
      &TOOL_CLOCK.round.failing_words,
      &[
        ("command", &crate::text::one_line(&one.command)),
        ("minutes", &one.minutes.max(1).to_string()),
        ("failed", &counts.failed.to_string()),
        ("passed", &counts.passed.to_string()),
        ("log", &one.log.path),
      ],
    );

    job_listener::tell(ground, flight.job, Moment::RunFailing(one)).await;

    let line = format!("{}: its background run was told as failing", flight.run);

    println!("{line}");
    told.log.write(&ground.db, Line::note(&line)).await;

    if takes_words_mid_send(told.provider)
      && let (Some(herdr), Some(target)) = (told.herdr, told.target)
    {
      let _ =
        prompt_with_lead(herdr, target, Put::Notice.lead(flight.on_chat()), &flight.wrapped(&words)).await;
    }
  }
}

// The commands the round rested on that came to their end, kept with the job's checks; the send is told where one
// failed again over checkouts nobody changed.
pub(super) async fn rest_finished(
  ground: &Ground,
  herdr: Option<&Herdr>,
  flight: &InFlight,
  resting: &mut RestClock,
  log: &mut RunLog,
  target: Option<&str>,
  provider: &str,
) {
  while let Some(done) = resting.take_finished() {
    if let Some(looping) = job_listener::tell(ground, flight.job, Moment::RunFinished(done)).await {
      told_looping(ground, herdr, flight, log, provider, target, &looping).await;
    }
  }
}

// A job marked for a check it runs again over checkouts nobody changed: the log keeps the line and the send is told
// the same facts where its provider takes words mid-send.
pub(super) async fn told_looping(
  ground: &Ground,
  herdr: Option<&Herdr>,
  flight: &InFlight,
  log: &mut RunLog,
  provider: &str,
  target: Option<&str>,
  looping: &Marked,
) {
  let line = format!("{}: {}", flight.run, looping.note);

  println!("{line}");
  log.write(&ground.db, Line::note(&line)).await;

  if takes_words_mid_send(provider)
    && let (Some(herdr), Some(target)) = (herdr, target)
  {
    let _ =
      prompt_with_lead(herdr, target, Put::Notice.lead(flight.on_chat()), &flight.wrapped(&looping.words))
        .await;
  }
}

// The clock's notes kept as a live send's are: each sentence in the unit's log, and each note with its fields
// in the run's log. Answers the sentences.
pub(super) async fn keep_notes(ground: &Ground, notes: &[ClockNote], log: &mut RunLog) -> Vec<String> {
  let mut sentences = vec![];

  for note in notes {
    let sentence = note.sentence();

    println!("{sentence}");
    log.write(&ground.db, Line::clock(note)).await;
    sentences.push(sentence);
  }

  sentences
}

/// A picked-up send past its bound, with why it is cut; none for one within it, and none for one that has
/// answered, since the bound holds a send only until its answer, as the door's does. A job's send is held to the
/// job's own bound and its job marked stopped with the reason, so the send's end reads it and the job ends
/// stopped with its item's lease given back. A send no job holds is held to the bound of an adopted send, since
/// its caller went away with the process before (docs/sessions.md, 「A restart hands the session over」).
pub async fn over_bound(ground: &Ground, flight: &InFlight, answered: bool, now: i64) -> Option<String> {
  if answered {
    return None;
  }

  let Some(job) = flight.job else {
    // A handoff send is waited on as long as its note is, since its room's sends wait behind it.
    let minutes = match flight.handoff {
      Some(_) => HANDOFF.wait_seconds / 60,
      None => RESIDENT_RUN.adopted_bound_minutes,
    }
    .max(1);

    if now.saturating_sub(flight.started_at) < minutes_ms(minutes) {
      return None;
    }

    let why = fill_marks(&RESIDENT_RUN.adopted_cut, &[("minutes", &minutes.to_string())]);

    println!("{}: {why}", flight.run);

    return Some(why);
  };
  let bound_ms = minutes_ms(TOOL_CLOCK.send.bound_minutes);

  if now.saturating_sub(flight.started_at) < bound_ms {
    return None;
  }

  let minutes = (bound_ms / 60_000).max(1);
  let why = fill_marks(&TOOL_CLOCK.send.cut, &[("minutes", &minutes.to_string())]);

  if let Err(refused) = crate::queue::stops::mark_job_stopped(&ground.db, job, &why).await {
    eprintln!(
      "{}: job {job} was not marked stopped at its send's bound: {}",
      flight.run, refused.detail
    );
  }

  println!(
    "{}: the send passed its {minutes}-minute bound, so job {job} is marked stopped and the send is cut",
    flight.run
  );

  Some(why)
}
