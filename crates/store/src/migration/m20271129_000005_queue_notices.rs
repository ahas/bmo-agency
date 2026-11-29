//! The queue's reasons and recommendations, a job's long wait, a notice's delivery and a registration's most
//! runs (docs/store.md, 「Its tables」).

use sea_orm_migration::prelude::*;

pub const NAME: &str = "m20271129_000005_queue_notices";

pub struct Migration;

impl MigrationName for Migration {
  fn name(&self) -> &str {
    NAME
  }
}

#[async_trait::async_trait]
impl MigrationTrait for Migration {
  async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
    manager.get_connection().execute_unprepared(include_str!("queue_notices.sql")).await?;

    Ok(())
  }

  async fn down(&self, _manager: &SchemaManager) -> Result<(), DbErr> {
    Err(DbErr::Migration(
      "a migration of the store is not undone; its database is dropped instead".into(),
    ))
  }
}
