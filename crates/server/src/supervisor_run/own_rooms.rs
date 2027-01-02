//! The programs a supervisor's rooms keep of their own (docs/supervisors.md, 「A room with a program of its
//! own」): a room's session id, `<supervisor>@own-<room>`, names the room and its supervisor, and the place its
//! program stands in is keyed `own-<room>_<supervisor>`, a plain name the place folder and the lock take as it
//! is, which no supervisor's name can be, since none holds an underscore, and no checkout's key, which begins
//! with its own mark. The session that answers a room's live talk apart from the supervisor's own is named the
//! same way, `<supervisor>@live-<room>` in the place `live-<room>_<supervisor>`, and keeps its row in the same
//! table without being one of the rooms with a program of their own. The program that says a talk's first words
//! stands in the place `first-<room>_<supervisor>`, with no row of its own.

use std::path::Path;

use sea_orm::{ConnectionTrait, DatabaseConnection};
use store::{one, run};

use super::run::{Release, take_down_in};
use crate::Refusal;
use crate::places::Ground;
use crate::watches::links;

/// The mark after a session id's last `@` that names a room with a program of its own.
const SESSION_MARK: &str = "own-";

/// The mark a place of a room's own program begins with.
const PLACE_MARK: &str = "own-";

/// The mark of a live talk's own session, in its id and in its place alike.
const LIVE_MARK: &str = "live-";

/// The mark a place of a talk's first words' program begins with.
const FIRST_MARK: &str = "first-";

/// The id of a supervisor's session that answers a room's live talk apart from its own.
pub fn live_session_id(agent: &str, room: &str) -> String {
  format!("{agent}@{LIVE_MARK}{room}")
}

/// The room a session id's part after its last `@` names as a live talk's; none for any other.
pub fn live_room_marked(marker: &str) -> Option<&str> {
  marker.strip_prefix(LIVE_MARK).filter(|room| is_room(room))
}

/// The key of the place a live talk's own program stands in.
pub fn live_place_key(agent: &str, room: &str) -> String {
  format!("{LIVE_MARK}{room}_{agent}")
}

/// The room of the live talk whose own program stands in the place a key names; none for any other place.
pub fn live_place_room(key: &str) -> Option<&str> {
  key.starts_with(LIVE_MARK).then(|| place_named(key)).flatten().map(|(_, room)| room)
}

/// The key of the place the program saying a talk's first words stands in.
pub fn first_place_key(agent: &str, room: &str) -> String {
  format!("{FIRST_MARK}{room}_{agent}")
}

/// The room of the talk whose first words' program stands in the place a key names; none for any other place.
pub fn first_place_room(key: &str) -> Option<&str> {
  key.starts_with(FIRST_MARK).then(|| place_named(key)).flatten().map(|(_, room)| room)
}

/// The room of the talk a place serves, its own session's or its first words' alike.
pub fn talk_place_room(key: &str) -> Option<&str> {
  live_place_room(key).or_else(|| first_place_room(key))
}

fn is_room(room: &str) -> bool {
  !room.is_empty() && room.bytes().all(|byte| byte.is_ascii_digit() || byte == b'-')
}

/// The id of a supervisor's session in a room with a program of its own.
pub fn session_id(agent: &str, room: &str) -> String {
  format!("{agent}@{SESSION_MARK}{room}")
}

/// The room a session id's part after its last `@` names as one with a program of its own; none for any other.
pub fn room_marked(marker: &str) -> Option<&str> {
  marker.strip_prefix(SESSION_MARK).filter(|room| is_room(room))
}

/// The key of the place a supervisor's program of one room stands in.
pub fn place_key(agent: &str, room: &str) -> String {
  format!("{PLACE_MARK}{room}_{agent}")
}

/// Whether a place key is a live talk's.
pub fn is_live_place(key: &str) -> bool {
  key.starts_with(LIVE_MARK) && place_named(key).is_some()
}

/// The supervisor and the room a place key names, where it is the key of a room's own program, of a live
/// talk's or of its first words'.
pub fn place_named(key: &str) -> Option<(&str, &str)> {
  let marked = [PLACE_MARK, LIVE_MARK, FIRST_MARK].iter().find_map(|mark| key.strip_prefix(mark))?;
  let (room, agent) = marked.split_once('_')?;

  (!agent.is_empty() && is_room(room)).then_some((agent, room))
}

/// The supervisor a place stands for: the one a room's own or a live talk's program is of, or the place's own
/// name.
pub fn supervisor_of(key: &str) -> &str {
  place_named(key).map_or(key, |(agent, _)| agent)
}

