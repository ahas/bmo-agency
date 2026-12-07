//! Every road names the account it goes out on (docs/provider-order.md, 「A row's roads, in their order」): the first
//! road of an agent and of a supervisor keeps its account in a column of its own, a supervisor keeps the roads after
//! its first as an agent does, and an `api-key` account keeps its workspace. A platform row on Claude Code that named
//! no account is written out as the accounts its runs walked, in the order they walked them — the chosen account
//! first where one was chosen, then the owner's order — each a road of its own, so the row answers as it did.
//! Nothing is taken away.

use sea_orm_migration::prelude::*;
use sea_orm_migration::sea_orm::{ConnectionTrait, Statement, Value as Bound};
use serde_json::Value;

pub const NAME: &str = "m20271130_000001_road_accounts";

const PROVIDER: &str = "claude-code";

pub struct Migration;

impl MigrationName for Migration {
  fn name(&self) -> &str {
    NAME
  }
}

#[async_trait::async_trait]
impl MigrationTrait for Migration {
  async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
    let db = manager.get_connection();

    db.execute_unprepared(include_str!("road_accounts.sql")).await?;

    written_out(db).await
  }

  async fn down(&self, _manager: &SchemaManager) -> Result<(), DbErr> {
    Err(DbErr::Migration(
      "a migration of the store is not undone; its database is dropped instead".into(),
    ))
  }
}

/// Every platform row on Claude Code that names no account written out as the accounts its runs walked, in their
/// order, each a road of its own.
pub async fn written_out<C: ConnectionTrait>(db: &C) -> Result<(), DbErr> {
  let accounts = platform_accounts(db).await?;

  if accounts.is_empty() {
    return Ok(());
  }

  for table in ["role_agents", "supervisors"] {
    write_out(db, table, &accounts).await?;
  }

  Ok(())
}

fn statement<C: ConnectionTrait>(db: &C, sql: &str, values: Vec<Bound>) -> Statement {
  Statement::from_sql_and_values(db.get_database_backend(), sql, values)
}

// The platform's own accounts that are on, in the order its runs walked them: the chosen one first where one was
// chosen, then the owner's order.
async fn platform_accounts<C: ConnectionTrait>(db: &C) -> Result<Vec<String>, DbErr> {
  let administrator = setting(db, "users_administrator").await?;
  let chosen = setting(db, "claude_account_chosen").await?;
  let rows = db
    .query_all(statement(
      db,
      r#"SELECT "id", "owner_account" FROM "claude_accounts"
         WHERE "enabled" <> 0 AND "owner_unit" IS NULL ORDER BY "place", "id""#,
      vec![],
    ))
    .await?;
  let mut accounts = Vec::new();

  for row in rows {
    let id: String = row.try_get("", "id")?;
    let owner: Option<i64> = row.try_get("", "owner_account")?;

    if owner.is_none() || owner.map(|owner| owner.to_string()) == administrator {
      accounts.push(id);
    }
  }

  if let Some(chosen) = chosen
    && let Some(at) = accounts.iter().position(|id| *id == chosen)
  {
    let head = accounts.remove(at);

    accounts.insert(0, head);
  }

  Ok(accounts)
}

async fn setting<C: ConnectionTrait>(db: &C, key: &str) -> Result<Option<String>, DbErr> {
  let row = db
    .query_one(statement(db, r#"SELECT "value" FROM "settings" WHERE "key" = $1"#, vec![key.into()]))
    .await?;

  Ok(match row {
    Some(row) => row.try_get::<Option<String>>("", "value")?.map(|value| value.trim().to_owned()),
    None => None,
  })
}

// The unit is read off the row as a whole, since the supervisors' table holds none once no organisation holds an
// agent, and a later run of this pass reads it as none.
// Each platform row of `table` on Claude Code that names no account, written out as one road for each account:
// its first road on the first account, the same road on every other account after it, then its later roads, each
// of Claude Code naming no account written out the same way.
async fn write_out<C: ConnectionTrait>(db: &C, table: &str, accounts: &[String]) -> Result<(), DbErr> {
  let administrator = setting(db, "users_administrator").await?;
  let rows = db
    .query_all(statement(
      db,
      &format!(
        r#"SELECT "name", "provider", "model", "effort", "thinking", "answer_tokens", "advisor", "account",
                  "fallbacks", "owner_account", (to_jsonb("row") ->> 'owner_unit')::bigint AS "owner_unit"
           FROM "{table}" AS "row""#
      ),
      vec![],
    ))
    .await?;

  for row in rows {
    let name: String = row.try_get("", "name")?;
    let owner: Option<i64> = row.try_get("", "owner_account")?;
    let unit: Option<i64> = row.try_get("", "owner_unit")?;

    if unit.is_some() || !(owner.is_none() || owner.map(|owner| owner.to_string()) == administrator) {
      continue;
    }

    let provider: Option<String> = row.try_get("", "provider")?;
    let account: Option<String> = row.try_get("", "account")?;
    let kept: String = row.try_get::<Option<String>>("", "fallbacks")?.unwrap_or_else(|| "[]".to_owned());
    let later: Vec<Value> = serde_json::from_str(&kept).unwrap_or_default();
    let mut written: Vec<Value> = Vec::new();
    let first_unnamed = provider.as_deref() == Some(PROVIDER) && account.is_none();

    if first_unnamed {
      let first = serde_json::json!({
        "provider": PROVIDER,
        "model": row.try_get::<Option<String>>("", "model")?,
        "effort": row.try_get::<Option<String>>("", "effort")?,
        "thinking": row.try_get::<Option<String>>("", "thinking")?,
        "answerTokens": row.try_get::<Option<i64>>("", "answer_tokens")?,
        "advisor": row.try_get::<Option<String>>("", "advisor")?,
      });

      written.extend(accounts.iter().skip(1).map(|id| on(&first, id)));
    }

    let mut moved = first_unnamed;

    for road in later {
      if road["provider"] == PROVIDER && road.get("account").is_none_or(Value::is_null) {
        written.extend(accounts.iter().map(|id| on(&road, id)));
        moved = true;
      } else {
        written.push(road);
      }
    }

    if !moved {
      continue;
    }

    let first_account = if first_unnamed { accounts.first().cloned() } else { account };

    db.execute(statement(
      db,
      &format!(r#"UPDATE "{table}" SET "account" = $1, "fallbacks" = $2 WHERE "name" = $3"#),
      vec![
        first_account.into(),
        serde_json::to_string(&written).unwrap_or_else(|_| "[]".to_owned()).into(),
        name.into(),
      ],
    ))
    .await?;
  }

  Ok(())
}

// A road named on one account.
fn on(road: &Value, account: &str) -> Value {
  let mut road = road.clone();

  road["account"] = Value::String(account.to_owned());
  road
}
