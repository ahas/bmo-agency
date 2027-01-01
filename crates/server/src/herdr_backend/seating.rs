//! The send put on a seat, with the system prompt and provider it goes out on.

use super::*;

// What a supervisor's send reads of its row as the program in its place reads it: who it is, its order, its
// prompts and its threshold.
pub(super) struct Pinned {
  pub(super) place: String,
  pub(super) speaker: Speaker,
  pub(super) supervisor: crate::supervisors::Supervisor,
  prompts: Option<String>,
}

pub(super) async fn pinned(ground: &Ground, agent: &str, place: &str) -> Result<Option<Pinned>, Fault> {
  let held = room_settings::supervisor_at(ground, agent, place)
    .await
    .map_err(|why| store_fault(why.into()))?;
  let Some(supervisor) = held else { return Ok(None) };

  Ok(Some(Pinned {
    place: place.to_owned(),
    speaker: Speaker {
      name: agent.to_owned(),
      label: supervisor.label.clone(),
      pinned_model: None,
    },
    prompts: supervisor.prompts.clone(),
    supervisor,
  }))
}

// A supervisor's send carried on the supply its road takes (docs/supply.md): a person's supervisor asks its
// source first and fails with the one sentence where none is left; a reserved source is metered while the send
// goes, the send cancelled once it ran out, and settled as it ends. The deployment's own supervisors go out as
// they always went, their source kept on the ledger's run.
#[allow(clippy::too_many_arguments)]
pub(super) async fn supplied_send<F>(
  ground: &Ground,
  agent: &str,
  room: Option<i64>,
  // The key of the place the send's program stands in.
  place: &str,
  // The road the send goes out on where it is not the supervisor's own.
  on: Option<crate::road::Road>,
  run: &str,
  ledger: Option<i64>,
  send: F,
) -> Result<Came, Fault>
where
  F: std::future::Future<Output = Result<Came, Fault>> + Unpin,
{
  use crate::supply::meter::Reading;

  let supervisor = room_settings::supervisor_at(ground, agent, place)
    .await
    .map_err(|why| store_fault(why.into()))?;
  let Some((supervisor, road)) = supervisor.and_then(|supervisor| {
    let own = supervisor.road().map(|road| crate::road::Road::of(&road));

    on.or(own).map(|road| (supervisor, road))
  }) else {
    return send.await;
  };
  let asked = crate::supply::Asked {
    kind: crate::supply::Kind::Send,
    id: ledger.unwrap_or_else(now_ms),
    agent,
    account: crate::supply::payer_of_supervisor(&supervisor),
    provider: &road.provider,
    model: &road.model,
    credential: road.account.as_deref(),
    job: None,
    supervisor: Some(agent),
    room,
  };
  let kept_as = room_settings::supply_name(&ground.db, agent, place)
    .await
    .map_err(|why| store_fault(why.into()))?;
  let supplying = Supplying {
    kept_as: &kept_as,
    metered_as: agent,
    owner: supervisor.owner_account,
    told: crate::supply::told::Told {
      supervisor: Some(agent.to_owned()),
      room,
    },
    run,
    ledger,
  };
  let chosen = match supplying.choose(ground, &asked).await {
    Ok(chosen) => chosen,
    Err(came) => return Ok(*came),
  };
  let claude = road.provider == "claude-code";

  supplying
    .carry(
      ground,
      chosen,
      &asked,
      |since| match claude {
        true => Reading::StatusLine {
          place: ground.roots.place(place),
          since,
        },
        false => Reading::Gateway {
          run: agent.to_owned(),
          since,
        },
      },
      send,
    )
    .await
}

