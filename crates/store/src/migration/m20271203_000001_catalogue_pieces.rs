//! An installed content item's instruction piece held for one account: the persona its agents wear or the system prompt they are given (docs/person-nodes.md, 「Shared apps」).

use sea_orm_migration::prelude::*;

pub const NAME: &str = "m20271203_000001_catalogue_pieces";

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
      .execute_unprepared(include_str!("catalogue_pieces.sql"))
      .await?;

    Ok(())
  }

  async fn down(&self, _manager: &SchemaManager) -> Result<(), DbErr> {
    Err(DbErr::Migration(
      "a migration of the store is not undone; its database is dropped instead".into(),
    ))
  }
}
