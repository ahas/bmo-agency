//! What a room keeps over its supervisor's settings for the sessions that answer in it (docs/supervisors.md,
//! 「A room's own settings」). They are found by the key of the place such a session's program stands in, never
//! by the supervisor's name alone, so the main session and every other room read the supervisor's row as it is.

use sea_orm::ConnectionTrait;
use store::{Fault, one};

use super::own_rooms::place_named;
use crate::control::claude_accounts::Judging;
use crate::control::harness::levels;
use crate::order::Entry;
use crate::places::Ground;
use crate::road::Road;
use crate::rooms::OnePerRoom;
use crate::supervisors::Supervisor;

crate::room_one_per_agent!(OnePerRoom {
  table: "room_session_settings",
});

/// One room's settings of one supervisor; an empty one follows the supervisor's.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RoomSettings {
  /// The provider and model the room's sessions go out on first.
  pub model: Option<(String, String)>,
  pub effort: Option<String>,
}

/// The settings the place of `agent`'s program reads; none for a place that is no room's and for a room that
/// keeps none.
pub async fn at<C: ConnectionTrait>(
  db: &C,
  agent: &str,
  place: &str,
) -> Result<Option<RoomSettings>, Fault> {
  let Some(chat_id) = place_named(place)
    .filter(|(of, _)| *of == agent)
    .and_then(|(_, room)| room.parse::<i64>().ok())
  else {
    return Ok(None);
  };
  let row = one(
    db,
    r#"SELECT "provider", "model", "effort" FROM "room_session_settings" WHERE "agent" = $1 AND "chat_id" = $2"#,
    vec![agent.into(), chat_id.into()],
  )
  .await?;
  let Some(row) = row else { return Ok(None) };
  let text = |column: &str| row.try_get::<Option<String>>("", column);

  Ok(Some(RoomSettings {
    model: text("provider")?.zip(text("model")?),
    effort: text("effort")?,
  }))
}

/// The supervisor as the program in `place` reads it: its row, with the roads the room's model and effort make
/// of its own.
pub async fn supervisor_at(ground: &Ground, agent: &str, place: &str) -> Result<Option<Supervisor>, Fault> {
  let Some(supervisor) = crate::supervisors::named(&ground.db, agent).await? else {
    return Ok(None);
  };

  match at(&ground.db, agent, place).await? {
    Some(own) if own.model.is_some() || own.effort.is_some() => {
      Ok(Some(laid(ground, supervisor, own).await))
    }
    _ => Ok(Some(supervisor)),
  }
}

/// The name the supply of a send in `place` is kept under: the place's own where its room names a model, since
/// that send's provider may differ from the one the supervisor's other sends go out on, and the supervisor's
/// otherwise.
pub async fn supply_name<C: ConnectionTrait>(db: &C, agent: &str, place: &str) -> Result<String, Fault> {
  let own_model = at(db, agent, place).await?.is_some_and(|own| own.model.is_some());

  Ok(if own_model { place } else { agent }.to_owned())
}

// The room's model as the first road and the supervisor's roads behind it in the order they are walked; an
// effort the model does not take is left to the model's default.
async fn laid(ground: &Ground, mut supervisor: Supervisor, own: RoomSettings) -> Supervisor {
  let mut roads = supervisor.roads();
  let first = roads.first().cloned();
  let head = match own.model {
    Some((provider, model)) => Some(road_to(&roads, provider, model)),
    None => first.clone(),
  };
  let Some(mut head) = head else { return supervisor };

  head.effort = own.effort.or_else(|| first.and_then(|road| road.effort));

  if let Some(effort) = &head.effort
    && let Some(provider) = harness_providers::provider(&head.provider)
    && !levels(Judging::of(ground), &ground.machine(), provider, &head.model)
      .await
      .contains(effort)
  {
    head.effort = None;
  }

  let taken = Road::of(&head);

  roads.retain(|road| !taken.names(road));
  supervisor.road = Some(head);
  supervisor.later = roads;
  supervisor.road_in_use = None;

  supervisor
}

// The entry for a model: the supervisor's own where one of its roads is on it, else a bare one on the login its
// first road of that provider names.
fn road_to(roads: &[Entry], provider: String, model: String) -> Entry {
  if let Some(held) = roads.iter().find(|road| road.provider == provider && road.model == model) {
    return held.clone();
  }

  let account = roads
    .iter()
    .find(|road| road.provider == provider)
    .and_then(|road| road.account.clone());

  Entry {
    provider,
    account,
    model,
    effort: None,
    thinking: None,
    thinking_budget: None,
    answer_tokens: None,
    advisor: None,
    subagent_model: None,
  }
}
