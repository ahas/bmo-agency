//! A send handed to the road its session's scope takes.

use super::*;

// What a run on a seat or on none is placed by, read before it goes out.
struct Seating<'a> {
  apart: &'a Apart,
  work: &'a WorkParts,
  home: Option<String>,
  unseated: bool,
  foreign: Option<String>,
}

impl HerdrSessions {
  pub(super) async fn carried_as(
    &self,
    turn: &SendTurn<'_>,
    work: Option<&WorkParts>,
  ) -> Result<Came, Fault> {
    let SendTurn {
      send,
      agent,
      scope,
      run,
      ..
    } = *turn;

    match scope {
      Scope::Apart(apart) => match (&send.context.gate, work) {
        (Some(gate), _) => {
          let shown = self.shown(turn);

          crate::on_heap(|| self.gate_send(send, agent, &apart.provider, &apart.cwd, gate, run, shown))
            .await
        }
        (None, Some(work)) => self.apart_work(turn, apart, work).await,
        (None, None) => Err(apart_refused(agent)),
      },
      Scope::Conversation(conversation) => {
        let shown = self.shown(turn);

        match &send.context.gate {
          Some(gate) => {
            let (provider, cwd) = (&conversation.provider, &conversation.cwd);

            crate::on_heap(|| self.gate_send(send, agent, provider, cwd, gate, run, shown)).await
          }
          None => crate::on_heap(|| self.conversation_send(send, agent, conversation, run, shown)).await,
        }
      }
      Scope::Worker => Err(no_worker_scope(&send.session)),
      Scope::LiveTalk(room) => {
        let chat_id = room_number(room)?;
        let shown = self.shown(turn);

        crate::on_heap(|| {
          self.live_sent(agent, chat_id, run, turn.ledger, &send.prompt, &send.context, shown)
        })
        .await
      }
      Scope::OwnRoom(room) if self.keeps_one(agent).await => self.own_program_send(turn, room).await,
      Scope::Room(room) | Scope::OwnRoom(room) => self.shared_room_send(turn, room).await,
      Scope::Agent => {
        let shown = self.shown(turn);
        let send_of = crate::on_heap(|| {
          self.agent_send(Lane::Main(agent), run, &send.prompt, &send.context, shown, turn.lent)
        });

        crate::on_heap(|| supplied_send(self.ground(), agent, None, agent, None, run, turn.ledger, send_of))
          .await
      }
    }
  }

  fn shown<'a>(&'a self, turn: &SendTurn<'a>) -> OutputWatch<'a> {
    OutputWatch {
      outputs: &self.outputs,
      session: &turn.send.session,
    }
  }

  // A room with a program of its own: the shape of the one session across rooms, on a session of that room
  // alone (docs/supervisors.md, 「A room with a program of its own」).
  async fn own_program_send(&self, turn: &SendTurn<'_>, room: &str) -> Result<Came, Fault> {
    let SendTurn {
      send,
      agent,
      scope,
      run,
      ..
    } = *turn;
    let chat_id = room_number(room)?;
    let place = program_place(agent, scope);
    let shown = self.shown(turn);
    let send_of = crate::on_heap(|| {
      let lane = Lane::Own { agent, chat_id };

      self.agent_send(lane, run, &send.prompt, &send.context, shown, turn.lent)
    });

    crate::on_heap(|| {
      supplied_send(self.ground(), agent, turn.room_id, &place, None, run, turn.ledger, send_of)
    })
    .await
  }

  async fn shared_room_send(&self, turn: &SendTurn<'_>, room: &str) -> Result<Came, Fault> {
    let SendTurn {
      send,
      agent,
      scope,
      run,
      ..
    } = *turn;
    let chat_id = room_number(room)?;
    let room = InRoom {
      chat_id,
      own: matches!(scope, Scope::OwnRoom(_)),
      spoken: turn.room_id.unwrap_or(chat_id),
    };
    let place = program_place(agent, scope);
    let shown = self.shown(turn);
    let send_of = crate::on_heap(|| self.room_send(agent, room, run, &send.prompt, &send.context, shown));

    crate::on_heap(|| {
      supplied_send(self.ground(), agent, turn.room_id, &place, None, run, turn.ledger, send_of)
    })
    .await
  }

