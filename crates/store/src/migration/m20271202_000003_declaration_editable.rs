//! Whether a declaration's agents may be changed by their people, and which declaration an agent was given of
//! (docs/role-agents.md, 「The agents an account is given」).

use sea_orm_migration::prelude::*;

pub const NAME: &str = "m20271202_000003_declaration_editable";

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
      .execute_unprepared(include_str!("declaration_editable.sql"))
      .await?;

    Ok(())
  }

  async fn down(&self, _manager: &SchemaManager) -> Result<(), DbErr> {
    Err(DbErr::Migration(
      "a migration of the store is not undone; its database is dropped instead".into(),
    ))
  }
}