// A role session's send that stands on a person's seat, carried on the supply its road takes as a supervisor's
// send is (docs/supply.md, 「Choosing a source as a run starts」): the choice is kept under the seat's name, so two
// people's runs of one role never read each other's. A send no person's seat stands behind, and a job's send,
// which chose its own as it began, go as they went.
#[allow(clippy::too_many_arguments)]
pub(super) async fn seat_send<F>(
  ground: &Ground,
  seat: &crate::role_agents::RoleAgent,
  apart: &Apart,
  agent: &str,
  session: &SessionId,
  run: &str,
  ledger: Option<i64>,
  send: F,
) -> Result<Came, Fault>
where
  F: std::future::Future<Output = Result<Came, Fault>> + Unpin,
{
  use crate::supply::meter::Reading;

  let Some(owner) = seat.owner_account.filter(|_| seat.owner_unit.is_none()) else {
    return send.await;
  };
  let asked = crate::supply::Asked {
    kind: crate::supply::Kind::Send,
    id: ledger.unwrap_or_else(now_ms),
    agent: &seat.name,
    account: Some(owner),
    provider: &apart.provider,
    model: &apart.model,
    credential: None,
    job: None,
    supervisor: None,
    room: None,
  };
  let supplying = Supplying {
    kept_as: &seat.name,
    metered_as: &seat.name,
    owner: Some(owner),
    told: crate::supply::told::Told {
      supervisor: None,
      room: None,
    },
    run,
    ledger,
  };
  let chosen = match supplying.choose(ground, &asked).await {
    Ok(chosen) => chosen,
    Err(came) => return Ok(*came),
  };
  let claude = apart.provider == "claude-code";

  supplying
    .carry(
      ground,
      chosen,
      &asked,
      |since| match claude {
        true => Reading::StatusLine {
          place: ground.roots.place(&crate::apart_places::place_name(session)),
          since,
        },
        false => Reading::Gateway {
          run: agent.to_owned(),
          since,
        },
      },
      send,
    )
    .await
}

// Whom a send's supply is chosen for and what it is kept and told under.
struct Supplying<'a> {
  // The name the choice is kept under, which the send's own program reads it by.
  kept_as: &'a str,
  // The agent a reserved source's use is metered and told under.
  metered_as: &'a str,
  owner: Option<i64>,
  told: crate::supply::told::Told,
  run: &'a str,
  ledger: Option<i64>,
}

impl Supplying<'_> {
  // The source the send goes out on, or what the send comes to where none is left, told once.
  async fn choose(
    &self,
    ground: &Ground,
    asked: &crate::supply::Asked<'_>,
  ) -> Result<crate::supply::Chosen, Box<Came>> {
    match crate::supply::choose(ground, asked).await {
      Ok(crate::supply::Choice::Go(chosen)) => Ok(chosen),
      Ok(crate::supply::Choice::Closed(closed)) => {
        crate::supply::told::closed(
          ground,
          self.run,
          self.owner,
          None,
          asked.provider,
          asked.model,
          &self.told,
          &closed,
        )
        .await;
        Err(Came::supply_closed(&closed, false).into())
      }
      Err(refused) => Err(Came::Failed(refused.detail, None).into()),
    }
  }

  // The send carried on the source chosen for it: the choice kept, a reserved source metered while the send goes
  // and the send cancelled once it ran out, settled as it ends.
  async fn carry<F>(
    &self,
    ground: &Ground,
    chosen: crate::supply::Chosen,
    asked: &crate::supply::Asked<'_>,
    reading: impl FnOnce(i64) -> crate::supply::meter::Reading,
    send: F,
  ) -> Result<Came, Fault>
  where
    F: std::future::Future<Output = Result<Came, Fault>> + Unpin,
  {
    use crate::supply::meter;

    let (run, room) = (self.run, self.told.room);

    crate::supply::settle_choice(ground, self.kept_as, &chosen, None, &self.told).await;

    if let Some(ledger) = self.ledger
      && let Err(why) = run_ledger::mark_supply(&ground.db, ledger, chosen.source.word()).await
    {
      eprintln!("{run}: its supply source was not kept: {why}");
    }

    let Some(shared) = meter::metered(&chosen, reading(now_ms()), self.metered_as, None, room) else {
      return send.await;
    };
    let watch = meter::watch(ground, shared.clone());

    let mut send = send;
    let watch = Box::pin(watch);

    tokio::pin!(watch);

    let came = tokio::select! {
      came = &mut send => came,
      closed = &mut watch => {
        let _ = crate::queue::stops::Stops::of(ground, None).cancel(run).await;
        let came = send.await;

        crate::supply::told::closed(
          ground,
          run,
          self.owner,
          None,
          asked.provider,
          asked.model,
          &self.told,
          &closed,
        )
        .await;
        came.map(|_| Came::supply_closed(&closed, true))
      }
    };

    if let Err(why) = meter::finish(ground, &shared).await {
      eprintln!("{run}: its supply reservation was not settled: {why}");
    }

    came
  }
}

