//! The kind of place a record's agent names, so a supervisor and a checkout of one name keep their records apart
//! (docs/agents.md, 「Two axes」; docs/run-records.md).

use sea_orm_migration::prelude::*;

pub const NAME: &str = "m20271201_000003_agent_kind";

pub struct Migration;

impl MigrationName for Migration {
  fn name(&self) -> &str {
    NAME
  }
}

#[async_trait::async_trait]
impl MigrationTrait for Migration {
  async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
    manager.get_connection().execute_unprepared(include_str!("agent_kind.sql")).await?;

    Ok(())
  }

  async fn down(&self, _manager: &SchemaManager) -> Result<(), DbErr> {
    Err(DbErr::Migration(
      "a migration of the store is not undone; its database is dropped instead".into(),
    ))
  }
}
