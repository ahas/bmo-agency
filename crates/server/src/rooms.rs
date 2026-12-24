//! A room forgotten (docs/api.md, 「Sessions」, forgetting a room): every row of agency's own tables naming the
//! room goes, as the consumer that owns the room removes its registration. The columns naming a room are read
//! off the database's own schema, within the tables the store makes and no other service's; the rows of a
//! table that stay are declared by the code that owns the table, beside that code, through `room_stays!`.
//! Nothing here names a table.
//!
//! A room moved to another number (docs/api.md, 「repositories, prefix-checks and room-holdings」) is read off the same
//! schema: what keeps a room elsewhere than in a column of its own, a settings key or a notice, is declared or moved
//! by the code that owns it.

use std::collections::BTreeMap;

use sea_orm::{ConnectionTrait, TransactionTrait};
use serde::Serialize;
use store::migration::OWN_TABLES;
use store::{all, one, run};

use crate::Refusal;
use crate::queue::settings;
use crate::supervisor_run::sessions;

/// Rows of a swept table that stay as its room is forgotten: those matching `stays`, a condition on the
/// table's own columns, for the reason given.
pub struct Stays {
  pub table: &'static str,
  pub stays: &'static str,
  pub why: &'static str,
}

inventory::collect!(Stays);

/// Declares which rows of a table stay as a room is forgotten, beside the code that owns the table.
#[macro_export]
macro_rules! room_stays {
  ($stays:expr) => {
    ::inventory::submit! { $stays }
  };
}

/// Every declaration linked into this binary.
pub fn stays() -> impl Iterator<Item = &'static Stays> {
  inventory::iter::<Stays>.into_iter()
}

/// Whether a column's name says it holds a room's number.
pub fn names_a_room(column: &str) -> bool {
  column == "chat_id" || column.starts_with("chat_") || column.contains("_chat")
}

/// What forgetting a room came to, or would: the rows of each table that go, and the rows that stay with
/// why, table by table.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Forgotten {
  pub gone: BTreeMap<String, u64>,
  pub stayed: Vec<Stayed>,
}

/// Rows of a table that stay, with why.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Stayed {
  pub table: String,
  pub rows: u64,
  pub why: String,
}

// Each of the store's own tables and its columns, each with its type.
async fn own_columns(
  db: &impl ConnectionTrait,
) -> Result<BTreeMap<String, Vec<(String, String)>>, Refusal> {
  let rows = all(
    db,
    "SELECT c.table_name::text AS t, c.column_name::text AS c, c.data_type::text AS d
     FROM information_schema.columns c
     JOIN information_schema.tables b ON b.table_schema = c.table_schema AND b.table_name = c.table_name
     WHERE c.table_schema = current_schema() AND b.table_type = 'BASE TABLE'
     ORDER BY c.table_name, c.ordinal_position",
    vec![],
  )
  .await?;
  let mut columns: BTreeMap<String, Vec<(String, String)>> = BTreeMap::new();

  for row in rows {
    let table: String = row.try_get("", "t")?;

    if OWN_TABLES.contains(&table.as_str()) {
      columns.entry(table).or_default().push((row.try_get("", "c")?, row.try_get("", "d")?));
    }
  }

  Ok(columns)
}

// Each of the store's own tables and the columns of it naming a room.
async fn room_columns(db: &impl ConnectionTrait) -> Result<Vec<(String, Vec<String>)>, Refusal> {
  Ok(
    own_columns(db)
      .await?
      .into_iter()
      .map(|(table, columns)| {
        let named = columns.into_iter().map(|(column, _)| column);

        (table, named.filter(|column| names_a_room(column)).collect::<Vec<_>>())
      })
      .filter(|(_, columns)| !columns.is_empty())
      .collect(),
  )
}

