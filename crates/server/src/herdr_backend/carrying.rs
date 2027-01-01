//! One send carried from its files to what is handed back.

use super::*;

// One send under way: what its dispatch and its end are both told of it.
#[derive(Clone, Copy)]
pub(super) struct SendTurn<'a> {
  pub(super) send: &'a Send,
  pub(super) agent: &'a str,
  pub(super) scope: &'a Scope,
  pub(super) run: &'a str,
  pub(super) room_id: Option<i64>,
  pub(super) ledger: Option<i64>,
  // Whether it is the handoff's own send on a session lent to it.
  pub(super) lent: bool,
  pub(super) at: i64,
}

// The room a send is of. An own room's session answers the rooms linked to it too: its send is of the room it
// is spoken in.
fn spoken_room(scope: &Scope, send: &Send) -> Option<String> {
  match scope {
    Scope::Room(room) | Scope::LiveTalk(room) => Some(room.clone()),
    Scope::OwnRoom(own) => Some(
      send
        .context
        .room
        .as_ref()
        .map_or_else(|| own.clone(), |spoken| spoken.chat_id.to_string()),
    ),
    Scope::Agent => send.context.room.as_ref().map(|room| room.chat_id.to_string()),
    Scope::Worker | Scope::Apart(_) | Scope::Conversation(_) => None,
  }
}

fn parts_fit(scope: &Scope, send: &Send, work: Option<&WorkParts>) -> Result<(), Fault> {
  // A gate's send carries the gate's ask instead of work, and goes out on the gate road.
  if matches!(scope, Scope::Apart(_)) && work.is_none() && send.context.gate.is_none() {
    return Err(fault(
      FaultKind::Refused,
      format!("{}: a thrown-away session's send names its work parts", send.session),
    ));
  }

  if matches!(scope, Scope::Conversation(_)) && send.context.work.is_some() {
    return Err(fault(
      FaultKind::Refused,
      format!("{}: a conversation's send carries no work parts", send.session),
    ));
  }

  Ok(())
}

// Ended by the stop of a slot given back, whatever its program made of it: a stop is never a failure.
fn stopped_by_cut(end: &mut SendEnd, reason: String) {
  if end.outcome != Outcome::Answered {
    end.outcome = Outcome::Stopped;
    end.ending = Some("stopped".to_owned());
    end.reason = Some(reason);
    end.failure = None;
    end.engine_error = None;
  }
}

// A send about to stand in the ledger.
struct Opening<'a> {
  send: &'a Send,
  agent: &'a str,
  run: &'a str,
  room: Option<&'a str>,
  work: Option<&'a WorkParts>,
  at: i64,
}

impl HerdrSessions {
  // A room's and a supervisor's words with the room files they name laid on the node the supervisor stands on,
  // a room with a program of its own standing there too (docs/account-isolation.md, 「A room's files on the
  // node」); any other session's words go as they are.
  pub(super) async fn files_laid(
    &self,
    agent: &str,
    scope: &Scope,
    words: &str,
    files: &[String],
  ) -> String {
    if files.is_empty() || !takes_files(scope) {
      return words.to_owned();
    }

    let ground = self.ground();
    let node = match crate::supervisor_run::run::placed(ground, agent).await {
      Ok(placed) => placed.and_then(|(_, node)| node),
      Err(why) => {
        eprintln!("{agent}: a send's files were not laid, since its node does not read: {why:?}");
        None
      }
    };

    crate::word_files::laid(&ground.roots.data, node.as_deref(), words, files).await
  }

  // When a room's own or a talk's program last took a send.
  fn note_used(&self, agent: &str, scope: &Scope) {
    if matches!(scope, Scope::OwnRoom(_) | Scope::LiveTalk(_)) {
      self
        .own_used
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .insert(program_place(agent, scope), Instant::now());
    }
  }

  // The node a session's files are placed on, none where it stands on this machine; the inner error says why no
  // file is placed for it.
  pub(super) async fn node_of_session(
    &self,
    session: &SessionId,
  ) -> Result<Result<Option<String>, String>, Fault> {
    let (agent, scope) = self.scope_held(session)?;

    self.admitted(&agent, &scope).await?;

    Ok(match crate::supervisor_run::run::placed(self.ground(), &agent).await {
      Ok(placed) => match placed.and_then(|(_, node)| node) {
        Some(node) if !takes_files(&scope) => Err(format!("{session} takes no file on {node}")),
        node => Ok(node),
      },
      Err(why) => Err(format!("{agent}'s node does not read: {why:?}")),
    })
  }

