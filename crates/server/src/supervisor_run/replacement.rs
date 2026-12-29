//! The replacement a supervisor's session owes (docs/sessions.md, 「Session replacement」), written down so a
//! restart forgets none of it. The agent's one session across rooms owes one where a send found the session's
//! prompt moved, its road moved or a document reload named the agent, the word kept being why, for the journal; a
//! room's own session owes its handover where its prompt, its road moved or a reset of it was asked, kept with why
//! and what the handoff send goes out on.
//! Each is read off by what makes it while the session is quiet.

use indexmap::IndexMap;
use policy::handoff::HANDOFF;
use sea_orm::{ConnectionTrait, DatabaseConnection};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::handoff::{Due, Speaker, Why};
use super::own_rooms::Lane;
use super::sessions;
use crate::Refusal;
use crate::queue::settings;
use crate::rooms::RoomKey;
use crate::worker_session::warmth;

crate::room_key!(RoomKey {
  prefix: ROOM_PREFIX,
  mark: ':',
});
crate::room_key!(RoomKey {
  prefix: ASKED_PREFIX,
  mark: ':',
});
crate::room_key!(RoomKey {
  prefix: LOST_PREFIX,
  mark: '@',
});

fn key(agent: &str) -> String {
  format!("handoff_owed:{agent}")
}

/// Why the agent's session owes a replacement, or none where it owes none.
pub async fn owed(db: &impl ConnectionTrait, agent: &str) -> Result<Option<String>, Refusal> {
  Ok(settings::get(db, &key(agent)).await?.filter(|why| !why.is_empty()))
}

/// The replacement written down as owed, with why; one owed already keeps its first reason, unless that was
/// the cooled cache alone, which is judged again before it is made and so gives way to any other.
pub async fn owe(db: &impl ConnectionTrait, agent: &str, why: &str) -> Result<(), Refusal> {
  if owed(db, agent).await?.is_some_and(|held| held != HANDOFF.reasons.cold) {
    return Ok(());
  }

  settings::set(db, &key(agent), why).await
}

/// The debt settled: the replacement was made, or nothing was left to replace.
pub async fn settle(db: &impl ConnectionTrait, agent: &str) -> Result<(), Refusal> {
  settings::forget(db, &key(agent)).await
}

/// The family a room's own session's owed handover is kept under, by the agent and the room.
pub const ROOM_PREFIX: &str = "room_handoff_owed:";

fn room_key(agent: &str, chat_id: i64) -> String {
  format!("{ROOM_PREFIX}{agent}:{chat_id}")
}

/// The handover a room's own session owes, written down where its prompt or its road moved or a reset of it was
/// asked, with what the handoff send goes out on: the supervisor, the provider, model and system prompt the
/// session was last sent, the generation's settings, the session and its place, and why.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RoomOwed {
  pub supervisor: String,
  #[serde(default)]
  pub label: Option<String>,
  #[serde(default)]
  pub pinned_model: Option<String>,
  pub provider: String,
  pub model: String,
  pub system: String,
  #[serde(default)]
  pub generation: IndexMap<String, Value>,
  pub session: String,
  #[serde(default)]
  pub placement: Option<String>,
  /// Why the session hands over; a record written before it named one is owed for its documents.
  #[serde(default)]
  pub why: Why,
}

impl RoomOwed {
  /// What a handover owed is written down as.
  pub fn of(speaker: &Speaker, due: &Due) -> Self {
    Self {
      supervisor: speaker.name.clone(),
      label: speaker.label.clone(),
      pinned_model: speaker.pinned_model.clone(),
      provider: due.provider.name().to_owned(),
      model: due.model.clone(),
      system: due.system.clone(),
      generation: due.generation.clone(),
      session: due.session.clone(),
      placement: due.placement.clone(),
      why: due.why,
    }
  }

  /// The supervisor and the handover read back; none where its provider is one this build no longer holds.
  pub fn due(&self) -> Option<(Speaker, Due)> {
    let provider = harness_providers::provider(&self.provider)?;

    Some((
      Speaker {
        name: self.supervisor.clone(),
        label: self.label.clone(),
        pinned_model: self.pinned_model.clone(),
      },
      Due {
        provider,
        model: self.model.clone(),
        system: self.system.clone(),
        generation: self.generation.clone(),
        session: self.session.clone(),
        placement: self.placement.clone(),
        ratio: 1.0,
        why: self.why,
      },
    ))
  }
}

/// The handover a room's own session owes written down; a later finding writes over it, so the handoff send
/// goes out on the prompt the room's session was last sent.
pub async fn owe_room(
  db: &impl ConnectionTrait,
  agent: &str,
  chat_id: i64,
  owed: &RoomOwed,
) -> Result<(), Refusal> {
  let text = serde_json::to_string(owed).map_err(|why| Refusal::failed(why.to_string()))?;

  settings::set(db, &room_key(agent, chat_id), &text).await
}

/// The handover a room's own session owes, or none; a row that no longer reads is let go.
pub async fn room_owed(
  db: &impl ConnectionTrait,
  agent: &str,
  chat_id: i64,
) -> Result<Option<RoomOwed>, Refusal> {
  let Some(text) = settings::get(db, &room_key(agent, chat_id)).await? else {
    return Ok(None);
  };

  match serde_json::from_str(&text) {
    Ok(owed) => Ok(Some(owed)),
    Err(why) => {
      eprintln!(
        "supervisor {agent} in chat {chat_id}: the handover owed does not read, so it is let go: {why}"
      );
      settle_room(db, agent, chat_id).await?;

      Ok(None)
    }
  }
}

