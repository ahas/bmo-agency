//! A system prompt moved under a session a supervisor holds (docs/supervisors.md, 「A changed system prompt」): a
//! resumed session keeps the prompt it opened on, so that one is written down, and a later send tells the
//! session what differs from it.

use policy::handoff::HANDOFF;
use sea_orm::DatabaseConnection;
use similar::TextDiff;
use store::{one, run};

use super::own_rooms::Lane;
use crate::door::resident::chat_line;
use crate::{Refusal, now_ms};

/// What a send does about the system prompt of the session it goes on in.
#[derive(Debug, PartialEq, Eq)]
pub enum Change {
  Nothing,
  /// The prompt the session opened on is unknown, so nothing can be told against it: a replacement is owed.
  Owe,
  /// `note` goes ahead of the send's words; `owe` where the difference is too long to stand in for a new session.
  Tell {
    note: String,
    owe: bool,
  },
}

impl Change {
  pub fn owes(&self) -> bool {
    matches!(self, Self::Owe | Self::Tell { owe: true, .. })
  }

  /// The words of a send with what this tells ahead of them.
  pub fn ahead_of(&self, words: &str) -> String {
    match self {
      Self::Tell { note, .. } => format!("{note}\n\n{words}"),
      Self::Nothing | Self::Owe => words.to_owned(),
    }
  }
}

/// What the move to `system`, whose hash is `hash`, calls for at `at`: `held` whether the send goes on in a
/// session, `opened` the prompt that session opened on, `told` the hash of the prompt it was last told of.
pub fn judge(
  held: bool,
  opened: Option<&str>,
  told: Option<&str>,
  system: &str,
  hash: &str,
  at: i64,
) -> Change {
  if !held || told == Some(hash) {
    return Change::Nothing;
  }

  let Some(opened) = opened else { return Change::Owe };

  if opened == system {
    return match told {
      Some(_) => Change::Tell {
        note: chat_line(&HANDOFF.lines.restored, at),
        owe: false,
      },
      None => Change::Nothing,
    };
  }

  // Read against the opening prompt, so one telling covers every move since.
  let difference = TextDiff::from_lines(opened, system).unified_diff().context_radius(2).to_string();

  Change::Tell {
    owe: difference.chars().count() > HANDOFF.told_chars,
    note: format!("{}\n{}", chat_line(&HANDOFF.lines.changed, at), difference.trim_end()),
  }
}

/// A lane's session compacted: the next send tells its moved prompt again. One whose opening prompt is
/// unknown was told nothing and stays as it is. Answers whether the telling was taken back.
pub async fn compacted(db: &DatabaseConnection, lane: Lane<'_>, harness: &str) -> Result<bool, Refusal> {
  let told = opened(db, harness).await?.is_some();

  if told {
    lane.unmark_system(db).await?;
  }

  Ok(told)
}

/// The prompt the harness session `harness` opened on, under whatever name agency knows it by now: a room
/// renumbered or moved to a program of its own keeps its harness session.
pub async fn opened(db: &DatabaseConnection, harness: &str) -> Result<Option<String>, Refusal> {
  let row = one(
    db,
    r#"SELECT "system" FROM "session_prompts" WHERE "harness_session" = $1 LIMIT 1"#,
    vec![harness.into()],
  )
  .await?;

  Ok(row.map(|row| row.try_get("", "system")).transpose()?)
}

/// The prompt a new harness session of `session` opened on, written over the one before it.
pub async fn keep_opened(
  db: &DatabaseConnection,
  agent: &str,
  session: &str,
  harness: &str,
  system: &str,
) -> Result<(), Refusal> {
  run(
    db,
    r#"INSERT INTO "session_prompts" ("session_id", "agent", "harness_session", "system", "opened_at")
       VALUES ($1, $2, $3, $4, $5)
       ON CONFLICT ("session_id") DO UPDATE SET "harness_session" = excluded."harness_session",
         "system" = excluded."system", "opened_at" = excluded."opened_at""#,
    vec![session.into(), agent.into(), harness.into(), system.into(), now_ms().into()],
  )
  .await
  .map(drop)
  .map_err(Refusal::from)
}
