//! Runs found at a start and attached to, or let go.

use super::*;

/// Every send the process before this one left in flight, read at start from the place its program carries
/// it in: handed back where it ended, attached to where it goes on, the lease bound to its run then standing
/// as seen and its open execution rows kept as this process's own, ended as lost where nothing names it or
/// its program never took it, the pane of its own closed then. A job's lost send is let go, and its job is
/// launched again from the words it keeps.
pub async fn at_start(ground: &Arc<Ground>) -> Result<usize, Refusal> {
  let sends = in_flight(&ground.db).await?;
  let count = sends.len();

  for flight in sends {
    let name = place_name_of(&ground.roots.data, &flight);
    let place = Place::of(&ground.roots.data, &name);
    let herdr = ground.herdr_at(&place);
    let herdr = herdr.as_ref();

    // The send answers the output read under the run it went in with, and a repeat of its send attaches to
    // it by its caller's key, from before its end is read until that end is handed back.
    // A handoff send of agency's own is no send of the session's: its output is read by no one and it hears no
    // words.
    if flight.handoff.is_none() {
      ground.outputs.begun(&SessionId(flight.session.clone()), &flight.run);
    }

    if let Some(key) = &flight.key {
      ground.send_keys.stand(&flight.session, key);
    }

    // A send whose record cannot be read is left kept, its job's send neither lost nor launched again, its
    // output read ended since nothing here waits on it, and the reason is logged.
    let (now, pane) = match found(ground, &place, &flight).await {
      Ok(found) => found,
      Err(why) => {
        eprintln!("send {}: where it stands could not be read, so it is left unwaited: {why}", flight.run);
        unwaited(ground, &flight).await;
        continue;
      }
    };
    // The pane of its own the send went out in, closed once its end is handed back, though the send is read
    // in its place: a job's send has its hooks write into a place of its own and stands in a pane of its own.
    let own = match &pane {
      Some(pane) => Some(pane.clone()),
      None => match own_pane(&ground.db, &flight.run).await {
        Ok(own) => own,
        Err(why) => {
          eprintln!("send {}: its pane could not be read, so it is left unwaited: {why}", flight.run);
          unwaited(ground, &flight).await;
          continue;
        }
      },
    };
    // A send read going in the place its hooks write into has lost its program where the program of its pane
    // of its own no longer runs.
    let now = match now {
      Standing::Going if own.is_some() && !program_stands(&place, own.as_ref()) => Standing::Gone,
      now => now,
    };

    match now {
      Standing::Ended(came) => {
        let mut following = Following::of(ground, &flight, &place, pane.as_ref()).await;

        following.feed(ground, &flight, &place, pane.as_ref()).await;
        end_followed(ground, &place, own.as_ref(), &flight, &mut following, came).await;
        close_pane(ground, herdr, own.as_ref()).await;
      }
      // No program took a job's send, so the job is launched again from the words it keeps; the pane of its
      // own that stands on nothing is closed with its rows.
      Standing::Lost if flight.job.is_some() => {
        let why = "no program took it; its job is launched again";

        let_go(ground, herdr, &flight, own.as_ref(), None, why).await
      }
      // A job's send whose program did not outlive the restart goes out again in a new program on the session
      // that program was working in, its job launched again after the pickup.
      Standing::Gone if let Some(job) = flight.job => {
        let worked = match &own {
          Some(own) => Some(resumed_from(own)),
          None => resident_worked(&open_rows(ground, &flight.run).await),
        };

        if let Some(worked) = &worked {
          let resumes = Moment::Resumes {
            worked: worked.clone(),
            words: RESIDENT_RUN.resumed_words.clone(),
          };

          job_listener::tell(ground, Some(job), resumes).await;
        }

        let_go(
          ground,
          herdr,
          &flight,
          own.as_ref(),
          worked.map(|worked| worked.session),
          "its program did not outlive the restart; its job is resumed",
        )
        .await
      }
      Standing::Gone => {
        let mut following = Following::of(ground, &flight, &place, pane.as_ref()).await;

        following.feed(ground, &flight, &place, pane.as_ref()).await;
        following.readings.look(ground).await;
        hand_back(ground, &place, &flight, Came::Lost(GONE.to_owned()), true).await;
        close_pane(ground, herdr, own.as_ref()).await;
      }
      Standing::Lost => {
        let why = lost_why(node_waited(&ground.db, &flight.run).await.as_deref());

        hand_back(ground, &place, &flight, Came::Lost(why), false).await;
        close_pane(ground, herdr, own.as_ref()).await;
      }
      Standing::Going => {
        // The adopted send stands as seen: the lease bound to its run is given back by its end, or by its
        // program found gone, and never waits on a sight of it this process would not have.
        if let Err(why) = crate::order_run::dispatch::seen_standing(&ground.db, &flight.run).await {
          eprintln!("{}: the lease bound to the adopted send was not marked seen: {why}", flight.run);
        }

        // Its rows are this process's from now, before any pass of the executions reads their collector.
        own_rows(ground, &flight.run).await;
        carried_apart(ground, &flight, &place, own.as_ref()).await;

        // A job's send may hear no words, and only its live send knows which.
        if flight.job.is_none() && flight.handoff.is_none() {
          let session = SessionId(flight.session.clone());

          crate::herdr_backend::remember_picked_up(ground, session, flight.run.clone());
        }

        let ground = ground.clone();

        tokio::spawn(async move { attach(&ground, &name, place, pane, own, flight).await });
      }
    }
  }

  Ok(count)
}

