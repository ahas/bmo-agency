//! A job keeps when its present review wait began with no turn running, when its orderer was last told of it,
//! and when it was raised to the owner's room (docs/job-review.md, 「The checks」).

use sea_orm_migration::prelude::*;

pub const NAME: &str = "m20271222_000001_review_wait_clock";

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
      .execute_unprepared(include_str!("review_wait_clock.sql"))
      .await?;

    Ok(())
  }

  async fn down(&self, _manager: &SchemaManager) -> Result<(), DbErr> {
    Err(DbErr::Migration(
      "a migration of the store is not undone; its database is dropped instead".into(),
    ))
  }
}
