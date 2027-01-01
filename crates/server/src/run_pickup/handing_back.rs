//! A run's end handed back: its rows closed, its spend told and the dead reaped.

use super::*;
use crate::supervisor_run::handoff::Why;
use crate::supervisor_run::prompt_change;

// A number of minutes in milliseconds, held at the largest a moment holds.
pub(super) fn minutes_ms(minutes: u64) -> i64 {
  i64::try_from(minutes).unwrap_or(i64::MAX / 60_000).saturating_mul(60_000)
}

// A picked-up send ended by the surface's own interrupt: the keys its provider cuts a send with, typed into
// the pane its execution row names.
pub(super) async fn surface_interrupt(
  ground: &Ground,
  herdr: Option<&Herdr>,
  run: &str,
  pane: Option<&OwnPane>,
) {
  let Some(herdr) = herdr else { return };
  let Some(keys) = harness_providers::provider("claude-code")
    .and_then(|provider| provider.declared().resident.as_ref())
    .map(|resident| resident.interrupt.clone())
  else {
    return;
  };
  let target = match pane.and_then(|pane| pane.pane.clone()) {
    Some(pane) => Some(pane),
    None => open_rows(ground, run)
      .await
      .into_iter()
      .next()
      .and_then(|row| row.text("paneId").map(str::to_owned)),
  };
  let Some(target) = target else { return };

  let _ = herdr.call("pane.send_keys", json!({ "pane_id": target, "keys": keys }), None).await;
}

// A kept send cut short: its surface's interrupt typed into the pane of each open row it put in, at once;
// a role's send in a pane of its own is told the stop words, as the door tells a run that is no chat round.
pub(super) async fn interrupt(ground: &Ground, herdr: Option<&Herdr>, run: &str, pane: Option<&OwnPane>) {
  let Some(herdr) = herdr else { return };

  if let Some(pane) = pane.and_then(|pane| pane.pane.as_deref()) {
    let words = &policy::run_stop::RUN_STOP.instruction;
    let _ = prompt_with_lead(herdr, pane, Put::Joined.lead(false), words).await;

    return;
  }

  for row in open_rows(ground, run).await {
    let directory = ground.roots.data.join("executions").join(row.id());
    let body = Value::Object(row.body);

    Stops::interrupt_resident(&ground.db, herdr, &body, &directory, true).await;
  }
}

/// The open execution rows a send put in under a run left behind, kept as this process's own while it waits on
/// them, so no pass of the executions reads their collector as gone.
pub async fn own_rows(ground: &Ground, run: &str) {
  for row in open_rows(ground, run).await {
    publish_envelope(&ground.roots.data, row.id(), None);
  }
}

/// The open execution rows a send put in under a run left behind, closed on how the send came out.
pub async fn close_rows(ground: &Ground, run: &str, answered: bool) {
  for mut row in open_rows(ground, run).await {
    let state = if answered { "exited" } else { "cancelled" };

    publish_envelope(&ground.roots.data, row.id(), Some(state));
    row.set("state", json!(state));
    row.set("endedAt", json!(now_ms()));
    row.set("reconciliationEvidence", json!("picked up again after agency restarted"));

    if let Err(why) = row.save(&ground.db).await {
      eprintln!("{run}: the execution row was not closed: {}", why.detail);
    }
  }
}

// The open execution rows a send's program put in under its run: a dsh pane's send names its run on its
// row, and a Claude Code pane's is named by the send's liveness row, which names the run and its execution.
pub(super) async fn open_rows(ground: &Ground, run: &str) -> Vec<Row> {
  all(
    &ground.db,
    r#"SELECT "body" FROM "agent_executions"
       WHERE ("body"::jsonb)->>'endedAt' IS NULL
         AND (("body"::jsonb)->'inboxSend'->>'name' = $1
              OR "id" IN (SELECT "execution" FROM "run_liveness" WHERE "run" = $1))"#,
    vec![run.into()],
  )
  .await
  .unwrap_or_default()
  .iter()
  .filter_map(|row| row.try_get::<String>("", "body").ok())
  .filter_map(|body| serde_json::from_str::<Map<String, Value>>(&body).ok())
  .map(|body| Row { body })
  .collect()
}

