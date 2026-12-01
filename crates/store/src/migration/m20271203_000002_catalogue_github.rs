//! What the store installed of a company from a GitHub repository, pinned to its commit, with the newest commit it has seen upstream (docs/person-nodes.md, 「Installing from a repository」).

use sea_orm_migration::prelude::*;

pub const NAME: &str = "m20271203_000002_catalogue_github";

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
      .execute_unprepared(include_str!("catalogue_github.sql"))
      .await?;

    Ok(())
  }

  async fn down(&self, _manager: &SchemaManager) -> Result<(), DbErr> {
    Err(DbErr::Migration(
      "a migration of the store is not undone; its database is dropped instead".into(),
    ))
  }
}
