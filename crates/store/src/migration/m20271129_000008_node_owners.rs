//! The nodes an account owns and an organisation unit holds (docs/person-nodes.md, 「Shared nodes and owned
//! nodes」): the co-owned mark under its own name, an account's one default node, its own node else its newest
//! record marked as it stood placing its runs, and the nodes each unit holds.

use sea_orm_migration::prelude::*;

pub const NAME: &str = "m20271129_000008_node_owners";

pub struct Migration;

impl MigrationName for Migration {
  fn name(&self) -> &str {
    NAME
  }
}

#[async_trait::async_trait]
impl MigrationTrait for Migration {
  async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
    manager.get_connection().execute_unprepared(include_str!("node_owners.sql")).await?;

    Ok(())
  }

  async fn down(&self, _manager: &SchemaManager) -> Result<(), DbErr> {
    Err(DbErr::Migration(
      "a migration of the store is not undone; its database is dropped instead".into(),
    ))
  }
}
