//! Whether each free agent can be used now, and the state of every registration and node an agent stands on
//! (docs/agent-control.md, 「An agent that cannot be used now」 and 「A registration's and a node's change are told to
//! the owner」): read once a minute by the queue's pass, the reasons the system's own, said with their figures.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use policy::fill_marks;
use policy::job_notices::JOB_NOTICES;
use sea_orm::DatabaseConnection;
use serde_json::{Value, json};

use crate::control::registry::{self, Registration};
use crate::outbox::{self, Keep, Notice, Receiver};
use crate::peak_hours::{self, Peaks};
use crate::queue::orderer::Orderer;
use crate::queue::settings;
use crate::role_agents::RoleAgent;

/// The settings rows the last state told of a registration and of a node stand in, its name after the prefix.
pub const MODEL_STATE_PREFIX: &str = "model_state:";
pub const NODE_LINK_PREFIX: &str = "node_link:";

/// What one pass read: why each agent that cannot be used now cannot, by its name; the state of each
/// registration, by its name; and whether each node's link is heard, by the node.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Reading {
  pub unusable: BTreeMap<String, String>,
  /// The agents switched on that rest for their provider's peak hours, by name, with when each is free of them, in
  /// epoch seconds. Whoever's an agent is, it is here.
  pub peak: BTreeMap<String, i64>,
  /// The agents held back because their engine already serves all of its runs at once, by name. One of these is
  /// unusable too; it is named apart because it is the one shared cause a seat waits for, and because a seat
  /// whose engine is full asks for nothing of its own.
  pub limited: BTreeSet<String>,
  pub registrations: BTreeMap<String, String>,
  /// The registrations on and placed whose health was not read, since no agent's road names them or their
  /// engine gave no answer: what they stand at is not known, so their kept state stands.
  pub unread: BTreeSet<String>,
  pub nodes: BTreeMap<String, bool>,
}

/// The state words a registration is kept and told under.
pub mod state {
  pub const ON: &str = "on";
  pub const OFF: &str = "off";
  pub const NO_ADDRESS: &str = "no-address";
  pub const CARD_HELD: &str = "card-held";
  pub const ASIDE: &str = "aside";
  /// What a registration added or removed moved from or to.
  pub const ABSENT: &str = "absent";
}

/// Why a registration holds a run back now as a registration reads it, by itself: gone, switched off or placed
/// nowhere; none where it may take one, so far as its row says.
pub fn row_unusable(name: &str, held: Option<&Registration>) -> Option<String> {
  let words = &JOB_NOTICES.reasons.unusable;

  match held {
    None => Some(fill_marks(&words.registration_gone, &[("model", name)])),
    Some(held) if !held.enabled => Some(fill_marks(&words.registration_off, &[("model", name)])),
    Some(held) if !held.offered() => Some(fill_marks(&words.registration_unplaced, &[("model", name)])),
    Some(_) => None,
  }
}

/// The state word of a registration as its row and, where asked, its health say it.
pub fn state_of(held: &Registration, aside: Option<&str>) -> &'static str {
  if !held.enabled {
    return state::OFF;
  }

  if !held.offered() {
    return state::NO_ADDRESS;
  }

  match aside {
    Some(_) if held.card_service.is_some() => state::CARD_HELD,
    Some(_) => state::ASIDE,
    None => state::ON,
  }
}

/// Why a registration's health holds a run back: the master's held placement or the engine's own reason; none
/// where nothing stands aside.
pub fn health_unusable(held: &Registration, aside: Option<&str>) -> Option<String> {
  let words = &JOB_NOTICES.reasons.unusable;
  let reason = aside?;

  Some(match &held.card_service {
    Some(service) => fill_marks(&words.card_held, &[("model", &held.name), ("service", service)]),
    None => fill_marks(&words.engine_aside, &[("model", &held.name), ("reason", reason)]),
  })
}

/// Whether a registration's most runs are met by `runs` jobs at work on it: why, where they are.
pub fn most_runs_met(held: &Registration, runs: usize) -> Option<String> {
  let most = held.most_at_once()?;

  (i64::try_from(runs).unwrap_or(i64::MAX) >= most).then(|| {
    fill_marks(
      &JOB_NOTICES.reasons.unusable.most_runs,
      &[("model", &held.name), ("most", &most.to_string()), ("runs", &runs.to_string())],
    )
  })
}

