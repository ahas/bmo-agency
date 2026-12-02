//! What a review waits on before its next turn goes out: the close turn whose permission is yet to be written or
//! handed over, and the stage that works on the live system (docs/job-review.md, 「The close's turn」).

use sea_orm_migration::prelude::*;

pub const NAME: &str = "m20271205_000001_review_waits";

pub struct Migration;

impl MigrationName for Migration {
  fn name(&self) -> &str {
    NAME
  }
}

#[async_trait::async_trait]
impl MigrationTrait for Migration {
  async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
    manager.get_connection().execute_unprepared(include_str!("review_waits.sql")).await?;
    Ok(())
  }
}