  // One send put into a session and carried to its end.
  pub(super) async fn sent(&self, mut send: Send) -> Result<SendEnd, Fault> {
    let (agent, scope) = self.scope_held(&send.session)?;

    // There is no worker scope: a run in a repository is a role's session on its slot (docs/api.md,
    // 「sessions」).
    if matches!(scope, Scope::Worker) {
      return Err(no_worker_scope(&send.session));
    }

    self.admitted(&agent, &scope).await?;

    send.prompt = self.files_laid(&agent, &scope, &send.prompt, &send.context.files).await;

    let at = now_ms();
    let room = spoken_room(&scope, &send);
    // A job's send goes out under the run name its runner gives it, on Claude Code alone; a thrown-away
    // session carries nothing else.
    let work = match scope {
      Scope::Worker | Scope::Apart(_) => send.context.work.as_ref(),
      _ => None,
    };

    parts_fit(&scope, &send, work)?;

    let run = match (&room, work) {
      (_, Some(work)) => work.name.clone(),
      (Some(room), None) => {
        format!("chat:{room}:{}", run_stamp())
      }
      (None, None) => format!("send:{agent}:{}", run_stamp()),
    };
    let room_id: Option<i64> = room.as_deref().and_then(|room| room.parse().ok());
    let (lent, waits) = self.claimed(&send, &run, room_id)?;

    // A send standing aside leaves the output to the handoff's sends until its turn comes.
    if !waits {
      self.outputs.begun(&send.session, &run);
    }

    let ledger = self
      .ledger_opened(Opening {
        send: &send,
        agent: &agent,
        run: &run,
        room: room.as_deref(),
        work,
        at,
      })
      .await;

    if !hears_words(work) {
      self.deaf().insert(send.session.clone());
    }

    let turn = SendTurn {
      send: &send,
      agent: &agent,
      scope: &scope,
      run: &run,
      room_id,
      ledger,
      lent,
      at,
    };

    self.kept_in_flight(&turn).await;

    // Carried by this process until its end, which closes it; the queue's pass leaves it to that end.
    let _carrying = crate::run_pickup::Carrying::of(&run);

    self.ground().events.publish(SessionChanged {
      session: send.session.0.clone(),
      run: run.clone(),
      at,
      waiting: None,
      end: None,
    });

    let came = match self.unplaced(&agent, &scope, &send.session).await {
      Some(refused) => Err(refused),
      None => crate::on_heap(|| self.carried_as(&turn, work)).await,
    };

    self.ended(&send.session, &run);
    self.note_used(&agent, &scope);
    self.handoff_answered(&turn, &came).await;
    self.settle_after(&agent, &scope).await;
    self.answered(&turn, came).await
  }

  // The session taken for a send, refused where it is busy or its room is moving. Answers whether the send is
  // the handoff's own on a session lent to it, and whether it stands aside for the handoff's sends.
  fn claimed(&self, send: &Send, run: &str, room_id: Option<i64>) -> Result<(bool, bool), Fault> {
    let mut going = self.going();
    let mut parked = self.parked();

    let moving = [room_id, own_room_of(&send.session)];

    if let Some(room) = moving.into_iter().flatten().find(|room| self.moving_rooms().contains(room)) {
      return Err(fault(FaultKind::Busy, format!("the room {room} is being moved to another number")));
    }

    // A session lent to the receiver's handoff takes each send marked as the handoff's, one at a time, for as
    // long as the ask stands; any other stands aside and waits for what the replacement leaves.
    let handing = self.handing().contains(&send.session);
    let lent = handing && send.context.handoff;
    let waits = handing && !lent;
    let runs = going.entry(send.session.clone()).or_default();
    // Busy: a second send of a session not lent; of a lent one, a handoff send while another goes, or any
    // other send while one stands already.
    let busy = if lent {
      runs.iter().any(|going| going.handoff)
    } else if handing {
      runs
        .iter()
        .chain(parked.get(&send.session).into_iter().flatten())
        .any(|going| !going.handoff)
    } else {
      !runs.is_empty()
    };

    if busy {
      return Err(fault(FaultKind::Busy, format!("{} is in a run", send.session)));
    }

    let running = Running {
      run: run.to_owned(),
      room: room_id,
      handoff: lent,
    };

    if waits {
      parked.entry(send.session.clone()).or_default().push(running);
    } else {
      if lent {
        parked.entry(send.session.clone()).or_default().extend(std::mem::take(runs));
      }

      runs.push(running);
    }

    Ok((lent, waits))
  }

  // A send agency carries stands in the ledger from its start, wherever it is no job's and no gate's: a chat
  // send into a room, and a role session's send under its title, in the room it names, under the name its log
  // lines are written under (docs/run-records.md, 「The run ledger」).
  async fn ledger_opened(&self, opening: Opening<'_>) -> Option<i64> {
    let Opening {
      send,
      agent,
      run,
      room,
      work,
      at,
    } = opening;
    let carried = match (room, work, &send.context.gate, &send.context.job) {
      (Some(room), None, None, _) => CarriedRun {
        kind: AgentKind::Supervisor,
        unit: run.to_owned(),
        room: room.parse().ok(),
        title: None,
      },
      (None, Some(work), None, None) => CarriedRun {
        kind: AgentKind::Unnamed,
        unit: work.unit.clone().unwrap_or_else(|| work.name.clone()),
        room: (work.chat != 0).then_some(work.chat),
        title: Some(work.title.clone()),
      },
      _ => return None,
    };

    carried.open(self.ground(), agent, &send.context, at).await
  }