// The moment a block opens, as the time of day it is said in.
fn moment(at: i64) -> String {
  chrono::DateTime::from_timestamp_millis(at)
    .map(|moment| moment.with_timezone(&chrono::Local).format("%H:%M").to_string())
    .unwrap_or_default()
}

/// One reading: every agent among `agents` switched on, of the deployment's own account and naming a road, not
/// among `carrying`, judged in the order the document gives; every registration's state, its health asked for
/// those an agent's road names; and every node an agent's home or a registration's address names.
pub async fn read(
  db: &DatabaseConnection,
  data: &Path,
  agents: &[RoleAgent],
  carrying: &[String],
) -> Reading {
  let now = crate::now_ms();
  let words = &JOB_NOTICES.reasons.unusable;
  let held = registry::registrations(db).await.unwrap_or_else(|why| {
    eprintln!("queue: the registrations were not read: {}", why.error);
    vec![]
  });
  let on_road = |agent: &RoleAgent| {
    (agent.provider.as_deref() == Some(registry::PROVIDER))
      .then(|| agent.model.clone())
      .flatten()
  };
  let named: BTreeSet<String> = agents.iter().filter(|agent| agent.enabled).filter_map(on_road).collect();
  let mut aside: BTreeMap<String, String> = BTreeMap::new();
  let mut reading = Reading::default();

  for registration in &held {
    let placed = registration.enabled && registration.offered();
    let health = match placed && named.contains(&registration.name) {
      true => registry::registration_health(db, data, &registration.name).await.ok().flatten(),
      false => None,
    };

    if placed && health.is_none() {
      reading.unread.insert(registration.name.clone());
    }

    if let Some(said) = health.and_then(|health| health.aside) {
      aside.insert(registration.name.clone(), said.reason);
    }

    if !reading.unread.contains(&registration.name) {
      let state = state_of(registration, aside.get(&registration.name).map(String::as_str));

      reading.registrations.insert(registration.name.clone(), state.to_owned());
    }

    for address in &registration.addresses {
      reading
        .nodes
        .insert(address.node.clone(), crate::watches::links::link_heard(data, &address.node));
    }
  }

  for node in agents.iter().filter(|agent| agent.enabled).filter_map(|agent| agent.home_node.as_ref()) {
    reading.nodes.insert(node.clone(), crate::watches::links::link_heard(data, node));
  }

  // The runs at work on each registration an agent's road names, each a send on the model, counted as a slot
  // request's admission counts them, so an agent working two sends at once counts two.
  let mut runs: BTreeMap<String, usize> = BTreeMap::new();

  for model in &named {
    let at_work = crate::order_run::dispatch::runs_at_work_on(db, model).await.unwrap_or_else(|why| {
      eprintln!("queue: the runs at work on {model} were not read: {why}");
      0
    });

    runs.insert(model.clone(), usize::try_from(at_work).unwrap_or_default());
  }

  let peaks = Peaks::read(db, agents).await.unwrap_or_else(|why| {
    eprintln!("queue: the peak hours were not read: {}", why.error);
    Peaks::default()
  });
  let second = peak_hours::now();

  reading.peak = agents
    .iter()
    .filter(|agent| agent.enabled)
    .filter_map(|agent| peaks.rests(agent, second).map(|until| (agent.name.clone(), until)))
    .collect();

  for agent in agents {
    let (Some(provider), Some(model)) = (agent.provider.as_deref(), agent.model.as_deref()) else {
      continue;
    };

    if !agent.enabled
      || agent.owner_account.is_some()
      || agent.owner_unit.is_some()
      || carrying.contains(&agent.name)
    {
      continue;
    }

    let why = if let Some(node) =
      agent.home_node.as_deref().filter(|node| reading.nodes.get(*node) != Some(&true))
    {
      Some(fill_marks(&words.node_unheard, &[("node", node)]))
    } else if !crate::control::harness::provider_enabled(db, provider).await.unwrap_or(true) {
      Some(fill_marks(&words.provider_off, &[("provider", provider)]))
    } else if let Some(block) =
      crate::queue::routes::standing_block(db, &format!("{provider}::{model}"), now)
        .await
        .ok()
        .flatten()
    {
      Some(fill_marks(
        &words.road_blocked,
        &[
          ("road", &format!("{provider}/{model}")),
          ("until", &moment(block.until)),
          ("reason", &block.reason),
        ],
      ))
    } else if provider == registry::PROVIDER {
      let registration = held.iter().find(|one| one.name == model);

      row_unusable(model, registration).or_else(|| {
        let registration = registration?;

        health_unusable(registration, aside.get(model).map(String::as_str))
          .or_else(|| most_runs_met(registration, runs.get(model).copied().unwrap_or_default()))
      })
    } else {
      None
    };

    if let Some(why) = why {
      reading.unusable.insert(agent.name.clone(), why);
    }

    if provider == registry::PROVIDER
      && held.iter().find(|one| one.name == *model).is_some_and(|registration| {
        most_runs_met(registration, runs.get(model).copied().unwrap_or_default()).is_some()
      })
    {
      reading.limited.insert(agent.name.clone());
    }
  }

  reading
}

