//! The pool: its seats, reservations, places, slots and releases.

use super::*;

/// One of the values the API accepts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub enum SeatRequestState {
  #[serde(rename = "waiting")]
  Waiting,
  #[serde(rename = "reserved")]
  Reserved,
  #[serde(rename = "active")]
  Active,
  #[serde(rename = "released")]
  Released,
  #[serde(rename = "cancelled")]
  Cancelled,
}

/// One of the values the API accepts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub enum ReservationState {
  #[serde(rename = "held")]
  Held,
  #[serde(rename = "released")]
  Released,
}

/// One of the values the API accepts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub enum PlaceState {
  #[serde(rename = "taken")]
  Taken,
  #[serde(rename = "prepared")]
  Prepared,
  #[serde(rename = "remembered")]
  Remembered,
  #[serde(rename = "retired")]
  Retired,
}

/// Pool:
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Pool {
  pub buckets: Vec<Value>,
  pub workers: Vec<Value>,
  /// epoch milliseconds
  pub read_at: i64,
}

/// SeatRequest: a seat asked of the pool: `waiting` in its bucket's line, `reserved` under a reservation,
/// `active` once let in, and `released` or `cancelled` once given back; the provider, model, effort and tier
/// its work key resolved to.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct SeatRequest {
  pub token: String,
  pub source: String,
  pub owner: String,
  pub role: String,
  pub provider: String,
  pub model: String,
  /// None where the mapping it resolved to names no effort.
  pub effort: Option<String>,
  pub tier: String,
  pub work_key: Option<String>,
  pub state: SeatRequestState,
  pub child_id: Option<String>,
  pub outcome: Option<String>,
  /// The session a worker's own send continues, or none where it opens a fresh one.
  pub session: Option<String>,
  /// One line naming the work the seat is asked for, where its asker named one.
  pub title: Option<String>,
  /// The agent that asked for the seat, where its asker named one.
  pub asked_by: Option<String>,
  /// The agent the seat's child runs on, where its binding named one.
  pub agent_name: Option<String>,
}

/// Reservation:
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Reservation {
  pub token: String,
  pub owner: String,
  pub role: String,
  pub tier: String,
  pub count: i64,
  pub state: ReservationState,
  pub outcome: Option<String>,
}

/// Place:
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Place {
  pub id: String,
  pub path: String,
  pub node_name: Option<String>,
  pub slot: Option<i64>,
  pub role: Option<String>,
  pub state: PlaceState,
  /// any JSON value, or null
  pub last_write: Option<Value>,
}

/// PoolLimit: how many children of one co-worker tier may be alive on one provider.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct PoolLimit {
  pub provider: String,
  pub tier: String,
  /// from 0, which closes the tier on the provider
  pub capacity: i64,
}

/// SeatRequestPage:
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct SeatRequestPage {
  pub items: Vec<SeatRequest>,
  pub more: bool,
}

/// ReservationPage:
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ReservationPage {
  pub items: Vec<Reservation>,
  pub more: bool,
}

/// PlacePage:
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct PlacePage {
  pub items: Vec<Place>,
  pub more: bool,
}

/// What a seat request or a reservation asks of the pool.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct PoolWanted {
  pub role: String,
  pub selection: String,
  pub tier: Option<String>,
  pub provider: Option<String>,
  pub work_key: Option<String>,
}

/// The body that asks for a co-worker seat.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct SeatRequestAsk {
  pub request_key: String,
  pub owner: String,
  pub role: String,
  pub selection: String,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub tier: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub provider: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub work_key: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub generation: Option<i64>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub yielding: Option<bool>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub token: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub place_key: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub source: Option<String>,
  /// One line naming the work the seat is asked for.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub title: Option<String>,
  /// The agent asking for the seat.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub asked_by: Option<String>,
}

