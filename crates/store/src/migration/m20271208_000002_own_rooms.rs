//! A room that keeps a program of its own: the mark on its room session row and the session a supervisor of the
//! agent scope keeps there (docs/supervisors.md, 「A room with a program of its own」).

use sea_orm_migration::prelude::*;

pub const NAME: &str = "m20271208_000002_own_rooms";

pub struct Migration;

impl MigrationName for Migration {
  fn name(&self) -> &str {
    NAME
  }
}

#[async_trait::async_trait]
impl MigrationTrait for Migration {
  async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
    manager.get_connection().execute_unprepared(include_str!("own_rooms.sql")).await?;

    Ok(())
  }

  async fn down(&self, _manager: &SchemaManager) -> Result<(), DbErr> {
    Err(DbErr::Migration(
      "a migration of the store is not undone; its database is dropped instead".into(),
    ))
  }
}
