//! The place a seat belongs to, its rest switch, and the asks its free seats put (docs/role-agents.md, 「The place
//! a seat belongs to」, 「A seat at rest」; docs/agent-control.md, 「A free seat asks for the top item of its
//! place」), in place of the seat's held-for-named mark and the recommendations an idle agent's notice carried.

use sea_orm_migration::prelude::*;

pub const NAME: &str = "m20271204_000001_queue_take";

pub struct Migration;

impl MigrationName for Migration {
  fn name(&self) -> &str {
    NAME
  }
}

#[async_trait::async_trait]
impl MigrationTrait for Migration {
  async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
    manager.get_connection().execute_unprepared(include_str!("queue_take.sql")).await?;

    Ok(())
  }

  async fn down(&self, _manager: &SchemaManager) -> Result<(), DbErr> {
    Err(DbErr::Migration(
      "a migration of the store is not undone; its database is dropped instead".into(),
    ))
  }
}
