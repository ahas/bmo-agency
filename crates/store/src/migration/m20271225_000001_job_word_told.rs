//! A job keeps what its log last said became of each word kept for it, so a word offered again writes its
//! outcome only where it changed (docs/agent-control.md, 「Words for a running job」).

use sea_orm_migration::prelude::*;

pub const NAME: &str = "m20271225_000001_job_word_told";

pub struct Migration;

impl MigrationName for Migration {
  fn name(&self) -> &str {
    NAME
  }
}

#[async_trait::async_trait]
impl MigrationTrait for Migration {
  async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
    manager.get_connection().execute_unprepared(include_str!("job_word_told.sql")).await?;

    Ok(())
  }

  async fn down(&self, _manager: &SchemaManager) -> Result<(), DbErr> {
    Err(DbErr::Migration(
      "a migration of the store is not undone; its database is dropped instead".into(),
    ))
  }
}