// A kept send this process waits on no longer: its output read ended, and a repeat of a send of no job
// answered failed, so its caller goes on rather than waiting on an end nobody hands back.
async fn unwaited(ground: &Ground, flight: &InFlight) {
  ground.outputs.ended(&SessionId(flight.session.clone()), &flight.run);

  if let (None, Some(key)) = (flight.job, &flight.key) {
    let end = lost_end(&flight.run, UNREAD);

    ground.send_keys.ended(&ground.db, &flight.session, key, &end).await;
  }
}

// A job's kept send let go for its job to be launched again after the pickup: its output read ended, a send
// repeated under its key answered failed as the send's end, marked as let go, its rows and its pane of its own
// closed, and the send no longer kept, so the launches that follow the pickup take its job up.
async fn let_go(
  ground: &Ground,
  herdr: Option<&Herdr>,
  flight: &InFlight,
  own: Option<&OwnPane>,
  continues: Option<String>,
  why: &str,
) {
  ground.outputs.ended(&SessionId(flight.session.clone()), &flight.run);

  // A job's caller is the job itself, launched again from the words it keeps: here after this pickup, or by a
  // pipeline apart that reads this end.
  if let Some(key) = &flight.key {
    let end = SendEnd::failed(&flight.run, LOST.to_owned(), None);

    ground
      .send_keys
      .ended(
        &ground.db,
        &flight.session,
        key,
        &SendEnd {
          ending: Some(LET_GO.to_owned()),
          continues,
          ..end
        },
      )
      .await;
  }

  close_rows(ground, &flight.run, false).await;
  close_pane(ground, herdr, own).await;
  forget(&ground.db, &flight.run, why).await
}

/// The session a job's send a standing program carried worked in, read off that send's open row, since such a send
/// has no pane of its own: the session the row went out on, else the one the record the program writes names, on
/// the provider, model and effort the row names; none where no open row is a standing program's.
pub fn resident_worked(rows: &[Row]) -> Option<crate::job_listener::Resumed> {
  rows.iter().find_map(|row| {
    let resident = row.body.get("resident").filter(|resident| resident.is_object())?;
    let written = resident
      .get("record")
      .and_then(Value::as_str)
      .and_then(|record| Path::new(record).file_stem())
      .map(|stem| stem.to_string_lossy().into_owned());
    let session = row
      .text("sessionId")
      .map(str::to_owned)
      .filter(|session| !session.is_empty())
      .or(written)
      .filter(|session| !session.is_empty())?;

    Some(crate::job_listener::Resumed {
      provider: row.text("provider").unwrap_or_default().to_owned(),
      account: None,
      model: row.text("model").unwrap_or_default().to_owned(),
      session,
      effort: row.text("effort").map(str::to_owned),
      prefix: None,
    })
  })
}

/// The session a job's send whose program went away is resumed on: the one the transcript its program wrote
/// names, on the provider, model and effort its execution row names.
pub fn resumed_from(own: &OwnPane) -> crate::job_listener::Resumed {
  let written = own.transcript.file_stem().map(|stem| stem.to_string_lossy().into_owned());

  crate::job_listener::Resumed {
    provider: own.provider.clone(),
    account: None,
    model: own.model.clone(),
    session: written.filter(|stem| !stem.is_empty()).unwrap_or_else(|| own.session.clone()),
    effort: own.effort.clone(),
    prefix: None,
  }
}

// Where a kept send stands as the pickup reads it: in its place's record, else in a pane of its own, which a
// send no place names may have gone out in.
async fn found(
  ground: &Ground,
  place: &Place,
  flight: &InFlight,
) -> Result<(Standing, Option<OwnPane>), String> {
  let now = standing(place, flight);

  // A job's send still in its place's inbox, with no program recorded there and no pane of its own, was never taken:
  // the process that would have started its program is gone, so it is lost and its job is launched again, rather
  // than kept for a program nobody starts (docs/sessions.md, 「A restart hands the session over」).
  if now == Standing::Going
    && flight.job.is_some()
    && place.running().is_none()
    && waiting_in_inbox(&place.path, &flight.run)
    && own_pane(&ground.db, &flight.run).await?.is_none()
  {
    return Ok((Standing::Lost, None));
  }

  if now != Standing::Lost {
    return Ok((now, None));
  }

  Ok(match own_pane(&ground.db, &flight.run).await? {
    Some(pane) => (standing_in_pane(&pane), Some(pane)),
    None => (Standing::Lost, None),
  })
}