// The seat a role's send goes out as: that of the slot its session was started on, or the one its start named
// outright.
pub(crate) async fn send_seat<C: sea_orm::ConnectionTrait>(
  db: &C,
  session: &SessionId,
  apart: &Apart,
) -> Result<Option<String>, store::Fault> {
  match crate::role_agents::session_seat(db, &session.0).await {
    Ok(None) => Ok(apart.seat.clone()),
    read => read,
  }
}

/// A role session's send that its provider would not answer leaves its road blocked for the span the
/// failure's kind holds, so the next run asked of that road is carried elsewhere while the provider cannot
/// answer (`docs/provider-order.md`, 「A road that fails」). Where the send went out on a person's own source,
/// a refused credential or a limit met is that source's to wait for: the run takes its next source, and the
/// road stands open for every other run (`docs/supply.md`, 「Running out mid-send」). A send that failed for
/// anything else, its own request refused for its shape or the work having nothing to say, blocks nothing.
pub async fn left_blocked(
  ground: &Ground,
  agent: &str,
  session: &SessionId,
  apart: &Apart,
  run: &str,
  end: &SendEnd,
) {
  use crate::road::{BlockKind, Road};

  let Some(stopped) = crate::road::stopped_answering(end, run) else {
    return;
  };
  let road = Road {
    provider: apart.provider.clone(),
    model: apart.model.clone(),
    account: None,
  };
  let seat = send_seat(&ground.db, session, apart).await.ok().flatten();
  let holder = seat.unwrap_or_else(|| {
    crate::apart_places::session_agent(&ground.roots.data, agent).unwrap_or_else(|| agent.to_owned())
  });
  let on_own_source = crate::supply::chosen_for(&ground.roots.data, &holder)
    .is_some_and(|chosen| chosen.source.is_persons_own());

  if on_own_source && BlockKind::of_words(&stopped).is_some_and(|kind| kind.is_credential()) {
    eprintln!("{run}: {} refused its own source, so its road stands open", road.words());
    return;
  }

  if let Some(kind) = crate::road::leave(ground, &road, &stopped).await {
    eprintln!("{run}: its road {} left blocked for its {}", road.words(), kind.word());
  }
}

// The provider and model a supervisor's send goes out on: its one road, where the road's provider has quota
// left and can answer now (docs/supervisors.md, 「Where a supervisor's send runs」). A road that cannot
// take the send ends it closed with the sentence that says why: nothing stands in and nothing waits.
pub(super) async fn choice_of(
  ground: &Ground,
  pinned: &Pinned,
) -> Result<(&'static dyn harness_providers::Provider, String), Box<Came>> {
  let supervisor = &pinned.supervisor;
  let failed = |why: String| Box::new(Came::Failed(why, None));

  if supervisor.road().is_none() {
    return Err(failed(format!("{} names no road to go out on", supervisor.name)));
  }

  let order = supervisor.order();
  let mut ask = crate::road::Ask::of(crate::road::Row::Supervisor(&supervisor.name), "chat", &order);

  // A supervisor walks the logins its supply took, its owner's otherwise.
  let kept_as = room_settings::supply_name(&ground.db, &supervisor.name, &pinned.place)
    .await
    .map_err(|why| failed(why.detail))?;
  ask.user = crate::supply::carrying(
    crate::supply::chosen_for(&ground.roots.data, &kept_as).as_ref(),
    crate::role_agents::carrying_of(&ground.db, &supervisor.name).await,
  );
  let resolution = crate::road::resolve(ground, &ask).await.map_err(failed)?;
  let Some(road) = resolution.road() else {
    return Err(Box::new(Came::Closed {
      closing: resolution.closing(),
      sent: false,
      reason: resolution.sentence(),
    }));
  };
  let provider = harness_providers::provider(&road.provider)
    .ok_or_else(|| failed(format!("{} is no provider of this build", road.provider)))?;

  Ok((provider, road.model.clone()))
}