/// A room's handover settled: made, or nothing left to hand over.
pub async fn settle_room(db: &impl ConnectionTrait, agent: &str, chat_id: i64) -> Result<(), Refusal> {
  settings::forget(db, &room_key(agent, chat_id)).await
}

/// Every room whose own session owes a handover, by the agent and the room.
pub async fn rooms_owing(db: &impl ConnectionTrait) -> Result<Vec<(String, i64)>, Refusal> {
  Ok(
    settings::named(db, ROOM_PREFIX)
      .await?
      .iter()
      .filter_map(|name| {
        let (agent, chat) = name.rsplit_once(':')?;

        Some((agent.to_owned(), chat.parse().ok()?))
      })
      .collect(),
  )
}

/// The family the moment a session was last asked for its handoff is kept under, by the agent and the room, 0 for
/// the agent's one session across rooms.
pub const ASKED_PREFIX: &str = "handoff_asked:";

/// The family a session opened without its handoff is kept under, by the session's id.
pub const LOST_PREFIX: &str = "handoff_lost:";

fn lost_key(session: &str) -> String {
  format!("{LOST_PREFIX}{session}")
}

/// A supervisor's session, by the id the receiver names it by, written down as opened without the handoff it was
/// owed, with the moment, so its state says so until a send begun after it has answered (docs/sessions.md, 「A
/// restart hands the session over」).
pub async fn lose(db: &impl ConnectionTrait, session: &str) -> Result<(), Refusal> {
  settings::set(db, &lost_key(session), &crate::now_ms().to_string()).await
}

// What a mark ends in where the handoff was skipped on purpose.
const SKIPPED: &str = " skipped";

/// A session written down as `lose` writes it, at the moment `at`, its handoff skipped on purpose.
pub async fn skip(db: &impl ConnectionTrait, session: &str, at: i64) -> Result<(), Refusal> {
  settings::set(db, &lost_key(session), &format!("{at}{SKIPPED}")).await
}

/// Whether the handoff a session opened without was skipped on purpose.
pub async fn skipped(db: &impl ConnectionTrait, session: &str) -> Result<bool, Refusal> {
  Ok(settings::get(db, &lost_key(session)).await?.is_some_and(|mark| mark.ends_with(SKIPPED)))
}

/// Whether a session last answered at `answered_at` on a provider and model is past the cache lifetime the
/// provider declares for it at `now`; not where either is unknown.
pub fn cold(provider: &str, model: &str, answered_at: Option<i64>, now: i64) -> bool {
  warmth::lifetime_ms(provider, model)
    .zip(answered_at)
    .is_some_and(|(lifetime, at)| !warmth::warm(at, now, lifetime))
}

// Whether a reset waiting for the session asks it for its note whatever its cache: a person pressed it, or it
// is clean and the session consolidates.
async fn asks_anyway(db: &DatabaseConnection, agent: &str, room: Option<i64>) -> Result<bool, Refusal> {
  Ok(
    sessions::waiting_reset(db, agent, room)
      .await?
      .is_some_and(|reset| reset.clean || !reset.saved),
  )
}

/// Whether the session a lane holds is replaced without being asked for its handoff.
pub async fn unasked(db: &DatabaseConnection, lane: Lane<'_>) -> Result<bool, Refusal> {
  if asks_anyway(db, lane.agent(), lane.reset_room()).await? {
    return Ok(false);
  }

  let Some((provider, model)) = lane.last_answered(db).await else { return Ok(false) };

  Ok(cold(&provider, &model, lane.answered_at(db).await?, crate::now_ms()))
}

/// Whether a room's own session is replaced without being asked, on the provider and model its handover owes.
pub async fn room_unasked(
  db: &DatabaseConnection,
  agent: &str,
  chat_id: i64,
  provider: &str,
  model: &str,
) -> Result<bool, Refusal> {
  if asks_anyway(db, agent, Some(chat_id)).await? {
    return Ok(false);
  }

  Ok(cold(provider, model, sessions::answered_at(db, agent, chat_id).await?, crate::now_ms()))
}

/// Whether the replacement a lane's next send makes, owed or reset, skips its handoff.
pub async fn skips_next(db: &DatabaseConnection, lane: Lane<'_>) -> Result<bool, Refusal> {
  // A debt for the cooled cache alone is never made by a send, so it says nothing of the next one.
  let replaced = owed(db, &lane.session()).await?.is_some_and(|why| why != HANDOFF.reasons.cold)
    || sessions::waiting_reset(db, lane.agent(), lane.reset_room()).await?.is_some();

  Ok(replaced && unasked(db, lane).await?)
}

/// Whether a supervisor's session was opened without the handoff it was owed and no send begun since has answered.
pub async fn lost(db: &impl ConnectionTrait, session: &str) -> Result<bool, Refusal> {
  Ok(settings::get(db, &lost_key(session)).await?.is_some())
}

/// A send of the session begun at `began` answered: a handoff lost before it began is told no more, since that
/// send was the one the receiver opened on what it keeps; one lost while it ran, under the send itself, is told
/// to the next.
pub async fn answered_since(db: &impl ConnectionTrait, session: &str, began: i64) -> Result<(), Refusal> {
  let at = settings::get(db, &lost_key(session))
    .await?
    .and_then(|mark| mark.strip_suffix(SKIPPED).unwrap_or(&mark).parse::<i64>().ok());

  match at {
    Some(at) if at < began => settings::forget(db, &lost_key(session)).await,
    _ => Ok(()),
  }
}
