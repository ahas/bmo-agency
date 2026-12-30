//! The live talk review leaves the supervisors' settings, the owners who had it on kept for the server to carry
//! to the installation's switch (docs/store.md, 「The settings table」).

use sea_orm_migration::prelude::*;

pub const NAME: &str = "m20280208_000001_live_review_owners";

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
      .execute_unprepared(include_str!("live_review_owners.sql"))
      .await?;

    Ok(())
  }

  async fn down(&self, _manager: &SchemaManager) -> Result<(), DbErr> {
    Err(DbErr::Migration(
      "a migration of the store is not undone; its database is dropped instead".into(),
    ))
  }
}