// How many of a send's record lines its run log already holds: each progress and answer line is filed once,
// as the line it is, by whichever process read it.
pub(super) async fn filed(ground: &Ground, flight: &InFlight) -> usize {
  one(
    &ground.db,
    r#"SELECT COUNT(*) AS "filed" FROM "agent_log"
       WHERE "agent" = $1 AND "run" = $2 AND "kind" IN ('progress', 'answer')"#,
    vec![flight.agent.clone().into(), flight.run.clone().into()],
  )
  .await
  .ok()
  .flatten()
  .and_then(|row| row.try_get::<i64>("", "filed").ok())
  .unwrap_or(0)
  .max(0) as usize
}

// The send's end published as its session's change, and its output marked ended.
fn tell_end(ground: &Ground, flight: &InFlight, end: &SendEnd) {
  ground.events.publish(SessionChanged {
    session: flight.session.clone(),
    run: flight.run.clone(),
    at: now_ms(),
    waiting: None,
    end: Some(end.clone()),
  });
  ground.outputs.ended(&SessionId(flight.session.clone()), &flight.run);
}

// A supervisor's send picked up is refused by its model's side as one followed to its end is.
fn end_refused(end: &mut SendEnd, flight: &InFlight) {
  use agent_session::Scope;

  if flight.job.is_some() {
    return;
  }

  let (_, scope) = crate::herdr_backend::scope_of(&SessionId(flight.session.clone()));

  if matches!(scope, Scope::Room(_) | Scope::OwnRoom(_) | Scope::LiveTalk(_) | Scope::Agent) {
    crate::road::end_closed(end, &flight.run);
  }
}

// What the send's own program left says of the session it worked in, the road it went out on and the effort it
// answered at, read while its execution row still stands open — off its pane of its own, or off the row of the
// standing program that carried it: a job's review goes on in that session (docs/sessions.md, 「A restart hands
// the session over」).
async fn worked_of(
  db: &sea_orm::DatabaseConnection,
  flight: &InFlight,
  rows: &[Row],
) -> Option<crate::job_listener::Resumed> {
  flight.job?;

  match own_pane(db, &flight.run).await {
    Ok(Some(pane)) => Some(resumed_from(&pane)),
    Ok(None) => resident_worked(rows),
    Err(why) => {
      eprintln!(
        "send {}: its pane could not be read, so no session is kept for its job: {why}",
        flight.run
      );
      None
    }
  }
}

// What the send's span of the record holds that its run log does not have yet.
async fn feed_rest(
  ground: &Ground,
  flight: &InFlight,
  (written, records): (&[String], &[Value]),
  source: &str,
  log: &mut RunLog,
) {
  let Some(span) = span_named(records, &flight.run) else { return };
  let skip = filed(ground, flight).await;
  let mut seen = 0;
  let rest: Vec<String> = written[span.clone()]
    .iter()
    .zip(&records[span])
    .filter(|(_, record)| {
      let filed = matches!(record.get("kind").and_then(Value::as_str), Some("progress" | "answer"));

      if filed {
        seen += 1;
      }

      filed && seen > skip
    })
    .map(|(line, _)| line.clone())
    .collect();

  log.feed(&ground.db, &rest, source).await;
}

// The run log's closing words for how the send came out.
fn said_of(came: &Came) -> String {
  match came {
    Came::Answered(_) => SUPERVISOR_RUNNER.log.answered.clone(),
    Came::Failed(why) | Came::Lost(why) | Came::Stalled(why) => why.clone(),
    Came::Errored { error, .. } => error.clone(),
    Came::Stopped => "the send was stopped from outside".to_owned(),
  }
}

// The end the send's consumer is handed, with what it spent.
async fn end_of(
  ground: &Ground,
  place: &Place,
  (flight, source, rows): (&InFlight, &str, &[Row]),
  came: &Came,
) -> (SendEnd, Option<crate::run_ledger::Spent>) {
  match came {
    Came::Answered(reply) => (
      SendEnd {
        compacted: reply.compacted,
        ..SendEnd::answered_of(&flight.run, reply.text.clone(), reply.answers.clone())
      },
      spent_of(&reply.spend),
    ),
    Came::Failed(why) => (SendEnd::failed(&flight.run, why.clone(), None), None),
    Came::Lost(why) => (lost_end(&flight.run, why), None),
    Came::Stalled(why) => (
      SendEnd {
        ending: Some("stalled".to_owned()),
        ..SendEnd::failed(&flight.run, why.clone(), None)
      },
      None,
    ),
    Came::Errored { error, kind } => {
      let mut failed = crate::job_run::claude::failure::of_errored(error, kind.as_deref(), &flight.run);

      rest_met_limit(ground, place, flight, source, rows, &mut failed).await;

      (
        SendEnd {
          failure: Some(crate::job_run::claude::send::failure_of(&failed)),
          engine_error: Some(EngineError { kind: kind.clone() }),
          ending: Some("errored".to_owned()),
          ..SendEnd::failed(&flight.run, error.clone(), None)
        },
        None,
      )
    }
    Came::Stopped => (
      SendEnd {
        failure: Some(Failure::Stopped),
        ..SendEnd::of(&flight.run, Outcome::Stopped)
      },
      None,
    ),
  }
}

