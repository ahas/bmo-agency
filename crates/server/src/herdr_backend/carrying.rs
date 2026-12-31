//! One send carried from its files to what is handed back.

use super::*;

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

  // A send's end published as `session.changed`, before its send is answered with it.
  // One send put into a session and carried to its end.
  pub(super) async fn sent(&self, mut send: Send) -> Result<SendEnd, Fault> {
    let (agent, scope) = self.scope_held(&send.session)?;

    // There is no worker scope: a run in a repository is a role's session on its slot (docs/api.md,
    // 「sessions」).
    if matches!(scope, Scope::Worker) {
      return Err(no_worker_scope(&send.session));
    }

    let row = self.admitted(&agent, &scope).await?;

    send.prompt = self.files_laid(&agent, &scope, &send.prompt, &send.context.files).await;

    let at = now_ms();
    // An own room's session answers the rooms linked to it too: its send is of the room it is spoken in.
    let room = match &scope {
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
    };

    // A job's send goes out under the run name its runner gives it, on Claude Code alone; a thrown-away
    // session carries nothing else.
    let work = match scope {
      Scope::Worker | Scope::Apart(_) => send.context.work.as_ref(),
      _ => None,
    };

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

    let run = match (&room, work) {
      (_, Some(work)) => work.name.clone(),
      (Some(room), None) => {
        format!("chat:{room}:{}", run_stamp())
      }
      (None, None) => format!("send:{agent}:{}", run_stamp()),
    };

    let room_id: Option<i64> = room.as_deref().and_then(|room| room.parse().ok());
    // A session lent to the receiver's handoff takes each send marked as the handoff's, one at a time, for as
    // long as the ask stands; any other stands aside and waits for what the replacement leaves.
    let (lent, waits) = {
      let mut going = self.going();
      let mut parked = self.parked();

      let moving = [room_id, own_room_of(&send.session)];

      if let Some(room) = moving.into_iter().flatten().find(|room| self.moving_rooms().contains(room)) {
        return Err(fault(FaultKind::Busy, format!("the room {room} is being moved to another number")));
      }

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
        run: run.clone(),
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

      (lent, waits)
    };

    // A send standing aside leaves the output to the handoff's sends until its turn comes.
    if !waits {
      self.outputs.begun(&send.session, &run);
    }

    // A send agency carries stands in the ledger from its start, wherever it is no job's and no gate's: a chat
    // send into a room, and a role session's send under its title, in the room it names, under the name its log
    // lines are written under (docs/run-records.md, 「The run ledger」).
    let carried = match (&room, work, &send.context.gate, &send.context.job) {
      (Some(room), None, None, _) => Some(CarriedRun {
        kind: AgentKind::Supervisor,
        unit: run.clone(),
        room: room.parse().ok(),
        title: None,
      }),
      (None, Some(work), None, None) => Some(CarriedRun {
        kind: AgentKind::Unnamed,
        unit: work.unit.clone().unwrap_or_else(|| work.name.clone()),
        room: (work.chat != 0).then_some(work.chat),
        title: Some(work.title.clone()),
      }),
      _ => None,
    };
    let ledger = match carried {
      Some(carried) => carried.open(self.ground(), &agent, &send.context, at).await,
      None => None,
    };

    if !hears_words(work) {
      self.deaf().insert(send.session.clone());
    }

    // The send is kept while it goes, so a server started after this one goes down hands its end back to
    // the caller (docs/sessions.md, 「A restart hands the session over」).
    crate::run_pickup::keep(
      &self.ground().db,
      &crate::run_pickup::InFlight {
        session: send.session.0.clone(),
        run: run.clone(),
        agent: agent.clone(),
        key: send.context.key.clone(),
        chat_id: room_id,
        ledger,
        job: send.context.job.as_ref().map(|job| job.job),
        handoff: None,
        seat: seat_of(&scope),
        started_at: at,
      },
    )
    .await;

    // Carried by this process until its end, which closes it; the queue's pass leaves it to that end.
    let _carrying = crate::run_pickup::Carrying::of(&run);

    self.ground().events.publish(SessionChanged {
      session: send.session.0.clone(),
      run: run.clone(),
      at,
      waiting: None,
      end: None,
    });

    let shown = OutputWatch {
      outputs: &self.outputs,
      session: &send.session,
    };
    let came = match (self.unplaced(&agent, &scope, &send.session).await, &scope, &row) {
      (Some(refused), ..) => Err(refused),
      (None, Scope::Apart(apart), _) => match (&send.context.gate, work) {
        (Some(gate), _) => {
          crate::on_heap(|| self.gate_send(&send, &agent, &apart.provider, &apart.cwd, gate, &run, shown))
            .await
        }
        (None, Some(work)) => {
          let db = &self.ground().db;

          if send.context.job.is_some() {
            keep_worker_job(db, &agent, send.context.job).await;
          }

          // The seat's home node stands over every other claim to where the run goes: the administrator placed
          // this agent on it (docs/role-agents.md, 「What an agent is」). A run of an account with a node and no
          // home of its own goes the place-based road whatever its provider, so the link carries its place to
          // the node (docs/person-nodes.md, 「Which node is a person's」); a JOB without a home stands where its
          // worker does, whose checkout it works (docs/worker-slots.md, 「Names and places」). A node that
          // cannot be read ends the send refused, as any other send refused once it began.
          // The seat the run goes out as: that of the slot its session was started on, or the one its start
          // named outright, a run that holds no slot (docs/role-agents.md, 「What a run reads off its agent」).
          let seat = send_seat(db, &send.session, apart).await;
          let seated = match seat.as_ref().ok().cloned().flatten() {
            Some(name) => crate::role_agents::named(db, &name).await.ok().flatten(),
            None => None,
          };
          let unseated = matches!(seat, Ok(None));
          let home = seated.as_ref().and_then(|agent| agent.home_node.clone());
          // This machine is the platform's: an agent of a unit, or of an account the relations do not answer
          // `admin` on the platform, that nothing places on a node of its own runs nowhere; a check unanswered
          // keeps it off (docs/role-agents.md, 「What an agent is」).
          let foreign = match &seated {
            Some(agent) if agent.home_node.is_none() => {
              let platform_owner = match (agent.owner_account, agent.owner_unit) {
                (Some(user), None) => {
                  crate::relations::is_admin(self.ground(), user).await.unwrap_or_else(|why| {
                    eprintln!(
                      "{}: whether account {user} stands on the platform went unanswered: {why}",
                      agent.name
                    );
                    false
                  })
                }
                _ => false,
              };

              agent.foreign_here(platform_owner)
            }
            Some(_) | None => None,
          };
          let going = crate::on_heap(|| async {
            let mut placed =
              match crate::person_nodes::run_placed(db, apart.role.as_deref(), &apart.cwd).await {
                Err(why) => return Err(fault(FaultKind::Refused, why.detail)),
                Ok(placed) => placed,
              };

            if let Some(home) = home.clone() {
              placed.node = Some(home);
            } else if send.context.job.is_some() {
              placed = match crate::queue::workers::worker_row(db, &agent).await {
                Ok(worker) => crate::person_nodes::RunPlaced {
                  account: None,
                  node: worker.and_then(|worker| worker.node).filter(|node| !node.trim().is_empty()),
                },
                Err(why) => {
                  eprintln!("{run}: where its worker stands could not be read: {}", why.detail);
                  placed
                }
              };
            } else if unseated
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

            if placed.node.is_none()
              && let Some(why) = foreign.clone()
            {
              return Err(fault(FaultKind::Refused, why));
            }

            match placed.node.is_none() && apart.provider == worker_session::PROVIDER {
              true => crate::on_heap(|| self.carried(&send, &agent, apart, work)).await,
              false => {
                let began = send.context.began.unwrap_or(at);

                crate::on_heap(|| {
                  self.apart_in_place(
                    &send.session,
                    &agent,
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
          });
          // The send runs as the seat of the slot its session was started on, whatever folder it works in
          // (docs/role-agents.md, 「What a run reads off its agent」), so a slot asked with no path still goes out
          // on its seat's account and node.
          let came = match (seat, &seated) {
            (Ok(Some(seat)), Some(seated)) if send.context.job.is_none() => {
              let supplied =
                seat_send(self.ground(), seated, apart, &agent, &send.session, &run, ledger, going);

              crate::role_agents::composed_as(seat, supplied).await
            }
            (Ok(Some(seat)), _) => crate::role_agents::composed_as(seat, going).await,
            (Ok(None), _) => going.await,
            (Err(why), _) => Err(fault(FaultKind::Refused, why.to_string())),
          };

          if send.context.job.is_some() {
            keep_worker_job(db, &agent, None).await;
          }

          came
        }
        (None, None) => Err(apart_refused(&agent)),
      },
      (None, Scope::Conversation(conversation), _) => match &send.context.gate {
        Some(gate) => {
          crate::on_heap(|| {
            self.gate_send(&send, &agent, &conversation.provider, &conversation.cwd, gate, &run, shown)
          })
          .await
        }
        None => crate::on_heap(|| self.conversation_send(&send, &agent, conversation, &run, shown)).await,
      },
      (None, Scope::Worker, _) => Err(no_worker_scope(&send.session)),
      (None, Scope::LiveTalk(room), _) => match room_number(room) {
        Ok(chat_id) => {
          crate::on_heap(|| {
            self.live_sent(&agent, chat_id, &run, ledger, &send.prompt, &send.context, shown)
          })
          .await
        }
        Err(refused) => Err(refused),
      },
      (None, Scope::OwnRoom(room), _) if self.keeps_one(&agent).await => match room_number(room) {
        Ok(chat_id) => {
          let place = program_place(&agent, &scope);
          let send_of = crate::on_heap(|| {
            // A room with a program of its own: the shape of the one session across rooms, on a session of that
            // room alone (docs/supervisors.md, 「A room with a program of its own」).
            self.agent_send(
              Lane::Own {
                agent: &agent,
                chat_id,
              },
              &run,
              &send.prompt,
              &send.context,
              shown,
              lent,
            )
          });

          crate::on_heap(|| {
            supplied_send(self.ground(), &agent, room_id, &place, None, &run, ledger, send_of)
          })
          .await
        }
        Err(refused) => Err(refused),
      },
      (None, Scope::Room(room) | Scope::OwnRoom(room), _) => match room_number(room) {
        Ok(chat_id) => {
          let room = InRoom {
            chat_id,
            own: matches!(scope, Scope::OwnRoom(_)),
            spoken: room_id.unwrap_or(chat_id),
          };
          let place = program_place(&agent, &scope);
          let send_of =
            crate::on_heap(|| self.room_send(&agent, room, &run, &send.prompt, &send.context, shown));

          crate::on_heap(|| {
            supplied_send(self.ground(), &agent, room_id, &place, None, &run, ledger, send_of)
          })
          .await
        }
        Err(refused) => Err(refused),
      },
      (None, Scope::Agent, _) => {
        let send_of = crate::on_heap(|| {
          self.agent_send(Lane::Main(&agent), &run, &send.prompt, &send.context, shown, lent)
        });

        crate::on_heap(|| supplied_send(self.ground(), &agent, None, &agent, None, &run, ledger, send_of))
          .await
      }
    };

    self.ended(&send.session, &run);

    self.note_used(&agent, &scope);

    // A session opened without its handoff is told so until a send begun after it has answered.
    if matches!(came, Ok(Came::Answered(..)))
      && matches!(scope, Scope::Agent | Scope::Room(_) | Scope::OwnRoom(_))
      && let Err(why) =
        crate::supervisor_run::replacement::answered_since(&self.ground().db, &send.session.0, at).await
    {
      eprintln!("{}: the handoff it lost was not let go: {}", send.session.0, why.detail);
    }

    // A replacement this send found owed is made now that the send has ended, apart from the answer going
    // back (docs/sessions.md, 「Session replacement」).
    match (&scope, self.shared()) {
      (Scope::Agent, Some(backend)) => {
        let agent = agent.clone();

        tokio::spawn(async move {
          backend.settle_owed(&agent).await;
        });
      }
      (Scope::Agent, None) => {
        self.settle_owed(&agent).await;
      }
      (Scope::OwnRoom(room), backend) if self.keeps_one(&agent).await => {
        if let Ok(chat_id) = room_number(room) {
          match backend {
            Some(backend) => {
              let agent = agent.clone();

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
              self
                .settle_owed_on(
                  Lane::Own {
                    agent: &agent,
                    chat_id,
                  },
                  None,
                )
                .await;
            }
          }
        }
      }
      (Scope::Room(room) | Scope::OwnRoom(room), backend) => {
        if let Ok(chat_id) = room_number(room) {
          match backend {
            Some(backend) => {
              let agent = agent.clone();

              tokio::spawn(async move {
                backend.settle_room(&agent, chat_id).await;
              });
            }
            None => self.settle_room(&agent, chat_id).await,
          }
        }
      }
      _ => {}
    }

    // A send cut because its session's slot was given back says so.
    let cut = self.cut.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).remove(&run);

    // A send refused once its start was published still ends, failed with the refusal.
    match came {
      Ok(came) => {
        let spent = came.spent();
        let context = came.context();

        if let (Some(context), Scope::Room(_) | Scope::OwnRoom(_) | Scope::LiveTalk(_) | Scope::Agent) =
          (context, &scope)
        {
          self
            .left
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .insert(send.session.clone(), context);
        }

        let mut end = came.end(&run);

        let prefix = self
          .prefixes
          .lock()
          .unwrap_or_else(|poisoned| poisoned.into_inner())
          .remove(&send.session);

        end.prefix = end.prefix.take().or(prefix);

        // Ended by that stop, whatever its program made of it: a stop is never a failure.
        if let Some(reason) = cut
          && end.outcome != Outcome::Answered
        {
          end.outcome = Outcome::Stopped;
          end.ending = Some("stopped".to_owned());
          end.reason = Some(reason);
          end.failure = None;
          end.engine_error = None;
        }

        // A role's session send that its provider would not answer leaves its road blocked, as a job's send
        // leaves the road it left. A job's send is its own walk's, which knows the source it went out on and
        // moves the job to the next road, and a supervisor's road never moves
        // (`docs/provider-order.md`, 「A road that fails」).
        if let (Scope::Apart(apart), None) = (&scope, send.context.job) {
          left_blocked(self.ground(), &agent, &send.session, apart, &run, &end).await;
        }

        close_session_run(self.ground(), ledger, &end, spent, context).await;

        let end = self.published(&send.session, end);

        self.handed_back(&send, &run, &end, None).await;
        Ok(end)
      }
      Err(refused) => {
        let end = SendEnd::failed(&run, refused.message.clone(), None);

        close_session_run(self.ground(), ledger, &end, None, None).await;

        let end = self.published(&send.session, end);

        self.handed_back(&send, &run, &end, Some(refused.kind)).await;
        Err(refused)
      }
    }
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
  async fn carried(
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
