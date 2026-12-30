//! What a store that already holds agents keeps as it stood when the roles came to be given their first roads
//! and features their agents (docs/store.md): the screen watch off, and no first road for the roles whose roads
//! the deployment already runs on. A fresh store holds no agent and is written nothing.

use sea_orm_migration::prelude::*;

pub const NAME: &str = "m20280205_000001_agent_functions";

pub struct Migration;

impl MigrationName for Migration {
  fn name(&self) -> &str {
    NAME
  }
}

#[async_trait::async_trait]
impl MigrationTrait for Migration {
  async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
    manager.get_connection().execute_unprepared(include_str!("agent_functions.sql")).await?;

    Ok(())
  }

  async fn down(&self, _manager: &SchemaManager) -> Result<(), DbErr> {
    Err(DbErr::Migration(
      "a migration of the store is not undone; its database is dropped instead".into(),
    ))
  }
}