// A chat send's road told, its spend with it, and its run in the ledger closed.
async fn close_chat_send(
  ground: &Ground,
  flight: &InFlight,
  source: &str,
  came: &Came,
  end: &SendEnd,
  spent: Option<crate::run_ledger::Spent>,
) {
  // A send no program's record names walked no road anybody could read.
  if let Some(chat_id) = flight.chat_id.filter(|_| !source.is_empty()) {
    let reply = match came {
      Came::Answered(reply) => Some(reply.as_ref()),
      Came::Failed(_) | Came::Lost(_) | Came::Stalled(_) | Came::Errored { .. } | Came::Stopped => None,
    };

    ground.events.publish(road_walked(chat_id, flight, source, reply));
  }

  if let Came::Answered(reply) = came {
    spend_told(ground, flight, reply).await;
  }

  close_session_run(ground, flight.ledger, end, spent, None).await;
}

/// A kept send's end handed back through the path a live send's end takes: what of its record its run log
/// lacks filed there with the end, its execution row and its place's run closed, its road and spend
/// published for a chat send, its run in the ledger closed where it is no job's, its end published as `session.changed` under its
/// run, a job ended with it, and the send no longer kept.
pub async fn hand_back(ground: &Ground, place: &Place, flight: &InFlight, came: Came, noted: bool) {
  let db = &ground.db;

  crate::run_waits::released(&flight.run);
  let (written, records) = record_of(&place.path);
  let rows = open_rows(ground, &flight.run).await;
  let worked = worked_of(db, flight, &rows).await;
  let source = rows
    .first()
    .and_then(|row| row.text("provider").map(str::to_owned))
    .or_else(|| span_named(&records, &flight.run).and_then(|span| provider_named(&records[span])))
    .unwrap_or_default();
  let mut log = RunLog::new(Target {
    agent: flight.agent.clone(),
    kind: AgentKind::of_job_or(flight.job, AgentKind::Unnamed),
    run: flight.run.clone(),
    chat_id: flight.chat_id,
    job_id: flight.job,
  });

  feed_rest(ground, flight, (&written, &records), &source, &mut log).await;

  let answered = matches!(came, Came::Answered(_));

  if !noted {
    log.write(db, Line::note(NOTED)).await;
  }

  if let Some(why) = flight.handoff {
    return hand_back_note(ground, place, flight, why, &came, &mut log).await;
  }

  log
    .write(
      db,
      Line {
        kind: "end",
        text: said_of(&came),
        state: Some(if answered { "succeeded" } else { "failed" }),
        ..Line::default()
      },
    )
    .await;

  close_rows(ground, &flight.run, answered).await;
  close_place_run(place, flight);
  crate::herdr_backend::forget_carried(ground, &SessionId(flight.session.clone()));
  crate::herdr_backend::forget_picked_up(ground, &SessionId(flight.session.clone()), &flight.run);

  let (mut end, spent) = end_of(ground, place, (flight, &source, &rows), &came).await;
  end_refused(&mut end, flight);

  if flight.job.is_none() {
    close_chat_send(ground, flight, &source, &came, &end, spent).await;
  }

  if end.ending.is_none() {
    end.ending = Some(crate::herdr_backend::ending_of(&end).to_owned());
  }

  tell_end(ground, flight, &end);

  // Kept under the caller's key before the send is let go of, so a repeat of its send is answered with it.
  if let Some(key) = &flight.key {
    ground.send_keys.ended(db, &flight.session, key, &end).await;
  }

  if let Some(job) = flight.job {
    // The session the program worked in is kept for the review's next send before the end is written, however
    // that end came: an earlier send's session never stands in its place.
    let ended = Moment::PickedUpEnded {
      worked,
      prefix: end.prefix.clone(),
      end: Box::new(end),
    };

    job_listener::tell(ground, Some(job), ended).await;
  }

  forget(db, &flight.run, "its end was handed back").await;
}

