//! The point an owner's own queue is asked at (docs/api.md, 「Hook points」): where the service that files a
//! room's or a repository's work in a queue of its own owns the item being filed, it answers that queue and scope.

use serde::{Deserialize, Serialize};

use crate::hooks::HookPoint;

pub struct RoomQueue;

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RoomQueueAsk {
  /// The room the item was asked in; null where no room asked for it.
  pub room: Option<i64>,
  /// The room of the turn that files; null where its run answers no room.
  pub turn_room: Option<i64>,
  pub account: Option<i64>,
  pub repository: Option<String>,
  pub repositories: Vec<String>,
  /// Whether the filer takes an answer chosen by the repositories alone, for a room that is nobody's.
  pub by_repository: bool,
  /// The queue's owner the filing chose by its id, or `none` for no owner's; null where it chose nothing.
  pub project: Option<String>,
  /// The one room the filing supervisor is bound to; null for one bound to none.
  pub bound_room: Option<i64>,
  /// The messages the filing answers.
  pub messages: Vec<i64>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RoomPlace {
  pub queue_name: String,
  pub scope: String,
  /// The sentence telling the filer where the item went, given where the room asked in is not the queue's own.
  #[serde(default)]
  pub placed: Option<String>,
  /// Whether who asked cannot see the queue's room, so the item is told in the room asked in.
  #[serde(default)]
  pub told_where_asked: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct Declined {
  pub code: String,
  pub error: String,
  #[serde(default)]
  pub next: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(untagged)]
pub enum RoomQueueAnswer {
  Place(RoomPlace),
  Declined(Declined),
  /// No owner's queue takes the item: `null`.
  Nowhere,
  #[serde(skip_deserializing)]
  Unanswered,
}

impl HookPoint for RoomQueue {
  type Ask = RoomQueueAsk;
  type Answer = RoomQueueAnswer;

  const NAME: &'static str = "room-queue";
  const KEPT: bool = true;

  fn default_answer(_ask: RoomQueueAsk) -> RoomQueueAnswer {
    RoomQueueAnswer::Nowhere
  }

  // A silent owner is not an absent one: the item must not fall back to the queue the call names.
  fn unanswered(_ask: RoomQueueAsk) -> RoomQueueAnswer {
    RoomQueueAnswer::Unanswered
  }
}

crate::wired!(RoomQueue);