/// The body that moves a seat request.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct SeatRequestChange {
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub state: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub action: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub child_id: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub outcome: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub cancel: Option<bool>,
  /// On an admission ask: a granted demand of the caller's own the seat stands on, with none of its own
  /// asked.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub demand_id: Option<i64>,
  /// On an admission ask: the asking run's granted demand the seat's own is asked within.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub within: Option<i64>,
  /// The rank a demand this work asks stands at, a whole number of zero or more.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub card_rank: Option<u32>,
  /// The pool a demand this work asks stands in.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub card_pool: Option<CardPool>,
  /// On a binding: the agent the seat's child runs on.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub agent_name: Option<String>,
}

/// The body that reserves seats for an owner.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ReservationAsk {
  pub reservation_key: String,
  pub owner: String,
  pub source: String,
  pub role: String,
  pub selection: String,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub tier: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub provider: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub work_key: Option<String>,
  pub count: i64,
}

/// The body that releases a reservation.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ReservationChange {
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub outcome: Option<String>,
}

/// The body that takes a branch place.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct PlaceAsk {
  pub cwd: String,
  pub selection: String,
  pub role: String,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub tier: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub held: Option<Vec<Value>>,
}

/// The body that prepares, remembers or retires a place, or records its last write.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct PlaceChange {
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub state: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub source: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub cwd: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub slot: Option<i64>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub role: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub mode: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub model: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub effort: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub upstream: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub used: Option<Vec<i64>>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub held: Option<Vec<Value>>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub provider: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub last_write: Option<Value>,
}

/// SlotRequest: one slot request of a role with its lease.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct SlotRequest {
  pub sequence: i64,
  pub token: String,
  pub request_key: String,
  pub owner: String,
  pub source: String,
  pub role: String,
  pub path: Option<String>,
  /// the road it is let in on; empty until it is, unless its caller fixed it
  pub provider: String,
  pub model: String,
  pub effort: Option<String>,
  /// the role's cap when it was let in
  pub capacity: i64,
  /// `waiting`, `reserved`, `active`, `released` or `cancelled`
  pub state: String,
  /// epoch milliseconds
  pub enqueued_at: i64,
  pub leased_at: Option<i64>,
  pub child_id: Option<String>,
  pub ended_at: Option<i64>,
  pub outcome: Option<String>,
  pub reservation: Option<String>,
  pub yielding: bool,
  pub place_key: Option<String>,
  pub session: Option<String>,
  pub title: Option<String>,
  pub asked_by: Option<String>,
  /// the account it belongs to, or null for the deployment's own
  #[serde(default)]
  pub account: Option<String>,
  pub agent_name: Option<String>,
  /// the one agent of its role it asks to be let in on, or null
  #[serde(default)]
  pub agent_wanted: Option<String>,
  /// the queue whose run it is, or null for the global place
  #[serde(default)]
  pub seat_place: Option<String>,
  /// the agent of its role it was let in on; null until it is
  #[serde(default)]
  pub seat: Option<String>,
  /// why it waits where its provider has no quota, or null
  pub held_for: Option<String>,
  /// who gave it back — `holder`, `owner` or `run-ended` — or null while it stands
  #[serde(default)]
  pub ended_by: Option<String>,
  /// whether the work it asks for was already under way, which peak hours do not hold back
  #[serde(default)]
  pub under_way: bool,
}

/// SlotAdmission: what an admission asked of a slot request answers.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct SlotAdmission {
  /// the request, active, where it is let in; null otherwise
  pub request: Option<SlotRequest>,
  /// the card demand a slot on a registration the card master stands asks, or null
  pub demand: Option<Value>,
  /// `waiting`, `reserved`, `active`, `released` or `cancelled`: the request now
  pub state: String,
  /// who gave it back — `holder`, `owner` or `run-ended` — or null while it stands
  pub ended_by: Option<String>,
  /// the words it was given back with, or null while it stands
  pub outcome: Option<String>,
}

/// SlotFinished: what giving a slot request back answers.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct SlotFinished {
  /// whether it was still held
  pub held: bool,
  pub stood_down: bool,
  pub note: Option<String>,
}

