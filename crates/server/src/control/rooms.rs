#![allow(
  dead_code,
  unused_imports,
  unused_variables,
  clippy::needless_lifetimes,
  clippy::let_and_return,
  clippy::unnecessary_to_owned
)]
//! A room forgotten as its owner removes its registration (docs/api.md, 「Sessions」, forgetting a room): a
//! dry run answers what would go and what stays, table by table; the forgetting answers what went. And a room moved
//! to another number (「repositories, prefix-checks and room-holdings」), as its owner has moved it.

use std::collections::HashSet;

use agent_session::FaultKind;
use axum::http::{Method, StatusCode};
use axum::response::{IntoResponse, Response};
use bmo_agency_client::{RoomMoveAsk, RoomMoved};
use serde_json::{Value, json};

use super::{Call, Refused, Route, answer, bad, whole};
use crate::rooms::MessageMove;

/// A room's rows forgotten, or counted.
pub struct RoomForget;

impl Route for RoomForget {
  const METHOD: Method = Method::DELETE;
  const PATH: &'static str = "/room-holdings/{roomId}";

  async fn answer(&self, call: Call) -> Result<Response, Refused> {
    let room: i64 = call
      .param("roomId")
      .and_then(|room| room.parse().ok())
      .ok_or_else(|| Refused::new(StatusCode::BAD_REQUEST, "roomId (a whole number) is required"))?;
    let dry_run = call.query("dryRun").is_some_and(|dry| dry == "true");
    let forgotten = crate::rooms::forget(call.store(), room, dry_run).await?;
    let member = serde_json::to_value(&forgotten).map_err(Refused::failed)?;

    if dry_run {
      return Ok(answer(StatusCode::OK, member));
    }

    Ok(StatusCode::NO_CONTENT.into_response())
  }
}

crate::moved!(RoomForget {
  id: "deleteRoomHolding",
  summary: "Let a room's data go; dryRun says what would go.",
  params: [
    ROOM_ID_IN_PATH,
    Param {
      name: "dryRun",
      place: "query",
      required: false,
      kind: "boolean",
      description: "",
    },
  ],
  answers: [204],
  codes: ["not-found"],
});

/// What the agency holds of a room, counted without letting go.
pub struct RoomHolding;

impl Route for RoomHolding {
  const METHOD: Method = Method::GET;
  const PATH: &'static str = "/room-holdings/{roomId}";

  async fn answer(&self, call: Call) -> Result<Response, Refused> {
    let room: i64 = call
      .param("roomId")
      .and_then(|room| room.parse().ok())
      .ok_or_else(|| Refused::new(StatusCode::BAD_REQUEST, "roomId (a whole number) is required"))?;
    let held = crate::rooms::forget(call.store(), room, true).await?;
    let holdings = serde_json::to_value(&held).map_err(Refused::failed)?;

    Ok(answer(StatusCode::OK, serde_json::json!({ "roomId": room, "holdings": holdings })))
  }
}

crate::moved!(RoomHolding {
  id: "getRoomHolding",
  summary: "What the agency holds of a room.",
  params: [ROOM_ID_IN_PATH],
  answers: [200: RoomHolding],
  codes: ["not-found"],
});

/// A room moved to another number, with how its messages' numbers changed.
pub struct RoomMove;

impl Route for RoomMove {
  const METHOD: Method = Method::POST;
  const PATH: &'static str = "/room-moves";

  async fn answer(&self, mut call: Call) -> Result<Response, Refused> {
    let asked: RoomMoveAsk =
      serde_json::from_value(call.body().await?).map_err(|why| bad(format!("a room's move: {why}")))?;
    let (from, to) = (asked.from_room_id, asked.to_room_id);

    if from == to {
      return Err(bad("fromRoomId and toRoomId are the same room").with_field("toRoomId"));
    }

    if from == 0 || to == 0 {
      return Err(bad("no room is numbered 0"));
    }

    let messages: Vec<MessageMove> = asked
      .messages
      .iter()
      .map(|pair| MessageMove {
        from: pair.from,
        to: pair.to,
      })
      .collect();
    let mut olds = HashSet::new();

    if !messages.iter().all(|pair| olds.insert(pair.from)) {
      return Err(bad("messages names one from twice").with_field("messages"));
    }

    let sessions = call.sessions().ok_or_else(|| {
      Refused::new(StatusCode::SERVICE_UNAVAILABLE, "agency stands no places to carry sessions on")
    })?;
    let _held = sessions.hold_rooms(from, to).await.map_err(|fault| match fault.kind {
      FaultKind::Busy => Refused::new(StatusCode::CONFLICT, fault.message)
        .with_code("conflict")
        .with_recourse(None, Some("Ask again once the send there has ended.".to_owned())),
      _ => Refused::new(StatusCode::SERVICE_UNAVAILABLE, fault.message),
    })?;
    let moved = crate::rooms::move_room(call.store(), from, to, &messages).await?;

    sessions.room_moved(from);

    Ok(answer(
      StatusCode::OK,
      serde_json::to_value(RoomMoved { moved }).map_err(Refused::failed)?,
    ))
  }
}

crate::moved!(RoomMove {
  id: "makeRoomMove",
  tag: "room-holdings",
  summary: "Move what names a room to another room's number, its messages' numbers with it.",
  body: RoomMoveAsk,
  answers: [200: RoomMoved],
  codes: ["bad-request", "conflict"],
});