/// The sends this process carries that a restart would cut (docs/sessions.md, 「A restart hands the session
/// over」, what the deployment's quiet counts): each no job's, and one no program's record names yet, so the
/// pickup at the next start, reading as it does here, would find nothing to attach to. A job's send is left
/// out, since the lease pass takes its item again; a send waiting for its node's link, which the next start ends; a send this process does not carry, which the reap or the
/// next start ends; and a send of a supervisor removed, which ends with it.
pub async fn unresumable(ground: &Ground) -> Result<Vec<InFlight>, Refusal> {
  let mut cut = vec![];

  for flight in in_flight(&ground.db).await? {
    if flight.job.is_some() || !carried_here(&flight.run) || !agent_stands(ground, &flight).await {
      continue;
    }

    let place = Place::of(&ground.roots.data, &place_name_of(&ground.roots.data, &flight));

    // A send waiting for its node's link has started nothing, and the next server ends it with why
    // (docs/sessions.md, 「A restart hands the session over」), so the deployment waits on none.
    if found(ground, &place, &flight).await.map_err(Refusal::failed)?.0 == Standing::Lost
      && node_waited(&ground.db, &flight.run).await.is_none()
    {
      cut.push(flight);
    }
  }

  Ok(cut)
}

// Whether the agent a kept send is carried for still stands: a thrown-away session's send stands with its
// session, any other with the row of its agent's kind, so the sends of a supervisor removed are no work a restart would cut
// (docs/supervisors.md, 「Adding and removing a supervisor」). A row that cannot be read counts the send.
async fn agent_stands(ground: &Ground, flight: &InFlight) -> bool {
  if crate::herdr_backend::is_apart(&SessionId(flight.session.clone())) {
    return true;
  }

  // A checkout's session is scoped to the worker; every other a session keeps is a supervisor's.
  let row = match crate::herdr_backend::scope_of(&SessionId(flight.session.clone())).1 {
    agent_session::Scope::Worker => {
      crate::places::AgentRow::checkout_named(&ground.db, &flight.agent).await
    }
    _ => crate::places::AgentRow::supervisor_named(&ground.db, &flight.agent).await,
  };

  row.map_or(true, |row| row.is_some())
}

// A send the program goes on with, waited on with its place's program held, so no send of this process
// goes into it meanwhile, and handed back once the record says it ended; a program gone is a send gone. A
// cancellation of its run cuts it short with its surface's interrupt, as the door carrying a live send
// does: a job's send is handed back at once, with the answer it had finished or stopped, and its place and pane
// ended with it, while a send of no job is waited on and the record's end handed back as any other. A thrown-away session's place it was
// carried in is ended once the end is handed back, its session ending with its send, and the pane of the
// send's own, `own`, is closed, as the door closes it with its run, whether the send was read in it (`pane`) or
// in its place.
async fn attach(
  ground: &Ground,
  name: &str,
  place: Place,
  pane: Option<OwnPane>,
  own: Option<OwnPane>,
  flight: InFlight,
) {
  // Resolved while the place still says which machine it stands on.
  let herdr = ground.herdr_at(&place);

  {
    let _held = hold(agent_lock_path(&ground.roots.data, name)).await;

    waited(ground, &place, pane.as_ref(), own.as_ref(), &flight, flight.clock()).await;
  }

  close_pane(ground, herdr.as_ref(), own.as_ref()).await;

  if crate::apart_places::is_apart_place(&ground.roots.data, name) {
    crate::apart_places::end(ground, name).await;
  }

  crate::apart_places::end_run_places(ground, &flight.run, name).await;
}

// A pane of the send's own closed once its end is handed back.
async fn close_pane(ground: &Ground, herdr: Option<&Herdr>, pane: Option<&OwnPane>) {
  if let (Some(herdr), Some(pane)) = (herdr, pane.and_then(|pane| pane.pane.as_deref())) {
    let _ = herdr.call("pane.close", json!({ "pane_id": pane }), None).await;
  }

  // Whatever the adopted run started ends with it (docs/run-groups.md).
  if let Some(own) = pane
    && let Some(line) = crate::run_groups::end_of_run(&ground.roots.data, &own.execution).await
  {
    println!("{line}");
  }
}

/// Whether a picked-up send is ended for standing still, as its live send was: a role session's send no job
/// holds (docs/agent-control.md, 「A send no job holds that stands still is ended」).
pub fn ends_stalled(flight: &InFlight) -> bool {
  flight.job.is_none() && crate::herdr_backend::is_apart(&SessionId(flight.session.clone()))
}

/// Whether a picked-up send's tool calls are held to the call clock, as its live send's were: a job's send,
/// a role session's and a supervisor's are, and a conversation a caller opened is not
/// (docs/agent-control.md, 「A run's tool calls are held to a clock」).
pub fn holds_call_clock(flight: &InFlight) -> bool {
  let session = agent_session::SessionId(flight.session.clone());

  flight.job.is_some() || !crate::herdr_backend::is_conversation(&session)
}