// Whether a room's harness session stands on another road than the one its supervisor answers on now: another
// provider or model, or a place its registration no longer holds.
pub(super) async fn harness_moved(
  ground: &Ground,
  harness: &Harness,
  provider: &dyn harness_providers::Provider,
  model: &str,
) -> bool {
  harness.road != harness_road(provider.name(), model)
    || match (&harness.placement, provider.not_registered()) {
      (Some(node), Some(_)) => registration_named(ground, model)
        .await
        .map(|held| !held.holds_node(node))
        .unwrap_or(false),
      _ => false,
    }
}

// The system prompt a supervisor's settings compose, out of the documents of the tree the process runs, for
// the provider and model it answers on, with the layers its account's standing and the delegation chain give it
// (docs/prompt-layers.md).
pub(super) async fn system_of(
  ground: &Ground,
  pinned: &Pinned,
  settings: &Settings,
  provider: &dyn harness_providers::Provider,
  model: &str,
) -> Result<String, String> {
  let chosen = one(
    &ground.db,
    "SELECT p.text FROM agent_base_prompts c JOIN base_prompts p ON p.name = c.prompt WHERE c.agent = $1",
    vec![pinned.speaker.name.clone().into()],
  )
  .await
  .map_err(|why| why.detail)?
  .and_then(|row| row.try_get::<String>("", "text").ok());
  let base = chosen.map(|text| harness_machine::supervisor_prompt::Base {
    text,
    model: model.to_owned(),
  });
  let roots = harness_machine::supervisor_prompt::Roots {
    assets: ground.code_root(),
    data: ground.roots.data.clone(),
  };
  let call_names = pinned.supervisor.call_names();
  let supervisor = harness_machine::supervisor_prompt::Supervisor {
    name: &pinned.speaker.name,
    label: pinned.supervisor.label.as_deref(),
    call_names: &call_names,
    prompts: pinned.prompts.as_deref(),
  };

  let layers = crate::prompt_layers::of_supervisor(
    &ground.db,
    &crate::apps::service(ground),
    pinned.supervisor.owner_account,
    pinned.supervisor.serves_platform,
  )
  .await?;
  let layers = room_settings::layered(&ground.db, &pinned.speaker.name, &pinned.place, layers)
    .await
    .map_err(|why| why.detail)?;

  let owner = crate::outbox::Receiver::owner_for_prompt(ground.env()).await;
  let persona =
    crate::supervisor_choices::persona(&ground.db, &pinned.speaker.name, pinned.supervisor.owner_account)
      .await
      .map_err(|why| why.to_string())?;

  let mut composition = settings.composition(&pinned.place, owner, persona);

  composition.guidance =
    crate::app_guidance::read(ground).await.map_err(|why| why.detail)?.chat.for_role(None);

  harness_machine::supervisor_prompt::system(
    &roots,
    supervisor,
    &composition,
    base.as_ref(),
    crate::lines::pieces::takes_harness(provider.name()),
    &layers,
  )
  .map_err(|why| why.to_string())
  .map(|system| (system, pinned.supervisor.owner_account))
  .map(|(system, account)| match account {
    Some(account) => format!("{}\n{system}", crate::supervisors::account_mark(account)),
    None => system,
  })
}

// The generation settings a supervisor's row holds, in the order they were saved.
pub(super) fn generation_of(settings: &Settings) -> IndexMap<String, Value> {
  settings
    .generation()
    .iter()
    .filter(|(_, value)| value.is_number() || value.is_boolean())
    .map(|(name, value)| (name.clone(), value.clone()))
    .collect()
}