  // A role run's work: on the seat of the slot its session was started on, or the one its start named outright,
  // or on none, a run that holds no slot (docs/role-agents.md, 「What a run reads off its agent」).
  async fn apart_work(&self, turn: &SendTurn<'_>, apart: &Apart, work: &WorkParts) -> Result<Came, Fault> {
    let SendTurn {
      send,
      agent,
      run,
      ledger,
      ..
    } = *turn;
    let db = &self.ground().db;

    if send.context.job.is_some() {
      keep_worker_job(db, agent, send.context.job).await;
    }

    let seat = send_seat(db, &send.session, apart).await;
    let seated = match seat.as_ref().ok().cloned().flatten() {
      Some(name) => crate::role_agents::named(db, &name).await.ok().flatten(),
      None => None,
    };
    let seating = Seating {
      apart,
      work,
      home: seated.as_ref().and_then(|agent| agent.home_node.clone()),
      unseated: matches!(seat, Ok(None)),
      foreign: self.foreign_seat(seated.as_ref()).await,
    };
    let going = crate::on_heap(|| self.placed_send(turn, seating));
    // The send runs as the seat of the slot its session was started on, whatever folder it works in
    // (docs/role-agents.md, 「What a run reads off its agent」), so a slot asked with no path still goes out on
    // its seat's account and node.
    let came = match (seat, &seated) {
      (Ok(Some(seat)), Some(seated)) if send.context.job.is_none() => {
        let supplied = seat_send(self.ground(), seated, apart, agent, &send.session, run, ledger, going);

        crate::role_agents::composed_as(seat, supplied).await
      }
      (Ok(Some(seat)), _) => crate::role_agents::composed_as(seat, going).await,
      (Ok(None), _) => going.await,
      (Err(why), _) => Err(fault(FaultKind::Refused, why.to_string())),
    };

    if send.context.job.is_some() {
      keep_worker_job(db, agent, None).await;
    }

    came
  }

  // Why the seat's agent runs nowhere on this machine, none where it may. This machine is the platform's: an
  // agent of a unit, or of an account the relations do not answer `admin` on the platform, that nothing places
  // on a node of its own runs nowhere; a check unanswered keeps it off (docs/role-agents.md, 「What an agent
  // is」).
  async fn foreign_seat(&self, seated: Option<&crate::role_agents::RoleAgent>) -> Option<String> {
    let agent = seated.filter(|agent| agent.home_node.is_none())?;
    let platform_owner = match (agent.owner_account, agent.owner_unit) {
      (Some(user), None) => crate::relations::is_admin(self.ground(), user).await.unwrap_or_else(|why| {
        eprintln!("{}: whether account {user} stands on the platform went unanswered: {why}", agent.name);
        false
      }),
      _ => false,
    };

    agent.foreign_here(platform_owner)
  }

  // Where a role run goes. The seat's home node stands over every other claim to it: the administrator placed
  // this agent on it (docs/role-agents.md, 「What an agent is」). A run of an account with a node and no home of
  // its own goes the place-based road whatever its provider, so the link carries its place to the node
  // (docs/person-nodes.md, 「Which node is a person's」); a JOB without a home stands where its worker does, whose
  // checkout it works (docs/worker-slots.md, 「Names and places」). A node that cannot be read ends the send
  // refused, as any other send refused once it began.
  async fn run_of(
    &self,
    turn: &SendTurn<'_>,
    seating: &mut Seating<'_>,
  ) -> Result<crate::person_nodes::RunPlaced, Fault> {
    let SendTurn {
      send, agent, run, ..
    } = *turn;
    let db = &self.ground().db;
    let apart = seating.apart;
    let mut placed = match crate::person_nodes::run_placed(db, apart.role.as_deref(), &apart.cwd).await {
      Err(why) => return Err(fault(FaultKind::Refused, why.detail)),
      Ok(placed) => placed,
    };

    if let Some(home) = seating.home.take() {
      placed.node = Some(home);
    } else if send.context.job.is_some() {
      placed = match crate::queue::workers::worker_row(db, agent).await {
        Ok(worker) => crate::person_nodes::RunPlaced {
          account: None,
          node: worker.and_then(|worker| worker.node).filter(|node| !node.trim().is_empty()),
        },
        Err(why) => {
          eprintln!("{run}: where its worker stands could not be read: {}", why.detail);
          placed
        }
      };
    } else if seating.unseated
      && placed.account.is_none()
      && apart.provider == worker_session::PROVIDER
      && let Some(asker) = apart.asked_by.as_deref()
    {
      // Claude Code's own road takes a login of whom the run is for, so a run on no seat is its asker's.
      placed = match crate::person_nodes::asker_placed(db, asker).await {
        Err(why) => return Err(fault(FaultKind::Refused, why.detail)),
        Ok(placed) => placed,
      };
    }

    match &seating.foreign {
      Some(why) if placed.node.is_none() => Err(fault(FaultKind::Refused, why.clone())),
      _ => Ok(placed),
    }
  }

  async fn placed_send(&self, turn: &SendTurn<'_>, mut seating: Seating<'_>) -> Result<Came, Fault> {
    let SendTurn { send, agent, .. } = *turn;
    let placed = self.run_of(turn, &mut seating).await?;
    let Seating { apart, work, .. } = seating;

    if placed.node.is_none() && apart.provider == worker_session::PROVIDER {
      return crate::on_heap(|| self.carried(send, agent, apart, work)).await;
    }

    let began = send.context.began.unwrap_or(turn.at);
    let shown = self.shown(turn);

    crate::on_heap(|| {
      self.apart_in_place(
        &send.session,
        agent,
        apart,
        work,
        &send.prompt,
        began,
        send.context.job,
        placed,
        shown,
      )
    })
    .await
  }
}