// A count of the rows a condition picks.
async fn count(db: &impl ConnectionTrait, table: &str, condition: &str, room: i64) -> Result<u64, Refusal> {
  let row = one(
    db,
    &format!(r#"SELECT COUNT(*) AS "rows" FROM "{table}" WHERE {condition}"#),
    vec![room.into()],
  )
  .await?;

  Ok(row.map_or(Ok(0), |row| row.try_get::<i64>("", "rows"))?.max(0) as u64)
}

/// The room forgotten, in one write: every row of the store's own tables naming it goes but those a
/// declaration keeps. A dry run writes nothing and answers what would go.
pub async fn forget<D>(db: &D, room: i64, dry_run: bool) -> Result<Forgotten, Refusal>
where
  D: ConnectionTrait + TransactionTrait,
{
  let transaction = db.begin().await?;
  let mut forgotten = Forgotten::default();

  for (table, columns) in room_columns(&transaction).await? {
    let names = columns
      .iter()
      .map(|column| format!(r#""{column}" = $1"#))
      .collect::<Vec<_>>()
      .join(" OR ");
    let staying: Vec<&Stays> = stays().filter(|stays| stays.table == table).collect();
    let mut goes = format!("({names})");

    for stays in &staying {
      let rows = count(&transaction, &table, &format!("({names}) AND ({})", stays.stays), room).await?;

      if rows > 0 {
        forgotten.stayed.push(Stayed {
          table: table.clone(),
          rows,
          why: stays.why.to_owned(),
        });
      }

      goes = format!("{goes} AND NOT ({})", stays.stays);
    }

    let rows = if dry_run {
      count(&transaction, &table, &goes, room).await?
    } else {
      run(&transaction, &format!(r#"DELETE FROM "{table}" WHERE {goes}"#), vec![room.into()]).await?
    };

    if rows > 0 {
      forgotten.gone.insert(table, rows);
    }
  }

  if dry_run {
    transaction.rollback().await?;
  } else {
    transaction.commit().await?;
  }

  Ok(forgotten)
}

/// A table whose rows keep the number they were written under as their room is moved, for the reason given.
pub struct Unmoved {
  pub table: &'static str,
  pub why: &'static str,
}

inventory::collect!(Unmoved);

/// Declares a table whose rows stay as a room is moved, beside the code that owns the table.
#[macro_export]
macro_rules! room_unmoved {
  ($unmoved:expr) => {
    ::inventory::submit! { $unmoved }
  };
}

/// A table holding one row an agent and a room that is no session's: where the room moved to holds the agent's
/// row already, that one stands and the old room's stays.
pub struct OnePerRoom {
  pub table: &'static str,
}

inventory::collect!(OnePerRoom);

/// Declares a table of one row an agent and a room, beside the code that owns the table.
#[macro_export]
macro_rules! room_one_per_agent {
  ($table:expr) => {
    ::inventory::submit! { $table }
  };
}

/// Every table declared to hold one row an agent and a room.
pub fn one_per_room() -> impl Iterator<Item = &'static str> {
  inventory::iter::<OnePerRoom>.into_iter().map(|one| one.table)
}

/// A family of settings keys that end in an agent, `mark` and a room: `:` for a key by the two, `@` for one by the
/// id of the agent's session in the room.
pub struct RoomKey {
  pub prefix: &'static str,
  pub mark: char,
}

inventory::collect!(RoomKey);

/// Declares a family of settings keys naming a room, beside the code that owns the family.
#[macro_export]
macro_rules! room_key {
  ($key:expr) => {
    ::inventory::submit! { $key }
  };
}

/// Whether a column's name says it holds a room's number a move rewrites: one the forgetting reads, and the rooms of
/// the rows that outlive a room forgotten.
pub fn moves_with_a_room(column: &str) -> bool {
  names_a_room(column) || column == "room" || column == "room_id" || column.ends_with("_room_id")
}

// Whether a column's name says it holds the number of a message of the room its row names.
fn names_a_message(column: &str) -> bool {
  column == "message_id" || column.ends_with("_message_id")
}

/// `<agent><mark><from>` with the room moved, none where the name is not exactly that or its agent stays.
pub fn renamed(name: &str, mark: char, from: i64, to: i64, staying: &[String]) -> Option<String> {
  let agent = name.strip_suffix(&from.to_string())?.strip_suffix(mark)?;

  (!staying.iter().any(|stays| stays == agent)).then(|| format!("{agent}{mark}{to}"))
}

/// How a room's message changed its number.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct MessageMove {
  pub from: i64,
  pub to: i64,
}

/// The room `from` moved to the number `to`, in one write, its messages' numbers by `messages`: the rows changed, by
/// table, each table that names a room counted. An agent that holds a session in both rooms keeps both.
pub async fn move_room<D>(
  db: &D,
  from: i64,
  to: i64,
  messages: &[MessageMove],
) -> Result<BTreeMap<String, u64>, Refusal>
where
  D: ConnectionTrait + TransactionTrait,
{
  let pairs = serde_json::to_string(messages).map_err(|why| Refusal::failed(why.to_string()))?;
  let transaction = db.begin().await?;
  let staying = sessions::held_in_both(&transaction, from, to).await?;
  let agents = serde_json::to_string(&staying).map_err(|why| Refusal::failed(why.to_string()))?;
  let unmoved: Vec<&str> = inventory::iter::<Unmoved>.into_iter().map(|unmoved| unmoved.table).collect();
  let mut moved: BTreeMap<String, u64> = BTreeMap::new();

  for (table, columns) in own_columns(&transaction).await? {
    if unmoved.contains(&table.as_str()) {
      continue;
    }

    let of_type = |kind: &'static str, named: fn(&str) -> bool| {
      columns
        .iter()
        .filter(move |(column, held)| held == kind && named(column))
        .map(|(column, _)| column.as_str())
    };
    let of_a_session = sessions::OF_A_ROOMS_SESSION.contains(&table.as_str());
    let one_a_room = one_per_room().any(|one| one == table);

    for room in of_type("bigint", moves_with_a_room) {
      let stays = if of_a_session {
        r#"AND "agent" NOT IN (SELECT jsonb_array_elements_text($3::jsonb))"#.to_owned()
      } else if one_a_room {
        format!(
          r#"AND $3::jsonb IS NOT NULL
             AND "agent" NOT IN (SELECT "agent" FROM "{table}" WHERE "{room}" = $2)"#
        )
      } else {
        "AND $3::jsonb IS NOT NULL".to_owned()
      };

      // Each number is mapped in one statement, so one mapped onto another pair's is not mapped again, and while
      // the row still names the old room, so a move made again maps nothing.
      for message in of_type("bigint", names_a_message).filter(|_| !messages.is_empty()) {
        run(
          &transaction,
          &format!(
            r#"UPDATE "{table}" SET "{message}" = "moved"."to"
               FROM jsonb_to_recordset($2::jsonb) AS "moved"("from" bigint, "to" bigint)
               WHERE "{table}"."{room}" = $1 AND "{table}"."{message}" = "moved"."from" {stays}"#
          ),
          vec![from.into(), pairs.clone().into(), agents.clone().into()],
        )
        .await?;
      }

      *moved.entry(table.clone()).or_default() += run(
        &transaction,
        &format!(r#"UPDATE "{table}" SET "{room}" = $2 WHERE "{room}" = $1 {stays}"#),
        vec![from.into(), to.into(), agents.clone().into()],
      )
      .await?;
    }

    for session in of_type("text", |column| column == "session_id") {
      *moved.entry(table.clone()).or_default() += run(
        &transaction,
        &format!(
          r#"UPDATE "{table}" SET "{session}" = left("{session}", -char_length($1)) || $2
             WHERE right("{session}", char_length($1)) = $1
               AND left("{session}", -char_length($1)) NOT IN (SELECT jsonb_array_elements_text($3::jsonb))
               AND NOT EXISTS (SELECT 1 FROM "{table}" AS "held"
                               WHERE "held"."{session}" = left("{table}"."{session}", -char_length($1)) || $2)"#
        ),
        vec![format!("@{from}").into(), format!("@{to}").into(), agents.clone().into()],
      )
      .await?;
    }
  }

  let settings = move_keys(&transaction, from, to, &staying).await?
    + crate::send_keys::move_room(&transaction, from, to, &staying).await?;

  moved.insert("settings".to_owned(), settings);
  moved.insert("notices".to_owned(), crate::outbox::move_room(&transaction, from, to).await?);
  transaction.commit().await?;

  Ok(moved)
}

// The settings rows of every declared family whose key names the room moved, but one whose new key is taken.
async fn move_keys(
  db: &impl ConnectionTrait,
  from: i64,
  to: i64,
  staying: &[String],
) -> Result<u64, Refusal> {
  let mut moved = 0;

  for family in inventory::iter::<RoomKey> {
    for name in settings::named(db, family.prefix).await? {
      if let Some(new) = renamed(&name, family.mark, from, to, staying) {
        moved += run(
          db,
          r#"UPDATE "settings" SET "key" = $2
             WHERE "key" = $1 AND NOT EXISTS (SELECT 1 FROM "settings" WHERE "key" = $2)"#,
          vec![format!("{}{name}", family.prefix).into(), format!("{}{new}", family.prefix).into()],
        )
        .await?;
      }
    }
  }

  Ok(moved)
}