/// The key of every place a supervisor's programs stand in now: its main place first, then the places of its
/// rooms' own programs and live talks, as their folders stand under the agent places.
pub fn places_of(data: &Path, agent: &str) -> Vec<String> {
  let suffix = format!("_{agent}");
  let mut own: Vec<String> = std::fs::read_dir(crate::lines::place::places_dir(data))
    .into_iter()
    .flatten()
    .flatten()
    .map(|entry| entry.file_name().to_string_lossy().into_owned())
    .filter(|name| name.ends_with(&suffix) && place_named(name).is_some_and(|(of, _)| of == agent))
    .collect();

  own.sort();
  std::iter::once(agent.to_owned()).chain(own).collect()
}

/// The key of the place a room's sends stand in, as the room's session row marks it: the room's own where its
/// program is the room's own, the supervisor's name otherwise and where the room holds no session yet.
pub async fn room_place(db: &impl ConnectionTrait, agent: &str, chat_id: i64) -> Result<String, Refusal> {
  Ok(if marked(db, agent, chat_id).await?.is_some_and(|(own, _)| own) {
    place_key(agent, &chat_id.to_string())
  } else {
    agent.to_owned()
  })
}

/// A room's own or a live talk's place marked on the node its supervisor stands on, or unmarked where that is this
/// machine, before anything is composed for it: the mark is what takes its program there and its hooks home. A
/// place leaving a node lets go the program it held there. Answers whether it moved; a node that cannot be
/// told of the place leaves it unmarked, so the next ask tries again, and is refused with why.
pub async fn mark_on_node(ground: &Ground, agent: &str, key: &str) -> Result<bool, Refusal> {
  let place = ground.roots.place(key);
  let node = crate::person_nodes::supervisor_node(&ground.db, agent).await?;

  if links::place_node(&place) == node {
    return Ok(false);
  }

  links::moved_off(&ground.roots, key).await;

  let folder = harness_machine::supervisor_prompt::homes(&ground.roots.data).join(agent);

  links::mark_place_on(&place, node.as_deref(), &folder.display().to_string()).map_err(Refusal::failed)?;

  if let Some(node) = &node
    && let Err(why) =
      links::write_node_spec(&ground.db, ground.peers.machines.as_ref(), &ground.roots, node).await
  {
    links::mark_place_on(&place, None, "").map_err(Refusal::failed)?;

    return Err(Refusal::failed(format!("{agent}'s place cannot stand on {node}: {why}")));
  }

  Ok(true)
}

/// The place a room's send stands in, `own` saying whether the room keeps a program of its own as the send's
/// session names it. A room whose session row was marked the other way moves: the program in the place it left is
/// taken down where it stands on the room's harness session, so no two programs ever go on in one session, and the
/// row is marked anew; the next program resumes the session in the place the room stands in now.
pub async fn moved_to(ground: &Ground, agent: &str, chat_id: i64, own: bool) -> String {
  let room = chat_id.to_string();
  let (to, from) = if own {
    (place_key(agent, &room), agent.to_owned())
  } else {
    (agent.to_owned(), place_key(agent, &room))
  };

  match marked(&ground.db, agent, chat_id).await {
    Ok(Some((was, harness))) if was != own => {
      if let Some(harness) = harness {
        take_down_in(ground, &from, &Release::Asked, |program| program.resumes(&harness)).await;
      }

      if let Err(why) = mark(&ground.db, agent, chat_id, own).await {
        eprintln!(
          "supervisor {agent} in chat {chat_id}: where its program stands was not written: {}",
          why.detail
        );
      }
    }
    Ok(_) => {}
    Err(why) => {
      eprintln!(
        "supervisor {agent} in chat {chat_id}: where its program stood was not read: {}",
        why.detail
      );
    }
  }

  to
}

/// The room's session row marked as keeping a program of its own or not; a room holding no row is left alone.
pub async fn mark(db: &impl ConnectionTrait, agent: &str, chat_id: i64, own: bool) -> Result<(), Refusal> {
  run(
    db,
    r#"UPDATE "room_sessions" SET "own_program" = $3 WHERE "agent" = $1 AND "chat_id" = $2 AND "own_program" <> $3"#,
    vec![agent.into(), chat_id.into(), own.into()],
  )
  .await
  .map(drop)
  .map_err(Refusal::from)
}

// Whether a room's session row marks its program as the room's own, and the harness session it holds; none where
// the room holds no row.
async fn marked(
  db: &impl ConnectionTrait,
  agent: &str,
  chat_id: i64,
) -> Result<Option<(bool, Option<String>)>, Refusal> {
  let row = one(
    db,
    r#"SELECT "own_program", "harness_session" FROM "room_sessions" WHERE "agent" = $1 AND "chat_id" = $2"#,
    vec![agent.into(), chat_id.into()],
  )
  .await?;

  Ok(row.map(|row| {
    (
      row.try_get::<bool>("", "own_program").unwrap_or(false),
      row.try_get::<Option<String>>("", "harness_session").ok().flatten(),
    )
  }))
}