// The place's run closed where it is this send's: a send that waited on another in the same place ends without
// closing the other's.
fn close_place_run(place: &Place, flight: &InFlight) {
  if run_of(place, flight).is_some() {
    let _ = end_run(&place.path, now_ms());
  }
}

// A picked-up handoff send ends as its live one does: its note taken in, and no send's end told to anyone.
async fn hand_back_note(
  ground: &Ground,
  place: &Place,
  flight: &InFlight,
  why: Why,
  came: &Came,
  log: &mut RunLog,
) {
  if let Came::Answered(reply) = came {
    spend_told(ground, flight, reply).await;
  }

  close_rows(ground, &flight.run, matches!(came, Came::Answered(_))).await;
  // The place records a run once its program is handed it.
  let reached = run_of(place, flight).is_some();

  close_place_run(place, flight);
  crate::supervisor_run::handoff::taken_up(ground, flight, why, came, reached, log).await;
  forget(&ground.db, &flight.run, "its handoff came to an end").await;
}

// A limit a picked-up send ended on rests its login as one the account walk passes over does: the login its
// place's latest reading names, for the model its execution row went out on. The failure names the login only
// once the rest is written.
async fn rest_met_limit(
  ground: &Ground,
  place: &Place,
  flight: &InFlight,
  provider: &str,
  rows: &[Row],
  failed: &mut claude::failure::Failure,
) {
  if !matches!(failed, claude::failure::Failure::Limit { .. })
    || !harness_providers::provider(provider).is_some_and(|provider| provider.holds_logins())
  {
    return;
  }

  // Only a place that carries this send's run holds the readings of this send's program.
  if run_of(place, flight).is_none() {
    return;
  }

  let Some(model) = rows.iter().find_map(|row| row.text("model")).filter(|model| !model.is_empty()) else {
    return;
  };
  let login = read_status(&place.path, flight.started_at)
    .into_iter()
    .rev()
    .find_map(|record| record.login);
  let Some(login) = login else { return };
  let accounts = match claude_accounts::accounts(&ground.db).await {
    Ok(accounts) => accounts,
    Err(why) => {
      eprintln!("{}: the accounts were not read, so no login is rested: {}", flight.run, why.error);
      return;
    }
  };
  let Some(account) = account_of_login(&accounts, &login, &ground.roots.data)
    .and_then(|id| accounts.iter().find(|account| account.id == id))
  else {
    return;
  };
  let mut rested = failed.clone();
  let walking = Walking {
    ground,
    model,
    accounts: &[],
  };

  match rest_limit(&walking, account, &mut rested).await {
    Ok(()) => *failed = rested,
    Err(why) => eprintln!("{}: the login {} was not rested: {}", flight.run, account.id, why.message()),
  }
}

/// A send whose program died with its run still open: closed with the moment and the reason, as the
/// program's own end would close it, so the room's send is free and the words it did not answer wait for
/// the next send. A pane that is still standing but whose send's collector is gone is left alone. Each send
/// is read in the place its program carries it in, and only where that place's run is the send's: the run
/// of another send, an earlier one in the agent's own place among them, says nothing of this one. A send
/// this process still carries is its own end's to close, and is left to it.
pub async fn reap_dead(ground: &Ground) -> usize {
  let mut closed = 0;

  for flight in in_flight(&ground.db).await.unwrap_or_default() {
    if carried_here(&flight.run) {
      continue;
    }

    let place = Place::of(&ground.roots.data, &place_name_of(&ground.roots.data, &flight));
    let Some(run) = crate::door::place_run::read_run(&place.path)
      .filter(|run| run.name.as_deref() == Some(flight.run.as_str()))
    else {
      continue;
    };

    if run.ended_at.is_some() {
      forget(&ground.db, &flight.run, "its place's run has ended").await;
      continue;
    }

    let rows = open_rows(ground, &flight.run).await;
    let dead = rows.iter().any(|row| crate::queue::reconcile::resident_gone(&row.body));

    if !dead {
      continue;
    }

    let (pid, birth) = rows
      .iter()
      .find_map(|row| {
        let resident = row.body.get("resident")?;
        Some((
          resident.get("pid").and_then(Value::as_i64),
          resident.get("birth").and_then(Value::as_str).map(str::to_owned),
        ))
      })
      .unwrap_or((None, None));
    let reason = format!(
      "The send died silent: run {} in room {:?} on pid {:?} birth {:?} had no end.",
      flight.run, flight.chat_id, pid, birth
    );

    crate::door::place_run::end_run(&place.path, now_ms()).ok();
    hand_back(ground, &place, &flight, Came::Failed(reason), false).await;
    closed += 1;
  }

  closed
}

