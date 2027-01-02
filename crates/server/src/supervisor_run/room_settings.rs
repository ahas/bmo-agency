//! What a room keeps over its supervisor's settings for the sessions that answer in it (docs/supervisors.md,
//! 「A room's own settings」). They are found by the key of the place such a session's program stands in, never
//! by the supervisor's name alone, so the main session and every other room read the supervisor's row as it is.

use harness_machine::supervisor_prompt::{Layers, project};
use sea_orm::{ConnectionTrait, DatabaseConnection, TransactionTrait};
use serde::{Deserialize, Serialize};
use store::{Fault, all, one, run};

use super::own_rooms::{place_named, talk_place_room};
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
crate::room_one_per_agent!(OnePerRoom {
  table: "live_talk_settings_rooms",
});

/// One room's settings of one supervisor; an empty one follows the supervisor's.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RoomSettings {
  /// The provider and model the room's sessions go out on first.
  pub model: Option<(String, String)>,
  pub effort: Option<String>,
  /// What the project adds to the system prompt of the room's sessions.
  pub instructions: Option<String>,
  pub extensions: Extensions,
}

/// The skills and MCP servers a room adds to what its supervisor is handed, or takes away from it.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Extensions {
  #[serde(default)]
  pub skills: Changes,
  #[serde(default)]
  pub mcp: Changes,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Changes {
  #[serde(default)]
  pub added: Vec<Item>,
  #[serde(default)]
  pub removed: Vec<Item>,
}

/// One skill or MCP server, built in or one the supervisor owner's account attaches.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Item {
  pub name: String,
  pub built_in: bool,
}

impl Changes {
  pub fn is_empty(&self) -> bool {
    self.added.is_empty() && self.removed.is_empty()
  }

  /// The names added of the built-ins, or of the account's.
  pub fn added(&self, built_in: bool) -> impl Iterator<Item = &String> {
    named(&self.added, built_in)
  }

  /// The names taken away of the built-ins, or of the account's.
  pub fn removed(&self, built_in: bool) -> impl Iterator<Item = &String> {
    named(&self.removed, built_in)
  }
}

fn named(items: &[Item], built_in: bool) -> impl Iterator<Item = &String> {
  items.iter().filter(move |item| item.built_in == built_in).map(|item| &item.name)
}

/// The settings the place of `agent`'s program reads; none for a place that is no room's and for a room that
/// keeps none. A live talk's places read those of the room its last start named, where it named one.
pub async fn at<C: ConnectionTrait>(
  db: &C,
  agent: &str,
  place: &str,
) -> Result<Option<RoomSettings>, Fault> {
  match place_named(place)
    .filter(|(of, _)| *of == agent)
    .and_then(|(_, room)| room.parse::<i64>().ok())
  {
    Some(chat_id) => {
      let named = match talk_place_room(place) {
        Some(_) => pointed(db, agent, chat_id).await?,
        None => None,
      };

      kept(db, agent, named.unwrap_or(chat_id)).await
    }
    None => Ok(None),
  }
}

/// The room whose settings the live talk of `chat_id` reads from now on in place of its own; none has it read
/// its own.
pub async fn point_live<C: ConnectionTrait>(
  db: &C,
  agent: &str,
  chat_id: i64,
  settings_room: Option<i64>,
) -> Result<(), Fault> {
  match settings_room {
    Some(settings_room) => run(
      db,
      r#"INSERT INTO "live_talk_settings_rooms" ("agent", "chat_id", "settings_chat_id") VALUES ($1, $2, $3)
           ON CONFLICT ("agent", "chat_id") DO UPDATE SET "settings_chat_id" = $3"#,
      vec![agent.into(), chat_id.into(), settings_room.into()],
    )
    .await?,
    None => {
      run(
        db,
        r#"DELETE FROM "live_talk_settings_rooms" WHERE "agent" = $1 AND "chat_id" = $2"#,
        vec![agent.into(), chat_id.into()],
      )
      .await?
    }
  };

  Ok(())
}

async fn pointed<C: ConnectionTrait>(db: &C, agent: &str, chat_id: i64) -> Result<Option<i64>, Fault> {
  let row = one(
    db,
    r#"SELECT "settings_chat_id" FROM "live_talk_settings_rooms" WHERE "agent" = $1 AND "chat_id" = $2"#,
    vec![agent.into(), chat_id.into()],
  )
  .await?;

  Ok(row.map(|row| row.try_get("", "settings_chat_id")).transpose()?)
}

