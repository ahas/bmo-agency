//! The built-in skills and MCP tools an agent or a supervisor is held off, and the extensions group a declaration
//! holds fixed apart from its instructions (docs/person-nodes.md, 「Built-in skills and MCP tools」).

use sea_orm_migration::prelude::*;

pub const NAME: &str = "m20271215_000001_builtin_holds";

pub struct Migration;

impl MigrationName for Migration {
  fn name(&self) -> &str {
    NAME
  }
}

#[async_trait::async_trait]
impl MigrationTrait for Migration {
  async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
    manager.get_connection().execute_unprepared(include_str!("builtin_holds.sql")).await?;

    Ok(())
  }

  async fn down(&self, _manager: &SchemaManager) -> Result<(), DbErr> {
    Err(DbErr::Migration(
      "a migration of the store is not undone; its database is dropped instead".into(),
    ))
  }
}
