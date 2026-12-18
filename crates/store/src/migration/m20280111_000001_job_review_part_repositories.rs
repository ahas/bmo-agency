//! A job keeps the repository each part of its work order is meant for, so the next part can go on in the session
//! of the one before it when both stand in the same repository (docs/job-review.md, 「Parts」).

use sea_orm_migration::prelude::*;

pub const NAME: &str = "m20280111_000001_job_review_part_repositories";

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
      .execute_unprepared(include_str!("job_review_part_repositories.sql"))
      .await?;

    Ok(())
  }

  async fn down(&self, _manager: &SchemaManager) -> Result<(), DbErr> {
    Err(DbErr::Migration(
      "a migration of the store is not undone; its database is dropped instead".into(),
    ))
  }
}
