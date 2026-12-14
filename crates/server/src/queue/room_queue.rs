//! The point a room's own queue is asked at (docs/api.md, 「Hook points」): where the service that owns a room
//! files the room's work in a queue of its own, it answers that queue and scope for an item filed from the room.

use serde::{Deserialize, Serialize};

use crate::hooks::HookPoint;

pub struct RoomQueue;

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RoomQueueAsk {
  pub room: i64,
  pub account: Option<i64>,
  pub repository: Option<String>,
  pub repositories: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RoomPlace {
  pub queue_name: String,
  pub scope: String,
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
  /// The room is nobody's: `null`.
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
