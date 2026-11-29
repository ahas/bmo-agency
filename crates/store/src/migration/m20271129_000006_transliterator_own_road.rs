//! The transliterator taken off its asker's road onto its agents' own, in a store its seed already gave it
//! following its asker (docs/agent-roles.md, 「The translator and the transliterator roles」).

use sea_orm_migration::prelude::*;

pub const NAME: &str = "m20271129_000006_transliterator_own_road";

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
      .execute_unprepared(include_str!("transliterator_own_road.sql"))
      .await?;

    Ok(())
  }

  async fn down(&self, _manager: &SchemaManager) -> Result<(), DbErr> {
    Err(DbErr::Migration(
      "a migration of the store is not undone; its database is dropped instead".into(),
    ))
  }
}
