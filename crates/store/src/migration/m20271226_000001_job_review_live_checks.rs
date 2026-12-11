//! A job keeps the checks owed once the change is live that the word running a stage on named, so the final
//! report carries them to the orderer (docs/job-review.md, 「The worker's word that the work is done」).

use sea_orm_migration::prelude::*;

pub const NAME: &str = "m20271226_000001_job_review_live_checks";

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
      .execute_unprepared(include_str!("job_review_live_checks.sql"))
      .await?;

    Ok(())
  }

  async fn down(&self, _manager: &SchemaManager) -> Result<(), DbErr> {
    Err(DbErr::Migration(
      "a migration of the store is not undone; its database is dropped instead".into(),
    ))
  }
}
