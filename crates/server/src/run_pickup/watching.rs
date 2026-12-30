//! A followed run watched to its end: its words, tools, rest and bounds.

use super::*;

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

  followed(ground, place, pane, own.or(pane), flight, clock, asks.as_mut()).await;

  if let Some(asks) = asks.as_mut() {
    asks.ended(&ground.db, &ground.events, None).await;
  }

  job_listener::tell(ground, flight.job, Moment::Ended).await;
}

#[allow(clippy::too_many_arguments)]
async fn followed(
  ground: &Ground,
  place: &Place,
  pane: Option<&OwnPane>,
  own: Option<&OwnPane>,
  flight: &InFlight,
  clock: ToolClock,
  mut asks: Option<&mut CallAsks>,
) {
  let every = Duration::from_millis(RESIDENT_RUN.inbox_poll_ms);
  let herdr = ground.herdr_at(place);
  let herdr = herdr.as_ref();
  let mut unseen = 0u32;
  let mut cut = false;
  let mut stop_seen_at: Option<i64> = None;
  let clocked = holds_call_clock(flight);
  let stop_bound_ms = clocked.then_some(clock.stop_bound_ms);
  let grace_ms = clock.in_process_grace_ms;
  let grace_cut = clock.in_process_grace_cut.clone();
  let mut in_process_cut: Option<InProcessCut> = None;
  // A job whose loop reached the stop count: the job and how many alike calls it made.
  let mut looped: Option<(i64, usize)> = None;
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
  let progress =
    crate::door::stall::Progress::taken_up_carried(crate::door::stall::StallClock::policy(), carried);
  let mut tools = clocked.then(|| ToolWatch::stalling(clock.clone(), progress));
  // The same clock, kept for the commands this round may come to rest on once the send's own calls are all
  // answered (docs/agent-control.md, 「A command the round rests on is held to the same clock」).
  let mut resting = clocked.then(|| RestClock::taken_up(clock, crate::door::stall::StallClock::policy()));
  let stall_clock = crate::door::stall::StallClock::policy();
  let mut standstill = ends_stalled(flight).then(Standstill::default);
  // Since when the calls a send had in hand as it was taken up are counted: a quiet command shows it works only
  // once its processes have been sampled, so none of them is judged by a record line written before that.
  let mut in_hand_since: Option<i64> = None;
  // The rest rule a send read off its place's hooks is ended by where their stop left its run open.
  let mut rest = RoundRest::default();
  // Whether the last look found the program resting on work of its own, which the resting clock then judges.
  let mut rests = false;
  let mut following = Following::of(ground, flight, place, pane).await;
  let provider = pane
    .map(|pane| pane.provider.as_str())
    .filter(|provider| !provider.is_empty())
    .unwrap_or(CLAUDE_CODE);
  // Words offered to the run while it goes, as the live door listens for them (docs/sessions.md, 「A restart
  // hands the session over」): every offer it did not take is answered refused as the send's end lets it go.
  let listening = takes_words_mid_send(provider).then(|| aside::listen(&flight.run));

  own_rows(ground, &flight.run).await;

  loop {
    let now = now_ms();

    following.readings.look_if_due(ground).await;

    if pane.is_none() {
      following.follow_hooks(ground, flight, place).await;
    }

    let standing = match pane {
      Some(pane) => following.standing_in(pane),
      None => following.standing_in_place(place, flight),
    };

    match standing {
      Standing::Ended(came) => {
        following.feed(ground, flight, place, pane).await;

        return end_followed(ground, place, own, flight, &mut following, came).await;
      }
      Standing::Lost => {
        following.feed(ground, flight, place, pane).await;

        return end_followed(ground, place, own, flight, &mut following, Came::Lost(LOST.to_owned())).await;
      }
      Standing::Gone => {
        following.feed(ground, flight, place, pane).await;

        return end_followed(ground, place, own, flight, &mut following, Came::Lost(GONE.to_owned())).await;
      }
      Standing::Going => {}
    }

    following.feed(ground, flight, place, pane).await;

    if (!rests || standstill.is_some())
      && let (Some(watch), Some(tail)) = (tools.as_mut(), following.tail.as_ref())
    {
      watch.subagent_records(tail.path(), now);
    }

    following.look();

    // The calls are read off the send's own lines, since the reader keeps a place for every line before them.
    let records = following.tail.as_ref().and_then(|tail| tail.lines().get(following.begins..));
    let program = tool_program(place, own);

    if let (Some(watch), Some(records)) = (tools.as_mut(), records) {
      watch_tools(ground, flight, records, program, watch, asks.as_deref_mut(), &mut following.log, now)
        .await;
    }

    // A call with no process of its own is cut by words put into the working send, as the door cuts one:
    // the program ends the waiting call on them and hands the model a failed result. A program that does
    // not take them is ended at the cut's grace.
    let target = target_of(place, own);

    if let Some(watch) = tools.as_mut() {
      while let Some(cut) = watch.take_in_process_cut() {
        let said = format!("{}: the call {} was cut, its words put into the send", flight.run, cut.tool);

        println!("{said}");
        following.log.write(&ground.db, Line::note(&said)).await;

        if takes_words_mid_send(provider) {
          if let (Some(herdr), Some(target)) = (herdr, target.as_deref()) {
            let _ = prompt_with_lead(
              herdr,
              target,
              Put::Notice.lead(flight.on_chat()),
              &flight.wrapped(&cut.words),
            )
            .await;
          }
        } else {
          surface_interrupt(ground, herdr, &flight.run, own).await;
        }

        if in_process_cut.is_none() {
          in_process_cut = Some(cut);
        }
      }

      if !watch.in_process_cut_still() {
        in_process_cut = None;
      }

      // A call gone silent and idle is asked about as the door asks about one, and only a cut on it stops
      // the call, with words put into the send.
      while let Some(silent) = watch.take_silent() {
        let verdict = match asks.as_deref_mut() {
          Some(asks) => asks.hear(&ground.db, &ground.events, &silent).await,
          None => CallVerdict::NotAsked,
        };
        let answered = watch.answer(&flight.run, &silent.id, verdict, now).await;

        keep_notes(ground, &answered.lines, &mut following.log).await;

        if let (Some(words), true, Some(herdr), Some(target)) =
          (answered.words, takes_words_mid_send(provider), herdr, target.as_deref())
        {
          let _ =
            prompt_with_lead(herdr, target, Put::Notice.lead(flight.on_chat()), &flight.wrapped(&words))
              .await;
        }
      }

      for ended in watch.take_closed_asks() {
        if let Some(asks) = asks.as_deref_mut() {
          asks.ended(&ground.db, &ground.events, Some(&ended)).await;
        }
      }

      // The alike-call run goes back to its job whenever a pair moved it, so a later send or a further
      // restart counts on from it.
      if let Some(run) = watch.take_call_run()
        && let Some(job) = flight.job
        && let Some(words) = run.words()
        && let Err(why) =
          settings::set(&ground.db, &crate::job_run::claude::send::job_clock_key(job), &words).await
      {
        eprintln!("{}: the job's alike-call run was not kept: {}", flight.run, why.detail);
      }

      // A run of alike tool calls is told in the send itself, where its provider takes words mid-send
      // (docs/agent-control.md, 「A call made again and again is told in the send」).
      while let Some(count) = watch.take_repeated() {
        // Past the stop count the loop the words did not break ends the job's send and stops the job.
        if count >= policy::tool_clock::TOOL_CLOCK.stall.repeat_stop
          && let Some(job) = flight.job
        {
          looped = Some((job, count));
          break;
        }

        if let (true, Some(herdr), Some(target)) =
          (takes_words_mid_send(provider), herdr, target.as_deref())
        {
          let words = fill_marks(
            if flight.on_chat() {
              &TOOL_CLOCK.chat.repeat_words
            } else {
              &TOOL_CLOCK.stall.repeat_words
            },
            &[("count", &count.to_string())],
          );
          let _ =
            prompt_with_lead(herdr, target, Put::Notice.lead(flight.on_chat()), &flight.wrapped(&words))
              .await;
          println!("{}: {count} alike tool calls in a row told in its send", flight.run);
        }
      }

      // A check that came to its end is kept with the state of the job's checkouts, and its send is told where
      // it failed again over checkouts nobody changed.
      while let Some(done) = watch.take_finished() {
        if let Some(looping) = job_listener::tell(ground, flight.job, Moment::RunFinished(done)).await {
          told_looping(ground, herdr, flight, &mut following.log, provider, target.as_deref(), &looping)
            .await;
        }
      }
    }

    if let Some((job, count)) = looped.take() {
      let why =
        fill_marks(&policy::tool_clock::TOOL_CLOCK.stall.repeat_stop_why, &[("count", &count.to_string())]);

      if let Err(refused) = crate::queue::stops::mark_job_stopped(&ground.db, job, &why).await {
        eprintln!("{}: job {job} was not marked stopped for its loop: {}", flight.run, refused.detail);
      }

      job_listener::tell(ground, Some(job), Moment::Looped).await;

      println!("{}: {}", flight.run, why);
      following.log.write(&ground.db, Line::note(&why)).await;
      let _ = settings::forget(&ground.db, &crate::job_run::claude::send::job_clock_key(job)).await;
      surface_interrupt(ground, herdr, &flight.run, own).await;
      following.feed(ground, flight, place, pane).await;

      return end_followed(ground, place, own, flight, &mut following, Came::Failed(why)).await;
    }

    if let Some(cut) = &in_process_cut
      && tools.as_ref().is_some_and(|watch| watch.in_process_cut_still())
      && now - cut.at >= grace_ms
    {
      let why = fill_marks(&grace_cut, &[("tool", &cut.tool), ("seconds", &cut.seconds.to_string())]);

      if let Some(job) = flight.job
        && let Err(refused) = crate::queue::stops::mark_job_stopped(&ground.db, job, &why).await
      {
        eprintln!(
          "{}: job {job} was not marked stopped at a cut call's grace: {}",
          flight.run, refused.detail
        );
      }

      println!("{}: {}", flight.run, why);
      following.log.write(&ground.db, Line::note(&why)).await;
      surface_interrupt(ground, herdr, &flight.run, own).await;
      following.feed(ground, flight, place, pane).await;

      return end_followed(ground, place, own, flight, &mut following, Came::Failed(why)).await;
    }

    let looked = program_look(herdr, place, own).await;
    // The round off the place's hooks is read once a look, where anything of this look reads it: the words
    // offered to the send, and on a pane not its own the commands it rests on and its rest rule.
    let round = (listening.is_some() || pane.is_none())
      .then(|| following.round_in_place(place, flight))
      .flatten();

    // The shells of a round waiting on work of its own that still goes, none where no such work goes: read off the
    // place's hooks, or off the send's own lines in a pane of its own.
    let waits_on = match pane {
      Some(_) => {
        let lines = following.send_lines();

        (notices_of(place) == Notices::Joined && background_going(lines)).then(|| shells_left(lines))
      }
      None => round
        .as_ref()
        .filter(|round| round.read.work_going)
        .map(|round| round.read.shells.clone()),
    };
    rests = waits_on.is_some() && looked.as_ref().is_some_and(|looked| looked.at_rest());

    // A job's send standing still is told to its item's orderer as a live send's is; one resting on its own work
    // is judged by the resting clock below instead. A look herdr left unanswered does not say which of the two
    // such a round stands in, so the next one is waited for.
    let unread = waits_on.is_some() && matches!(looked, Some(crate::door::looks::Look::Silent(_)));

    if !unread && let Some(watch) = tools.as_mut() {
      // A send ended for standing still keeps its own last move through its rest, which the deadline is read off.
      if rests && standstill.is_none() {
        watch.hand_to_rest(now);
      }

      while let Some(change) = watch.take_stall() {
        job_listener::tell(ground, flight.job, Moment::Stall(change)).await;
      }
    }

    // A send over on the program's own error writes no closing line and, on a full window, leaves the program at
    // its own menu, which no notice or background work gets past: it is closed and the send ends here
    // (docs/agent-control.md, 「The order for putting in one send and waiting for it to end」).
    if pane.is_none()
      && round.as_ref().is_some_and(|round| round.read.rests_on_error)
      && let Some(now) = looked.as_ref().filter(|now| now.at_rest() || now.is("blocked"))
      // A job's send being stopped is left to the stop below, which closes the menu with the same keys.
      && !(flight.job.is_some() && cancelled(&ground.db, &[flight.run.as_str()]).await.unwrap_or(false))
    {
      if now.is("blocked") {
        following.log.write(&ground.db, Line::note(&DOOR_WORDS.notes.error_menu)).await;
        surface_interrupt(ground, herdr, &flight.run, own).await;
      }

      following.feed(ground, flight, place, pane).await;

      if let Some(came) = following.came_in_place(place, flight) {
        return end_followed(ground, place, own, flight, &mut following, came).await;
      }
    }

    let answered = match pane {
      Some(_) => answer_written(following.send_lines(), 0),
      None => answered_on_hooks(place, flight, round.as_ref()),
    };

    // A send past its bound that has not answered is cut, as the door cuts a live one: a job's with its item
    // released, its stop mark written first, so the end of the send reads it and the job ends stopped.
    if standstill.is_none()
      && let Some(why) = over_bound(ground, flight, answered, now).await
    {
      // The send's program is cut short as the door cuts one past its bound, so it does not go on
      // working a job whose item and queue have been released.
      surface_interrupt(ground, herdr, &flight.run, own).await;
      following.feed(ground, flight, place, pane).await;

      return end_followed(ground, place, own, flight, &mut following, Came::Failed(why)).await;
    }

    if let Some(standstill) = standstill.as_mut() {
      let lines = following.send_lines();

      // A call on a node, or of a program not found, is read off its record alone.
      if program.is_none()
        && let Some(watch) = tools.as_mut()
      {
        watch.read(lines, 0, None, now);
      }

      let since = *in_hand_since.get_or_insert_with(|| {
        let in_hand = !tool_uses(lines, 0).is_empty() || background_going(lines);

        if in_hand { now } else { 0 }
      });
      let working =
        waits_on.is_some() || looked.as_ref().is_none_or(|now| !now.at_rest() && !now.is("blocked"));
      let moved_at = tools
        .as_ref()
        .and_then(ToolWatch::moved_at)
        .max(resting.as_ref().and_then(RestClock::moved_at))
        .map(|moved_at| moved_at.max(since));

      if let Some(why) = standstill.ended(&stall_clock, moved_at, now, working) {
        println!("{}: {why}", flight.run);
        following.log.write(&ground.db, Line::note(&why)).await;
        surface_interrupt(ground, herdr, &flight.run, own).await;
        following.feed(ground, flight, place, pane).await;

        let came = finished_answer(place, pane, flight, &mut following).unwrap_or(Came::Stalled(why));

        return end_followed(ground, place, own, flight, &mut following, came).await;
      }
    }

    // Whether a word went in on this look, after which what was read of the round is from before it.
    let handed = match &listening {
      Some(listening) => {
        let round = round.as_ref();

        took_words(
          herdr,
          provider,
          flight.on_chat(),
          place,
          own,
          listening,
          looked.as_ref(),
          round,
          &mut following,
        )
        .await
      }
      None => false,
    };

    if !cut && cancelled(&ground.db, &[flight.run.as_str()]).await.unwrap_or(false) {
      cut = true;
      stop_seen_at = Some(now);

      let records = following.tail.as_ref().and_then(|tail| tail.lines().get(following.begins..));

      if let (Some(watch), Some(records)) = (tools.as_mut(), records) {
        cut_tools(ground, flight, records, program, watch, &mut following.log, now).await;
      }

      // A job's send is cut at once with the surface's interrupt, as the door cuts it, and handed back without
      // waiting on the program's record, its place and pane ending with the hand-back: with the answer it had
      // finished where the record holds one, stopped otherwise. A kept send of no job is interrupted as its own
      // kind is and waited on.
      if flight.job.is_some() {
        surface_interrupt(ground, herdr, &flight.run, own).await;
        following.feed(ground, flight, place, pane).await;

        let came = finished_answer(place, pane, flight, &mut following).unwrap_or(Came::Stopped);

        return end_followed(ground, place, own, flight, &mut following, came).await;
      } else {
        interrupt(ground, herdr, &flight.run, own).await;
      }
    } else if let (Some(seen), Some(bound)) = (stop_seen_at, stop_bound_ms)
      && now - seen >= bound
    {
      // Past the stop's bound the surface's own interrupt ends the send, and its end is handed back as a
      // stop. A job's stop mark was already written before the cancellation.
      surface_interrupt(ground, herdr, &flight.run, own).await;
      following.feed(ground, flight, place, pane).await;

      let why =
        format!("{}: the stop was not ended within its bound, so the send is interrupted", flight.run);

      println!("{why}");

      let came = (flight.job.is_none())
        .then(|| finished_answer(place, pane, flight, &mut following))
        .flatten()
        .unwrap_or(Came::Failed(why));

      return end_followed(ground, place, own, flight, &mut following, came).await;
    }

    // What a word just put in was read before is stale.
    if handed {
      between_looks(listening.as_ref(), every).await;
      continue;
    }

    // A round resting on a command of its own holds that command to the same clock as its calls before its own
    // rest rule is read: the ask, the stall telling, and nothing cut but what a verdict cuts (docs/agent-control.md,
    // 「A command the round rests on is held to the same clock」).
    if let Some(resting) = resting.as_mut() {
      let shells: Vec<RestCall> = waits_on
        .into_iter()
        .flatten()
        .map(|shell| RestCall {
          task: shell.task,
          command: shell.command,
          description: shell.description,
          started_at: shell.at,
        })
        .collect();

      if let (true, Some(program)) = (rests, program) {
        resting.note_records(following.send_lines(), 0, now);

        if let Some(record) = following.tail.as_ref().map(Tail::path) {
          resting.note_subagents(record, now);
        }

        rest_tools(
          ground,
          flight,
          program,
          &shells,
          resting,
          &mut RestTold {
            herdr,
            asks: asks.as_deref_mut(),
            log: &mut following.log,
            target: target.as_deref(),
            provider,
            records: following
              .tail
              .as_ref()
              .and_then(|tail| tail.lines().get(following.begins..))
              .unwrap_or_default(),
          },
          now,
        )
        .await;
      } else if pane.is_some() || round.is_some() {
        // A command that ended while the program woke, or with nothing of the round going, is handed over now,
        // since no later rest may come to look.
        resting.retire(&shells, now);
        let log = &mut following.log;
        rest_finished(ground, herdr, flight, resting, log, target.as_deref(), provider).await;
      }
    }

    // A pane of its own has no round of its place for the rest rule below to end.
    if pane.is_some() {
      between_looks(listening.as_ref(), every).await;
      continue;
    }

    // A round whose count expects a send none is coming for is over on the door's rest rule: the place's run is
    // closed, and the next look reads the send's end from it. A send the record says is still coming holds that
    // rule off, up to its bound.
    if let Some(ended) = hook_round_end(
      place,
      flight,
      round.as_ref(),
      looked.is_some_and(|now| now.at_rest()),
      &mut rest,
      every,
    ) {
      let said = format!("{}: {}", flight.run, ended.line());

      println!("{said}");
      following.log.write(&ground.db, Line::note(&said)).await;

      // A session that wrote nothing to the notice put to it is ended here, and its send handed back as one
      // that did not end; its orderer is told by that end. The other is the round read as ended: the next
      // look reads the send's end from the run the hooks closed.
      if matches!(ended, HookEnd::Session(_)) {
        keep_left(ground, flight, place, own, &mut following).await;
        end_program(place).await;
        following.feed(ground, flight, place, pane).await;

        return end_followed(ground, place, own, flight, &mut following, Came::Failed(said)).await;
      }

      let _ = end_run(&place.path, now_ms());
      continue;
    }

    // The program gone is the send's end; read so on as many looks in a row as a pane gone is confirmed
    // on, so one read caught between its record's writes does not end a send that goes on.
    unseen = if program_stands(place, own) { 0 } else { unseen + 1 };

    if unseen >= RESIDENT_RUN.gone_looks {
      following.feed(ground, flight, place, pane).await;

      let came =
        finished_answer(place, pane, flight, &mut following).unwrap_or_else(|| Came::Lost(GONE.to_owned()));

      return end_followed(ground, place, own, flight, &mut following, came).await;
    }

    between_looks(listening.as_ref(), every).await;
  }
}

