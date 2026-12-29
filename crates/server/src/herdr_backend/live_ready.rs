//! The launch of a live talk's next send, composed ahead of it (docs/supervisors.md, 「The live talk's own
//! session」): a setting changed mid-talk may reach the talk one send late, which the send's speed is bought with.

use super::*;

use crate::road::Road;

/// What a session holds for its next send. Its number names the latest preparation, so one overtaken by a
/// later send or a clearing stores nothing.
pub(super) struct Slot {
  number: u64,
  made: Option<Made>,
}

/// A run and what it was composed for.
pub(super) struct Made {
  pub road: Road,
  pub named: Option<String>,
  pub base_persona: Option<String>,
  pub run: ChatRun,
}

impl Made {
  // The run with what is this send's own in place of what it was composed with.
  pub(super) fn for_send(self, launch: &ChatLaunch<'_>, prompt: &str) -> ChatRun {
    let mut run = self.run;

    run.prompt = prompt.to_owned();
    run.room = launch.room.clone();
    run.resume = launch.resume.clone();
    run.env.insert("BMO_RUN_CHAT".to_owned(), launch.chat_id.to_string());

    if let Some(via) = launch.via {
      run.env.insert("BMO_RUN_VIA".to_owned(), via.to_owned());
    }

    run
  }
}

/// The model a talk's launch names: the road's, where it is not the supervisor's own, whose row otherwise
/// gives its effort and advisor with it.
pub(super) fn named_model<'a>(pinned: &Pinned, road: &'a Road) -> Option<&'a str> {
  pinned
    .supervisor
    .road()
    .is_none_or(|own| (own.provider.as_str(), own.model.as_str()) != (&road.provider, &road.model))
    .then_some(road.model.as_str())
}

impl HerdrSessions {
  fn live_slots(&self) -> std::sync::MutexGuard<'_, HashMap<SessionId, Slot>> {
    self.live_ready.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
  }

  // What was prepared for a session, taken out, and the number a preparation for the send after it carries.
  pub(super) fn take_prepared(&self, session: &SessionId) -> (u64, Option<Made>) {
    let number = self.numbered.fetch_add(1, Ordering::Relaxed);
    let made = self
      .live_slots()
      .insert(session.clone(), Slot { number, made: None })
      .and_then(|slot| slot.made);

    (number, made)
  }

  pub(super) fn drop_prepared(&self, session: &SessionId) {
    self.live_slots().remove(session);
  }

  /// Composes the next send's launch and keeps it, apart from the caller where the server holds the backend.
  /// One that cannot be composed leaves nothing, and the send composes its own.
  pub(super) async fn prepare_live(
    &self,
    agent: &str,
    chat_id: i64,
    road: Road,
    base_persona: Option<String>,
    number: u64,
  ) {
    let agent = agent.to_owned();

    match self.shared() {
      Some(backend) => {
        tokio::spawn(async move {
          backend.compose_ahead(&agent, chat_id, road, base_persona, number).await;
        });
      }
      None => crate::on_heap(|| self.compose_ahead(&agent, chat_id, road, base_persona, number)).await,
    }
  }

  async fn compose_ahead(
    &self,
    agent: &str,
    chat_id: i64,
    road: Road,
    base_persona: Option<String>,
    number: u64,
  ) {
    let ground = self.ground();
    let lane = Lane::Live { agent, chat_id };
    let (place, session) = (lane.place(), lane.session());
    let pinned = match pinned(ground, agent, &place).await {
      Ok(Some(pinned)) => pinned,
      Ok(None) => return,
      Err(why) => return eprintln!("{session}: the next send was not prepared: {}", why.message),
    };
    let named = named_model(&pinned, &road).map(str::to_owned);
    let room = RoomBlock {
      chat_id,
      text: String::new(),
      mark: String::new(),
    };
    let context = SendContext {
      base_persona,
      ..SendContext::default()
    };
    let launch = launch_on(agent, &place, &session, &room, &context, None, named.as_deref(), None);
    let run = match crate::lines::chat::chat_run(ground, &ground.machine(), &launch, "", false).await {
      Ok(run) => run,
      Err(why) => return eprintln!("{session}: the next send was not prepared: {}", why.detail),
    };

    if let Some(slot) = self.live_slots().get_mut(&SessionId(session))
      && slot.number == number
    {
      slot.made = Some(Made {
        road,
        named,
        base_persona: context.base_persona,
        run,
      });
    }
  }
}
