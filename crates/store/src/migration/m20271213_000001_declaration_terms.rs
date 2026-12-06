//! Which groups of a declaration's settings its people may not change, and whether it locks its role against the
//! links below (docs/role-agents.md, 「The agents an account is given」).

use sea_orm_migration::prelude::*;

pub const NAME: &str = "m20271213_000001_declaration_terms";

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
      .execute_unprepared(include_str!("declaration_terms.sql"))
      .await?;

    Ok(())
  }

  async fn down(&self, _manager: &SchemaManager) -> Result<(), DbErr> {
    Err(DbErr::Migration(
      "a migration of the store is not undone; its database is dropped instead".into(),
    ))
  }
}
