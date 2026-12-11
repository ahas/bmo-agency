//! A job resumed from a stopped one keeps which job it took up, so a read of the job names it
//! (docs/job-review.md, 「A stopped job resumed」).

use sea_orm_migration::prelude::*;

pub const NAME: &str = "m20271224_000001_job_resumed_from";

pub struct Migration;

impl MigrationName for Migration {
  fn name(&self) -> &str {
    NAME
  }
}

#[async_trait::async_trait]
impl MigrationTrait for Migration {
  async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
    manager
      .get_connection()
      .execute_unprepared(include_str!("job_resumed_from.sql"))
      .await?;

    Ok(())
  }

  async fn down(&self, _manager: &SchemaManager) -> Result<(), DbErr> {
    Err(DbErr::Migration(
      "a migration of the store is not undone; its database is dropped instead".into(),
    ))
  }
}
