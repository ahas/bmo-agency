//! The place a slot request takes its seats from, where it names no agent
//! (docs/role-agents.md, 「The place a seat belongs to」; docs/role-slots.md, 「Who takes a slot」).

use sea_orm_migration::prelude::*;

pub const NAME: &str = "m20271204_000002_seat_place";

pub struct Migration;

impl MigrationName for Migration {
  fn name(&self) -> &str {
    NAME
  }
}

#[async_trait::async_trait]
impl MigrationTrait for Migration {
  async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
    manager.get_connection().execute_unprepared(include_str!("seat_place.sql")).await?;

    Ok(())
  }

  async fn down(&self, _manager: &SchemaManager) -> Result<(), DbErr> {
    Err(DbErr::Migration(
      "a migration of the store is not undone; its database is dropped instead".into(),
    ))
  }
}