// The road a picked-up chat send walked, from its start to now.
fn road_walked(chat_id: i64, flight: &InFlight, provider: &str, reply: Option<&Reply>) -> RoadWalked {
  let spend = reply.map_or(&[][..], |reply| reply.spend.as_slice());
  let sum = |pick: fn(&crate::door::record::ModelSpend) -> Option<i64>| {
    spend.iter().map(pick).fold(None, crate::run_ledger::added)
  };

  RoadWalked {
    stage: "chat".to_owned(),
    chat_id,
    run: flight.run.clone(),
    provider: reply.map_or_else(|| provider.to_owned(), |reply| reply.mode.clone()),
    model: reply.and_then(|reply| reply.model.clone()).unwrap_or_default(),
    outcome: if reply.is_some() { "answered" } else { "error" },
    ms: now_ms() - flight.started_at,
    input_tokens: sum(|one| one.input_tokens),
    output_tokens: sum(|one| one.output_tokens),
    cache_read_tokens: sum(|one| one.cache_read_tokens),
    cache_write_tokens: sum(|one| one.cache_write_tokens),
    context_ratio: reply.and_then(|reply| reply.context_ratio),
  }
}

// The answer of a picked-up send noted on the row its session is kept on: a live talk's own, else the
// supervisor's. A live talk's session is kept from here, the send that opened it having never kept it.
async fn note_carried(ground: &Ground, flight: &InFlight, reply: &Reply) -> Result<(), Refusal> {
  let (model, effort) = (reply.model.as_deref(), reply.effort.as_deref());
  let (agent, scope) = crate::herdr_backend::scope_of(&SessionId(flight.session.clone()));
  let live = match &scope {
    agent_session::Scope::LiveTalk(room) => room.parse().ok(),
    _ => None,
  };
  let Some(chat_id) = live else {
    if reply.compacted
      && let Some(session) = &reply.session_id
    {
      told_again(ground, &agent, &scope, session).await?;
    }

    return note_answer(&ground.db, &flight.agent, &reply.mode, model, effort).await;
  };
  let lane = Lane::Live {
    agent: &agent,
    chat_id,
  };

  lane.note_answer(&ground.db, &reply.mode, model, effort).await?;

  if let Some(session) = &reply.session_id {
    lane.keep(&ground.db, Some((session, chat_id))).await?;
  }

  Ok(())
}

// A picked-up send that compacted its session folded away what the session was told of a moved prompt.
async fn told_again(
  ground: &Ground,
  agent: &str,
  scope: &agent_session::Scope,
  harness: &str,
) -> Result<(), Refusal> {
  let db = &ground.db;
  let room = match scope {
    agent_session::Scope::Agent => {
      return prompt_change::compacted(db, Lane::Main(agent), harness).await.map(drop);
    }
    agent_session::Scope::Room(room) | agent_session::Scope::OwnRoom(room) => room,
    _ => return Ok(()),
  };
  let Ok(chat_id) = room.parse() else { return Ok(()) };

  // The room's session stands on its own row or on the room's, by its supervisor's scope.
  if prompt_change::compacted(db, Lane::Own { agent, chat_id }, harness).await? {
    crate::supervisor_run::sessions::unmark_system(db, agent, chat_id).await?;
  }

  Ok(())
}

// What a picked-up chat send spent, written and published as a live send's is.
async fn spend_told(ground: &Ground, flight: &InFlight, reply: &Reply) {
  if let Err(why) = note_carried(ground, flight, reply).await {
    eprintln!("{}: its last answer was not written: {}", flight.agent, why.detail);
  }

  if let Some(session) = &reply.session_id
    && let Err(why) = crate::supervisor_run::sessions::touch_answered(&ground.db, session).await
  {
    eprintln!("{}: when its session answered was not written: {}", flight.agent, why.detail);
  }

  let account = slot_account(&reply.mode, reply.account.as_deref());

  if let Some(spent) =
    UsageSpent::of(&flight.agent, Some(&flight.run), now_ms() / 1000, &reply.spend, |_| account.clone())
  {
    ground.events.publish(spent);
  }
}

// The failed end of a send nothing is left of to wait on.
pub(super) fn lost_end(run: &str, why: &str) -> SendEnd {
  SendEnd {
    ending: Some("program-lost".to_owned()),
    ..SendEnd::failed(run, why.to_owned(), None)
  }
}