/// SlotRequestMoved: what a move of a slot request answers: the request bound, the request given back, or an
/// admission. Each is read in that order, the first whose required members the answer holds: a bound request
/// carries its token, a given-back one `held`, and an admission neither.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(untagged)]
pub enum SlotRequestMoved {
  Bound(SlotRequest),
  Finished(SlotFinished),
  Admission(SlotAdmission),
}

/// OwnerRelease: what an owner's release gave back.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct OwnerRelease {
  /// its requests that waited or stood reserved, cancelled
  pub cancelled: i64,
  /// its requests that were let in, released
  pub released: i64,
  /// its reservations, released
  pub reservations: i64,
  /// the role sessions its leases were bound to, ended
  pub sessions_ended: Vec<String>,
}

/// OwnerReleaseQuery: whose holds an owner's release gives back.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct OwnerReleaseQuery {
  pub owner: String,
  /// the words each request and reservation given back is kept with
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub outcome: Option<String>,
}

/// SlotRequestAsk: the body that asks a slot of a role.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct SlotRequestAsk {
  pub request_key: String,
  pub owner: String,
  /// The role the slot is asked of; an ask naming none is refused.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub role: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub source: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub path: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub provider: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub model: Option<String>,
  /// the effort of the named road in place of the role order's, an empty text for none
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub effort: Option<String>,
  /// the one agent of the role it is to be let in on
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub agent: Option<String>,
  /// the account it belongs to in place of its supervisor's, the control token's holder alone
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub account: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub place_key: Option<String>,
  /// the queue whose seats take an ask naming no agent
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub seat_place: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub yielding: Option<bool>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub token: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub session: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub title: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub asked_by: Option<String>,
  /// the work is already under way, so the peak hours its agent rests at do not hold it back
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub under_way: Option<bool>,
}

/// SlotJudgement: whether a slot asked so would wait at its first ask.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct SlotJudgement {
  pub waits: bool,
}

/// SlotRequestMove: a slot request asked for its admission, bound to its run, or given back.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct SlotRequestMove {
  /// `bound` or `finished`; none asks for admission
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub state: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub child_id: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub agent_name: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub outcome: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub cancel: Option<bool>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub demand_id: Option<i64>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub within: Option<i64>,
  /// The rank a demand this work asks stands at, a whole number of zero or more.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub card_rank: Option<u32>,
  /// The pool a demand this work asks stands in.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub card_pool: Option<CardPool>,
}

/// SlotRequestPage: the open slot requests.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct SlotRequestPage {
  pub items: Vec<SlotRequest>,
  pub more: bool,
}

/// SlotRequestsQuery: the open slot requests narrowed.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct SlotRequestsQuery {
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub role: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub owner: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub waiting: Option<bool>,
}

/// SlotRun: one run let in on a role's slot, or one seated run that holds none.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct SlotRun {
  /// the slot's token, null for a seated run
  #[serde(default)]
  pub token: Option<String>,
  pub role: String,
  pub path: Option<String>,
  pub provider: String,
  pub model: String,
  pub source: String,
  /// epoch milliseconds
  pub since: Option<i64>,
  /// the agent of the role it was let in on, or null where none is named
  #[serde(default)]
  pub agent: Option<String>,
  /// the place of the agent it was let in on, or null where it names none or a seat of no place
  #[serde(default)]
  pub place: Option<String>,
  /// the run a binding named since the slot's last start; else, for a slot bound to a role session, the run
  /// name of that session's running send, null while none runs; else the child it is bound to, null until bound
  pub run_name: Option<String>,
  /// the role session it is bound to, or null
  pub session: Option<String>,
  /// the job whose run it is, where its source is `job`
  pub job_id: Option<i64>,
  pub title: Option<String>,
}

/// RoleSlots: one role's slots: its cap, its runs let in, reserved and waiting, and each run let in.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct RoleSlots {
  pub role: String,
  pub max_concurrent: i64,
  pub active: i64,
  pub reserved: i64,
  pub waiting: i64,
  pub runs: Vec<SlotRun>,
}

/// Slots: every role's slots.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Slots {
  pub items: Vec<RoleSlots>,
}
