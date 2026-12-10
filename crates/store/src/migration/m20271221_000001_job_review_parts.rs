//! A job keeps the parts its investigation divided the work into, and the report that division stands on, so
//! each part's implementation and verification is handed what the investigation found (docs/job-review.md, 「Parts」).

use sea_orm_migration::prelude::*;

pub const NAME: &str = "m20271221_000001_job_review_parts";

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
      .execute_unprepared(include_str!("job_review_parts.sql"))
      .await?;

    Ok(())
  }

  async fn down(&self, _manager: &SchemaManager) -> Result<(), DbErr> {
    Err(DbErr::Migration(
      "a migration of the store is not undone; its database is dropped instead".into(),
    ))
  }
}
