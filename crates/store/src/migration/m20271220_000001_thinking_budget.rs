//! A road keeps the most tokens a run's thinking may spend, where its provider's program reads a cap
//! (docs/provider-order.md, 「Effort and thinking」).

use sea_orm_migration::prelude::*;

pub const NAME: &str = "m20271220_000001_thinking_budget";

pub struct Migration;

impl MigrationName for Migration {
  fn name(&self) -> &str {
    NAME
  }
}

#[async_trait::async_trait]
impl MigrationTrait for Migration {
  async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
    manager.get_connection().execute_unprepared(include_str!("thinking_budget.sql")).await?;

    Ok(())
  }

  async fn down(&self, _manager: &SchemaManager) -> Result<(), DbErr> {
    Err(DbErr::Migration(
      "a migration of the store is not undone; its database is dropped instead".into(),
    ))
  }
}
