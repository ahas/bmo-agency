//! Each support checkout keeps the folder it is made at, under the data root's workbench, beside its record; a
//! record holding none is one made beside its base before this, which stands there until its job ends
//! (docs/worker-slots.md, 「Names and places」).

use sea_orm_migration::prelude::*;

pub const NAME: &str = "m20271210_000001_support_paths";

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
      .execute_unprepared(include_str!("support_paths.sql"))
      .await?;

    Ok(())
  }

  async fn down(&self, _manager: &SchemaManager) -> Result<(), DbErr> {
    Err(DbErr::Migration(
      "a migration of the store is not undone; its database is dropped instead".into(),
    ))
  }
}
