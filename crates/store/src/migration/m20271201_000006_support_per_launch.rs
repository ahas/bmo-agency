//! A repository's count of support checkouts taken away, since every launch on this machine is held a checkout of
//! its own, and each support checkout marked by the last ended job whose leftovers were cleared from it
//! (docs/worker-slots.md, 「A checkout for every launch」, 「A support checkout after its job」).

use sea_orm_migration::prelude::*;

pub const NAME: &str = "m20271201_000006_support_per_launch";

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
      .execute_unprepared(include_str!("support_per_launch.sql"))
      .await?;

    Ok(())
  }

  async fn down(&self, _manager: &SchemaManager) -> Result<(), DbErr> {
    Err(DbErr::Migration(
      "a migration of the store is not undone; its database is dropped instead".into(),
    ))
  }
}
