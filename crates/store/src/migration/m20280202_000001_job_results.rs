//! A job keeps the files it named as made for whoever asked for the work, so that another service can tell a
//! result of the work by what it holds (docs/job-review.md, 「The worker's word that the work is done」).

use sea_orm_migration::prelude::*;

pub const NAME: &str = "m20280202_000001_job_results";

pub struct Migration;

impl MigrationName for Migration {
  fn name(&self) -> &str {
    NAME
  }
}

#[async_trait::async_trait]
impl MigrationTrait for Migration {
  async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
    manager.get_connection().execute_unprepared(include_str!("job_results.sql")).await?;

    Ok(())
  }

  async fn down(&self, _manager: &SchemaManager) -> Result<(), DbErr> {
    Err(DbErr::Migration(
      "a migration of the store is not undone; its database is dropped instead".into(),
    ))
  }
}