// The answer a send's record holds finished, which a cut or a program gone hands back in place of its failure.
// The end the send's standing reads is taken first, the program's answer written to its place among it; else one
// a send wrote its end after, with nothing of its round still going or still to come.
fn finished_answer(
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
async fn keep_left(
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
fn answered_on_hooks(place: &Place, flight: &InFlight, round: Option<&HookedRound>) -> bool {
  match round {
    Some(round) => round.read.answered,
    None => read_run(&place.path)
      .is_some_and(|run| run.name.as_deref() == Some(flight.run.as_str()) && run.ended_at.is_some()),
  }
}

// What the program a picked-up send stands on is doing, as herdr reads its pane once a look; none where no
// herdr or pane answers. Its words and its rest rule both read this one look.
async fn program_look(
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
fn target_of(place: &Place, pane: Option<&OwnPane>) -> Option<String> {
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
async fn took_words(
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
fn tool_program(place: &Place, pane: Option<&OwnPane>) -> Option<i32> {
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
struct RestTold<'a> {
  herdr: Option<&'a Herdr>,
  asks: Option<&'a mut CallAsks>,
  log: &'a mut RunLog,
  target: Option<&'a str>,
  provider: &'a str,
  records: &'a [Value],
}

// The commands a picked-up round rests on read once, and what came of it carried out as a live round's are
// (docs/agent-control.md, 「A command the round rests on is held to the same clock」). Nothing here ends a
// command but a cut on its ask; the words it gives go into the resting program where its provider takes words
// mid-send, and stand in the log wherever they cannot go.
async fn rest_tools(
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
    let lines = crate::door::resident::resting_lines(&one.log.lines);
    let words = fill_marks(
      if flight.on_chat() {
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
async fn rest_finished(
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
async fn told_looping(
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
async fn keep_notes(ground: &Ground, notes: &[ClockNote], log: &mut RunLog) -> Vec<String> {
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
    let minutes = RESIDENT_RUN.adopted_bound_minutes.max(1);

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