/// What the seat's own engine serves at once, where its road is a registration with a number of its own: the
/// registration, its ceiling and the runs at work on it now (docs/own-llm.md, 「What a registration holds」).
pub async fn road_limit(
  db: &DatabaseConnection,
  agent: &RoleAgent,
) -> Result<Option<(String, i64, usize)>, crate::Refusal> {
  if agent.provider.as_deref() != Some(registry::PROVIDER) {
    return Ok(None);
  }

  let Some(model) = agent.model.as_deref() else { return Ok(None) };
  let Some(registration) = registry::registrations(db)
    .await
    .unwrap_or_default()
    .into_iter()
    .find(|one| one.name == model)
    .filter(|one| one.most_at_once().is_some())
  else {
    return Ok(None);
  };
  let at_work = crate::order_run::dispatch::runs_at_work_on(db, model).await.unwrap_or_default();

  Ok(Some((
    registration.name.clone(),
    registration.most_at_once().unwrap_or_default(),
    usize::try_from(at_work).unwrap_or_default(),
  )))
}

// The agents a registration or a node stands under, named for its notice: the agents whose road is the
// registration, or whose home is the node.
fn agents_on(agents: &[RoleAgent], on: impl Fn(&RoleAgent) -> bool) -> String {
  let named: Vec<&str> = agents.iter().filter(|agent| on(agent)).map(|agent| agent.name.as_str()).collect();

  if named.is_empty() { JOB_NOTICES.none_named.clone() } else { named.join(", ") }
}

/// An instruction about no one item, of the kind `event` with no number after it, told to `to`: its room and its
/// supervisor, or where the receiver places it where it names neither.
pub fn owner_instruction(event: &str, key: &str, summary: String, order: String, to: &Orderer) -> Value {
  crate::outbox::tagged(json!({
    "room": to.room,
    "said": { "order": crate::outbox::one_line(order) },
    "agentName": to.ordered_by,
    "sort": "job",
    "kind": key,
    "summary": summary,
    "events": [event],
    "run": Value::Null,
  }))
}

