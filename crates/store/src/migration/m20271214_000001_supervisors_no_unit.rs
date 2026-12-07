//! A supervisor is filed under an account alone: an organisation unit holds no supervisor, only declarations
//! (docs/agent-ownership.md, 「What the supervisor's row carries」).

use sea_orm_migration::prelude::*;

pub const NAME: &str = "m20271214_000001_supervisors_no_unit";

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
      .execute_unprepared(include_str!("supervisors_no_unit.sql"))
      .await?;

    Ok(())
  }

  async fn down(&self, _manager: &SchemaManager) -> Result<(), DbErr> {
    Err(DbErr::Migration(
      "a migration of the store is not undone; its database is dropped instead".into(),
    ))
  }
}