/// Where a supervisor of the agent scope keeps the session a send goes on in: its one session across rooms, on its
/// row, or the session of a room that keeps a program of its own, on that room's own row. Each answers the same
/// readings and writings for itself, so a send of that shape is one send whichever it goes on in.
#[derive(Clone, Copy, Debug)]
pub enum Lane<'a> {
  /// The one session across the supervisor's rooms.
  Main(&'a str),
  /// The session of one room with a program of its own.
  Own { agent: &'a str, chat_id: i64 },
  /// The session that answers one room's live talk apart from the others.
  Live { agent: &'a str, chat_id: i64 },
}

impl Lane<'_> {
  /// The supervisor the lane is of.
  pub fn agent(&self) -> &str {
    match self {
      Self::Main(agent) | Self::Own { agent, .. } | Self::Live { agent, .. } => agent,
    }
  }

  /// The id the lane's session goes by across the boundary.
  pub fn session(&self) -> String {
    match self {
      Self::Main(agent) => (*agent).to_owned(),
      Self::Own { agent, chat_id } => session_id(agent, &chat_id.to_string()),
      Self::Live { agent, chat_id } => live_session_id(agent, &chat_id.to_string()),
    }
  }

  /// The key of the place its program stands in.
  pub fn place(&self) -> String {
    match self {
      Self::Main(agent) => (*agent).to_owned(),
      Self::Own { agent, chat_id } => place_key(agent, &chat_id.to_string()),
      Self::Live { agent, chat_id } => live_place_key(agent, &chat_id.to_string()),
    }
  }

  /// The room a reset of the lane's session is asked in: none for the one across rooms.
  pub fn reset_room(&self) -> Option<i64> {
    match self {
      Self::Main(_) => None,
      Self::Own { chat_id, .. } | Self::Live { chat_id, .. } => Some(*chat_id),
    }
  }

  /// The harness session the lane holds, where it holds one.
  pub async fn held(&self, db: &DatabaseConnection) -> Result<Option<String>, Refusal> {
    match self {
      Self::Main(agent) => crate::herdr_backend::agent_session(db, agent).await,
      Self::Own { .. } | Self::Live { .. } => {
        Ok(self.read(db, "session_id").await?.filter(|session| !session.is_empty()))
      }
    }
  }

  /// The provider the lane's last answer went out on.
  pub async fn last_mode(&self, db: &DatabaseConnection) -> Result<Option<String>, Refusal> {
    match self {
      Self::Main(agent) => crate::herdr_backend::agent_last_mode(db, agent).await,
      Self::Own { .. } | Self::Live { .. } => {
        Ok(self.read(db, "last_mode").await?.filter(|mode| !mode.is_empty()))
      }
    }
  }

  /// The provider and model the lane's last answer went out on.
  pub async fn last_answered(&self, db: &DatabaseConnection) -> Option<(String, String)> {
    let (mode, model) = match self {
      Self::Main(agent) => {
        let held = crate::supervisors::named(db, agent).await.ok().flatten()?;

        (held.last_mode, held.last_model)
      }
      Self::Own { .. } | Self::Live { .. } => {
        (self.read(db, "last_mode").await.ok()?, self.read(db, "last_model").await.ok()?)
      }
    };

    Some((mode.filter(|mode| !mode.is_empty())?, model.filter(|model| !model.is_empty())?))
  }

  /// When the session the lane keeps last answered, in epoch milliseconds; none where that is not known.
  pub async fn answered_at(&self, db: &DatabaseConnection) -> Result<Option<i64>, Refusal> {
    let (sql, key) = match self {
      Self::Main(agent) => {
        (r#"SELECT "answered_at" FROM "supervisors" WHERE "name" = $1"#, (*agent).to_owned())
      }
      Self::Own { .. } | Self::Live { .. } => {
        (r#"SELECT "answered_at" FROM "own_room_sessions" WHERE "session" = $1"#, self.session())
      }
    };

    Ok(
      one(db, sql, vec![key.into()])
        .await?
        .and_then(|row| row.try_get("", "answered_at").ok().flatten()),
    )
  }

  /// The harness session the lane keeps from here on, or none to let it go.
  pub async fn keep(&self, db: &DatabaseConnection, kept: Option<(&str, i64)>) -> Result<(), Refusal> {
    match self {
      Self::Main(agent) => crate::herdr_backend::keep_agent_session(db, agent, kept).await,
      Self::Own { agent, chat_id } | Self::Live { agent, chat_id } => run(
        db,
        r#"INSERT INTO "own_room_sessions" ("session", "agent", "chat_id", "session_id", "answered_at")
           VALUES ($1, $2, $3, $4, $5)
           ON CONFLICT ("session") DO UPDATE SET "session_id" = excluded."session_id",
             "answered_at" = excluded."answered_at""#,
        vec![
          self.session().into(),
          (*agent).into(),
          (*chat_id).into(),
          kept.map(|(session, _)| session.to_owned()).into(),
          kept.map(|_| crate::now_ms()).into(),
        ],
      )
      .await
      .map(drop)
      .map_err(Refusal::from),
    }
  }

  /// The hash of the system prompt the lane's session was last sent.
  pub async fn system_hash(&self, db: &DatabaseConnection) -> Result<Option<String>, Refusal> {
    match self {
      Self::Main(agent) => super::sessions::agent_system_hash(db, agent).await,
      Self::Own { .. } | Self::Live { .. } => self.read(db, "system_hash").await,
    }
  }

  /// The hash of the system prompt the lane's session is sent now.
  pub async fn mark_system(&self, db: &DatabaseConnection, hash: &str) -> Result<(), Refusal> {
    match self {
      Self::Main(agent) => super::sessions::mark_agent_system(db, agent, hash).await,
      Self::Own { .. } | Self::Live { .. } => self.write(db, "system_hash", Some(hash.to_owned())).await,
    }
  }

  /// The lane's session holds its telling of a moved prompt no more, so the next send tells it again.
  pub async fn unmark_system(&self, db: &DatabaseConnection) -> Result<(), Refusal> {
    match self {
      Self::Main(agent) => run(
        db,
        r#"UPDATE "supervisors" SET "system_hash" = NULL WHERE "name" = $1"#,
        vec![(*agent).into()],
      )
      .await
      .map(drop)
      .map_err(Refusal::from),
      // Written over a row that stands, never making one.
      Self::Own { .. } | Self::Live { .. } => run(
        db,
        r#"UPDATE "own_room_sessions" SET "system_hash" = NULL WHERE "session" = $1"#,
        vec![self.session().into()],
      )
      .await
      .map(drop)
      .map_err(Refusal::from),
    }
  }

  /// The road the lane's last answer went out on.
  pub async fn note_answer(
    &self,
    db: &DatabaseConnection,
    mode: &str,
    model: Option<&str>,
    effort: Option<&str>,
  ) -> Result<(), Refusal> {
    match self {
      Self::Main(agent) => {
        crate::worker_session::records::note_answer(db, agent, mode, model, effort).await
      }
      Self::Own { .. } | Self::Live { .. } => {
        self.write(db, "last_mode", Some(mode.to_owned())).await?;
        self.write(db, "last_model", model.map(str::to_owned)).await?;
        self.write(db, "last_effort", effort.map(str::to_owned)).await
      }
    }
  }

  // One text column of a room's own row; none where the room keeps no row yet.
  async fn read(&self, db: &DatabaseConnection, column: &'static str) -> Result<Option<String>, Refusal> {
    let row = one(
      db,
      &format!(r#"SELECT "{column}" FROM "own_room_sessions" WHERE "session" = $1"#),
      vec![self.session().into()],
    )
    .await?;

    Ok(row.and_then(|row| row.try_get::<Option<String>>("", column).ok().flatten()))
  }

  // One text column of a room's own row written, the row made where the room keeps none yet.
  async fn write(
    &self,
    db: &DatabaseConnection,
    column: &'static str,
    value: Option<String>,
  ) -> Result<(), Refusal> {
    let (Self::Own { agent, chat_id } | Self::Live { agent, chat_id }) = self else {
      return Ok(());
    };

    run(
      db,
      &format!(
        r#"INSERT INTO "own_room_sessions" ("session", "agent", "chat_id", "{column}") VALUES ($1, $2, $3, $4)
           ON CONFLICT ("session") DO UPDATE SET "{column}" = excluded."{column}""#
      ),
      vec![self.session().into(), (*agent).into(), (*chat_id).into(), value.into()],
    )
    .await
    .map(drop)
    .map_err(Refusal::from)
  }
}

/// The rooms with a program of their own in which a supervisor of the agent scope holds a session.
pub async fn held_rooms(db: &DatabaseConnection, agent: &str) -> Vec<i64> {
  store::all(
    db,
    r#"SELECT "chat_id" FROM "own_room_sessions" WHERE "agent" = $1 AND "session_id" IS NOT NULL
         AND "session" NOT LIKE '%@live-%' ORDER BY "chat_id""#,
    vec![agent.into()],
  )
  .await
  .unwrap_or_default()
  .iter()
  .filter_map(|row| row.try_get::<i64>("", "chat_id").ok())
  .collect()
}