/// Each registration's and each node's change since the state kept for it told once to the account that owns it, a
/// node's being the account it is the machine of, and to the deployment's owner where none does, and the state kept
/// anew. The notice names the global seats of that account alone. An account with nobody to tell is told nothing and
/// its state kept; one that could not be read keeps its old state, to be told by a later pass. A registration that
/// appears or goes is told as moving from or to `absent`, once a state of one has been kept before; a node first
/// read keeps its state and tells nothing, and one no longer read lets its row go. A registration whose health was
/// not read keeps its state. A deployment that names no receiver keeps and tells nothing.
pub async fn tell_changes(
  db: &DatabaseConnection,
  vars: &BTreeMap<String, String>,
  reading: &Reading,
  agents: &[RoleAgent],
) -> Result<(), String> {
  let Some(receiver) = Receiver::of(vars) else { return Ok(()) };
  let platform = crate::supervisors::every(db)
    .await
    .map_err(|why| why.to_string())?
    .into_iter()
    .find(|supervisor| supervisor.serves_platform)
    .and_then(|supervisor| supervisor.owner_account);

  let fault = |why: crate::Refusal| why.detail;
  let model_owners: BTreeMap<String, Option<i64>> = registry::registrations(db)
    .await
    .map_err(|why| why.error)?
    .into_iter()
    .map(|registration| (registration.name, registration.owner_account))
    .collect();
  let link =
    |heard: bool| if heard { JOB_NOTICES.link_heard.clone() } else { JOB_NOTICES.link_lost.clone() };
  let kept_models = settings::named(db, MODEL_STATE_PREFIX).await.map_err(fault)?;
  let models_kept = !kept_models.is_empty();
  // Each change as its prefix, its name, the state it reached, and whether a name first read tells.
  let mut now: Vec<(&str, String, String, bool)> = reading
    .registrations
    .iter()
    .map(|(name, state)| (MODEL_STATE_PREFIX, name.clone(), state.clone(), models_kept))
    .collect();

  now.extend(
    reading
      .nodes
      .iter()
      .map(|(node, heard)| (NODE_LINK_PREFIX, node.clone(), link(*heard), false)),
  );

  for name in kept_models {
    if !reading.registrations.contains_key(&name) && !reading.unread.contains(&name) {
      now.push((MODEL_STATE_PREFIX, name, state::ABSENT.to_owned(), false));
    }
  }

  // A registration on and placed whose health was never read is kept as on, so its first change is told as one.
  for name in &reading.unread {
    let key = format!("{MODEL_STATE_PREFIX}{name}");

    if settings::get(db, &key).await.map_err(fault)?.is_none() {
      settings::set(db, &key, state::ON).await.map_err(fault)?;
    }
  }

  for name in settings::named(db, NODE_LINK_PREFIX).await.map_err(fault)? {
    if !reading.nodes.contains_key(&name) {
      settings::forget(db, &format!("{NODE_LINK_PREFIX}{name}")).await.map_err(fault)?;
    }
  }

  for (prefix, name, state, first_tells) in now {
    let key = format!("{prefix}{name}");
    let kept = settings::get(db, &key).await.map_err(fault)?;

    if kept.as_deref() == Some(state.as_str()) {
      continue;
    }

    let was = match kept {
      Some(was) => Some(was),
      None if first_tells => Some(state::ABSENT.to_owned()),
      None => None,
    };

    if let Some(was) = was {
      let owner = match prefix == MODEL_STATE_PREFIX {
        true => model_owners.get(&name).copied().flatten(),
        false => crate::person_nodes::machine_owner(db, &name).await.map_err(fault)?,
      };
      let to = match owner {
        Some(account) => Orderer::of_account(db, &receiver, account).await,
        None => Ok(Some(Orderer::default())),
      };

      match to {
        Ok(Some(to)) => {
          // The global seats of the account told; a seat of no account is the platform's.
          let theirs = |agent: &RoleAgent| {
            agent.counted_place() == crate::queue::GLOBAL_PLACE
              && agent.owner_unit.is_none()
              && agent.owner_account.or(platform) == owner.or(platform)
          };
          let (event, order, on) = if prefix == MODEL_STATE_PREFIX {
            let named = agents_on(agents, |agent| {
              theirs(agent)
                && agent.provider.as_deref() == Some(registry::PROVIDER)
                && agent.model.as_deref() == Some(name.as_str())
            });

            ("model-state", &JOB_NOTICES.model_state_order, named)
          } else {
            (
              "node-link",
              &JOB_NOTICES.node_link_order,
              agents_on(agents, |agent| theirs(agent) && agent.home_node.as_deref() == Some(name.as_str())),
            )
          };
          let order =
            fill_marks(order, &[("name", &name), ("was", &was), ("now", &state), ("agents", &on)]);
          let body = owner_instruction(
            event,
            &format!("{event}:{name}"),
            format!("{name} is now {state}"),
            order,
            &to,
          );

          outbox::owe(db, vars, Notice::instruction(body, Keep::Once)).await?;
          println!("queue: {name} moved from {was} to {state}, owed to its owner");
        }
        Ok(None) => println!("queue: {name} moved from {was} to {state}, its owner has nobody to tell"),
        Err(why) => {
          eprintln!("queue: whom to tell that {name} is now {state} was not read: {why}");
          continue;
        }
      }
    }

    match state == state::ABSENT {
      true => settings::forget(db, &key).await.map_err(fault)?,
      false => settings::set(db, &key, &state).await.map_err(fault)?,
    }
  }

  Ok(())
}
