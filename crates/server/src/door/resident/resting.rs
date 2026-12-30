//! A run resting on its background work, watched, woken and stopped.

use super::*;

// The commands of the round's own that still go, as its record names them: each shell it left running in the
// program's background, with the command it runs and the moment the call moved it there.
pub(super) fn rest_shells(round: &[Value]) -> Vec<RestCall> {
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
pub(super) async fn rest_finished<W: Watch>(
  door: &mut Door<'_, W>,
  pane: &str,
  name: &str,
  from: usize,
  resting: &mut RestClock,
) {
  while let Some(done) = resting.take_finished() {
    if let Some(looping) = door.watch.run_finished(&done).await {
      let said = match door
        .push_word(pane, from, Put::Notice, &door.send.wrapped(&looping.words), None, None)
        .await
      {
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
pub(super) async fn rest_look<W: Watch>(
  door: &mut Door<'_, W>,
  name: &str,
  program: i32,
  calls: &[RestCall],
  blocked: bool,
  resting: &mut RestClock,
) {
  let now = now_ms();
  let record = door.tail.path().to_path_buf();

  resting.note_subagents(&record, now);

  for note in resting.look(name, program, calls, blocked, now).await {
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
pub(super) async fn rest_watch<W: Watch>(
  door: &mut Door<'_, W>,
  pane: &str,
  name: &str,
  from: usize,
  program: i32,
  calls: &[RestCall],
  resting: &mut RestClock,
) {
  rest_look(door, name, program, calls, false, resting).await;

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
      let said = match door.push_word(pane, from, Put::Notice, &door.send.wrapped(&words), None, None).await
      {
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

  let going = resting.standing(calls);

  if !door.send.on_chat()
    && let Some(words) = resting.keep_warm(&door.send.provider, &going, door.lines(), now_ms())
  {
    let said = match door.push_word(pane, from, Put::Notice, words, None, None).await {
      Ok(_) => {
        format!("{name}: its cache is about to cool while it rests, so a line was put into the program")
      }
      Err(fault) => {
        format!("{name}: the line keeping its cache did not go in: {}: {}", fault.code, fault.message)
      }
    };

    println!("{said}");
    door.watch.note(&said).await;
  }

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
    let said = match door.push_word(pane, from, Put::Notice, &door.send.wrapped(&words), None, None).await {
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
pub(super) async fn stop_while_resting<W: Watch>(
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
      let went_in = match door.push_word(pane, from, Put::Joined, &stop, None, None).await {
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
// price after its end was waited on, and its caller asked for the send to be over, a send with no finished answer
// for a stop that cuts it to hand back (docs/agent-control.md,
// 「Telling that a send's program is gone」). The program is at rest or gone, so nothing is cut.
pub(super) async fn stopped_after_end<W: Watch>(
  door: &mut Door<'_, W>,
  pane: &str,
  ending: &mut End,
) -> Ending {
  *ending = End::Cancelled;

  let shown = door.screen(pane).await;
  let screen = door.kept_screen(&DOOR_WORDS.screens.stopped, shown).await;

  Ending::Stopped { screen }
}
