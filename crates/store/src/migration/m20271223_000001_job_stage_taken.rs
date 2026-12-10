//! A job keeps what each stage of its plan actually ran on, so a read of the job answers each stage's own seat
//! beside the plan (docs/job-review.md, 「Stages」).

use sea_orm_migration::prelude::*;

pub const NAME: &str = "m20271223_000001_job_stage_taken";

pub struct Migration;

impl MigrationName for Migration {
  fn name(&self) -> &str {
    NAME
  }
}

#[async_trait::async_trait]
impl MigrationTrait for Migration {
  async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
    manager.get_connection().execute_unprepared(include_str!("job_stage_taken.sql")).await?;

    Ok(())
  }

  async fn down(&self, _manager: &SchemaManager) -> Result<(), DbErr> {
    Err(DbErr::Migration(
      "a migration of the store is not undone; its database is dropped instead".into(),
    ))
  }
}
