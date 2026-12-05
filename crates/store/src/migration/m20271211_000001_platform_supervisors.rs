//! A supervisor that serves the platform is marked so; it stands on this machine and carries the platform's
//! rulebooks by that role, whichever account it is filed under (docs/supervisors.md, 「Serving the platform」).

use sea_orm_migration::prelude::*;

pub const NAME: &str = "m20271211_000001_platform_supervisors";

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
      .execute_unprepared(include_str!("platform_supervisors.sql"))
      .await?;

    Ok(())
  }

  async fn down(&self, _manager: &SchemaManager) -> Result<(), DbErr> {
    Err(DbErr::Migration(
      "a migration of the store is not undone; its database is dropped instead".into(),
    ))
  }
}