  // The send is kept while it goes, so a server started after this one goes down hands its end back to the
  // caller (docs/sessions.md, 「A restart hands the session over」).
  async fn kept_in_flight(&self, turn: &SendTurn<'_>) {
    crate::run_pickup::keep(
      &self.ground().db,
      &crate::run_pickup::InFlight {
        session: turn.send.session.0.clone(),
        run: turn.run.to_owned(),
        agent: turn.agent.to_owned(),
        key: turn.send.context.key.clone(),
        chat_id: turn.room_id,
        ledger: turn.ledger,
        job: turn.send.context.job.as_ref().map(|job| job.job),
        handoff: None,
        seat: seat_of(turn.scope),
        started_at: turn.at,
      },
    )
    .await;
  }

  // A session opened without its handoff is told so until a send begun after it has answered.
  async fn handoff_answered(&self, turn: &SendTurn<'_>, came: &Result<Came, Fault>) {
    let session = &turn.send.session.0;

    if matches!(came, Ok(Came::Answered(..)))
      && matches!(turn.scope, Scope::Agent | Scope::Room(_) | Scope::OwnRoom(_))
      && let Err(why) =
        crate::supervisor_run::replacement::answered_since(&self.ground().db, session, turn.at).await
    {
      eprintln!("{session}: the handoff it lost was not let go: {}", why.detail);
    }
  }

  // A replacement the send found owed is made now that the send has ended, apart from the answer going back
  // (docs/sessions.md, 「Session replacement」).
  async fn settle_after(&self, agent: &str, scope: &Scope) {
    match (scope, self.shared()) {
      (Scope::Agent, Some(backend)) => {
        let agent = agent.to_owned();

        tokio::spawn(async move {
          backend.settle_owed(&agent).await;
        });
      }
      (Scope::Agent, None) => {
        self.settle_owed(agent).await;
      }
      (Scope::OwnRoom(room), backend) if self.keeps_one(agent).await => {
        if let Ok(chat_id) = room_number(room) {
          match backend {
            Some(backend) => {
              let agent = agent.to_owned();

              tokio::spawn(async move {
                backend
                  .settle_owed_on(
                    Lane::Own {
                      agent: &agent,
                      chat_id,
                    },
                    None,
                  )
                  .await;
              });
            }
            None => {
              self.settle_owed_on(Lane::Own { agent, chat_id }, None).await;
            }
          }
        }
      }
      (Scope::Room(room) | Scope::OwnRoom(room), backend) => {
        if let Ok(chat_id) = room_number(room) {
          match backend {
            Some(backend) => {
              let agent = agent.to_owned();

              tokio::spawn(async move {
                backend.settle_room(&agent, chat_id).await;
              });
            }
            None => self.settle_room(agent, chat_id).await,
          }
        }
      }
      _ => {}
    }
  }

  // The send's end answered to its caller. A send refused once its start was published still ends, failed with
  // the refusal.
  async fn answered(&self, turn: &SendTurn<'_>, came: Result<Came, Fault>) -> Result<SendEnd, Fault> {
    let SendTurn {
      send, run, ledger, ..
    } = *turn;
    // A send cut because its session's slot was given back says so.
    let cut = self.cut.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).remove(run);
    let came = match came {
      Ok(came) => came,
      Err(refused) => {
        let end = SendEnd::failed(run, refused.message.clone(), None);

        close_session_run(self.ground(), ledger, &end, None, None).await;

        let end = self.published(&send.session, end);

        self.handed_back(send, run, &end, Some(refused.kind)).await;

        return Err(refused);
      }
    };
    let spent = came.spent();
    let context = came.context();

    if let (Some(context), Scope::Room(_) | Scope::OwnRoom(_) | Scope::LiveTalk(_) | Scope::Agent) =
      (context, turn.scope)
    {
      self
        .left
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .insert(send.session.clone(), context);
    }

    let mut end = came.end(run);

    let prefix = self
      .prefixes
      .lock()
      .unwrap_or_else(|poisoned| poisoned.into_inner())
      .remove(&send.session);

    end.prefix = end.prefix.take().or(prefix);

    if let Some(reason) = cut {
      stopped_by_cut(&mut end, reason);
    }

