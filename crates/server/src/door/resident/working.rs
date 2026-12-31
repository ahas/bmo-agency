//! A pane opened and a send watched in it to its end.

use super::*;
use crate::door::cache_rewrite;

// A program gone before it stands leaves no screen to read; the paths its command names that stand nowhere,
// its folder among them, are said with it, so such an ending names a missing file where one is its cause.
async fn gone_unready<W: Watch>(door: &mut Door<'_, W>, screen: String) -> Ending {
  let missing = missing_paths(&door.send.command, &door.send.cwd);
  let why = if missing.is_empty() {
    DOOR_WORDS.screens.vanished.clone()
  } else {
    fill_marks(&DOOR_WORDS.screens.vanished_missing, &[("paths", &missing.join(", "))])
  };
  let screen = door.kept_screen(&why, screen).await;

  Ending::Vanished {
    screen,
    unready: true,
  }
}

// The workspace made and the run laid out alone in its tab, so no shell is left standing beside it to keep
// the workspace up after the run; a workspace that ends up with nothing running in it, and a pane that
// cannot be named, are closed rather than left behind with nobody to close them.
pub(super) async fn open_pane(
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

// The line a send's first answer leaves where its request wrote much of the session's cache again; whether
// that answer has come.
async fn tell_rewrite<W: Watch>(door: &mut Door<'_, W>, from: usize) -> bool {
  let send = door.send;
  let path = door.tail.path().to_path_buf();
  let Some(found) = cache_rewrite::judge(door.lines(), from, &path, &send.provider) else {
    return false;
  };

  if let Some(rewrite) = found {
    let line = rewrite.line(&send.session, &send.name);

    println!("agency: {line}");
    door.watch.note(&line).await;
  }

  true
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

// A send that stood still for its span, interrupted and ended as stalled.
async fn stalled_over<W: Watch>(
  door: &mut Door<'_, W>,
  pane: &str,
  why: String,
  ending: &mut End,
) -> Ending {
  let said = format!("{}: {why}", door.send.name);

  println!("{said}");
  door.watch.note(&said).await;
  door.interrupt(pane, &door.send.interrupt).await;
  *ending = End::Cancelled;

  let shown = door.screen(pane).await;
  let screen = door.kept_screen(&said, shown).await;

  if door.notices == Notices::Apart {
    door.end_background().await;
  }

  Ending::Stalled { screen, why }
}

// Whether a send stands still past its span at this look, `working` where its program works, waits on its own
// background work, or could not be looked at.
fn stands_still(
  standstill: &mut Option<Standstill>,
  clock: &crate::door::stall::StallClock,
  tools: Option<&crate::door::tool_clock::Watch>,
  resting: Option<&RestClock>,
  records: &[Value],
  now: &Look,
) -> Option<String> {
  let working = matches!(now, Look::Silent(_)) || now.is("working") || background_going(records);
  let moved_at = tools
    .and_then(crate::door::tool_clock::Watch::moved_at)
    .max(resting.and_then(RestClock::moved_at));

  standstill.as_mut()?.ended(clock, moved_at, now_ms(), working)
}

// Whether a send has finished its answer: its prompt taken, an answer with a send's end after it, and nothing of
// its round still going or still to come. A prompt put behind the program's own work is asked about only once
// the record shows it taken.
fn answer_finished(
  records: &[Value],
  from: usize,
  answer_from: usize,
  behind: bool,
  notices: Notices,
) -> bool {
  (behind || prompted_since(records, from))
    && answer_written(records, answer_from)
    && read_round(records.get(from..).unwrap_or_default(), notices).state == RoundState::Ended
}

// The end of a send stopped once its answer was read from `at`: that answer with no price, or stopped where
// nothing was written there, its handoff then coming from the run log.
async fn answered_at_stop<W: Watch>(
  door: &mut Door<'_, W>,
  pane: &str,
  records: &[Value],
  read: &SendRead,
  at: usize,
  ending: &mut End,
) -> Ending {
  let round = read_round(records.get(at..).unwrap_or_default(), door.notices);

  if round.text.is_empty() {
    return stopped_after_end(door, pane, ending).await;
  }

  let mut reply = read.reply(&door.send.session, read.spend.clone());

  reply.text = round.text;
  reply.answers = round.answers;
  door.close(ending.word()).await;

  Ending::Answered {
    reply: Box::new(reply),
    records: records.len(),
  }
}

// Whether a send whose closing line never came has its answer all the same: no call of it is open, nothing of
// it still goes, and its model's last line is words alone.
fn answer_in_hand(records: &[Value], from: usize) -> bool {
  let lines = records.get(from..).unwrap_or_default();
  let words =
    last_said(lines)
      .and_then(|line| line["message"]["content"].as_array())
      .is_some_and(|blocks| {
        blocks.iter().any(|block| block["type"] == "text")
          && blocks.iter().all(|block| block["type"] != "tool_use")
      });

  words && crate::door::tool_clock::tool_uses(records, from).is_empty() && !background_going(lines)
}

// Whether that answer's turn is closed too, as a send still watched at work needs it: words written before a
// call read the same until the call's line comes.
fn answer_closed(records: &[Value], from: usize) -> bool {
  answer_in_hand(records, from)
    && last_said(&records[from..]).is_some_and(|line| line["message"]["stop_reason"] == "end_turn")
}

fn last_said(lines: &[Value]) -> Option<&Value> {
  lines
    .iter()
    .rev()
    .find(|line| line["type"] == "assistant" && line["isSidechain"] != true)
}

// The record and the processes of its open calls read for the stall clock, in a wait that holds no call to the
// call clock.
fn read_progress<W: Watch>(
  door: &mut Door<'_, W>,
  tools: &mut Option<crate::door::tool_clock::Watch>,
  from: usize,
) {
  let program = door.program.as_ref().map(|program| program.pid);

  if let Some(watching) = tools.as_mut() {
    watching.subagent_records(door.tail.path(), now_ms());
    watching.read(door.lines(), from, program, now_ms());
  }
}

// The line a resident program's send is typed behind, none where the send has no lead.
fn typed_lead(send: &ResidentRun, prompted_at: i64) -> String {
  if send.lead.is_empty() {
    String::new()
  } else {
    format!("{} {}", run_header(&send.name, &send.title, prompted_at), send.lead)
  }
}

pub(super) async fn watch_run<W: Watch>(
  door: &mut Door<'_, W>,
  pane: &str,
  opened_from: usize,
  attempted: &mut bool,
  ending: &mut End,
) -> Result<Ending, String> {
  let send = door.send;
  let timings = send.timings.clone();
  let every = timings.poll;
  let mut confirming = Spaced::new(timings.settle);
  // The clock the caller keeps on the send: the run's own, else the bound its caller sets. A job's send
  // carries the bound that cuts it and releases its item; every other send's clock only asks.
  let clock = send.clock.or_else(|| door.watch.send_clock());
  let tool_policy = door.watch.tool_clock();
  let stop_bound_ms = tool_policy.as_ref().map(|clock| clock.stop_bound_ms);
  let in_process_grace_ms = tool_policy.as_ref().map_or(i64::MAX, |clock| clock.in_process_grace_ms);
  let stall_clock = door.watch.stall_clock();
  // Followed through every wait of a send its caller ends for standing still.
  let mut standstill = door.watch.ends_stalled().then(Standstill::default);
  // The alike-call run the job's last send left, so a loop counted over one send is not begun again.
  let carried = door.watch.carried_calls().await;
  // The same numbers, kept for the commands the round may come to rest on after this send's own calls are all
  // answered (docs/agent-control.md, 「A command the round rests on is held to the same clock」).
  let rest_clock = tool_policy.clone();
  let mut tools = tool_policy.map(|clock| {
    crate::door::tool_clock::Watch::stalling(
      clock,
      crate::door::stall::Progress::carried(stall_clock.clone(), carried),
    )
  });
  // Where this send's own lines begin in the record, read again as the prompt goes in: a program
  // started again for this send writes lines of its own on the way up.
  let mut from = opened_from;
  let mut prompted_at;
  // Words offered to the run from outside it, taken while its send works, where its provider takes them.
  let listening = takes_words_mid_send(&send.provider).then(|| aside::listen(&send.name));

  let mut typed = send.prompt.clone();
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

      return Ok(gone_unready(door, screen).await);
    }

    behind = ready.is("working");

    if !behind && !ready.at_rest() {
      // A question nobody is coming to answer, or no state at all: a wedge, given its one reset. The
      // folder-trust question in a run that trusts its folder is nobody's to answer: the trust is
      // written again and the program stood up again, and where even that leaves it standing the send
      // names it. A plugin offer or a question about the key the run is handed its answers did not clear, or how its session is resumed, is
      // nobody's either: a wedge like any other.
      let untrusted = send.trusts_folder && ready.is("blocked") && folder_trust_keys(&screen).is_some();
      let offered = ready.is("blocked")
        && (plugin_offer_keys(&screen).is_some()
          || resume_keys(&screen).is_some()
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

        match door.stand_again(pane, why).await {
          Restood::Stood => continue,
          Restood::Left => {}
          Restood::Overdue(why) => {
            *ending = End::Cancelled;

            return Ok(door.take_cut(pane, why).await);
          }
          Restood::Gone => {
            *ending = End::Cancelled;

            return Ok(gone_unready(door, screen).await);
          }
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

    door.gather(listening.as_ref(), &mut typed);

    let sent = if send.prompt.starts_with('/') {
      prompt(door.herdr, pane, &typed).await
    } else if door.standing.is_some() {
      // A resident program's send is typed behind the line naming the run. A chat round's lead is nothing and
      // so is its head: the lines it pastes are all it is handed.
      let lead = typed_lead(send, prompted_at);

      if behind {
        door.type_behind(pane, from, &lead, &typed).await
      } else {
        door.put_words(pane, from, from, &lead, &typed).await
      }
    } else {
      // A pane of the send's own runs nothing else, so its first line needs no name of the run.
      prompt_with_lead(door.herdr, pane, &send.lead, &typed).await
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

        match door.stand_again(pane, &DOOR_WORDS.notes.not_taken).await {
          Restood::Stood => continue,
          Restood::Left => {}
          Restood::Overdue(why) => {
            *ending = End::Cancelled;

            return Ok(door.take_cut(pane, why).await);
          }
          Restood::Gone => {
            *ending = End::Cancelled;

            return Ok(gone_unready(door, screen).await);
          }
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

    if door.unread_refusal(pane).await.is_none() {
      door.watch.note(&DOOR_WORDS.notes.enter_pressed).await;
      let _ = send_keys(door.herdr, pane, &["enter"]).await;
    }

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
  let mut in_process_cut: Option<crate::door::tool_clock::InProcessCut> = None;
  // How many compaction boundaries of the record have been answered with words.
  let mut compact_said = 0usize;
  let mut silent_since: Option<i64> = None;
  // The answers typed to a plugin offer while the send is watched.
  let mut offers = OwnAnswers::new(timings.redraw);

  // Where the answer a stopped send hands back is read from: the record's length at the moment a stop's words
  // woke a resting program for a send of their own, never an answer written before them, or the send's own
  // beginning where it had finished its answer before a stop that cuts it.
  let mut stop_from: Option<usize> = None;

  // Whether the send's first answer was judged for a cache rewrite, from where the pane opened: a program coming
  // up can answer a notice left to it before the prompt goes in.
  let mut rewrite_judged = false;

  loop {
    rewrite_judged = rewrite_judged || tell_rewrite(door, opened_from).await;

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
          let said = match door.type_notice(pane, Put::Notice.lead(send.on_chat()), &words).await {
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
          let said = match door
            .type_notice(pane, Put::Notice.lead(send.on_chat()), &send.wrapped(&cut.words))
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
          let said =
            match door.type_notice(pane, Put::Notice.lead(send.on_chat()), &send.wrapped(&words)).await {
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
            true => match door.type_notice(pane, Put::Notice.lead(send.on_chat()), &looping.words).await {
              Ok(_) => format!("{}: {}, its words put into the send", send.name, looping.note),
              Err(fault) => format!(
                "{}: the words on its looping check did not go in: {}: {}",
                send.name, fault.code, fault.message
              ),
            },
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
          let words = policy::fill_marks(&TOOL_CLOCK.stall.repeat_words, &[("count", &count.to_string())]);
          let said = match door
            .type_notice(pane, Put::Notice.lead(send.on_chat()), &send.wrapped(&words))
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

      // A send that had finished its answer before a stop that cuts it keeps that answer: nothing is left to cut.
      let notices = door.notices;

      if door.watch.cuts_on_stop()
        && !command
        && queued.is_none()
        && answer_finished(door.lines(), from, answer_from, behind, notices)
      {
        if door.notices == Notices::Apart {
          door.end_background().await;
        }

        *ending = End::Cancelled;
        stop_from = Some(own_from);
        break;
      }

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

          let _ = door
            .type_notice(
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
    // silence lasts; by itself it ends nothing.
    if let Look::Silent(cause) = &now {
      if silent_since.is_none() {
        door
          .watch
          .note(&fill_marks(&DOOR_WORDS.notes.herdr_silent, &[("cause", &cause.to_string())]))
          .await;
        silent_since = Some(now_ms());
      }

      // A herdr that stays silent keeps no send that stands still for ever.
      if standstill.is_some() {
        read_progress(door, &mut tools, from);

        let records = door.lines().get(from..).unwrap_or_default();

        if let Some(why) = stands_still(&mut standstill, &stall_clock, tools.as_ref(), None, records, &now)
        {
          if closed || answer_closed(door.lines(), answer_from) {
            break;
          }

          return Ok(stalled_over(door, pane, why, ending).await);
        }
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
    let confirms = confirming.due(std::time::Instant::now());

    if confirms && let Some(lost) = door.judge.look(&peer, closed, &now, &signals) {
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

    if standstill.is_some() {
      // A program no process is named for is read off its record alone.
      if door.program.is_none() {
        read_progress(door, &mut tools, from);
      }

      let records = door.lines().get(from..).unwrap_or_default();

      if let Some(why) = stands_still(&mut standstill, &stall_clock, tools.as_ref(), None, records, &now) {
        // A send whose turn closed keeps its answer, whatever herdr reads its pane as.
        if closed || answer_closed(door.lines(), answer_from) {
          break;
        }

        return Ok(stalled_over(door, pane, why, ending).await);
      }
    }

    if let Some(typed) = queued {
      let records = door.lines();
      let waiting = sends_owed(records.get(typed..).unwrap_or_default(), Notices::Apart).queued > 0;
      let at_rest = now.at_rest() && !waiting;

      // A prompt gone from the queue of a resting program without being taken is never answered.
      if confirms && at_rest && rested_at == Some(records.len()) {
        own_from = records.len();
        answer_from = own_from;
        door.pushing(false);
        break;
      }

      if confirms || !at_rest {
        rested_at = at_rest.then_some(records.len());
      }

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
        if confirms {
          if rested_at == Some(records.len()) {
            break;
          }

          rested_at = Some(records.len());
        }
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
      let told = door.type_notice(pane, Put::Joined.lead(send.on_chat()), &send.wrapped(&owed)).await;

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

      if confirming.due(std::time::Instant::now())
        && let Some(lost) = door.judge.look(&peer, false, &now, &signals)
      {
        lost_after_rest = Some((lost, now.word().to_owned()));
        break;
      }

      if standstill.is_some() {
        read_progress(door, &mut tools, from);

        let records = door.lines().get(from..).unwrap_or_default();

        if let Some(why) = stands_still(&mut standstill, &stall_clock, tools.as_ref(), None, records, &now)
        {
          // An answer already written is never thrown away with its missing closing line.
          if answer_in_hand(door.lines(), answer_from) {
            break;
          }

          return Ok(stalled_over(door, pane, why, ending).await);
        }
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

  // The lines written since the last look read the record are progress too: a stall told is withdrawn on them.
  read_progress(door, &mut tools, from);

  while let Some(change) = tools.as_mut().and_then(crate::door::tool_clock::Watch::take_stall) {
    door.watch.stalled(&change).await;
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
  if round_waited(door.standing.is_some(), door.notices, door.lines().get(from..).unwrap_or_default())
    && answered_since(door.lines(), own_from)
  {
    let mut rest = RoundRest::default();
    let apart = every.max(timings.settle);
    let wake_after = Some(wake_looks(apart));
    let kill_after = kill_looks(apart);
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
        rest_look(door, &send.name, program, &shells, true, resting).await;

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

      if standstill.is_some() {
        read_progress(door, &mut tools, from);

        let records = door.lines().get(from..).unwrap_or_default();

        if let Some(why) =
          stands_still(&mut standstill, &stall_clock, tools.as_ref(), resting.as_ref(), records, &now)
        {
          // A round with nothing of it still going has its answer; one still owing work has only an interim.
          if (at_end && !going && !coming) || answer_in_hand(door.lines(), answer_from) {
            break;
          }

          return Ok(stalled_over(door, pane, why, ending).await);
        }
      }

      // A subagent or workflow the round launched writes into a record of its own while it goes, and a shell it
      // left running in the background writes nothing at all, so the program's resting over an unchanged record
      // says nothing of either: its notice is still to come and wakes the program in this round. A notice that
      // never goes into a send at all is not waited out for ever: the program is woken with agency's own words
      // and told of, and a session that stays silent after them is ended.
      let look = RoundLook {
        lines: count,
        at_rest: now.at_rest(),
        at_end,
        failure_reported: door.failure_since(failed_from).is_some(),
        work_going: going,
        send_coming: coming,
        wake_after,
        kill_after,
        unwritten_after: None,
      };
      let step = match confirming.due(std::time::Instant::now()) {
        true => rest.step(look),
        false => RestStep::Waiting,
      };

      match step {
        RestStep::Waiting => {}
        RestStep::Over => {
          door.watch.note(&rest_end_line(&owed, ended)).await;
          break;
        }
        RestStep::Wake => {
          let woke = wake_line(&owed, ended);
          let wake = door.send.wrapped(&TOOL_CLOCK.round.wake_words);
          let went_in = match door.push_word(pane, from, Put::Joined, &wake, None, None).await {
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
  if !rewrite_judged {
    tell_rewrite(door, opened_from).await;
  }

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

  // A stopped send's answer is handed over at once: the price a send's end is followed by is not waited on,
  // since a handoff is worth more than the line that prices the send (docs/sessions.md, 「The handoff a job's
  // session leaves」). The send's row still closes as the stop.
  if let Some(at) = stop_from {
    if door.standing.is_none() {
      let _ = door.herdr.call("pane.close", json!({ "pane_id": pane }), None).await;
    }

    return Ok(answered_at_stop(door, pane, &records, &read, at, ending).await);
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

    let bound = door.ground.status_after().min(Duration::from_millis(RESIDENT_RUN.apart_reading_ms));

    super::await_token_reading(door, prompted_at, from, bound).await;

    let _ = door.herdr.call("pane.close", json!({ "pane_id": pane }), None).await;

    let Some(spend) = door.account_line(pane, records.len()).await else {
      if door.watch.cuts_on_stop() && answer_finished(&records, from, answer_from, behind, door.notices) {
        *ending = End::Cancelled;

        return Ok(answered_at_stop(door, pane, &records, &read, own_from, ending).await);
      }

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
  // A stop that came while the reading was waited on ends the send as a stop, unless it cuts the send and the
  // answer was finished, which is handed back without its price.
  let Some(around) = around else {
    if door.watch.cuts_on_stop() && answer_finished(&records, from, answer_from, behind, door.notices) {
      *ending = End::Cancelled;

      return Ok(answered_at_stop(door, pane, &records, &read, own_from, ending).await);
    }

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
