//! The job carries the supervisor that ordered its item beside the one that launched it
//! (docs/agent-control.md, 「An item's change is told to its orderer」; docs/agent-ownership.md, 「What the
//! supervisor's row carries」).

use sea_orm_migration::prelude::*;

pub const NAME: &str = "m20271206_000002_job_ordered_by";

pub struct Migration;

impl MigrationName for Migration {
  fn name(&self) -> &str {
    NAME
  }
}

#[async_trait::async_trait]
impl MigrationTrait for Migration {
  async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
    manager.get_connection().execute_unprepared(include_str!("job_ordered_by.sql")).await?;

    Ok(())
  }

  async fn down(&self, _manager: &SchemaManager) -> Result<(), DbErr> {
    Err(DbErr::Migration(
      "a migration of the store is not undone; its database is dropped instead".into(),
    ))
  }
}
