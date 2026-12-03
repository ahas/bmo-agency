//! Whose text each prompt row holds: the mark each of the three prompt tables takes, and the one decision
//! that classifies the rows standing when the mark began (`crate::prompt_source`, docs/store.md,
//! 「Its seeds」).

use sea_orm_migration::prelude::*;

pub const NAME: &str = "m20271206_000001_prompt_follows_release";

pub struct Migration;

impl MigrationName for Migration {
  fn name(&self) -> &str {
    NAME
  }
}

#[async_trait::async_trait]
impl MigrationTrait for Migration {
  async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
    let db = manager.get_connection();

    db.execute_unprepared(include_str!("prompt_follows_release.sql")).await?;

    crate::prompt_source::mark_whose_text_each_prompt_holds(db)
      .await
      .map_err(|fault| DbErr::Migration(fault.detail))
  }

  async fn down(&self, _manager: &SchemaManager) -> Result<(), DbErr> {
    Err(DbErr::Migration(
      "a migration of the store is not undone; its database is dropped instead".into(),
    ))
  }
}