/// The settings a room keeps of one supervisor, none where it keeps none.
pub async fn kept<C: ConnectionTrait>(
  db: &C,
  agent: &str,
  chat_id: i64,
) -> Result<Option<RoomSettings>, Fault> {
  let row = one(
    db,
    r#"SELECT "provider", "model", "effort", "instructions", "extensions" FROM "room_session_settings"
         WHERE "agent" = $1 AND "chat_id" = $2"#,
    vec![agent.into(), chat_id.into()],
  )
  .await?;
  let Some(row) = row else { return Ok(None) };
  let text = |column: &str| row.try_get::<Option<String>>("", column);

  Ok(Some(RoomSettings {
    model: text("provider")?.zip(text("model")?),
    effort: text("effort")?,
    instructions: text("instructions")?,
    extensions: match text("extensions")? {
      Some(held) => serde_json::from_str(&held).map_err(|why| {
        Fault::new(format!("the extensions of {agent} in chat {chat_id} do not read: {why}"))
      })?,
      None => Extensions::default(),
    },
  }))
}

/// The supervisors a room keeps settings of, in order of their names.
pub async fn supervisors_of<C: ConnectionTrait>(db: &C, chat_id: i64) -> Result<Vec<String>, Fault> {
  all(
    db,
    r#"SELECT "agent" FROM "room_session_settings" WHERE "chat_id" = $1 ORDER BY "agent""#,
    vec![chat_id.into()],
  )
  .await?
  .iter()
  .map(|row| Ok(row.try_get("", "agent")?))
  .collect()
}

/// `next` written in place of what the room keeps of `agent`, the row taken away where it sets nothing; false,
/// and nothing written, where the room no longer keeps `held`, which the change was judged against.
pub async fn replace(
  db: &DatabaseConnection,
  agent: &str,
  chat_id: i64,
  held: &RoomSettings,
  next: &RoomSettings,
) -> Result<bool, Fault> {
  let written = db.begin().await?;

  // Two changes of one row take their turns, whether or not the row stands yet.
  run(
    &written,
    "SELECT pg_advisory_xact_lock(hashtextextended($1, 0))",
    vec![format!("room_session_settings:{chat_id}:{agent}").into()],
  )
  .await?;

  if kept(&written, agent, chat_id).await?.unwrap_or_default() != *held {
    return Ok(false);
  }

  if *next == RoomSettings::default() {
    forget(&written, agent, chat_id).await?;
  } else {
    let extensions = (next.extensions != Extensions::default())
      .then(|| serde_json::to_string(&next.extensions))
      .transpose()
      .map_err(|why| Fault::new(why.to_string()))?;
    let (provider, model) = next.model.clone().unzip();

    run(
      &written,
      r#"INSERT INTO "room_session_settings"
           ("agent", "chat_id", "instructions", "provider", "model", "effort", "extensions", "changed_at")
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8)
         ON CONFLICT ("agent", "chat_id") DO UPDATE SET "instructions" = $3, "provider" = $4, "model" = $5,
           "effort" = $6, "extensions" = $7, "changed_at" = $8"#,
      vec![
        agent.into(),
        chat_id.into(),
        next.instructions.clone().into(),
        provider.into(),
        model.into(),
        next.effort.clone().into(),
        extensions.into(),
        crate::now_ms().into(),
      ],
    )
    .await?;
  }

  written.commit().await?;

  Ok(true)
}

/// What a room keeps of `agent` taken away, so it follows the supervisor in everything.
pub async fn forget<C: ConnectionTrait>(db: &C, agent: &str, chat_id: i64) -> Result<(), Fault> {
  run(
    db,
    r#"DELETE FROM "room_session_settings" WHERE "agent" = $1 AND "chat_id" = $2"#,
    vec![agent.into(), chat_id.into()],
  )
  .await?;

  Ok(())
}

/// The layers of a prompt composed for `place`, with what its room adds: nothing where the organisation
/// withholds the person's own instructions.
pub async fn layered<C: ConnectionTrait>(
  db: &C,
  agent: &str,
  place: &str,
  mut layers: Layers,
) -> Result<Layers, Fault> {
  if !layers.personal_withheld {
    layers.project = at(db, agent, place)
      .await?
      .and_then(|own| own.instructions)
      .and_then(|instructions| project(&instructions));
  }

  Ok(layers)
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