    // A supervisor's send its model's side refused says so, whatever provider it went out on.
    if matches!(turn.scope, Scope::Room(_) | Scope::OwnRoom(_) | Scope::LiveTalk(_) | Scope::Agent) {
      crate::road::end_closed(&mut end, run);
    }

    // A role's session send that its provider would not answer leaves its road blocked, as a job's send leaves
    // the road it left. A job's send is its own walk's, which knows the source it went out on and moves the job
    // to the next road, and a supervisor's road never moves (`docs/provider-order.md`, 「A road that fails」).
    if let (Scope::Apart(apart), None) = (turn.scope, send.context.job) {
      left_blocked(self.ground(), turn.agent, &send.session, apart, run, &end).await;
    }

    close_session_run(self.ground(), ledger, &end, spent, context).await;

    let end = self.published(&send.session, end);

    self.handed_back(send, run, &end, None).await;

    Ok(end)
  }

  // A send's end handed back: kept under its caller's key, where it named one, for a repeat of its send, and
  // only then no longer kept in flight, so a process that ends between the two leaves the send for the next
  // one's pickup rather than losing its end (docs/sessions.md, 「A restart hands the session over」).
  async fn handed_back(&self, send: &Send, run: &str, end: &SendEnd, refused: Option<FaultKind>) {
    let ground = self.ground();

    if let Some(key) = &send.context.key {
      let mut kept = KeptEnd::of(&send.session.0, key, end);

      if let Some(kind) = refused {
        kept = kept.refused(kind);
      }

      ground.send_keys.keep(&ground.db, kept).await;
    }

    crate::run_pickup::forget(&ground.db, run, "its end reached its caller").await;

    // A stop this backend put to the send is taken back now the send is gone, so it refuses no later send
    // that goes out under the same name.
    let stopped = self.interrupted.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).remove(run);

    if stopped && let Err(refusal) = crate::queue::cancels::take_back(&ground.db, run).await {
      eprintln!("{run}: the stop put to it was not taken back: {}", refusal.detail);
    }

    // A cut no door read before the send ended is dropped with it, so no later send under the name is cut.
    crate::queue::stops::take_run_cut(&ground.db, &[run]).await;
  }

  // A send's end published, its `ending` the word the door's last send under the send ended on where the
  // send did not answer, else its outcome's own.
  fn published(&self, session: &SessionId, mut end: SendEnd) -> SendEnd {
    // A send stopped because its card was taken says so, whatever its program made of the stop.
    if let Some(by) = crate::cards::taken_from(&end.run) {
      end.ending = Some(crate::cards::CARD_TAKEN.to_owned());
      end.reason = Some(format!("the card was taken by {by}"));
    }

    if end.ending.is_none() {
      end.ending = Some(ending_of(&end).to_owned());
    }

    self.ground().events.publish(SessionChanged {
      session: session.0.clone(),
      run: end.run.clone(),
      at: now_ms(),
      waiting: None,
      end: Some(end.clone()),
    });

    // The output read answers ended only once the end is published, so a reader that sees it ended finds the
    // end among the events.
    self.outputs.ended(session, &end.run);

    end
  }

  // A state given the send its session carries now and what that send went out on.
  pub(super) fn going_shown(&self, session: &SessionId, state: &mut State) {
    state.run = match self.going().get(session).map(Vec::as_slice) {
      Some([run]) => Some(run.run.clone()),
      _ => None,
    };
    state.went_out = self.showing().get(session).cloned();
    state.question = self.questions.shown(session);
  }

  // A job's send carried on the thrown-away session given, what it went out on and what it writes shown to
  // a reading of its session while it goes.
  pub(super) async fn carried(
    &self,
    send: &Send,
    agent: &str,
    apart: &Apart,
    work: &WorkParts,
  ) -> Result<Came, Fault> {
    let asked = WorkAsked {
      ground: self.ground(),
      agent,
      apart,
      work,
      job: send.context.job,
      prompt: &send.prompt,
      session: &send.session,
      questions: &self.questions,
    };
    let shown = Showing {
      sessions: self,
      session: &send.session,
    };

    carry(&asked, &shown).await.map(|end| Came::Ended(Box::new(end)))
  }

  // A worker's latest session record, the one a fold or a reading of its state goes by.
  pub(super) async fn latest_worker(&self, worker: &str) -> Result<Option<records::WorkerSession>, Fault> {
    Ok(records::sessions(&self.ground().db, worker).await.map_err(store_fault)?.pop())
  }
}

// The scopes whose files are laid on their node.
fn takes_files(scope: &Scope) -> bool {
  matches!(scope, Scope::Room(_) | Scope::OwnRoom(_) | Scope::LiveTalk(_) | Scope::Agent)
}

// The seat a role session started with no slot stands on.
fn seat_of(scope: &Scope) -> Option<String> {
  match scope {
    Scope::Apart(apart) => apart.seat.clone(),
    _ => None,
  }
}
