//! An agent's display name, apart from the key every reference names it by (docs/role-agents.md, 「What an
//! agent row holds」).

use sea_orm_migration::prelude::*;

pub const NAME: &str = "m20271129_000004_agent_label";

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
      .execute_unprepared(r#"ALTER TABLE "role_agents" ADD COLUMN IF NOT EXISTS "label" text;"#)
      .await?;

    Ok(())
  }

  async fn down(&self, _manager: &SchemaManager) -> Result<(), DbErr> {
    Err(DbErr::Migration(
      "a migration of the store is not undone; its database is dropped instead".into(),
    ))
  }
}
