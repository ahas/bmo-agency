//! The owner relations agency wrote to the account service, so a reconcile removes those no row names any longer;
//! and the setting that once named the platform's administrator dropped, that standing being a relation there
//! (docs/account-isolation.md, 「Relations」).

use sea_orm_migration::prelude::*;

pub const NAME: &str = "m20271216_000001_owner_relations";

pub struct Migration;

impl MigrationName for Migration {
  fn name(&self) -> &str {
    NAME
  }
}

#[async_trait::async_trait]
impl MigrationTrait for Migration {
  async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
    manager.get_connection().execute_unprepared(include_str!("owner_relations.sql")).await?;

    Ok(())
  }

  async fn down(&self, _manager: &SchemaManager) -> Result<(), DbErr> {
    Err(DbErr::Migration(
      "a migration of the store is not undone; its database is dropped instead".into(),
    ))
  }
}
