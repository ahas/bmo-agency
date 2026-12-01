//! A Claude account's name held apart within its owner's own accounts alone, its id still one across every owner
//! (docs/cache-fallback.md, 「The Claude Code provider's accounts」).

use sea_orm_migration::prelude::*;

pub const NAME: &str = "m20271202_000001_account_names_per_owner";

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
      .execute_unprepared(include_str!("account_names_per_owner.sql"))
      .await?;

    Ok(())
  }

  async fn down(&self, _manager: &SchemaManager) -> Result<(), DbErr> {
    Err(DbErr::Migration(
      "a migration of the store is not undone; its database is dropped instead".into(),
    ))
  }
}
