//! The agency API's bodies and members as Rust types.
//!
//! Every route of `docs/openapi.json` names one of these in its request or answer; the document is
//! generated from them.

use std::collections::BTreeMap;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// One of the values the API accepts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub enum PromptDocumentKind {
  #[serde(rename = "base")]
  Base,
  #[serde(rename = "rulebook")]
  Rulebook,
  #[serde(rename = "persona")]
  Persona,
  #[serde(rename = "agent")]
  Agent,
  #[serde(rename = "system")]
  System,
}

/// One of the values the API accepts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub enum SessionScope {
  #[serde(rename = "room")]
  Room,
  #[serde(rename = "agent")]
  Agent,
  #[serde(rename = "role")]
  Role,
  #[serde(rename = "conversation")]
  Conversation,
}

/// One of the values the API accepts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub enum RunState {
  #[serde(rename = "open")]
  Open,
  #[serde(rename = "launched")]
  Launched,
  #[serde(rename = "stopping")]
  Stopping,
  #[serde(rename = "closed")]
  Closed,
}

/// One of the values the API accepts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub enum OvertimeRequestVerdict {
  #[serde(rename = "granted")]
  Granted,
  #[serde(rename = "refused")]
  Refused,
  #[serde(rename = "None")]
  None,
}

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

/// One of the values the API accepts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub enum PinCheckKind {
  #[serde(rename = "auto")]
  Auto,
  #[serde(rename = "provider")]
  Provider,
  #[serde(rename = "model")]
  Model,
}

/// One of the values the API accepts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub enum AssignmentState {
  #[serde(rename = "held")]
  Held,
  #[serde(rename = "running")]
  Running,
  #[serde(rename = "released")]
  Released,
}

/// Where a job stands: launched, its work's send going, its report under review, finished, or cut short.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub enum JobState {
  #[serde(rename = "starting")]
  Starting,
  #[serde(rename = "running")]
  Running,
  #[serde(rename = "reviewing")]
  Reviewing,
  #[serde(rename = "ended")]
  Ended,
  #[serde(rename = "stopped")]
  Stopped,
}

/// The state a change takes a job to: the two that end it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub enum JobEnd {
  #[serde(rename = "ended")]
  Ended,
  #[serde(rename = "stopped")]
  Stopped,
}

/// What chose a job's provider and model: its item's `model` label, its repository's pin or its role's
/// agents in their order (`order`). `forced` stands on a job row that holds it, and no job is given it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub enum JobChoice {
  #[serde(rename = "item")]
  Item,
  #[serde(rename = "forced")]
  Forced,
  #[serde(rename = "pin")]
  Pin,
  #[serde(rename = "order")]
  Order,
}

/// Error:
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
#[schemars(rename = "Error")]
pub struct ApiError {
  pub code: String,
  pub error: String,
  /// Who may do what was refused, where the refusal says.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub who_may: Option<String>,
  /// The step the caller takes instead, where the refusal says.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub next: Option<String>,
}

/// Health:
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Health {
  pub ready: bool,
  pub reason: Option<String>,
  pub version: String,
}

/// Quiet: the work the server holds that the next server could not pick up.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Quiet {
  /// Whether the server holds no such work.
  pub quiet: bool,
  pub work: Vec<QuietWork>,
}

/// QuietWork: a run the server carries that no program's record names yet.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct QuietWork {
  pub run: String,
  pub session: String,
  pub agent: String,
  /// epoch milliseconds
  pub since: i64,
}

/// Event:
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Event {
  pub id: i64,
  pub kind: String,
  /// epoch milliseconds
  pub at: i64,
  pub data: Value,
}

/// EventPage:
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct EventPage {
  pub items: Vec<Event>,
  pub more: bool,
  /// The notice that events after the number asked are no longer kept, or that it is a number the service
  /// never gave; none otherwise. The reader reads afresh the state it follows.
  #[serde(default)]
  pub missed: Option<EventsMissed>,
}

/// EventsMissed: what the stream's `events.missed` notice and a page's `missed` carry.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct EventsMissed {
  /// the number the reader named
  pub after: i64,
  /// the oldest number kept, none where none is
  pub kept_from: Option<i64>,
}

/// Agent:
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Agent {
  pub name: String,
  pub label: String,
  pub role: String,
  pub gates: Value,
  pub reasoning: Value,
  pub voice: Option<String>,
  /// epoch milliseconds
  pub reset_at: Option<i64>,
  /// the id of the login account that owns it, none for the administrator's
  pub owner_account: Option<i64>,
}

/// PromptDocument:
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct PromptDocument {
  pub name: String,
  pub kind: PromptDocumentKind,
  pub agent_name: Option<String>,
  pub version: String,
  pub text: String,
}

/// DocumentMove:
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct DocumentMove {
  pub paths: Vec<Value>,
  /// epoch milliseconds
  pub at: i64,
  pub agent_name: Option<String>,
  pub room_ids: Vec<Value>,
}

/// Session:
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Session {
  pub id: String,
  pub agent_name: String,
  pub scope: SessionScope,
  pub room_id: Option<i64>,
  pub provider: String,
  pub model: String,
  pub place: Option<String>,
  pub generation: i64,
  pub holder: Option<String>,
  pub prefix_change_reason: Option<String>,
  pub options: Value,
  /// The share of its model's window the session may fill before it is folded once the send that crossed it is
  /// over: the compaction threshold of its supervisor or its role, read afresh with each read.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub fold_ratio: Option<f64>,
  /// The context its last send left, `carried` tokens against the model's `window`, or none.
  #[serde(default)]
  pub context: Option<Value>,
  /// Whether the session's program compacts itself at its fold ratio and takes no fold call.
  #[serde(default)]
  pub folds_itself: bool,
  /// The supervisor the session runs for, or none.
  #[serde(default)]
  pub supervisor: Option<String>,
  /// The role the session runs for, or none.
  #[serde(default)]
  pub role: Option<String>,
  /// Whether a supervisor's or a room's session was opened without the handoff it was owed, until a send begun
  /// after that has answered on it.
  #[serde(default)]
  pub handoff_lost: bool,
  /// Whether that handoff was skipped on purpose, the session's cache having cooled.
  #[serde(default)]
  pub handoff_skipped: bool,
  /// Why agency owes a replacement of a supervisor's session and makes it itself, or none where it owes none.
  #[serde(default)]
  pub replacement_owed: Option<String>,
  /// The run the session carries as this member is read, none while it carries none. A listing does not say it.
  #[serde(default)]
  pub run_going: Option<String>,
}

/// SendEnd: what a send came to.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct SendEnd {
  pub delivery: String,
  pub run: String,
  pub outcome: String,
  /// The word the send's wait ended on, typed; none where its outcome's own word stands.
  #[serde(default)]
  pub ending: Option<String>,
  pub answer: Option<String>,
  /// The answer of each run of its program the round spanned, in order, which `answer` was built from.
  #[serde(default)]
  pub answers: Vec<SpannedAnswer>,
  #[serde(default)]
  pub reason: Option<String>,
  #[serde(default, rename = "engineError")]
  pub engine_error: Option<Value>,
  #[serde(default)]
  pub went_out: Option<Value>,
  #[serde(default)]
  pub reply: Option<Value>,
  #[serde(default)]
  pub failure: Option<Value>,
  #[serde(default)]
  pub spans: Vec<Value>,
  #[serde(default)]
  pub compacted: bool,
  /// The session a send put back to its caller would continue, none for a fresh one.
  #[serde(default)]
  pub continues: Option<String>,
  /// The fault's code where a send was refused after it began, none otherwise.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub refused: Option<String>,
}

/// RunOutput: what a session's current or last run has written so far.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct RunOutput {
  pub run: String,
  pub running: bool,
  pub text: String,
  /// What the run waits for before its program is put to work; none while nothing holds it back and once it
  /// has ended.
  #[serde(default)]
  pub waiting: Option<RunWaiting>,
}

/// RunInterrupted: the answer to interrupting a session's run.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct RunInterrupted {
  pub run: String,
  pub session_id: String,
  pub state: String,
  pub waiting: Option<RunWaiting>,
  pub outcome: Option<String>,
  pub ending: Option<String>,
}

/// SpannedAnswer: one send's answer among those a round spanned.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct SpannedAnswer {
  /// That send's last response.
  pub text: String,
  /// What opened that send.
  pub opened: SpannedAnswerOpened,
  /// When that send ended, in epoch milliseconds, where its record stamps it.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub ended_at: Option<i64>,
}

/// What opened a send of a round: `handed` for words handed over, the round's own prompt or words pushed
/// into it; `program` for a send the program opened on its own, a background task's notice.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub enum SpannedAnswerOpened {
  #[serde(rename = "handed")]
  Handed,
  #[serde(rename = "program")]
  Program,
}

/// RunWaiting: what a running send waits for, typed.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct RunWaiting {
  /// What it waits for: `card`, a card the arbiter's master has not yet granted, `node-program`, a program on
  /// a node that has stood past its notice without taking the send, or `node-link`, a person's node whose link is
  /// not heard.
  #[serde(rename = "for")]
  pub kind: RunWaitKind,
  /// The service whose grant it waits on, or the node whose program it waits on.
  pub service: String,
  /// Why it waits, as it stands now.
  pub reason: String,
  /// epoch milliseconds: when the wait began
  pub since: i64,
}

/// One of the values the API accepts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub enum RunWaitKind {
  #[serde(rename = "card")]
  Card,
  #[serde(rename = "node-program")]
  NodeProgram,
  #[serde(rename = "node-link")]
  NodeLink,
}

/// WordsTaken: words pushed into a session's run, and what became of them.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct WordsTaken {
  pub words: String,
  pub said: WordsSaid,
}

/// Answer:
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
#[schemars(rename = "Answer")]
pub struct QuestionAnswer {
  pub question_id: String,
  pub answer: Value,
}

/// Fold:
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Fold {
  pub session_id: String,
  /// epoch milliseconds
  pub at: i64,
}

/// TypedLineContextAsk:
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct TypedLineContextAsk {
  pub session_id: String,
  pub text: String,
}

/// TypedLineContext:
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct TypedLineContext {
  pub context: Option<String>,
}

/// StreamingBlock: the block a session's answer is writing right now, as the model gateway counts it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct StreamingBlock {
  /// Its place in the answer.
  pub index: u64,
  /// `thinking`, `text` or `tool`.
  pub kind: String,
  /// The bytes its deltas have written so far.
  pub bytes: u64,
}

/// Run:
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Run {
  pub id: i64,
  pub name: String,
  pub agent_name: String,
  pub unit_name: String,
  /// the account the run's agent was seated on when it opened; null where it is none's or predates the column
  #[serde(default)]
  pub owner_account: Option<i64>,
  /// the organisation unit the run's agent was seated on when it opened; null where it is none's
  #[serde(default)]
  pub owner_unit: Option<i64>,
  /// What the run was asked to do: a role session's send's title, or the title the body opening it named.
  #[serde(default)]
  pub title: Option<String>,
  pub worker_name: Option<String>,
  pub job_id: Option<i64>,
  pub state: RunState,
  /// epoch milliseconds
  pub started_at: i64,
  /// epoch milliseconds
  pub ended_at: Option<i64>,
  pub outcome: Option<String>,
  /// epoch milliseconds
  pub cap_ends_at: Option<i64>,
  /// epoch milliseconds
  pub kept_until: Option<i64>,
  pub context_tokens: Option<i64>,
  /// What the run's send spent, the kinds `usage` reports, together; none on an open run or where its
  /// road reported no figures.
  pub spent_tokens: Option<i64>,
  /// What the run's send spent, apart.
  #[serde(default)]
  pub usage: Option<RunUsage>,
  pub counts: Value,
  /// The room the run ran for.
  #[serde(default)]
  pub room_id: Option<i64>,
  /// The round of the room the run belongs to, as the send named it.
  #[serde(default)]
  pub round: Option<String>,
  /// The message the run's answer went out as once attached, the message the send answered until then.
  #[serde(default)]
  pub message_id: Option<i64>,
  /// The 1-upward stage of the item's work order a job send's run works; null on every run that works no
  /// stage, and on a job's send opened before the stage stood kept.
  #[serde(default)]
  pub stage: Option<i64>,
}

/// RunUsage: what a chat send or a job's send spent, each figure summed over the models that answered and
/// null where none of them reported that kind.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct RunUsage {
  pub input_tokens: Option<i64>,
  pub output_tokens: Option<i64>,
  pub cache_read_tokens: Option<i64>,
  pub cache_write_tokens: Option<i64>,
}

/// LogLine:
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct LogLine {
  pub id: i64,
  pub run_id: i64,
  pub job_id: Option<i64>,
  /// The stage of the job's plan the line was written under, counted from 1; null for a line of no stage.
  #[serde(default)]
  pub stage: Option<i64>,
  pub agent_name: String,
  pub kind: String,
  pub text: String,
  /// epoch milliseconds
  pub at: i64,
  pub fields: Value,
  /// The metadata the writer kept beside the line, the JSON object itself or null where it kept none.
  pub metadata: Value,
  /// The room of the ledger's run the line was written under, where the ledger holds it.
  #[serde(default)]
  pub room_id: Option<i64>,
  /// That run's round.
  #[serde(default)]
  pub round: Option<String>,
  /// That run's message.
  #[serde(default)]
  pub message_id: Option<i64>,
}

/// Execution:
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Execution {
  pub id: i64,
  pub run_id: i64,
  pub command: String,
  pub state: String,
  pub cancelled: bool,
}

/// OvertimeRequest:
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct OvertimeRequest {
  pub id: i64,
  pub run_id: i64,
  pub minutes: i64,
  pub why: String,
  pub verdict: Option<OvertimeRequestVerdict>,
  /// epoch milliseconds
  pub closed_at: Option<i64>,
}

/// StopMark:
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct StopMark {
  pub job_id: i64,
  pub reason: String,
  /// epoch milliseconds
  pub at: i64,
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

/// ProviderQuota: what a provider has left as an order reads it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ProviderQuota {
  /// Whether anything of it is left.
  pub has: bool,
  /// A fraction from 0 to 1, or null where the provider reports none.
  pub left: Option<f64>,
  /// The name of the window that counted, or null.
  pub window: Option<String>,
  /// What its balance reader last read, for a provider that keeps a balance, or null.
  pub balance: Option<f64>,
  /// The currency the balance is in, or null.
  pub currency: Option<String>,
  /// When the balance was seen, in epoch seconds, or null.
  pub balance_seen_at: Option<i64>,
  /// The request allowance read with the balance, or null where the provider states none.
  pub requests: Option<Requests>,
  /// When the counting window resets, in epoch seconds, or null.
  pub resets_at: Option<i64>,
}

/// Provider: one provider agency carries, with its switch, what it declares and what it has left.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Provider {
  pub name: String,
  /// The kebab-case word a screen words the provider by: its name.
  #[serde(default)]
  pub code: String,
  /// The English name a log keeps.
  #[serde(default)]
  pub label: String,
  pub enabled: bool,
  /// Whether its models are the registry's registrations alone.
  pub registered: bool,
  /// Whether its models are served by agency's model gateway.
  pub gateway: bool,
  /// Whether its engine is the owner's own, as the provider declares it: what a session on it reads stays with
  /// the owner. Neither `registered` nor `gateway` stands in for it.
  pub owners_engine: bool,
  /// Whether a road of it may name an advisor its program consults.
  #[serde(default)]
  pub takes_advisor: bool,
  /// The family words such a road may name its advisor by beside a model of its own; empty where it takes none.
  #[serde(default)]
  pub advisor_words: Vec<String>,
  /// Whether a road of it may name the model its subagents run on.
  #[serde(default)]
  pub takes_subagent_model: bool,
  /// The family words such a road may name that model by beside a model of its own; empty where it takes none.
  #[serde(default)]
  pub subagent_model_words: Vec<String>,
  /// Every launch line, the same on every provider.
  pub lines: Vec<String>,
  pub quota: ProviderQuota,
  /// Why it cannot answer now, the English sentence, or null where it can.
  pub reason: Option<String>,
  /// The kebab-case code of why it cannot answer now, or null where it can.
  pub reason_code: Option<String>,
  /// The compaction threshold a row whose order begins on it is given where its add names none.
  pub fold_ratio_default: f64,
  /// The file under the data root's `env/` its own key is read from, or null for a provider that reads none. Its
  /// content is never reported.
  #[serde(default)]
  pub key_file: Option<String>,
  /// Whether its requests name a workspace the owner chooses (docs/provider-presence.md, 「A provider's workspace」).
  #[serde(default)]
  pub takes_workspace: bool,
  /// The workspace its requests are spent in, where it takes one; none for the key's default.
  #[serde(default)]
  pub workspace: Option<String>,
  /// on a switch thrown off, what it does to the runs going out on it now: `run-to-end`, each finishing as it went
  /// out and no new run going out on it (docs/change-branches.md); absent where none goes
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub running_work: Option<String>,
  /// Whether the build carries it: a built-in provider is switched and never removed (docs/providers.md).
  pub built_in: bool,
  /// The provider a road names to reach it: its own name for a built-in provider, `registered` for a custom one.
  pub road: String,
  /// The shape its addresses are asked in, `openai` or `anthropic`; null for Codex, which stands outside the form.
  pub protocol: Option<String>,
  /// A custom provider's addresses; null on a built-in provider, whose addresses are its declaration's.
  pub addresses: Option<Vec<ProviderAddress>>,
  /// The models a custom provider lists, each as the registry holds it; null on a built-in provider, whose models
  /// are read through `/provider-models`.
  pub models: Option<Vec<CustomProviderModel>>,
  /// The headers every request to a custom provider's addresses carries beside its key, by name; absent on a
  /// built-in provider (docs/providers.md, 「The form」).
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub headers: Option<BTreeMap<String, String>>,
  /// The platform's windows of peak hours that are for it, in the order they were added (docs/peak-hours.md).
  #[serde(default)]
  pub peak_hours: Vec<PeakHours>,
}

/// One rest window, of the platform's peak hours or of a person's own.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct PeakHours {
  pub id: i64,
  /// The providers it is for, or null for every provider.
  pub providers: Option<Vec<String>>,
  /// ISO weekdays it starts on, 1 Monday to 7 Sunday.
  pub days: Vec<i64>,
  /// `HH:MM` on the zone's clock.
  pub starts: String,
  /// `HH:MM`; earlier than the start it ends the next day, equal to it it lasts 24 hours.
  pub ends: String,
  /// An IANA time zone name.
  pub timezone: String,
  /// The start of the occurrence running or to come, in epoch seconds.
  pub starts_at: Option<i64>,
  /// That occurrence's end, in epoch seconds.
  pub ends_at: Option<i64>,
}

/// A provider a person may choose for their rest hours.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct RestProvider {
  pub name: String,
  pub label: String,
}

/// A person's rest hours (docs/peak-hours.md, 「A person's own rest hours」).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct OwnRestHours {
  /// The person's own windows.
  pub windows: Vec<PeakHours>,
  /// The platform's peak hours, which theirs add to.
  pub defaults: Vec<PeakHours>,
  /// The providers the person takes none of the platform's windows for.
  pub without_defaults: Vec<String>,
  pub providers: Vec<RestProvider>,
}

/// The providers a person takes none of the platform's windows for, written whole.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct OwnRestHoursWrite {
  pub without_defaults: Vec<String>,
}

/// The whole of a rest window, as it is added or written anew.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct PeakHoursWrite {
  /// The providers it is for, or null for every provider.
  pub providers: Option<Vec<String>>,
  pub days: Vec<i64>,
  pub starts: String,
  pub ends: String,
  pub timezone: String,
}

/// One address of a custom provider.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ProviderAddress {
  /// Its label, unique within the provider.
  pub node: String,
  /// The address, ending in the protocol's path: `/chat/completions` for `openai`, `/v1/messages` for `anthropic`.
  pub url: String,
  /// Its most requests at once, a whole number from 1, or null for no limit of its own.
  #[serde(default)]
  pub most_runs: Option<i64>,
}

/// One model a custom provider lists, its settings the model's own.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct CustomProviderModel {
  pub key: String,
  pub label: String,
  pub model: String,
  /// Its window; null on a model naming a card service.
  pub context_tokens: Option<i64>,
  pub answer_tokens: i64,
  pub thinking: bool,
}

/// One entry of a custom provider's model list as a change names it: a model's key, or the key with settings saved
/// on the model by the registry's rules, which make it where the registry holds none of the key.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(untagged)]
pub enum ProviderModelEntry {
  Key(String),
  Settings(ProviderModelSettings),
}

/// A model's key with the settings a provider's change saves on it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ProviderModelSettings {
  pub key: String,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub model: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub context_tokens: Option<i64>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub answer_tokens: Option<i64>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub thinking: Option<bool>,
}

/// The body that adds a custom provider from its whole form (docs/providers.md).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ProviderAdd {
  /// Its key: a lowercase letter, then lowercase letters, digits and hyphens; none another provider holds.
  pub name: String,
  /// The name a screen shows it by, unique among the providers case aside; its name where absent.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub label: Option<String>,
  /// `openai` or `anthropic`.
  pub protocol: String,
  /// The saved secret's file name under the data root's `env/`, or null for an address that takes no key.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub key_file: Option<String>,
  pub addresses: Vec<ProviderAddress>,
  #[serde(default)]
  pub models: Vec<ProviderModelEntry>,
  /// The headers every request to its addresses carries beside its key, by name: each name letters, digits and `-`,
  /// each value one line and no secret; none where absent.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub headers: Option<BTreeMap<String, String>>,
  /// On where absent.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub enabled: Option<bool>,
}

/// One address of a registration, as the model read answers it (docs/providers.md,
/// 「One model at several addresses」).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ModelAddress {
  /// The short label naming the node, unique within the registration.
  pub node: String,
  /// The address itself.
  pub url: String,
  /// How many requests it is sent at once; null for no limit of its own.
  #[serde(default)]
  pub most_runs: Option<i64>,
  /// The custom provider that laid it; null for the model's own address, which the address route sets.
  #[serde(default)]
  pub provider: Option<String>,
}

/// Model: one registration of the registry's provider and its health.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Model {
  pub key: String,
  /// The registration's own name, which an order's entry and a repository's pin name.
  pub name: String,
  /// The name a screen shows the registration by, unique among its owner's registrations case aside; its name
  /// until a change gives it another.
  pub label: String,
  pub provider: String,
  pub model: String,
  /// The arbiter service its engine is, where it names one: its instances are those the arbiter's master
  /// reports standing, and it holds no address of its own.
  #[serde(default)]
  pub card_service: Option<String>,
  /// Whether the card service's instances keep role files.
  #[serde(default)]
  pub role_files: bool,
  /// Every supervisor, role and repository whose order or pin names it.
  #[serde(default)]
  pub used_by: Vec<String>,
  pub healthy: Option<bool>,
  /// When the engine behind it last answered a health probe, in unix seconds, where it ever has.
  pub last_answered_at: Option<i64>,
  /// Its window; null for a model that is no registration, and for a registration naming a card service, whose
  /// runs read the window the instance on their card opened.
  pub context_tokens: Option<i64>,
  /// Its answer ceiling; null for a model that is no registration.
  pub answer_tokens: Option<i64>,
  /// Its thinking default: what a run on it does where its order's entry leaves thinking to the provider;
  /// null for a model that is no registration.
  pub thinking: Option<bool>,
  /// The languages a run on it writes a result for a person in, each by its English name; empty for every
  /// language.
  #[serde(default)]
  pub languages: Vec<String>,
  /// How many jobs its engine serves at once; null for no number of its own, or a model that is no
  /// registration.
  #[serde(default)]
  pub most_runs: Option<i64>,
  /// Whether it is a reranker, which the model gateway serves on its rerank route.
  #[serde(default)]
  pub reranker: bool,
  /// The user id the registration belongs to; null for the deployment's own.
  #[serde(default)]
  pub account: Option<i64>,
  /// the organisation unit the registration is filed under; null where it is no unit's
  #[serde(default)]
  pub unit: Option<i64>,
  /// Where the model is served: every address of the registration in the registry's order, empty on a
  /// registration naming a card service.
  #[serde(default)]
  pub addresses: Vec<ModelAddress>,
  /// on a change, what the change does to the runs at work on the registration now: `run-to-end`, each going on
  /// and the change holding from the next request and admission (docs/change-branches.md); absent where none goes
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub running_work: Option<String>,
}

/// ModelCatalogueEntry:
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ModelCatalogueEntry {
  pub name: String,
  pub label: String,
  pub file: String,
  pub bytes: i64,
  pub sha256: String,
  pub source: Option<String>,
  pub engine: Option<String>,
  pub registration: Option<String>,
  pub nodes: Vec<String>,
  pub thinking: Option<bool>,
  pub temperature: Option<f64>,
  pub top_p: Option<f64>,
  pub presence_penalty: Option<f64>,
  pub max_tokens: Option<i64>,
  pub note: Option<String>,
  pub serving: bool,
}

/// ModelCatalogueUse:
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ModelCatalogueUse {
  pub id: i64,
  pub entry: String,
  pub engine: String,
  pub chosen_by: String,
  pub started_at: i64,
  pub ended_at: Option<i64>,
  pub state: String,
  pub step: Option<String>,
  pub reason: Option<String>,
  pub log_tail: Vec<String>,
  pub log: Option<String>,
}

/// ModelCatalogueView:
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ModelCatalogueView {
  pub entries: Vec<ModelCatalogueEntry>,
  pub uses: Vec<ModelCatalogueUse>,
}

/// ModelCatalogueChange: the action and the fields a change of the catalogue names.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ModelCatalogueChange {
  pub action: String,
  pub name: String,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub label: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub file: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub bytes: Option<i64>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub sha256: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub source: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub engine: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub registration: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub note: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub thinking: Option<bool>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub temperature: Option<f64>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub top_p: Option<f64>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub presence_penalty: Option<f64>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub max_tokens: Option<i64>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub by: Option<String>,
}

/// PinCheckAsk:
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct PinCheckAsk {
  pub value: String,
}

/// PinCheck:
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct PinCheck {
  pub kind: PinCheckKind,
  pub provider: Option<String>,
  pub model: Option<String>,
}

/// Tier:
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Tier {
  pub name: String,
  pub coworker: bool,
  pub mapping: Value,
}

/// Fallback:
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Fallback {
  #[serde(default)]
  pub routes: Vec<Value>,
  /// The agent serving the chat now and what it has used; null on a person's call.
  #[serde(default)]
  pub active: Option<FallbackActive>,
  /// The Claude accounts the caller reads, as they are registered: a person's own alone, and the deployment's own on
  /// the administrator's and the deployment's own calls.
  #[serde(default)]
  pub accounts: Vec<FallbackAccount>,
  /// Each person's supply as the roads it serves, on the administrator's and the deployment's own calls alone.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub personal_supply: Option<Vec<PersonSupply>>,
}

/// A person's supply as the platform reads it: the person and the roads their own credentials serve.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct PersonSupply {
  pub user: i64,
  /// `claude-code` where they hold a Claude account that is on, and the gateway roads of their keys that are on.
  pub roads: Vec<String>,
}

/// One of a person's own keys for a gateway road (docs/supply.md, 「What a person brings」).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct PersonalSupplyKey {
  pub id: i64,
  /// `codex`, `deepseek` or `openrouter`.
  pub road: String,
  /// The secret's name in the person's space of the secret store; its value is never reported.
  pub secret: String,
  /// Its place among the person's keys of the road, from 1.
  pub place: i64,
  pub enabled: bool,
  /// epoch milliseconds
  pub refused_at: Option<i64>,
  /// epoch milliseconds
  pub added_at: i64,
}

/// The personal supply a caller reads: a person's own keys, or for the platform each person's roads.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct PersonalSupplyPage {
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub items: Option<Vec<PersonalSupplyKey>>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub people: Option<Vec<PersonSupply>>,
}

/// One meter a usage source answered (docs/usage-sources.md, 「The form」).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct UsageSourceMeter {
  pub name: String,
  /// How much was used.
  pub used: f64,
  /// The limit, where the source states one.
  pub limit: Option<f64>,
  /// What is left: as the source states it, else the limit less what was used, none where there is no limit.
  pub remaining: Option<f64>,
  /// What the figures count, as the source names it.
  pub unit: Option<String>,
  /// epoch seconds
  pub resets_at: Option<i64>,
}

/// One of a person's own usage sources with its last reading (docs/usage-sources.md).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct UsageSource {
  pub id: i64,
  pub name: String,
  pub url: String,
  /// The name of the secret in the person's space its key is read from; its value is never reported.
  pub secret: Option<String>,
  pub enabled: bool,
  /// epoch milliseconds
  pub added_at: i64,
  /// The last reading's meters, none before the first.
  pub meters: Vec<UsageSourceMeter>,
  /// epoch milliseconds
  pub read_at: Option<i64>,
  /// Why the last read failed, where it failed after the last reading.
  pub failure: Option<String>,
  /// epoch milliseconds
  pub failed_at: Option<i64>,
}

/// The signed-in person's own usage sources.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct UsageSourcePage {
  pub items: Vec<UsageSource>,
}

/// A usage source of the signed-in person's added.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct UsageSourceAsk {
  pub name: String,
  /// An http or https address answering the form.
  pub url: String,
  /// One plain secret name in the person's space whose key goes as a bearer token, or none.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub secret: Option<String>,
}

/// A change of one of the person's usage sources: any of its name, address, key and switch.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct UsageSourceChange {
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub name: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub url: Option<String>,
  /// The secret's name; an empty name takes the key away.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub secret: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub enabled: Option<bool>,
}

/// A key of the signed-in person's added for a gateway road.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct PersonalSupplyAsk {
  pub road: String,
  /// One plain file name in the person's space of the secret store.
  pub secret: String,
}

/// A change of one of the person's keys: any of its place, its secret and its switch.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct PersonalSupplyChange {
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub place: Option<i64>,
  /// One plain file name in the person's space of the secret store.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub secret: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub enabled: Option<bool>,
}

/// One item of an organisation unit's own supply: a key for a gateway road, or an Anthropic API key standing as a
/// Claude account of the unit's, `claude-code` its road.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct OrganisationSupplyItem {
  /// `key-<n>` for a gateway key, `account-<id>` for a Claude account.
  pub id: String,
  pub road: String,
  /// The secret's name in the unit's space of the secret store; its value is never reported.
  pub secret: String,
  /// The Claude account's name, for an account.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub name: Option<String>,
  pub enabled: bool,
  /// epoch milliseconds: when its provider refused it, or the account was found waiting.
  pub refused_at: Option<i64>,
}

/// An organisation unit's own supply as its heads read it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct OrganisationSupplyPage {
  pub unit: i64,
  /// Whether organisation supply stands open for the unit on the delegation chain.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub open: Option<bool>,
  pub items: Vec<OrganisationSupplyItem>,
}

/// A key of an organisation unit's added: a gateway road and a secret of the unit's space, or `claude-code` for an
/// Anthropic API key.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct OrganisationSupplyAsk {
  pub road: String,
  /// One plain file name in the unit's space of the secret store.
  pub secret: String,
}

/// A change of one of an organisation unit's keys or accounts: its switch, an account's name, or both.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct OrganisationSupplyChange {
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub enabled: Option<bool>,
  /// A Claude account's name; a gateway key takes none.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub name: Option<String>,
}

/// The supply sources the signed-in person's delegation chain leaves open.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct SupplySources {
  /// Their own login or key.
  pub personal: bool,
  /// Their organisation's own supply.
  pub organisation: bool,
  /// Whether a unit on their path holds supply of its own that is on.
  pub organisation_supply: bool,
  /// Whether their own login or key is all that can carry their runs.
  pub personal_only: bool,
  /// Whether they hold a login, a key or a local AI of their own that is on.
  pub own_supply: bool,
  /// Whether they may add a local AI of their own now: their chain allows it and they hold a PC of their own.
  #[serde(default)]
  pub local_ai: bool,
  /// Every provider the build carries as it stands for the person, closed ones named with what closed them.
  #[serde(default)]
  pub providers: Vec<SupplyProvider>,
}

/// Every credential a row's owner may name on a road (docs/supply.md, 「A road naming a credential」).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Credentials {
  /// Whose rows the read stands for: `none` for the deployment's own, `person` or `unit`.
  pub holder: String,
  /// The person, where the read stands for one.
  pub account: Option<i64>,
  /// The unit, where the read stands for one.
  pub unit: Option<i64>,
  /// The units whose credentials the holder may name: a person's path, nearest first, or the unit's own path.
  pub units: Vec<i64>,
  /// The sources the person's supply order holds now; null for the platform and a unit.
  pub order: Option<Vec<String>>,
  pub items: Vec<CredentialItem>,
}

/// One credential a road may name.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct CredentialItem {
  /// What a road names it by: a Claude account's id, or `key:<row>` for a gateway road's key.
  pub reference: String,
  /// The provider whose roads may name it.
  pub provider: String,
  /// `directory`, `token`, `endpoint` or `api-key` for a Claude account, `key` for a gateway road's key.
  pub kind: String,
  /// A Claude account's name; null for a key.
  pub name: Option<String>,
  /// Its place among its owner's credentials of its provider.
  pub place: i64,
  /// `open`, `off`, `refused` or `needs-login`.
  pub state: String,
  /// `none`, `person` or `unit`.
  pub owner: String,
  pub owner_account: Option<i64>,
  pub owner_unit: Option<i64>,
  /// The sentence a person's run on it is closed with, where their supply order does not hold its source.
  pub closed: Option<String>,
}

/// One provider the build carries, as a person's supply reads leave it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct SupplyProvider {
  pub provider: String,
  /// null while its sources stand open for the person; `owner` where the owner's switch stands it off,
  /// `chain` where the person's chain holds `provider.<code>.offered` off.
  pub off: Option<String>,
  /// The link that closed it, where the chain did.
  pub from: Option<String>,
}

/// The declarations of one link, the platform's or a unit's (docs/role-agents.md, 「The agents an account is given」).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Declarations {
  /// `platform` or `unit:<id>`.
  pub link: String,
  /// Whether the caller writes this link's declarations.
  pub writable: bool,
  /// Each declaration, the oldest first, in the order people's seats are numbered by.
  pub items: Vec<RoleAgent>,
}

/// A declaration made: the unit declaring it, none for the platform's, its role, and the fields an agent's add takes;
/// or, for a service's own (`declaredBy`, the platform's own call alone), the `name` it is made under.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct DeclarationAsk {
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub unit: Option<i64>,
  pub role: String,
  /// the service bringing the declaration, which removes it; the declaration belongs to no link and needs `name`
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub declared_by: Option<String>,
  /// the declaration's key, kebab-case, which a service's declaration is made under; a link's is named by the service
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub name: Option<String>,
  #[serde(flatten)]
  pub fields: RoleAgentChange,
}

/// DeclarationSeatAsk: the account a service's declaration is given a seat for, or null for a run of no account.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct DeclarationSeatAsk {
  #[serde(default)]
  pub owner_account: Option<i64>,
}

/// One model of a provider as the chain stands for a subject: whether a link withholds it, and the outermost
/// link naming it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct WithheldModel {
  pub id: String,
  pub withheld: bool,
  pub from: Option<String>,
}

/// A provider's models as the chain stands for a subject.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct WithheldProvider {
  pub provider: String,
  pub label: String,
  pub models: Vec<WithheldModel>,
}

/// The models the chain withholds for a unit or a person, every provider the build carries.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct WithheldModels {
  /// `unit:<id>` or `person:<user>`.
  pub subject: String,
  pub providers: Vec<WithheldProvider>,
}

/// One provider's list of withheld models to judge: `{ withheld: [<model id>, …] }`, or null to follow above.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct WithheldModelsAsk {
  pub provider: String,
  pub value: Option<Value>,
}

/// A judged list of withheld models, as the console writes it on its chain.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct WithheldModelsJudged {
  pub value: Option<Value>,
}

/// The agents made for a person by their composition.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ComposedAgents {
  pub items: Vec<RoleAgent>,
}

/// What a person's off-boarding turned off.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct OffBoarded {
  /// How many of their Claude accounts were turned off.
  pub accounts: i64,
  /// How many of their keys were turned off.
  pub keys: i64,
  /// How many of their local AIs were turned off.
  pub local_ais: i64,
  /// How many of their usage sources were turned off.
  #[serde(default)]
  pub usage_sources: i64,
}

/// What removing an owner or an organisation unit for good would take now, by kind, every kind present.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct RemovalCounts {
  /// How many of each kind the removal would take.
  pub counts: BTreeMap<String, i64>,
}

/// What removing an owner or an organisation unit for good took, by kind, every kind present.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct RemovalDone {
  /// How many of each kind the removal took.
  pub removed: BTreeMap<String, i64>,
}

/// The source of a road a supply test asks of: the person's own for a person's call, the platform's otherwise.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct SupplyTestAsk {
  /// One of `claude-code`, `codex`, `deepseek`, `openrouter` and `registered`.
  pub road: String,
  /// The registration to test on `registered`, by its name or its key: the platform's for a platform's test, a
  /// local AI of the person's own for a person's.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub model: Option<String>,
  /// A local AI of the person's not saved yet, tried in place of `model` on `registered`.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub local: Option<LocalModelTried>,
}

/// A local AI tried before it is saved: its address, the model it serves and its key's secret name, where it asks one.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct LocalModelTried {
  /// A plain http address ending in `/chat/completions`, as the person's PC reaches it.
  pub url: String,
  pub model_name: String,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub key_name: Option<String>,
}

/// One local AI of a person's own (docs/supply.md, 「A person's local AI」).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct PersonalModel {
  /// The name the person gave it.
  pub name: String,
  /// Its registration's key on the registry's provider, `registered::<registration>`.
  pub model: String,
  /// The address as the person's PC reaches it.
  pub url: String,
  /// The model the server serves.
  pub model_name: String,
  /// The name of the person's secret its key is, or null.
  pub key_name: Option<String>,
  pub context_tokens: i64,
  pub enabled: bool,
  /// epoch seconds
  pub added_at: i64,
}

/// A person's own local AIs, and whether their chain lets them add one.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct PersonalModels {
  pub allowed: bool,
  pub items: Vec<PersonalModel>,
}

/// A local AI of the person's own made or changed.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct PersonalModelAsk {
  /// A plain http address ending in `/chat/completions`, as the person's PC reaches it.
  pub url: String,
  pub model_name: String,
  /// One plain name in the person's own space of the secret store, or null for no key.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub key_name: Option<String>,
  /// The window a run on it is told, within the registry's bounds; the policy's where none is named.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub context_tokens: Option<i64>,
}

/// One of the person's local AIs turned on or off.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct PersonalModelChange {
  pub enabled: bool,
}

/// Whether a source of a road answers now, and where it does not, why.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct SupplyTested {
  pub road: String,
  /// Whether the source answers now.
  pub ok: bool,
  /// Why it does not, the kebab-case code — `off`, `no-source`, `login-needed`, `not-ready`, `refused`,
  /// `failed`, `withheld`, `no-pc` or `unreachable` — or null where it does.
  pub reason_code: Option<String>,
  /// Why it does not, the English sentence, or null where it does.
  pub reason: Option<String>,
}

/// The agent serving the chat now: the provider its road answers on, the login it walks to where the
/// provider holds logins, and that slot's two headline windows and balance.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct FallbackActive {
  pub provider: String,
  pub account: Option<String>,
  /// The login's name, or the provider's label where it holds none.
  pub account_name: String,
  /// How many logins are on, where the provider holds logins; 0 otherwise.
  pub accounts: i64,
  pub session: Option<UsageWindow>,
  pub week: Option<UsageWindow>,
  /// What the slot has left, where its provider or its endpoint account offers a balance.
  pub balance: Option<Balance>,
}

/// One Claude account as the fallback's view shows it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct FallbackAccount {
  pub id: String,
  pub name: String,
  pub place: i64,
  pub enabled: bool,
  /// One of `directory`, `token`, `endpoint` or `api-key`.
  pub credential_kind: String,
  pub credential_path: String,
  pub endpoint_url: Option<String>,
  /// An endpoint account's key file or an `api-key` account's secret. Its content is never reported.
  pub key_file: Option<String>,
  pub models: Option<EndpointModels>,
  pub base_prompt: Option<String>,
  /// The person it belongs to, or null for the deployment's own.
  #[serde(default)]
  pub user_id: Option<i64>,
  /// The organisation unit it belongs to in place of a person, where one does.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub unit_id: Option<i64>,
  /// The node a person's login stands on, or null.
  #[serde(default)]
  pub node: Option<String>,
  /// The workspace an `api-key` account's requests are spent in, or null.
  #[serde(default)]
  pub workspace: Option<String>,
  /// How many roads of supervisors and agents name it.
  #[serde(default)]
  pub roads: i64,
  /// One of `none` (no login held on this machine), `standing`, `ending` or `gone`.
  pub login: String,
  /// The command that signs the login in again on this machine, or null where no login is held.
  #[serde(default)]
  pub login_command: Option<String>,
  /// epoch seconds
  pub login_ends_at: Option<i64>,
  /// The account's token for the work nodes where it is gone, never made or near its end, else null.
  #[serde(default)]
  pub node_token: Option<NodeTokenNotice>,
  /// The command that makes its token for the work nodes, or null for an account that has none.
  #[serde(default)]
  pub node_token_command: Option<String>,
  /// When the token kept apart for the work nodes ends, in epoch seconds, or null where none is held.
  #[serde(default)]
  pub node_token_ends_at: Option<i64>,
  /// Whether its runs here go out on its token for the work nodes now, its login here having ended, waiting
  /// for a person or near its end (docs/cache-fallback.md, 「A directory account carries on by its token」).
  #[serde(default)]
  pub on_token: bool,
  /// epoch seconds
  pub rest_until: Option<i64>,
  pub session: Option<UsageWindow>,
  pub week: Option<UsageWindow>,
  pub balance: Option<Balance>,
}

/// An account's token for the work nodes where there is something to tell of it (docs/work-nodes.md, 「The
/// logins on a node」).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct NodeTokenNotice {
  /// One of `gone`, `missing` or `ending`.
  pub stands: String,
  /// epoch seconds, or null where no end is read.
  pub ends_at: Option<i64>,
}

/// What a paid account has left, as its balance reader last read it (docs/usage-windows.md, 「Balances」).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Balance {
  pub amount: f64,
  pub currency: String,
  /// epoch seconds
  pub seen_at: i64,
  /// The request allowance read with it, or null where the provider states none.
  pub requests: Option<Requests>,
}

/// A request allowance as a provider states it (docs/usage-windows.md, 「Balances」): how many requests of the
/// day are used, the day's ceiling and how many are left.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Requests {
  pub used: i64,
  pub limit: i64,
  pub left: i64,
  /// What the allowance covers, a kebab-case word a screen words it by, or null where it covers every request.
  pub scope: Option<String>,
}

/// One piece of an item's conversation: a word the item was asked in, with who said it and when. An item's own
/// words are three — this conversation, its background and its goal. The goal opens every stage of the work, and
/// this conversation and the background are handed to the investigation alone
/// (bmo-job's `docs/api.md`, Items, 「Its three texts」).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ConversationPiece {
  /// The message the piece was copied from, where the room numbered it.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub message_id: Option<i64>,
  /// Who said it: the sender's own name, or the agent an answer stands under where the receiver archived it itself.
  pub speaker_name: String,
  /// Epoch milliseconds; the moment it was said.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub at: Option<i64>,
  /// What was said, as it was said, in the language the speaker used.
  pub text: String,
}

/// ItemFilingAsk: an item a supervisor files; the agent is the one its harness plugin was started for, and the
/// room whose words asked for it and the messages it answers are named by the calling program's own run record.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ItemFilingAsk {
  pub agent_name: String,
  /// The room whose words asked for the item, read off the run standing in the place the calling program
  /// stands in; none where its run answers no room.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub room: Option<i64>,
  /// The messages the item was asked in, in the order the receiver numbered them, read off the run standing in
  /// the place the calling program stands in; empty where its run answers none.
  #[serde(default, skip_serializing_if = "Vec::is_empty")]
  pub messages: Vec<i64>,
  pub title: String,
  /// What the work is to reach, in the language the asker used.
  pub goal: String,
  /// What stands around the work; left out, the item has no background.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub background: Option<String>,
  /// What was found of the work before filing it, as far as the filer looked: a fault's cause, the place, what it
  /// was checked against. The investigation starts from it; left out, nothing was found.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub found: Option<String>,
  /// The words the item was asked in, in the order they were said; left out, the `messages` named stand.
  #[serde(default, skip_serializing_if = "Vec::is_empty")]
  pub conversation: Vec<ConversationPiece>,
  /// An item's one older text. Named on a filing it is refused with the goal's name, since nothing writes a brief
  /// any more; the document carries it nowhere, so a typed caller files a goal.
  #[serde(
    default,
    deserialize_with = "present",
    skip_serializing,
    skip_serializing_if = "Option::is_none"
  )]
  #[schemars(skip)]
  pub brief: Option<Option<String>>,
  pub queue_name: String,
  /// The repository the work is in, written as the item's `assigneeName`; none for host work.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub repository: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub priority: Option<i64>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub assignee_name: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub requester_name: Option<String>,
  #[serde(default)]
  pub labels: std::collections::BTreeMap<String, String>,
}

/// FileItem: an item to file as the supervisor asks it, everything but the agent its plugin was started for.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct FileItem {
  /// The item's name in the queue: a short line in the asker's language.
  pub title: String,
  /// What the work is to reach, in the language the person who asked wrote in. It holds no step, no file name and
  /// no repository: what is to be done is said in `steps`.
  pub goal: String,
  /// What stands around the work, where the goal cannot hold it all; left out, the item has no background.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub background: Option<String>,
  /// What you found of the work before filing it, as far as you looked: a fault's cause, the place it stands (file
  /// and line where you saw it), what you checked it against, a choice you already made. The investigation starts
  /// from it instead of finding it again. Write what you saw, not guesses; left out, you found nothing.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub found: Option<String>,
  /// The words the item was asked in. Leave it out: agency writes the messages named in `answering`, each with who
  /// said it and when, as they were said. Name it only for words standing in no message of those.
  #[serde(default, skip_serializing_if = "Vec::is_empty")]
  pub conversation: Vec<ConversationPiece>,
  /// The numbers of the messages this item answers, as they stand at the head of each line you were given. Name
  /// them whenever your run holds more than one message; the item's conversation is those messages and no
  /// other. Left out where the run holds one, which is then the one.
  #[serde(default, skip_serializing_if = "Vec::is_empty")]
  pub answering: Vec<i64>,
  /// An item's one older text, which nothing writes any more: named here the filing is refused with the goal's
  /// name, and the document carries it nowhere.
  #[serde(
    default,
    deserialize_with = "present",
    skip_serializing,
    skip_serializing_if = "Option::is_none"
  )]
  #[schemars(skip)]
  pub brief: Option<Option<String>>,
  /// The queue it is filed in, unless the room's owning service answers a queue and scope of its own.
  pub queue_name: String,
  /// The repository the work is in, by its internal name, so only that repository's worker takes it;
  /// left out for host work, which is in no repository. One change that reaches two or more repositories is one
  /// item: its repository the one it runs in, an umbrella where it has no home of its own, and its label
  /// `repositories` naming every repository it reaches, comma-separated.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub repository: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub priority: Option<i64>,
  /// The worker it is to go to, where it names one; the repository's name where `repository` names one.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub assignee_name: Option<String>,
  /// Who asked for it.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub requester_name: Option<String>,
  /// Labels of the filer's own, each a string. `plan-from`, the number of an item whose finished investigation
  /// settled this work's cause, places and tests, has this item take that report as its plan and start at the
  /// implementation; `found` then says which part of the report is this work.
  #[serde(default)]
  pub labels: std::collections::BTreeMap<String, String>,
}

/// ItemFiled: the item as the job service raised it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ItemFiled {
  pub id: i64,
  /// `open` where the job service's unattended labels opened it, `draft` otherwise.
  pub state: String,
  pub scope: Option<String>,
  /// The item's labels, each a string.
  pub labels: Value,
  /// The words the item was asked in, as the filing wrote them: the pieces named, or the messages the request
  /// named, read off the receiver, in the order they were said. Empty where neither came.
  #[serde(default)]
  pub conversation: Vec<ConversationPiece>,
  /// Where `conversation` came back empty, the one piece the item was raised from: the filing itself, under the
  /// filing supervisor's name at the moment of the filing. Null where any piece was written, and nothing of it
  /// stands in the item.
  #[serde(default)]
  pub raised_from: Option<ConversationPiece>,
  /// The sentence saying why the messages the request named could not be read; null where none was to be read or
  /// they all came. The item is filed either way, with an empty conversation.
  #[serde(default)]
  pub words_refused: Option<String>,
}

/// ItemRewriteAsk: a further instruction put on an item filed already (docs/api.md, 「assignments and jobs」) —
/// its own words rewritten, the words this instruction was said in added to its conversation, and the steps its
/// work has not begun written again, all in one save. The agent is the one its harness plugin was started for.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ItemRewriteAsk {
  pub agent_name: String,
  /// The room whose words this instruction was said in, read off the run standing in the place the calling
  /// program stands in; none where its run answers no room.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub room: Option<i64>,
  /// The messages this instruction was said in, in the order the receiver numbered them, read off the run
  /// standing in the place the calling program stands in; empty where its run answers none.
  #[serde(default, skip_serializing_if = "Vec::is_empty")]
  pub messages: Vec<i64>,
  pub item_id: i64,
  /// What the work is to reach, rewritten; left out, the goal stands as it stood.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub goal: Option<String>,
  /// What stands around the work, rewritten; left out, the background stands as it stood.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub background: Option<String>,
  /// What was found of the work, rewritten; left out, what stood stands.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub found: Option<String>,
  /// The pieces this instruction adds, in the order they were said; left out, the messages your run answers stand.
  #[serde(default, skip_serializing_if = "Vec::is_empty")]
  pub conversation: Vec<ConversationPiece>,
}

/// ItemRewrite: a further instruction to put on an item filed already, everything but the agent its plugin was
/// started for. The words it names move the item's own texts; the plan it names stands behind the steps the work
/// has reached, which are out of every such write's reach.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ItemRewrite {
  /// The item the instruction is put on.
  pub item_id: i64,
  /// What the work is to reach, in the language the person who asked wrote in. Left out, the goal stands.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub goal: Option<String>,
  /// What stands around the work; left out, the background stands.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub background: Option<String>,
  /// What was found of the work, rewritten as it now stands; left out, what stood stands.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub found: Option<String>,
  /// The words this instruction was said in. Leave it out: agency adds the messages named in `answering`, each
  /// with who said it and when, as they were said.
  #[serde(default, skip_serializing_if = "Vec::is_empty")]
  pub conversation: Vec<ConversationPiece>,
  /// The numbers of the messages this instruction was said in, as they stand at the head of each line you were
  /// given. Name them whenever your run holds more than one message; only those are added to the item's
  /// conversation. Left out where the run holds one, which is then the one.
  #[serde(default, skip_serializing_if = "Vec::is_empty")]
  pub answering: Vec<i64>,
}

/// ItemRewritten: an item's further instruction as its one save left the item, and the judgement the orderer owes
/// it before it moves anything else (docs/api.md, 「assignments and jobs」).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ItemRewritten {
  pub item: i64,
  pub title: String,
  /// What the work is to reach, as the save left it.
  pub goal: String,
  /// What stands around the work; none where the item says nothing.
  pub background: Option<String>,
  /// What was found of the work before it was filed, as the save left it; none where nothing was.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub found: Option<String>,
  /// The words the item was asked in, whole as it now holds them: what stood, and this instruction's pieces behind
  /// them. The words a rewrite took out of the item stand in its history and are answered nowhere a job is launched
  /// from.
  pub conversation: Vec<ConversationPiece>,
  /// Where the item stood leased before the save, `run-to-end`: the words reached the item and the work under way
  /// was stopped by nothing.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub running_work: Option<String>,
  /// Where the messages the request named could not be read, why; null where they came or none was to be read.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub words_refused: Option<String>,
  /// The judgements the save leaves to the orderer, said with the goal as it now stands.
  pub owes: String,
}

/// ItemStates: where items stand on their whole road, each named once, as one read of them answered it
/// (docs/api.md, 「item states」).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ItemStates {
  /// epoch milliseconds: the moment this read was made.
  pub read_at: i64,
  /// One row per item named, in the order they were named.
  pub items: Vec<ItemState>,
}

/// ItemState: where one item stands, in one kebab-case code a consumer words as it likes, beside the facts of that
/// state. Every fact stands in every row and is null where the state names none, so a consumer reads the same
/// keys throughout (docs/api.md, 「item states」).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ItemState {
  pub item: i64,
  /// Where the item stands: one of the codes the document lists, never a sentence.
  pub state: String,
  /// The item's job under way; none where no job of it is going.
  pub job: Option<i64>,
  /// The stage of the item's plan that job stands in, counted from 1; none where it runs no plan of stages or the
  /// review has left the stages behind for its final report.
  pub stage: Option<i64>,
  /// How many stages the plan holds; none where the job runs no plan of stages.
  pub stages: Option<i64>,
  /// What a review under way waits on: `close` where the examination reached the close and the close's send is
  /// owed, `live` where the stage worked on the live system waits for the deployment.
  pub review_waits: Option<String>,
  /// Where a close or a deployment stands: the repository the record's entry names, or the one the item is
  /// assigned to where it names none.
  pub repository: Option<String>,
  /// The commit that state stands on.
  pub commit: Option<String>,
  /// Every commit of the item's change that is not live yet, in the order the change goes live.
  pub waiting_commits: Vec<WaitingCommit>,
  /// What the item waits on, as whoever ordered it wrote it; none where it waits on nothing. Its words are the
  /// orderer's, carried as the item holds them.
  pub wait: Option<Wait>,
  /// What the job of it under way waits on; none where it waits on nothing, or where the answer gives no facts of
  /// it (docs/api.md, 「item states」).
  pub job_waiting: Option<JobWaiting>,
  /// Since when the job of it under way has made no progress, where it has made none for the stall span.
  #[serde(default)]
  pub job_stalled: Option<JobStalled>,
  /// The check the job of it under way keeps running again over checkouts nobody changed, where one is marked.
  #[serde(default)]
  pub job_looping: Option<JobLooping>,
  /// The caller holding the item, as the job service names it.
  pub held_by: Option<String>,
  /// epoch milliseconds: the moment the state was reached where agency reads one — an ended item's end, a hold's
  /// moment — else the moment the item last moved.
  pub at: Option<i64>,
}

/// Wait: what an item waits on, as the item itself carries it. `named` is the thing a `wait` answer named, and
/// `reason` the words the orderer or the supervisor left for why it waits; each is null where none was written,
/// and both are the orderer's own words, which agency carries unchanged. `parts` is the same named thing read
/// part by part, in the order it was written — empty where nothing was named. A consumer words the wait of these
/// parts and never reads `named` itself.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Wait {
  pub named: Option<String>,
  pub reason: Option<String>,
  pub parts: Vec<WaitPart>,
}

/// WaitPart: one part of what an item was set to wait on, as it was written. `kind` is the form its words are
/// written in — `item-end`, `item-deploy`, `seat`, `moment`, or `unknown` for words naming nothing agency can
/// tell whether has come — and the value of that form stands under the key it names: `item` for an item's number,
/// `seat` for a seat's name, `at` for a moment in epoch milliseconds. `raw` is the part as the label holds it.
/// `come` says whether that thing has come by the moment the read was made; it is null where the read could not
/// tell, where the form is unknown, or where the seat whose own ask wrote the wait could not be read
/// (docs/api.md, 「item states」).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct WaitPart {
  pub kind: String,
  pub item: Option<i64>,
  pub seat: Option<String>,
  pub at: Option<i64>,
  pub raw: String,
  pub come: Option<bool>,
}

/// JobWaiting: what a job under way waits on, as one kind and its facts (docs/api.md,
/// 「assignments and jobs」, 「item states」). `for` is the kind: `background-work`, `command`, `answer`, `seat`,
/// `road`, `card`, `supply`, `checkout`, `room` or `review`. `since` is the epoch milliseconds the wait began; a live job
/// that is not on the model answers one for every kind. The kind's own value stands under the key that names the thing it names and under no
/// other: `seat` for the agent or role behind a seat, beside `place`, the queue whose seat of a role is waited for, `checkout` for the repository, `service` for the card
/// service, `check` and `orderer` for a report before its orderer and `owes` for the send a review owes of its
/// own (`close` or `live`). `resting` tells a round resting on its own background work (`true`) from a send holding its commands
/// open (`false`), and `waits` names each thing it stands on. `reason` is the code of why a `seat` wait of a stage
/// stands, null on every other kind and where none is read. `said` is the words that go with it: the supervisor's
/// own for `seat-wait`, and for a `room` wait the refusal with its figures; null otherwise.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct JobWaiting {
  #[serde(rename = "for")]
  pub kind: String,
  /// epoch milliseconds.
  pub since: Option<i64>,
  pub resting: Option<bool>,
  pub seat: Option<String>,
  #[serde(default)]
  pub place: Option<String>,
  pub checkout: Option<String>,
  pub service: Option<String>,
  #[serde(default)]
  pub reason: Option<String>,
  #[serde(default)]
  pub said: Option<String>,
  pub question: Option<i64>,
  pub parked: Option<bool>,
  #[serde(default)]
  pub check: Option<String>,
  #[serde(default)]
  pub orderer: Option<String>,
  #[serde(default)]
  pub owes: Option<String>,
  pub waits: Vec<JobWait>,
}

/// JobStalled: a job whose send has made no progress for the stall span while it still works. `since` is the epoch
/// milliseconds the progress stopped; the mark clears once the send moves or ends (docs/api.md, 「assignments and
/// jobs」).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct JobStalled {
  /// epoch milliseconds.
  pub since: i64,
}

/// JobLooping: a job whose send holds its seat over one check failing again while no checkout it holds changed
/// (docs/agent-control.md, 「A check run again over a checkout that did not change」). `command` is the check's
/// command line before its first pipe, `runs` how many failed runs of it stand together, `failed` the cases the
/// last of them counted failed (null where its runner counts none), `since` when the first of them began and
/// `changed_at` when a checkout last changed, both in epoch milliseconds. The mark clears once a checkout changes,
/// the check passes or the send ends.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct JobLooping {
  pub command: String,
  pub runs: i64,
  pub failed: Option<i64>,
  /// epoch milliseconds.
  pub since: i64,
  /// epoch milliseconds.
  pub changed_at: i64,
}

/// JobWait: one thing a job under way stands on, as the record of the program that made it says: its `id` and
/// `kind` (a shell, a subagent, or whatever else the program named it), the `description` its program gave it,
/// the `command` it runs, its own `since`, and, where the run says them, how far it has come (`passed`,
/// `failed`) and when its log last grew (`last_wrote_at`). A runner that prints no counts is no run with nothing
/// failing, so the counts stay null.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct JobWait {
  pub id: Option<String>,
  pub kind: String,
  pub description: Option<String>,
  pub command: Option<String>,
  /// epoch milliseconds.
  pub since: i64,
  /// epoch milliseconds.
  pub last_wrote_at: Option<i64>,
  pub passed: Option<i64>,
  pub failed: Option<i64>,
}

/// WaitingCommit: one commit of an item's change that is not live yet, and the repository it waits for; none where
/// the record names no repository and the item is assigned to none.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct WaitingCommit {
  pub repository: Option<String>,
  pub commit: String,
}

/// JobReviewAsk: a supervisor's move on a job's report under review; the agent is the one its harness plugin was
/// started for (docs/job-review.md, 「What the orderer may do」).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct JobReviewAsk {
  pub agent_name: String,
  pub job_id: i64,
  /// `ask`, `correct`, `reject`, `pass` or `escalate`.
  pub action: String,
  /// The words the action hands on; required for every action but `pass`.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub text: Option<String>,
  /// For `pass` only: the worker's report written again in the language the brief names, where its wording needed
  /// mending. It stands beside the worker's own words, which are never overwritten, and is what a person is shown.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub report: Option<String>,
}

/// ReviewJob: a move on a job's report under review as the supervisor asks it, everything but the agent its
/// plugin was started for.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ReviewJob {
  /// The job under review, as its review instruction names it.
  pub job_id: i64,
  /// `ask` puts a question to the worker on the check due; `correct` hands the job the exact sentences of the
  /// product to put in word for word, a correction and no sending back; `reject` sends the work back with why and
  /// what is to be done; `pass` passes the check due; `escalate` puts the work to the owner, refused until the work
  /// was sent back as often as the review's ceiling.
  pub action: String,
  /// The question, the sentences to be put in, the reason and the rework, what the check found, or what the owner
  /// is asked and why.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub text: Option<String>,
  /// For `pass` only: the worker's report written again in the language the brief names, which is what a person is
  /// then shown. The worker's own words stand on, unoverwritten.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub report: Option<String>,
}

/// JobMoveAsk: the seat of one stage of a running job changed as a supervisor asks, the job named by its id or by
/// its item; the agent is the one its harness plugin was started for.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct JobMoveAsk {
  pub agent_name: String,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub job_id: Option<i64>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub item_id: Option<i64>,
  /// The stage's key in the job's plan; left out, the stage under way.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub stage: Option<String>,
  /// The agent the stage runs on from now, a key or a label of an agent of the stage's role.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub agent: Option<String>,
  /// The model the stage runs on from now, where it names no agent.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub model: Option<String>,
}

/// MoveJob: a stage's seat to change as the supervisor asks it, everything but the agent its plugin was started for.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct MoveJob {
  /// The job, where the move names it by its id.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub job_id: Option<i64>,
  /// The item whose starting, running or reviewing job is moved, where the move names it by its item.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub item_id: Option<i64>,
  /// The stage's key in the job's plan (`investigation`, `implementation` or `verification`); left out, the stage
  /// under way. The key of a stage the job has passed is refused.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub stage: Option<String>,
  /// The agent the stage runs on from now, a key or a label of an agent of the stage's role. Name this or `model`.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub agent: Option<String>,
  /// The model the stage runs on from now, on a free agent of the stage's role. Name this or `agent`.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub model: Option<String>,
}

/// JobMoved: what a job's stage names for its seat after a move, and what it named before.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct JobMoved {
  pub job_id: i64,
  pub item_id: i64,
  /// The stage's key.
  pub stage: String,
  /// The role the stage runs as.
  pub role: String,
  /// The agent the stage now names; none where it names a model.
  pub agent: Option<String>,
  /// The model the stage now names; none where it names an agent.
  pub model: Option<String>,
  /// The agent the stage named before; none where it named a model or nothing.
  pub previous_agent: Option<String>,
  /// The model the stage named before; none where it named an agent or nothing.
  pub previous_model: Option<String>,
  /// Whether the stage is the one under way, whose send at work is cut at once so the stage goes on at the new
  /// seat.
  pub under_way: bool,
  /// What the send at work does: `graceful-resume` where a send was cut at once and the stage goes on at the new
  /// seat from the words the send went out with; left out where no send carries the job, whose next send goes out
  /// on the new seat.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub running_work: Option<String>,
}

/// What a pipeline node does (docs of the job pipeline, 「Pipelines」): works, carries out an instruction on the report
/// before it, calls a tool, has the report before it reviewed by the orderer, rules on the work before it, or waits
/// for every branch that leads into it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum PipelineNodeKind {
  Work,
  Instruction,
  Tool,
  Review,
  Check,
  Join,
}

/// What a pipeline node runs once for each of.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum PipelineRepeat {
  /// Once for each part the investigation divided the work into.
  Parts,
}

/// When a pipeline's edge is taken: whatever the node's end, or its passed or its failed verdict.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum PipelineCondition {
  Always,
  Pass,
  Fail,
}

/// PipelineTool: the tool a `tool` node calls, by its namespace and name as `bmo use` names it, and its input.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PipelineTool {
  pub namespace: String,
  pub name: String,
  #[serde(default)]
  pub input: serde_json::Map<String, Value>,
}

/// PipelineAgent: an agent a pipeline node declares in itself, registered with the agency under the pipeline's name.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PipelineAgent {
  /// The instructions the agent takes beside its role's.
  pub prompt: String,
  pub provider: String,
  pub model: String,
  #[serde(default)]
  pub effort: Option<String>,
}

/// PipelineNode: one node of a pipeline's graph.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PipelineNode {
  /// The key the node's labels and the edges name it by.
  pub key: String,
  /// The name the node is shown by.
  pub name: String,
  pub kind: PipelineNodeKind,
  /// The role the node's run holds; empty for a node that takes the seat of the node before it or runs no send.
  #[serde(default)]
  pub agent: String,
  /// The words the node's send works by; empty for a `tool` node.
  #[serde(default)]
  pub instruction: String,
  /// The tool a `tool` node calls.
  #[serde(default)]
  pub tool: Option<PipelineTool>,
  /// What the node runs once for each of; none for a node that runs once.
  #[serde(default)]
  pub repeat: Option<PipelineRepeat>,
  /// Whether the node's work ends in commits; such a node runs beside no other.
  #[serde(default)]
  pub commits: bool,
  /// An agent of the deployment the node's run takes, by its key or label.
  #[serde(default)]
  pub seat: Option<String>,
  /// An agent the node declares in itself; a node names a `seat` or declares one, never both.
  #[serde(default)]
  pub declare: Option<PipelineAgent>,
  /// Whether a `review` node stands aside: work that passes cleanly before it runs on past it, and only a report
  /// that falls short is put to the orderer at it.
  #[serde(default)]
  pub aside: bool,
}

/// PipelineEdge: a way from one node to another, taken when the first ends as `when` says.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PipelineEdge {
  pub from: String,
  pub to: String,
  pub when: PipelineCondition,
  /// The most times a `fail` edge may be taken before the failed verdict goes to the supervisor as a question;
  /// every edge of a loop carries one.
  #[serde(default)]
  pub max: Option<i64>,
}

/// PipelineCreate: a pipeline's first definition.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PipelineCreate {
  pub name: String,
  pub node: Vec<PipelineNode>,
  pub edge: Vec<PipelineEdge>,
}

/// PipelineChange: a pipeline's next definition, which is written as its next version.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PipelineChange {
  pub node: Vec<PipelineNode>,
  pub edge: Vec<PipelineEdge>,
}

/// PipelineVersion: one version a pipeline was written as.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct PipelineVersion {
  pub version: i64,
  /// `install` for the installation's own, else the caller that wrote it.
  pub written_by: String,
  /// Epoch milliseconds.
  pub written_at: i64,
}

/// PipelineRecord: one version of a pipeline's definition, and every version it was written as.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct PipelineRecord {
  pub name: String,
  /// The version `node` and `edge` are.
  pub version: i64,
  /// Whether the pipeline is the one a job runs where its item names none.
  pub default: bool,
  pub node: Vec<PipelineNode>,
  pub edge: Vec<PipelineEdge>,
  pub versions: Vec<PipelineVersion>,
}

/// PipelineSummary: one pipeline's latest version, without its definition.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct PipelineSummary {
  pub name: String,
  /// The latest version.
  pub version: i64,
  pub default: bool,
  pub written_by: String,
  /// Epoch milliseconds.
  pub written_at: i64,
}

/// PipelineList: the pipelines that stand, and the name of the one a job runs where its item names none.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct PipelineList {
  pub default: String,
  pub pipelines: Vec<PipelineSummary>,
}

/// PipelineDefaultChange: the pipeline a job runs where its item names none.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct PipelineDefaultChange {
  pub name: String,
}

/// OwnedPipelineDefault: the pipeline an owner's jobs run where their items name none.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct OwnedPipelineDefault {
  pub name: String,
  /// Whether it is a shared pipeline rather than one of the owner's own.
  pub shared: bool,
}

/// OwnedPipelineList: what one owner's jobs can run.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct OwnedPipelineList {
  /// The owner's own choice; null where the owner made none and the shared default runs.
  pub default: Option<OwnedPipelineDefault>,
  /// The owner's own; `default` marks the one the owner chose.
  pub pipelines: Vec<PipelineSummary>,
  /// The shared ones no pipeline of the owner's shares a name with; `default` marks the shared default.
  pub shared: Vec<PipelineSummary>,
}

/// OwnedPipelineRecord: one pipeline as an owner reads it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct OwnedPipelineRecord {
  /// Whether it is a shared pipeline rather than one of the owner's own; `default` marks the shared default on a
  /// shared one and the owner's choice on the owner's own.
  pub shared: bool,
  #[serde(flatten)]
  pub record: PipelineRecord,
}

/// OwnedPipelineDefaultChange: the pipeline an owner's jobs run where their items name none, the owner's own or a
/// shared one; null takes the choice back. The member is always said.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct OwnedPipelineDefaultChange {
  #[serde(deserialize_with = "Option::deserialize")]
  pub default: Option<String>,
}

/// WorkCheck: one check run when a coder says the work is done (docs/job-review.md, 「The worker's word that the work
/// is done」): a shell command run in a checkout, which passes on exit code 0, and the words handed back to the coder
/// where it fails.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct WorkCheck {
  /// The key that never changes.
  pub name: String,
  pub label: String,
  pub command: String,
  /// The words handed back, with `{repository}`, `{path}`, `{commit}` and `{output}` filled in.
  pub words: String,
  /// The repositories it is for; none is every one.
  pub repositories: Vec<String>,
  /// Whether it runs once a job rather than once for every changed repository.
  pub once: bool,
  pub enabled: bool,
  pub timeout_seconds: i64,
  /// Epoch milliseconds.
  pub updated_at: i64,
}

/// WorkCheckCreate: a check to add.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct WorkCheckCreate {
  pub name: String,
  pub label: String,
  pub command: String,
  pub words: String,
  #[serde(default)]
  pub repositories: Vec<String>,
  #[serde(default)]
  pub once: bool,
  pub enabled: bool,
  pub timeout_seconds: i64,
}

/// WorkCheckChange: a check's new content, written over the whole of it; its name stays.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct WorkCheckChange {
  pub label: String,
  pub command: String,
  pub words: String,
  #[serde(default)]
  pub repositories: Vec<String>,
  #[serde(default)]
  pub once: bool,
  pub enabled: bool,
  pub timeout_seconds: i64,
}

/// WorkCheckList: the checks that stand.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct WorkCheckList {
  pub checks: Vec<WorkCheck>,
}

/// JobStopAsk: a job a supervisor stops, by its id or by its item; the agent is the one its harness plugin was
/// started for.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct JobStopAsk {
  pub agent_name: String,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub job_id: Option<i64>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub item_id: Option<i64>,
  pub reason: String,
}

/// StopJob: a job to stop as the supervisor asks it, everything but the agent its plugin was started for.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct StopJob {
  /// The job, where the stop names it by its id.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub job_id: Option<i64>,
  /// The item whose starting or running job is stopped, where the stop names it by its item.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub item_id: Option<i64>,
  /// Why, in a short line: the job's report.
  pub reason: String,
}

/// WorkKeyAssignment: one work key's tier, the tiers it may be assigned, the owner's choices from before the
/// tiers kept for review, and what it resolves to on each provider of the registry's archive.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct WorkKeyAssignment {
  pub key: String,
  /// The key in kebab case, the word a screen words it by.
  pub code: String,
  /// The English name its profile gives, none for a key no profile declares.
  pub label: Option<String>,
  pub tier: String,
  pub choices: Vec<String>,
  /// Each `provider`, `previous` and `accepted`.
  pub conflicts: Vec<Value>,
  /// Each `provider`, `selection`, `error` (one short clause), `detail` (the whole of why) and `errorCode`.
  pub effective: Vec<Value>,
}

/// WorkKeyAssignmentPage:
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct WorkKeyAssignmentPage {
  pub items: Vec<WorkKeyAssignment>,
  pub more: bool,
}

/// WorkKey:
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct WorkKey {
  pub key: String,
  pub provider: String,
  pub model: String,
  pub thinking: Option<bool>,
  pub effort: Option<String>,
  pub answer_tokens: Option<i64>,
  pub cap_ms: i64,
  pub run_mode: String,
}

/// RoadBlock:
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct RoadBlock {
  pub id: i64,
  pub selection: String,
  /// epoch milliseconds
  pub until: i64,
  pub reason: String,
}

/// One reason the queue's minute pass kept: why a waiting item or a free agent does not start.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct QueueReason {
  /// `item:<number>` or `agent:<name>`.
  pub subject: String,
  /// `item`, `agent` for a free agent that is not idle, or `idle` for an idle agent.
  pub kind: String,
  /// Why it is, as one word a screen has fixed words for: `supervisor-answer`, `seat-wait`,
  /// `server-concurrency`, `no-seat-of-place` and the rest.
  pub code: String,
  pub reason: String,
  /// `system`, or `orderer` for the item's `waiting-why` label.
  pub source: String,
  /// Since when the same reason holds, in epoch milliseconds.
  pub since: i64,
}

/// The queue as the last minute pass read it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct QueueStanding {
  /// When the last pass read it, in epoch milliseconds; null before any pass.
  pub read_at: Option<i64>,
  pub reasons: Vec<QueueReason>,
}

/// LaunchRoom:
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct LaunchRoom {
  pub held: bool,
  pub reasons: Vec<Value>,
  pub job_count: i64,
  pub browser_job_count: i64,
}

/// An endpoint's model ids by the family word Claude Code picks a model by:
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct EndpointModels {
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub opus: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub sonnet: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub haiku: Option<String>,
}

/// One usage window of a slot as the usage-window store holds it (docs/usage-windows.md).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct UsageWindow {
  pub name: String,
  /// The login the slot is kept under, none on a provider that holds no logins.
  pub account: Option<String>,
  /// The provider the window was read of.
  pub mode: String,
  /// The share of the limit used, 0 to 1.
  pub utilization: f64,
  /// epoch seconds
  pub resets_at: Option<i64>,
  /// epoch seconds: when the reading it came in was seen.
  pub seen_at: i64,
  pub duration_minutes: Option<i64>,
  pub limit_name: Option<String>,
}

/// Account:
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Account {
  pub id: String,
  pub provider: String,
  /// The user it belongs to, as `userId` names it.
  pub user_name: Option<i64>,
  pub held: bool,
  pub home: Option<String>,
  /// The usage a report named, on the report's answer; null on the list.
  pub window: Value,
  /// The account's session window, none where it holds none: an endpoint account never does.
  #[serde(default)]
  pub session: Option<UsageWindow>,
  /// The account's week window, none where it holds none.
  #[serde(default)]
  pub week: Option<UsageWindow>,
  /// What an endpoint account has left, where its endpoint's provider offers a balance.
  #[serde(default)]
  pub balance: Option<Balance>,
  /// epoch milliseconds
  pub rest_until: Option<i64>,
  /// One of `directory`, `token`, `endpoint` or `api-key`.
  pub credential_kind: Option<String>,
  /// An endpoint account's base URL.
  pub endpoint_url: Option<String>,
  /// An endpoint account's key file or an `api-key` account's secret. Its content is never reported.
  pub key_file: Option<String>,
  /// An endpoint account's model ids by family word.
  pub models: Option<EndpointModels>,
  /// The base prompt a worker's run on it opens with.
  pub base_prompt: Option<String>,
  /// The person it belongs to, or null for the deployment's own.
  #[serde(default)]
  pub user_id: Option<i64>,
  /// The node a person's login stands on, or null.
  #[serde(default)]
  pub node: Option<String>,
}

/// Rest: the deployment's rest as it stands, or as a write or an end of it left it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Rest {
  pub resting: bool,
  /// epoch seconds
  pub until: Option<i64>,
  pub kind: Option<String>,
  /// The login a written rest stands under, null for the service's outage.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub account_id: Option<String>,
  /// Whether a write wrote its rest, false where one already standing there was left as it stood.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub written: Option<bool>,
  /// Whether a write's rest was the one that silenced the deployment.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub silenced: Option<bool>,
  /// Whether the deployment rested before an end by hand.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub ended: Option<bool>,
}

/// SupervisorRoad: a supervisor's one road, and whether a send would go out on it now.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct SupervisorRoad {
  pub supervisor: String,
  /// the provider of the road its next send goes out on — the first of its list that can answer, else its first —
  /// null where its row names no road
  #[serde(default)]
  pub provider: Option<String>,
  /// that road's account, where its provider holds logins
  #[serde(default)]
  pub account: Option<String>,
  #[serde(default)]
  pub model: Option<String>,
  #[serde(default)]
  pub effort: Option<String>,
  /// `on`, `off`, or null for the provider's own
  #[serde(default)]
  pub thinking: Option<String>,
  /// the most tokens a run's thinking may spend, where its provider's program reads a cap; null for the
  /// program's own
  #[serde(default)]
  pub thinking_budget: Option<i64>,
  /// its roads in order (docs/supervisors.md, 「What a supervisor row holds」)
  #[serde(default)]
  pub roads: Vec<AgentRoad>,
  /// whether a send would go out on one of its roads now
  pub answers: bool,
  /// the sentence a send would fail with where its road cannot take it, null where it can
  #[serde(default)]
  pub reason: Option<String>,
}

/// Usage:
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Usage {
  pub groups: Vec<UsageGroup>,
  /// epoch milliseconds
  pub after: i64,
  /// epoch milliseconds
  pub before: i64,
}

/// UsageGroup: what the jobs, or a round's sends, under one key of a usage query spent (docs/api.md,
/// 「accounts, rest and usage」).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct UsageGroup {
  /// The value the query groups by; empty where the job holds none.
  pub key: String,
  /// What the group's jobs' models spent.
  pub tokens: i64,
  /// How many jobs are behind the figure; 0 for a round.
  pub jobs: i64,
  /// How many sends a round holds; absent outside `round`.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub sends: Option<i64>,
  /// epoch milliseconds
  pub first_at: i64,
  /// epoch milliseconds
  pub last_at: i64,
  /// The input tokens summed over the jobs whose sends reported all four kinds; null where none did.
  pub input_tokens: Option<i64>,
  /// The output tokens summed over the jobs whose sends reported all four kinds; null where none did.
  pub output_tokens: Option<i64>,
  /// The cache-read tokens summed over the jobs whose sends reported all four kinds; null where none did.
  pub cache_read_tokens: Option<i64>,
  /// The cache-write tokens summed over the jobs whose sends reported all four kinds; null where none did.
  pub cache_write_tokens: Option<i64>,
  /// How many jobs spent tokens without reporting all four kinds.
  pub unsplit_jobs: i64,
  /// What those jobs spent.
  pub unsplit_tokens: i64,
  /// The tokens the roles' sessions on the key carry; null where no session is matched to the key.
  pub context_tokens: Option<i64>,
  /// What the group's jobs or runs cost in US dollars; null where none reported a cost.
  #[serde(default)]
  pub cost_usd: Option<f64>,
}

/// Settings:
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Settings {
  /// The supervisor whose brain a role's run reads and writes, or null.
  pub research_supervisor: Option<String>,
  pub downgrade_return: Value,
  /// The console secret, of the kind `card`, the DeepSeek top-up reads its card from, or null for none.
  pub deepseek_card_secret: Option<String>,
  /// The console secret, of the kind `account-login`, the DeepSeek top-up signs in with, or null for none.
  pub deepseek_login_secret: Option<String>,
  /// The minutes between two flushes of the deploy queue in force: the owner's, else the policy's.
  pub deploy_flush_minutes: i64,
  /// How long a standing notice waits after it was last told before it is told again, in seconds.
  #[serde(default)]
  pub notice_retell_seconds: Option<u64>,
  /// How long after a change the sender waits before it owes a notice not owed yet, in seconds.
  #[serde(default)]
  pub notice_owe_grace_seconds: Option<u64>,
  /// How long after it was last told a waiting job is told again, in seconds.
  #[serde(default)]
  pub wait_retell_seconds: Option<u64>,
  /// How long a job waits before the owner is told of its wait as well, in seconds.
  #[serde(default)]
  pub wait_raise_seconds: Option<u64>,
  /// How long a job stands starting before its orderer is told once more, in seconds.
  #[serde(default)]
  pub starting_seconds: Option<u64>,
  /// How long a commit waits for its batch deployment before it is told as not going live, in minutes.
  #[serde(default)]
  pub deploy_stale_minutes: Option<u64>,
  /// How many subagents a session may run at once.
  #[serde(default)]
  pub max_subagents: Option<u64>,
}

/// SupervisorSettings: a supervisor as its settings page shows it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct SupervisorSettings {
  pub agent: String,
  pub label: String,
  pub icon: Option<String>,
  /// Whether the deployment seeds it.
  pub builtin: bool,
  pub prompt_shape: String,
  /// What its order names first.
  pub provider: Option<String>,
  pub model: Option<String>,
  /// The registration its order names at the registry's provider, or null.
  pub registration: Option<String>,
  /// Every offered registration, each `name` and `label`.
  pub registrations: Vec<Value>,
  /// The model files behind its registration.
  pub entries: Vec<Value>,
  pub serving: Option<String>,
  pub model_use: Option<Value>,
  /// `referenceOn`, `brainOn`, `loopRecallOn`, `toolsAllowed`, `persona`, `liveOn`,
  /// `liveHearing`, `liveVoice`, `liveSilenceMs`, `livePatienceMs`,
  /// `messageLanguage`, `voiceLanguage`, `briefingLanguage`, `generation`, `updatedAt` and `updatedBy`.
  pub settings: Value,
  /// Every generation setting with its bounds.
  pub generation_settings: Vec<Value>,
  /// The bounds and default of `liveSilenceMs` and `livePatienceMs`, each `min`, `max` and `default`.
  pub live_waits: Value,
  /// The languages each of `messageLanguage`, `voiceLanguage` and `briefingLanguage` may be set to, by its name.
  pub output_languages: Value,
  pub thinking: Option<bool>,
  pub persona_file: String,
  pub base_prompt: Option<String>,
  pub base_prompts: Vec<Value>,
  /// The system prompt its next send carries, `characters`, `hash` and `text`, where its prompt shape is `pieces`.
  pub system: Option<Value>,
  /// Its room sessions.
  pub sessions: Vec<Value>,
}

/// SupervisorReset: what a reset of a supervisor took, or would take on a dry run.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct SupervisorReset {
  pub agent: String,
  pub label: String,
  pub ranges: Vec<String>,
  /// The rooms it answers alone, each `chatId` and `title`.
  pub alone: Vec<Value>,
  /// The rooms it shares with other supervisors, each `chatId` and `title`.
  pub shared: Vec<Value>,
  /// What it took of each table and range, each `table`, `range` and `rows`.
  pub rows: Vec<Value>,
  /// The harness records it took.
  pub files: Vec<String>,
  /// The brain's answer for the person range, or null.
  pub brain: Value,
}

/// Worker:
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Worker {
  pub name: String,
  pub label: String,
  pub cwd: String,
  pub icon: Option<String>,
  pub builtin: bool,
  pub node_name: Option<String>,
  pub role: Option<String>,
  /// working while a job of its is starting or running, or idle
  pub state: String,
  /// The job it is working on, where it is working.
  #[serde(default)]
  pub job_id: Option<i64>,
  /// That job's item.
  #[serde(default)]
  pub item_id: Option<i64>,
  pub sampling: Value,
  pub session_id: Option<String>,
  pub run_count: i64,
  /// epoch milliseconds
  pub last_run_at: Option<i64>,
  /// The documents its session's prefix carries, in order: a relative path from its checkout, an absolute
  /// one where it stands.
  #[serde(default)]
  pub prefix_documents: Vec<String>,
}

/// WorkerDefinition:
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct WorkerDefinition {
  pub trailer: String,
  pub handoff: Option<String>,
}

/// Workbench:
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Workbench {
  pub root: String,
  pub scratches: Vec<Value>,
}

/// PrefixCheckAsk:
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct PrefixCheckAsk {
  pub worker_name: String,
  pub files: Vec<Value>,
}

/// PrefixCheck:
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct PrefixCheck {
  pub touched: Vec<Value>,
}

/// Hook:
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Hook {
  pub point: String,
  pub url: String,
  pub token: Option<String>,
}

/// PublishedEvent:
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct PublishedEvent {
  pub kind: String,
  pub data: Value,
}

/// RoomHolding:
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct RoomHolding {
  pub room_id: i64,
  pub holdings: Vec<Value>,
}

/// RoomMoveAsk: a room moved from one number to another; a message number not listed keeps its value.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct RoomMoveAsk {
  pub from_room_id: i64,
  pub to_room_id: i64,
  pub messages: Vec<RoomMessageMove>,
}

/// RoomMessageMove: a message's number in the old room and in the new one.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct RoomMessageMove {
  pub from: i64,
  pub to: i64,
}

/// RoomMoved: the rows a room's move changed, by table.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct RoomMoved {
  pub moved: std::collections::BTreeMap<String, u64>,
}

/// HookPage:
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct HookPage {
  pub items: Vec<Hook>,
  pub more: bool,
}

/// AgentPage:
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct AgentPage {
  pub items: Vec<Agent>,
  pub more: bool,
}

/// AgentRoleBundle: a bundle a role may give, by its name and the label a screen writes it by.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct AgentRoleBundle {
  pub name: String,
  pub label: String,
}

/// RoleSessions: whether a role's runs go on in the session an earlier run left while its cache is warm,
/// `keep`, or each open a session of its own, `fresh`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum RoleSessions {
  #[default]
  Keep,
  Fresh,
}

/// AgentRole: one role an agent may hold, as the store keeps it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct AgentRole {
  pub name: String,
  pub label: String,
  pub bundles: Vec<AgentRoleBundle>,
  /// The most of its agents that run a send at once; null where it is unbounded.
  pub max_concurrent: Option<i64>,
  /// The prompt its agents are given before their own; null where it carries none.
  pub prompt: Option<String>,
  /// The tier its work key `role:<name>` is assigned; null where none is.
  pub tier: Option<String>,
  /// Whether its runs keep their sessions.
  pub sessions: RoleSessions,
  /// How many agent rows hold it.
  pub agents: i64,
  /// Whether a kind's own is it, which keeps it from being removed.
  pub kind_default: bool,
}

/// AgentRoleList: every role an agent may hold, and every bundle a role may give.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct AgentRoleList {
  pub roles: Vec<AgentRole>,
  pub bundles: Vec<AgentRoleBundle>,
}

/// AgentRoleAsk: the body that adds a role.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct AgentRoleAsk {
  /// kebab-case, held by no role and no co-worker role
  pub name: String,
  pub label: String,
  /// bundle names the policy declares
  pub bundles: Vec<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub max_concurrent: Option<i64>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub prompt: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub tier: Option<String>,
  /// `keep` where none is named
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub sessions: Option<RoleSessions>,
}

// A field given, even as null, read as given; a field left out stays none.
fn present<'de, D: serde::Deserializer<'de>, T: Deserialize<'de>>(
  given: D,
) -> Result<Option<Option<T>>, D::Error> {
  Option::<T>::deserialize(given).map(Some)
}

/// AgentRoleChange: a change to a role; a field left out keeps what it holds, and a bound, a prompt or a
/// tier given as null is cleared.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct AgentRoleChange {
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub label: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub bundles: Option<Vec<String>>,
  #[serde(default, deserialize_with = "present", skip_serializing_if = "Option::is_none")]
  pub max_concurrent: Option<Option<i64>>,
  #[serde(default, deserialize_with = "present", skip_serializing_if = "Option::is_none")]
  pub prompt: Option<Option<String>>,
  #[serde(default, deserialize_with = "present", skip_serializing_if = "Option::is_none")]
  pub tier: Option<Option<String>>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub sessions: Option<RoleSessions>,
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

/// PromptDocumentPage:
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct PromptDocumentPage {
  pub items: Vec<PromptDocument>,
  pub more: bool,
}

/// ChatDocument: one of the supervisor's own documents, as it stands now.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ChatDocument {
  pub name: String,
  pub kind: String,
  /// `stored` where the owner's text stands, `file` where the deployed file does.
  pub source: String,
  /// When the stored text was last saved, in seconds; null on a document standing as its file.
  pub version: Option<i64>,
  pub text: String,
}

/// ChatDocumentPage:
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ChatDocumentPage {
  pub items: Vec<ChatDocument>,
  pub more: bool,
}

/// ChatDocumentChange:
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ChatDocumentChange {
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub action: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub text: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub by: Option<String>,
}

/// Rulebook:
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Rulebook {
  pub name: String,
  pub text: String,
}

/// Rulebooks:
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Rulebooks {
  pub rulebooks: Vec<Rulebook>,
}

/// SessionPage:
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct SessionPage {
  pub items: Vec<Session>,
  pub more: bool,
}

/// RunPage:
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct RunPage {
  pub items: Vec<Run>,
  pub more: bool,
}

/// LogLinePage:
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct LogLinePage {
  pub items: Vec<LogLine>,
  pub more: bool,
}

/// One agent's log across its runs: its lines, whether another page waits towards the way it was read,
/// and, for a page opened at a moment, whether older lines stand before it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct AgentLogPage {
  pub items: Vec<LogLine>,
  pub has_more: bool,
  #[serde(default)]
  pub has_older: bool,
}

/// ExecutionPage:
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ExecutionPage {
  pub items: Vec<Execution>,
  pub more: bool,
}

/// BackgroundWork: one task a supervisor's program still runs in its own background after the send that launched it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct BackgroundWork {
  pub task: String,
  pub kind: String,
  pub description: String,
  pub command: Option<String>,
  pub room_id: Option<i64>,
  pub agent_name: Option<String>,
  /// The run whose program launched it, which is how a consumer ties the task to the job it belongs to.
  pub run_name: Option<String>,
  pub launched_at: i64,
  pub status: String,
}

/// BackgroundWorkPage:
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct BackgroundWorkPage {
  pub items: Vec<BackgroundWork>,
  pub more: bool,
}

/// BackgroundWorkStopAsk: a stop of one task of a supervisor's background work, and why, for the server's log.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct BackgroundWorkStopAsk {
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub reason: Option<String>,
}

/// BackgroundWorkStopped: what a stop of one task took: every task it ended, whether it ended the place's program
/// to reach them, and the processes still standing once its bound passed.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct BackgroundWorkStopped {
  pub ended: Vec<BackgroundWork>,
  pub program_ended: bool,
  pub left: Vec<i32>,
}

/// BackgroundWorkOutput: what one task of a supervisor's background work has written, as lines, oldest first.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct BackgroundWorkOutput {
  pub task: String,
  pub kind: String,
  pub lines: Vec<String>,
  pub more: bool,
  pub running: bool,
}

/// OvertimeRequestPage:
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct OvertimeRequestPage {
  pub items: Vec<OvertimeRequest>,
  pub more: bool,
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

/// ProviderPage:
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ProviderPage {
  pub items: Vec<Provider>,
  pub more: bool,
}

/// ModelPage:
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ModelPage {
  pub items: Vec<Model>,
  pub more: bool,
}

/// TierPage:
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct TierPage {
  pub items: Vec<Tier>,
  pub more: bool,
}

/// Where a fold ratio comes from: the table's row, the provider's own declared share where the table holds none, or the general share where the provider declares none either.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub enum FoldRatioSource {
  #[serde(rename = "set")]
  Set,
  #[serde(rename = "provider")]
  Provider,
  #[serde(rename = "default")]
  Default,
}

/// A provider's fold ratio at a tier: the share of a model's window a session may fill before it is folded once the send that crossed it is over.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct FoldRatio {
  pub provider: String,
  pub tier: String,
  pub ratio: f64,
  pub source: FoldRatioSource,
}

/// FoldRatioPage:
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct FoldRatioPage {
  pub items: Vec<FoldRatio>,
  pub more: bool,
}

/// The body that sets a provider's fold ratio at a tier: a share above 0 and at most 1.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct FoldRatioWrite {
  pub ratio: f64,
}

/// RoadBlockPage:
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct RoadBlockPage {
  pub items: Vec<RoadBlock>,
  pub more: bool,
}

/// AccountPage:
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct AccountPage {
  pub items: Vec<Account>,
  pub more: bool,
  /// Each person's supply as the roads it serves, on the administrator's and the deployment's own calls alone.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub personal_supply: Option<Vec<PersonSupply>>,
}

/// WorkerPage:
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct WorkerPage {
  pub items: Vec<Worker>,
  pub more: bool,
}

/// Assignment: A worker held for one item for the harness that asked. held until POST /jobs uses it; running while its job runs; released when the harness lets it go or the job ends. No clock ends a hold.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Assignment {
  pub id: i64,
  pub item_id: i64,
  pub holder_name: String,
  pub worker_name: String,
  /// The repository the checkout `workerName` names is of, none for a checkout no repository holds any longer.
  #[serde(default)]
  pub repository_name: Option<String>,
  /// The role the item's job runs as.
  #[serde(default)]
  pub role_name: Option<String>,
  pub state: AssignmentState,
  /// epoch milliseconds
  pub created_at: i64,
  /// epoch milliseconds
  pub changed_at: i64,
}

/// AssignmentPage:
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct AssignmentPage {
  pub items: Vec<Assignment>,
  pub more: bool,
}

/// JobItem: the item as the harness read it from the job service: its name, what its work is to reach and the
/// stage of the plan it stands on, with the labels, the room and the repository a launch reads. Of the words an
/// item holds of itself the goal opens every stage; its background and conversation are read from the job service
/// for the investigation alone, and the rewrites a further instruction left behind reach no launch.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct JobItem {
  pub title: String,
  /// What the work is to reach: the item's goal, or the one text of an item raised before a goal was one of its
  /// fields.
  pub goal: String,
  /// the caller's own metadata
  pub labels: BTreeMap<String, String>,
  /// The room the item was filed from, where it names one: the room a job's end is told in.
  #[serde(default)]
  pub scope: Option<String>,
  /// The repository the item goes to, where it names one: an assignment naming no assignee takes a checkout
  /// of this repository alone.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub assignee_name: Option<String>,
  /// The item's small-model instruction, where it carries one.
  #[serde(default)]
  pub instruction: Option<JobInstruction>,
}

/// JobInstruction: the whole of a small-model instruction: the checkout the change is made in, the
/// canonical documents it answers to, the sentences it must make or keep true and the commands whose
/// passing says it is done; every one present and none empty.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct JobInstruction {
  pub repository: String,
  pub documents: Vec<String>,
  pub sentences: Vec<String>,
  pub checks: Vec<String>,
}

/// Job: itemId and leaseId are the harness's references, kept as given: the harness renews the lease, and reports and closes the item in the job service from report and outcome.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Job {
  pub id: i64,
  pub item_id: i64,
  pub lease_id: i64,
  pub holder_name: String,
  pub assignment_id: i64,
  pub worker_name: String,
  /// The repository the checkout `workerName` names is of, none for a checkout no repository holds any longer.
  #[serde(default)]
  pub repository_name: Option<String>,
  /// The role the job runs as.
  #[serde(default)]
  pub role_name: Option<String>,
  /// The agent that does the job's work, the one its item's `agent` label named; none for a job launched before
  /// items named one. Its log's lines stand under this name.
  #[serde(default)]
  pub agent_name: Option<String>,
  pub session_id: Option<String>,
  pub run_id: Option<i64>,
  pub run_name: Option<String>,
  pub state: JobState,
  pub outcome: Option<String>,
  pub report: Option<String>,
  /// What the job's sends spent, the kinds `usage` reports, together; 0 until one ends or where its
  /// road reported no figures.
  pub token_count: i64,
  /// What the job's send spent, apart; none until it ends or where its road reported no figures.
  #[serde(default)]
  pub usage: Option<RunUsage>,
  /// The small-model instruction the job carries, where it carries one.
  #[serde(default)]
  pub instruction: Option<JobInstruction>,
  /// Every road the job's sends went out on, in order, each with why the road before it was left.
  #[serde(default)]
  pub roads: Vec<JobRoad>,
  /// Why the job waits, where no provider of its order can answer now; none whenever a send is out. Its words are
  /// the job's own sentence, for its log and its notices: what a consumer words a wait from is `jobWaiting`.
  #[serde(default)]
  pub held_for: Option<String>,
  /// What the job waits on, as one kind and its facts; none where it waits on nothing, or where the answer holds
  /// no facts of the wait (docs/api.md, 「assignments and jobs」).
  #[serde(default)]
  pub job_waiting: Option<JobWaiting>,
  /// Since when its send has made no progress, where it has made none for the stall span while it still works
  /// (docs/api.md, 「assignments and jobs」).
  #[serde(default)]
  pub job_stalled: Option<JobStalled>,
  /// The check it keeps running again over checkouts nobody changed, where one is marked.
  #[serde(default)]
  pub job_looping: Option<JobLooping>,
  /// Why its send last ended short, as a code: the engine's error kind (`rate_limit`, `overloaded`, ...), or
  /// `loop` for a job stopped for its loop; none where its sends ended as they should.
  #[serde(default)]
  pub end_cause: Option<String>,
  /// The job this one took up again from the stage it stood at; none for a job launched from its
  /// first stage.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub resumed_from: Option<i64>,
  /// What chose its provider and model; none for a job launched before it was kept.
  #[serde(default)]
  pub chosen_by: Option<JobChoice>,
  /// Where its review stands (docs/job-review.md).
  pub review: JobReview,
  /// epoch milliseconds
  pub started_at: i64,
  /// epoch milliseconds
  pub ended_at: Option<i64>,
}

/// JobStageSeat: one stage of a job's plan, as the plan's order answers it: what its send runs as, and what it
/// took as its seat once its send opened (docs/job-review.md, 「Stages」).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct JobStageSeat {
  /// The kind of stage it is: `investigation`, `implementation` or `verification`.
  pub key: String,
  /// The role it runs as: the one its seat names, else the one the plan's stage names.
  pub role: Option<String>,
  /// The agent its send went out on; none until its send settled a seat.
  pub agent: Option<String>,
  /// The provider of the road its sends went out on; none until its send settled a seat.
  pub provider: Option<String>,
  /// The model its sends went out on; none until its send settled a seat.
  pub model: Option<String>,
  /// Whether its send has settled a seat. False for a stage the job has not reached.
  pub taken: bool,
  /// The part it works, where the investigation divided the work; none otherwise.
  pub part: Option<String>,
  /// Its part's place among the parts, counted from 1; none where it works no part.
  pub part_index: Option<i64>,
  /// How many parts the work was divided into; none where it was divided into none.
  pub parts: Option<i64>,
}

/// JobReview: where a job's review stands.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct JobReview {
  /// The steps the job runs in order, empty for a job of one stage.
  pub stages: Vec<String>,
  /// Every stage of the plan in its order, each with the role it runs as and the seat its send took; empty for
  /// a job of one stage, which runs no plan of stages (docs/job-review.md, 「Stages」).
  #[serde(default)]
  pub stage_seats: Vec<JobStageSeat>,
  /// The stage under way counted from 1, or none for the final report.
  pub stage: Option<i64>,
  pub round: i64,
  /// The check due now, kept while a question of it is out; none while a work send runs.
  pub check: Option<String>,
  pub rejections: i64,
  /// The owner's question while the work waits on it.
  pub question: Option<i64>,
  /// Whether the job gave its checkout up while that question waited.
  pub parked: bool,
}

/// JobReviewed: where a job stands after its orderer's move, as `POST /job-reviews` answers it: nothing of its
/// report, its steps or its spend, which the review's instruction told or a read of the job answers.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct JobReviewed {
  pub id: i64,
  pub item_id: i64,
  pub state: JobState,
  /// Where its review stands now.
  pub review: ReviewPosition,
}

/// ReviewPosition: where a job's review stands, without its steps.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ReviewPosition {
  /// The stage under way counted from 1, or none for the final report.
  pub stage: Option<i64>,
  /// How many stages the job runs in, 1 for a job of one stage.
  pub stages: i64,
  pub round: i64,
  /// The check due now, kept while a question of it is out; none while a work send runs.
  pub check: Option<String>,
  pub rejections: i64,
  /// The owner's question while the work waits on it.
  pub question: Option<i64>,
}

/// JobRoad: one road a job's send went out on.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct JobRoad {
  pub provider: String,
  pub model: String,
  /// The login it went out on, where its provider holds logins.
  pub account: Option<String>,
  /// epoch milliseconds
  pub at: i64,
  /// Why the road before it was left; none on the first.
  pub reason: Option<String>,
}

/// JobPage:
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct JobPage {
  pub items: Vec<Job>,
  pub more: bool,
}

/// JobPrompt:
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct JobPrompt {
  pub job_id: i64,
  pub text: String,
  pub english: Option<String>,
}

/// SessionWork:
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct SessionWork {
  pub session_id: String,
  pub item_id: Option<i64>,
  pub results: Vec<Value>,
}

/// SessionLoads:
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct SessionLoads {
  pub session_id: String,
  pub documents: Vec<Value>,
}

/// The body that asks for a worker to be assigned to an item.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct AssignWorker {
  pub item_id: i64,
  pub holder_name: String,
  pub item: JobItem,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub assignee_name: Option<String>,
  /// The role the item's job runs as, a role the store holds; `worker` where it names none.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub role_name: Option<String>,
}

/// The body that asks for a checkout of another repository lent to a running job, which names the job by the run
/// it works in.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct BorrowAsk {
  pub run_name: String,
  pub repository_name: String,
  /// wait for a checkout to come free rather than be refused for none
  #[serde(default, skip_serializing_if = "std::ops::Not::not")]
  pub wait: bool,
}

/// A checkout lent to a job: the checkout's name, where it stands, and the assignment held in the job's name.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Borrowing {
  pub worker_name: String,
  pub cwd: String,
  pub assignment_id: i64,
}

/// The body that says, from a running job, that the step its send works is done: the job named by the run it works
/// in, the checks owed once the change is live, and the parts an investigation divided its work into.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct WorkDoneAsk {
  pub run_name: String,
  /// checks owed once the change is live, each in a sentence
  #[serde(default, skip_serializing_if = "Vec::is_empty")]
  pub live_checks: Vec<String>,
  /// the parts an investigation divides its work into, each in a sentence; two or more split the work
  #[serde(default, skip_serializing_if = "Vec::is_empty")]
  pub parts: Vec<String>,
  /// the repository each part is meant for, in the order of `parts`; empty where the parts name none
  #[serde(default, skip_serializing_if = "Vec::is_empty")]
  pub part_repositories: Vec<String>,
  /// the word, at any stage, that work is left which only the supervisor can unblock: what blocks it and the
  /// answer needed; the question goes to the supervisor and the job waits for the answer
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub blocked: Option<String>,
  /// the number, counted from 1, of the part this send carried out, where its work was handed one part of several
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub did_part: Option<i64>,
}

/// The word that a job's work is done, as it was kept: the job, where each checkout it holds stood, the checks
/// owed once the change is live, and the parts the investigation named.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct WorkDone {
  pub job_id: i64,
  /// each checkout's repository and the commit it stood at
  pub heads: BTreeMap<String, String>,
  pub live_checks: Vec<String>,
  #[serde(default)]
  pub parts: Vec<String>,
  /// what blocks the work and the answer needed, where the send said only the supervisor can unblock it
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub blocked: Option<String>,
}

/// The body that releases an assignment the harness will not run.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ReleaseWorker {
  pub assignment_id: i64,
}

/// The body that releases an assignment.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct AssignmentChange {
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub state: Option<AssignmentState>,
}

/// The body that hands an item and its lease over to be run.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct RunJob {
  pub assignment_id: i64,
  pub item_id: i64,
  pub lease_id: i64,
  pub holder_name: String,
  pub item: JobItem,
  /// The job's small-model instruction, over any its item carries.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub instruction: Option<JobInstruction>,
  /// True to take up again the item's job that stopped or failed past its first stage, from that stage, or that is
  /// past its verification without its close, from the verification.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub resume: Option<bool>,
}

/// The body that ends or stops a job.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct JobChange {
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub state: Option<JobEnd>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub outcome: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub report: Option<String>,
}

/// The body that records the item a session serves.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct SessionWorkChange {
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub item_id: Option<i64>,
}

/// The body that registers a hook's address at a point.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct HookRegistration {
  pub url: String,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub token: Option<String>,
}

/// The body that changes an agent's gates, reasoning, role, voice or own model.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct AgentChange {
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub gates: Option<Value>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub reasoning: Option<Value>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub role: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub voice: Option<Value>,
  /// the agent's own model
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub model: Option<AgentModel>,
}

/// An agent's own model: `fixed` on a provider and one model of it, or on a registration by its name
/// alone; `route` on the supervisor key's road, a supervisor's alone.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct AgentModel {
  pub method: String,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub provider: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub model: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub registration: Option<String>,
}

/// The body that registers an agent: its key, label, kind, role and owner, and the fields its kind
/// carries.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct AgentAsk {
  pub name: String,
  pub label: String,
  pub kind: String,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub role: Option<String>,
  /// the id of the login account that owns it, none for the administrator's
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub owner_account: Option<i64>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub icon: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub thinking: Option<bool>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub effort: Option<String>,
  /// the `chat` kind's pinned provider
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub provider: Option<String>,
  /// the `chat` kind's pinned model
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub model: Option<String>,
  /// the worker a `chat` agent's items go to
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub worker: Option<String>,
  /// a `worker`'s checkout
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub cwd: Option<String>,
  /// the node a `worker` stands on
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub node_name: Option<String>,
}

/// What became of a registered agent's brain.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum BrainBirth {
  Made,
  Kept,
  None,
  Failed,
}

/// An agent registered, and what became of its brain.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct AgentCreated {
  pub agent: Agent,
  pub brain: BrainBirth,
}

/// The body that creates, saves, removes or chooses a prompt document.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct PromptDocumentChange {
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub action: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub name: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub label: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub text: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub agent: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub prompt: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub by: Option<String>,
}

/// The body that words which session documents moved.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct DocumentMoveAsk {
  pub paths: Vec<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub room_ids: Option<Vec<i64>>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub rooms: Option<Vec<i64>>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub now: Option<bool>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub agent: Option<String>,
}

/// What a session's start options name: the provider, the model and the folder a throwaway or a
/// conversation's sends go out on, and the item and role a co-work branch's place labels its run with.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct SessionOptions {
  pub provider: Option<String>,
  pub model: Option<String>,
  pub cwd: Option<String>,
  pub todo: Option<i64>,
  pub role: Option<String>,
}

/// The body that starts a session: the agent, the scope, the room and the options, with the older
/// top-level names read where the options name none.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct SessionStart {
  /// The token of the slot request a role's run was let in on: the run takes its role, provider, model, effort
  /// and, where the start names no folder, its path. A start naming no slot goes out on a seat of the role it
  /// names, on that seat's road, effort and home node, and holds no lease.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub slot: Option<String>,
  /// The agent the session goes by: a supervisor's name, or a role's. Where a role's start holds no slot, the
  /// agent it names is the seat its run goes out as, and the session still goes by its role's name.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub agent_name: Option<String>,
  /// `agentName` under its older name, read where that names none.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub agent: Option<String>,
  /// On a role's start naming no slot, the supervisor that asked the run: its account bounds the seats the run
  /// may take, and a seat that follows its asker may go out on that supervisor's roads.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub asked_by: Option<String>,
  pub scope: Value,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub room_id: Option<i64>,
  /// The runner line a thrown-away session goes out on with the instructions its caller hands in whole.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub line: Option<String>,
  /// The line's instructions, handed in whole: after the platform's harness opening on the search and browse
  /// lines, and as the whole system prompt on the plain line; needs `line`.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub system_prompt: Option<String>,
  /// The program's own session the session's sends continue, the session an earlier send's end named as `continues`.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub continues: Option<String>,
  /// The words a send goes out with where the session `continues` names cannot be resumed; needs `continues`.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub continues_else: Option<String>,
  /// The key of the command the session `continues` names last went out under; needs `continues`.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub continues_prefix: Option<String>,
  /// Whether a start naming no session opens a new one rather than the one its agent kept.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub fresh: Option<bool>,
  /// The parts of its road the caller resolved for the session's sends, in place of the role's order's.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub road: Option<RoadParts>,
  /// False where the slot the start names stays unbound, so its lease outlives the session.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub bind_slot: Option<bool>,
  /// True where a role's start is its caller's own composition: no slot and no seat is laid on it, the session
  /// goes by the agent it names and its road is the body's own; the control token's holder's alone.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub composed: Option<bool>,
  /// The effort a composed start's sends go out at.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub effort: Option<String>,
  /// What the session's record carries under each key of its labels, for the placed tools that read them.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub labels: Option<serde_json::Map<String, Value>>,
  /// The capabilities the session's record keeps, of those its line and its agent's role give.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub tools_allowed: Option<Vec<String>>,
  /// A granted demand of the caller's own on the arbiter's master, which each send of a thrown-away session
  /// on a registration naming a card service stands on, with no other asked.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub demand_id: Option<i64>,
  /// The caller's granted demand each send's own demand is asked within.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub within: Option<i64>,
  /// The rank a demand this work asks stands at, a whole number of zero or more.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub card_rank: Option<u32>,
  /// The pool a demand this work asks stands in.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub card_pool: Option<CardPool>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub options: Option<SessionOptions>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub provider: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub model: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub cwd: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub todo: Option<i64>,
  /// The role its run holds: the slot's where the start names one, else the role named outright, which a start
  /// holding no slot must name.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub role: Option<String>,
}

/// What a session's change names besides its model and holder.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct SessionChangeOptions {
  pub provider: Option<String>,
  pub model: Option<String>,
  pub cwd: Option<String>,
  pub session: Option<String>,
}

/// The body that moves a conversation's or a throwaway session's provider and model, or hands a worker's
/// session over.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct SessionChange {
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub provider: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub model: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub options: Option<SessionChangeOptions>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub holder: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub prefix_change_reason: Option<String>,
}

/// A room's block as a send's body names it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct RoomBlockAsk {
  pub chat_id: i64,
  pub text: Option<String>,
  pub mark: Option<String>,
}

/// What a role's session's send names of its own; its road, effort and folder are the session's.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct WorkPartsAsk {
  pub resume: Option<Value>,
  pub name: Option<String>,
  pub title: Option<String>,
  pub chat: Option<i64>,
  pub unit: Option<String>,
  pub user: Option<String>,
  pub hears_words: Option<bool>,
  pub variables: Option<Value>,
}

/// The body that asks for a send: its prompt, the context around it, and what a role's session's send names of its
/// own.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct SendAsk {
  pub prompt: String,
  /// The caller's key for the send: a repeat of the send with it attaches to the send standing under it, or
  /// is answered with its end once it has ended.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub key: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub room: Option<RoomBlockAsk>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub via: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub base_persona: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub answers: Option<Vec<i64>>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub began: Option<i64>,
  /// The round of the room the send belongs to, which the send's run keeps.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub round: Option<String>,
  /// The room files the prompt names, each a path on agency's machine, laid on the node the session's program
  /// stands on where that is an isolation node of this machine.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub files: Option<Vec<String>>,
  /// Whether this is one of the sends of a handoff agency asked for, which alone goes into the session lent to
  /// it.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub handoff: Option<bool>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub job: Option<i64>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub item: Option<i64>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub resume: Option<Value>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub name: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub title: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub chat: Option<i64>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub unit: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub user: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub hears_words: Option<bool>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub variables: Option<Value>,
  /// The supervisor the run works for, whose own variables its program holds; the control token's holder alone.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub orderer: Option<String>,
}

/// The parts of a road a role's session's caller resolved: its answer ceiling, whether it thinks, the most its
/// thinking may spend, the model its subagents run on, and the accounts its send walks, in order.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct RoadParts {
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub answer_tokens: Option<u64>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub thinking: Option<bool>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub thinking_budget: Option<i64>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub subagent_model: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub accounts: Option<Vec<String>>,
}

/// The body that pushes words into a working run.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct SendWords {
  pub words: String,
  /// The room files the words name, laid as a send's are.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub files: Option<Vec<String>>,
  /// The numbers of the room messages the words carry, which the run's items may then answer.
  #[serde(default, skip_serializing_if = "Vec::is_empty")]
  pub answers: Vec<i64>,
  /// Whether the working program is to read the words at once rather than at its next step.
  #[serde(default, skip_serializing_if = "std::ops::Not::not")]
  pub now: bool,
}

/// One of the values the API accepts.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub enum WordsSaid {
  #[serde(rename = "delivered")]
  Delivered,
  #[serde(rename = "waiting")]
  Waiting,
  #[serde(rename = "kept")]
  Kept,
  #[default]
  #[serde(rename = "refused")]
  Refused,
  #[serde(rename = "started")]
  Started,
}

/// One file said with the words, as its bytes stand base64-encoded.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct WordFile {
  pub name: String,
  #[serde(default, skip_serializing_if = "Option::is_none", rename = "type")]
  pub kind: Option<String>,
  pub data: String,
}

/// The body that says words to a run's session, or to a repository's worker.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct WordsAsk {
  #[serde(default, alias = "text")]
  pub words: String,
  /// Who says them: `owner`, or the supervisor that asked for the run.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub by: Option<String>,
  #[serde(default, skip_serializing_if = "Vec::is_empty")]
  pub files: Vec<WordFile>,
  /// The checkout of the repository the words are said to, where one is named.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub worker: Option<String>,
}

/// What became of words said to a run or a worker.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct WordsSent {
  pub said: WordsSaid,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub session_id: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub run: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub job_id: Option<i64>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub reason: Option<String>,
}

/// The body that answers a question a send stands on.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct AnswerAsk {
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub question_id: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub question: Option<String>,
  pub answer: Value,
}

/// The body a fold takes, which reads nothing.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct FoldAsk {}

/// The body that opens a run in the ledger.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct RunOpen {
  pub agent: String,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub chat_id: Option<i64>,
  pub unit: String,
  pub depth: u32,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub cap_ms: Option<i64>,
  pub started_at: i64,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub started_by: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub search_id: Option<Value>,
  /// What the run was asked to do.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub title: Option<String>,
}

/// The body that closes a run.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct RunClose {
  /// The message the run's answer went out as; named alone, it is attached and the closing left as it
  /// stands.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub message_id: Option<i64>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub finished_at: Option<i64>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub outcome: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub context_tokens: Option<i64>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub state: Option<String>,
  /// The older name for `finishedAt`, read where that is absent.
  #[serde(default, rename = "finished_at", skip_serializing_if = "Option::is_none")]
  pub finished_at_legacy: Option<i64>,
  /// The older name for `contextTokens`, read where that is absent.
  #[serde(default, rename = "context_tokens", skip_serializing_if = "Option::is_none")]
  pub context_tokens_legacy: Option<i64>,
}

/// The body that writes a note into a run's log.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct LogLineAsk {
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub agent: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub agent_name: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub run: Option<Value>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub run_id: Option<Value>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub chat: Option<i64>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub chat_id: Option<i64>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub job: Option<i64>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub job_id: Option<i64>,
  pub text: String,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub kind: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub at: Option<i64>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub source: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub state: Option<String>,
}

/// A run's runner as a launch names it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ProgramAsk {
  pub program: String,
  pub args: Vec<String>,
  pub cwd: String,
  pub environment: std::collections::BTreeMap<String, String>,
}

/// The body that launches a run's runner.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ExecutionLaunch {
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub run_id: Option<i64>,
  pub title: String,
  pub agent: String,
  pub command: ProgramAsk,
}

/// The body that cancels an execution where `cancelled` is true, and takes the cancel back where it is not.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ExecutionChange {
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub cancelled: Option<bool>,
}

/// What a change of an execution came to: whether it was cancelled, or else the names whose cancellations
/// were taken back.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ExecutionChanged {
  pub id: String,
  pub state: String,
  pub cancelled: bool,
  pub dropped: Vec<String>,
}

/// What one run's send waits on, as agency's watches read it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct RunWait {
  pub run: String,
  /// Which part holds the run: `work` where its program rests on its own background work, `command` where its
  /// send waits on shell commands alone, none where neither does.
  pub holding: Option<String>,
  pub parked: bool,
  pub in_command: bool,
  /// When the present rest began.
  pub resting_since: Option<i64>,
  /// The question of its own the send was last seen waiting on.
  pub answer: Option<RunWaitAnswer>,
  /// What the rest's watch last read of each background command's log, by the command's task.
  pub logs: BTreeMap<String, RunWaitLog>,
  /// The shell commands the run rests on, oldest first.
  pub rests: Vec<RunWaitRest>,
  /// The shell commands the run's send stands in.
  pub command_run: Option<RunWaitCommands>,
  /// Every shell the send has left running in the background, at rest or at work, oldest first.
  #[serde(default)]
  pub background: Vec<RunWaitRest>,
}

/// The question a send waits on, and when its call was first seen waiting.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct RunWaitAnswer {
  pub question: i64,
  pub since: i64,
}

/// What a background command's log said: when it last grew, and what its runner counted where it prints counts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct RunWaitLog {
  pub wrote_at: i64,
  pub passed: Option<i64>,
  pub failed: Option<i64>,
}

/// One shell command moved into the background at `at`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct RunWaitRest {
  pub task: String,
  pub command: String,
  pub description: Option<String>,
  pub at: i64,
}

/// The shell commands a send holds open, and when the oldest of them was made.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct RunWaitCommands {
  pub since: i64,
  pub commands: Vec<RunWaitCommand>,
}

/// One shell command a send holds open.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct RunWaitCommand {
  pub command: String,
  pub description: Option<String>,
  pub at: i64,
}

/// The runs something waits for, as agency's process reads them now.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct RunWaitList {
  pub items: Vec<RunWait>,
}

/// One shell a job left running past its end, as agency's record keeps it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct KeptRun {
  /// The run's name of the job that started it.
  pub run: String,
  pub job: i64,
  /// The background task the shell ran as in that job's session.
  pub task: String,
  pub command: String,
  pub description: Option<String>,
  pub backgrounded_at: i64,
  pub kept_at: i64,
  /// The first of the shell's recorded processes, none where none was recorded.
  pub pid: Option<i32>,
  /// Whether any of its recorded processes still runs.
  pub running: bool,
  /// The file the task's output goes to.
  pub output: String,
  /// The log the command writes, where one was found.
  pub log: Option<String>,
}

/// The shells kept past their jobs' ends, the longest kept first.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct KeptRunList {
  pub items: Vec<KeptRun>,
}

/// Whether the job pipeline carries a send of a job now.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct JobCarried {
  pub carried: bool,
}

/// One ask of a job pipeline's hook point, as agency posts it to the address registered there.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct JobHookAsk {
  pub point: String,
  pub ask: Value,
}

/// What the pipeline answers an ask of its hook point.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct JobHookAnswered {
  pub answer: Value,
}

/// The body that offers words to a run's working send.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct AsideAsk {
  pub run: String,
  pub words: String,
}

/// What became of words offered to a working send: it has them, it stands on a person's answer, or they did
/// not go in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub enum AsideSaid {
  #[serde(rename = "delivered")]
  Delivered,
  #[serde(rename = "waiting")]
  Waiting,
  #[serde(rename = "refused")]
  Refused,
}

/// The answer of words offered to a working send.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct AsideTaken {
  pub said: AsideSaid,
}

/// The body that asks one tool called under a worker session of a job's run.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ToolCallAsk {
  /// The agent the run works for.
  pub agent: String,
  /// The role the run holds, whose bundles the session's record carries.
  pub role: String,
  /// The checkout the run works in.
  pub checkout: String,
  /// The run's name.
  pub run: String,
  pub namespace: String,
  pub name: String,
  /// The tool's own arguments.
  pub input: serde_json::Map<String, Value>,
}

/// A tool's result, as the tool host answered it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ToolCallResult {
  pub content: Vec<Value>,
  /// Whether the tool says it failed.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub is_error: Option<bool>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub structured_content: Option<Value>,
  /// Whatever else the tool wrote, kept as it wrote it.
  #[serde(flatten)]
  pub rest: serde_json::Map<String, Value>,
}

/// A tool call made, and the result as the tool answered it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ToolCalled {
  pub namespace: String,
  pub name: String,
  pub result: ToolCallResult,
  /// How long the call took, in milliseconds.
  pub spent_ms: u64,
}

/// Where a run's supply comes from (docs/supply.md, 「The sources」).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum SupplySource {
  Deployment,
  Personal,
  Owned,
  Organisation { unit: i64, reservation: i64 },
}

/// The supply a run was chosen as it started, which its launch goes out on.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct SupplyChoice {
  /// The key the run's asks of its supply are made under.
  pub run: String,
  pub account: Option<i64>,
  pub provider: String,
  pub model: String,
  pub source: SupplySource,
  /// The sources of the person's order, which a source that runs out hands on along.
  pub order: Vec<String>,
  /// The units whose own supply the run may take, the nearest first.
  pub units: Vec<i64>,
  /// The next step a money ask of the run takes.
  pub step: i64,
  /// The key row the run's road names, where it names one.
  pub key: Option<i64>,
}

/// The body that answers an overtime request.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct OvertimeAnswer {
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub ask: Option<i64>,
  pub verdict: String,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub minutes: Option<i64>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub why: Option<String>,
}

/// The body that marks a job to stop.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct StopMarkAsk {
  pub reason: String,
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

/// The body that throws a provider's switch.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ProviderChange {
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub enabled: Option<bool>,
  /// The workspace its requests are spent in, on a provider that takes one: a workspace's id, or null for the key's
  /// default (docs/provider-presence.md, 「A provider's workspace」); absent leaves it as it stands.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub workspace: Option<Option<String>>,
  /// A custom provider's label.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub label: Option<String>,
  /// A custom provider's protocol, `openai` or `anthropic`.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub protocol: Option<String>,
  /// A custom provider's saved secret's file name, or null for no key.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub key_file: Option<Option<String>>,
  /// A custom provider's addresses, the list replaced whole.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub addresses: Option<Vec<ProviderAddress>>,
  /// A custom provider's models, the list replaced whole.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub models: Option<Vec<ProviderModelEntry>>,
  /// A custom provider's headers, replaced whole; an empty object takes them all away.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub headers: Option<BTreeMap<String, String>>,
}

/// One address of a registration set, its key named by a file in the platform's space of the secret store.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ModelAddressAsk {
  /// An http or https address ending in `/chat/completions`.
  pub url: String,
  /// One plain file name under the data root's `env/`, or null or absent for no key. Agency keeps the name alone.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub key_file: Option<String>,
  /// Its most requests at once, a whole number from 1, or null for no limit of its own; absent leaves it as it
  /// stands (docs/providers.md, 「One model at several addresses」).
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub most_runs: Option<Option<i64>>,
}

/// The body that saves or removes a registration, or sets or removes one of its addresses.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ModelChange {
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub action: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub name: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub label: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub model: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub context_tokens: Option<i64>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub answer_tokens: Option<i64>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub thinking: Option<bool>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub walked: Option<bool>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub keeps_research: Option<bool>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub node: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub url: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub key: Option<String>,
  /// Whether the instance behind the address keeps role files, or on a registration naming a card service
  /// whether its instances do; left as it stands where none is named.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub role_files: Option<bool>,
  /// The arbiter service the registration's engine is, or `none`; naming one takes its addresses away.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub card_service: Option<String>,
  /// The languages a run on the registration writes a result for a person in, each by its English name; an
  /// empty list or null names none, which means every language. Left as they stand where none is named.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub languages: Option<Vec<String>>,
  /// How many jobs its engine serves at once, a whole number from 1, or null for no number of its own. Left as it
  /// stands where none is named.
  #[serde(default, deserialize_with = "present", skip_serializing_if = "Option::is_none")]
  pub most_runs: Option<Option<i64>>,
  /// Whether the registration is a reranker, which the model gateway serves on its rerank route. Left as it
  /// stands where none is named.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub reranker: Option<bool>,
  /// The user id the registration belongs to, or null to give it back to the platform; the owner's alone to
  /// set. Left as it stands where none is named.
  #[serde(default, deserialize_with = "present", skip_serializing_if = "Option::is_none")]
  pub account: Option<Option<i64>>,
}

/// One member of the gateway's members file; its key file is never reported.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct GatewayMember {
  pub name: String,
  /// The agent provider it belongs to; null for a member the gateway serves alone.
  pub road: Option<String>,
  /// What a screen shows in place of the name; null where the file names none.
  pub label: Option<String>,
  /// The LiteLLM provider it goes out on.
  pub provider: String,
  /// The user id it belongs to; null where it is no person's.
  pub account: Option<i64>,
  /// The organisation unit it is filed under; null where it is no unit's. At most one of `account` and
  /// `unit` stands, and neither for the platform's.
  #[serde(default)]
  pub unit: Option<i64>,
}

/// The gateway's members, in the members file's order.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct GatewayMemberPage {
  pub items: Vec<GatewayMember>,
}

/// A change of a gateway member's owner: exactly one of the two fields is named; whichever it is, the other
/// owner is given back at the same write, and null gives the named one back too — the member then stands the
/// platform's (docs/own-llm.md, 「The gateway's members」).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct GatewayMemberChange {
  /// The user id the member belongs to, or null for no account's.
  #[serde(default, deserialize_with = "present", skip_serializing_if = "Option::is_none")]
  pub account: Option<Option<i64>>,
  /// The organisation unit the member is filed under, or null for no unit's.
  #[serde(default, deserialize_with = "present", skip_serializing_if = "Option::is_none")]
  pub unit: Option<Option<i64>>,
}

/// The body that assigns a tier to a work key or sets a tier's mapping on a provider.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct TierChange {
  pub action: String,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub tier: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub key: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub accept_conflicts: Option<bool>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub provider: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub model: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub thinking: Option<bool>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub effort: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub answer_tokens: Option<i64>,
}

/// The body that changes the fallback screen's routes, providers and accounts.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct FallbackChange {
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub action: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub order: Option<Value>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub provider: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub enabled: Option<bool>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub account: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub name: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub kind: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub path: Option<String>,
  /// An endpoint account's base URL.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub endpoint: Option<String>,
  /// An endpoint account's key file, or the secret an `api-key` account's key sits in: a plain name or its
  /// address in its owner's secret space (docs/tools.md, 「Whose secret space」).
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub key_file: Option<String>,
  /// An endpoint account's model ids by family word.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub models: Option<EndpointModels>,
  /// The base prompt the account names, `none` or null to let it go.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub base_prompt: Option<String>,
  /// `update-account`: the organisation unit a platform account is given to, null to give it back; the owner's
  /// alone.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub unit_id: Option<Option<i64>>,
  /// `add-account` and `update-account` of an `api-key` account: the workspace its requests are spent in, null to
  /// let it go and spend them in the key's default.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub workspace: Option<Option<String>>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub key: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub mode: Option<String>,
  /// The registration a work key runs on at the registry's provider in place of its tier's cell, `auto`
  /// or null to read the cell again.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub registration: Option<String>,
}

/// The body that blocks a selection's road.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct RoadBlockAsk {
  pub selection: String,
  pub until: i64,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub reason: Option<String>,
}

/// The body that tells the launcher what holds launches.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct LaunchHeldAsk {
  pub held: bool,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub reasons: Option<Vec<String>>,
}

/// The body that reports a login's session usage.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct AccountUsage {
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub usage: Option<Value>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub window: Option<Value>,
}

/// The body that writes a rest down.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct RestAsk {
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub clear_passed: Option<bool>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub until: Option<f64>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub kind: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub account: Option<String>,
}

/// The body that changes agency's own switches.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct SettingsAsk {
  /// A supervisor the store holds, or null for none.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub research_supervisor: Option<Value>,
  /// A console secret's name, one plain file name, or null for none.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub deepseek_card_secret: Option<Value>,
  /// A console secret's name, one plain file name, or null for none.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub deepseek_login_secret: Option<Value>,
  /// The minutes between two flushes of the deploy queue, a positive whole number, or null for the policy's.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub deploy_flush_minutes: Option<Value>,
  /// How long a standing notice waits after it was last told before it is told again, in seconds: a whole number no smaller than its least, or null for its default.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub notice_retell_seconds: Option<Value>,
  /// How long after a change the sender waits before it owes a notice not owed yet, in seconds: a whole number no smaller than its least, or null for its default.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub notice_owe_grace_seconds: Option<Value>,
  /// How long after it was last told a waiting job is told again, in seconds: a whole number no smaller than its least, or null for its default.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub wait_retell_seconds: Option<Value>,
  /// How long a job waits before the owner is told of its wait as well, in seconds: a whole number no smaller than its least, or null for its default.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub wait_raise_seconds: Option<Value>,
  /// How long a job stands starting before its orderer is told once more, in seconds: a whole number no smaller than its least, or null for its default.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub starting_seconds: Option<Value>,
  /// How long a commit waits for its batch deployment before it is told as not going live, in minutes: a whole number no smaller than its least, or null for its default.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub deploy_stale_minutes: Option<Value>,
  /// How many subagents a session may run at once: a positive whole number, or null for the policy's.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub max_subagents: Option<Value>,
}

/// A supervisor's sleep setting (docs/sleep.md, 「Its setting」): whether it sleeps and its own hour, none for the
/// policy's, beside the policy's hour, the day it last slept for and the moment it last tried.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct SupervisorSleep {
  pub on: bool,
  pub hour: Option<u32>,
  pub default_hour: u32,
  pub slept_on: Option<String>,
  pub tried_at: Option<i64>,
}

/// The supervisors a supervisor shares its memories with (docs/supervisors.md, 「Sharing memories」): the partners
/// chosen, and those it can read now.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct SupervisorMemoryShares {
  pub with: Vec<String>,
  pub reads: Vec<SupervisorMemoryRead>,
}

/// A partner whose memory is read now, with the account its brain is filed under.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct SupervisorMemoryRead {
  pub name: String,
  pub label: Option<String>,
  pub owner_account: i64,
}

/// The body that sets whom a supervisor shares its memories with: the whole list, and who saves it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct SupervisorMemorySharesChange {
  pub with: Vec<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub by: Option<String>,
}

/// The line a person typed into a supervisor's program that the program is on now, or none.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct SupervisorTypedLine {
  pub line: Option<TypedLine>,
}

/// A person's typed line: when it began, and the account that alone reaches the pane it was typed into, or
/// null where no one account does.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct TypedLine {
  pub started_at: i64,
  pub typed_by: Option<i64>,
}

/// The body that sets a supervisor's sleep: whether it sleeps, and its own hour from 0 to 23, or null for the
/// policy's.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct SupervisorSleepChange {
  pub on: bool,
  #[serde(default)]
  pub hour: Option<u32>,
}

/// SupervisorAccount: one of a supervisor's accounts on a chat service: the service's key, the account's number
/// there and the name of the saved secret its sign-in is kept in.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct SupervisorAccount {
  pub service: String,
  pub number: String,
  pub secret: String,
}

/// SupervisorAccounts: a supervisor's accounts on chat services, by service.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct SupervisorAccounts {
  pub items: Vec<SupervisorAccount>,
}

/// SupervisorAccountRemoved: the supervisor and the chat service whose account was removed.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct SupervisorAccountRemoved {
  pub supervisor: String,
  pub service: String,
}

/// SupervisorAccountChange: an account's number and secret, both to stand one, either to change one.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct SupervisorAccountChange {
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub number: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub secret: Option<String>,
}

/// The body that changes a supervisor's settings.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct SupervisorSettingsChange {
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub by: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub reference_on: Option<bool>,
  /// Whether the supervisor's brain reaches its sends.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub brain_on: Option<bool>,
  /// Whether the supervisor's brain is asked again after each step of its sends.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub loop_recall_on: Option<bool>,
  /// The capabilities its sessions keep, a list, or null for everything they are given.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub tools_allowed: Option<Value>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub persona: Option<String>,
  /// Whether its live talk is on.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub live_on: Option<bool>,
  /// The speech-service registration its live talk hears with, or null for the default.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub live_hearing: Option<Value>,
  /// The speech-service registration its live talk speaks with, or null for the default.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub live_voice: Option<Value>,
  /// The silence after a line judged finished before it is sent, in milliseconds, or null for the default.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub live_silence_ms: Option<Value>,
  /// The same after a line judged unfinished.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub live_patience_ms: Option<Value>,
  /// The language its messages are held to, or null for no one language.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub message_language: Option<Value>,
  /// The same of its voice messages.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub voice_language: Option<Value>,
  /// The same of its voice briefings.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub briefing_language: Option<Value>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub registration: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub generation: Option<Value>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub thinking: Option<bool>,
}

/// The body that asks for a supervisor reset.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct SupervisorResetAsk {
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub conversation: Option<Value>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub person: Option<Value>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub alone: Option<Value>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub shared: Option<Value>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub dry_run: Option<bool>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub by: Option<String>,
}

/// The body that adds a worker.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct WorkerAdd {
  pub name: String,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub label: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub cwd: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub icon: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub role: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub node_name: Option<String>,
  /// The documents its session's prefix carries, in order.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub prefix_documents: Option<Vec<String>>,
}

/// The body that changes a worker.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct WorkerChange {
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub sampling: Option<Value>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub node_name: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub node: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub label: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub cwd: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub icon: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub role: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub stand: Option<bool>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub bench: Option<bool>,
  /// The documents its session's prefix carries, in order, the list whole; an empty list clears it.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub prefix_documents: Option<Vec<String>>,
}

/// The body that keeps a session's loads.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct SessionLoadsAsk {
  pub documents: Vec<Value>,
}

/// GithubDeliveryTaken: a GitHub delivery taken, to be acted on after the answer.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct GithubDeliveryTaken {
  pub taken: bool,
}

/// TranslationRunAsk: one text to translate on the `translate` road: what it is for (`document`, `worker` or
/// `record`), the language to render it in and the text.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct TranslationRunAsk {
  pub purpose: String,
  pub language: String,
  pub text: String,
  /// The caller's word on this one part, carried into the run's input as a note not to be translated.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub note: Option<String>,
  /// The words of this one part the translation renders as the caller says, set before the text as the
  /// translation model's reference translations.
  #[serde(default, skip_serializing_if = "Vec::is_empty")]
  pub terms: Vec<TranslationTerm>,
}

/// TranslationTerm: a word of a part to translate and how the translation writes it: `source` as the text
/// writes it, and `target`, the source itself where none is named.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct TranslationTerm {
  pub source: String,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub target: Option<String>,
}

/// TranslationRun: a translation as it came back, whole, with the road it went out on.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct TranslationRun {
  pub text: String,
  pub provider: String,
  pub model: String,
}

/// One gate kind as the gate declares it: its key, the part of a send it stands in, its step there and
/// the condition it runs under where it runs in some sends only.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct GateKind {
  pub key: String,
  pub part: String,
  pub step: i64,
  pub condition: Option<String>,
}

/// A page of the gate kinds the gate declared.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct GateKindPage {
  pub items: Vec<GateKind>,
  pub more: bool,
}

/// One gate of the gate's declaration, as the gate publishes it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct DeclaredGate {
  pub gate_name: String,
  /// `pre`, `post` or `apart`.
  pub part: String,
  pub step: i64,
  pub condition: Option<String>,
  pub switchable: bool,
  pub laya_probe: bool,
  pub default_laya_mode: Option<String>,
  pub answer_tokens: Option<i64>,
}

/// The gate's declaration of its kinds, written over the one standing.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct GateKindDeclaration {
  pub gates: Vec<DeclaredGate>,
}

/// A pool the demands of a work stand in: its key, and the most cards they use of one service at once.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct CardPool {
  pub key: String,
  pub cards: u32,
}

/// Supervisor: one supervisor as its row holds it, on its one road.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Supervisor {
  pub name: String,
  pub label: Option<String>,
  pub owner_account: Option<i64>,
  /// its call names as one line, joined by a comma and a space; null for none
  pub aliases: Option<String>,
  /// the words its answers carry before them in its owner's own account; null keeps the default
  #[serde(default)]
  pub name_tag: Option<String>,
  /// its accounts on chat services, by service
  #[serde(default)]
  pub accounts: Vec<SupervisorAccount>,
  pub icon: Option<String>,
  pub session_scope: String,
  pub prompt_shape: String,
  pub brain_folder: Option<String>,
  /// the repository its TODO items go to
  pub repository: Option<String>,
  /// its first road's provider; null where its row names no road
  #[serde(default)]
  pub provider: Option<String>,
  /// its first road's account, where the provider holds logins
  #[serde(default)]
  pub account: Option<String>,
  #[serde(default)]
  pub model: Option<String>,
  /// a level of the effort scale; null for the provider's own
  #[serde(default)]
  pub effort: Option<String>,
  /// `on`, `off`, or null for the provider's own
  #[serde(default)]
  pub thinking: Option<String>,
  /// the most tokens a run's thinking may spend, where its provider's program reads a cap; null for the
  /// program's own
  #[serde(default)]
  pub thinking_budget: Option<i64>,
  /// on the registry's provider, the answer ceiling; null for the registration's own
  #[serde(default)]
  pub answer_tokens: Option<i64>,
  /// the model its program may consult, a model of the provider or a family word; null for none
  #[serde(default)]
  pub advisor: Option<String>,
  /// its roads by rank (docs/supervisors.md, 「What a supervisor row holds」)
  #[serde(default)]
  pub roads: Vec<AgentRoad>,
  /// the position in `roads` of the road in use, which a send tries first before the others from the top
  #[serde(default)]
  pub road_in_use: i64,
  /// for each provider, whether its prefix is kept warm there
  pub warming: BTreeMap<String, bool>,
  /// its compaction threshold
  pub fold_ratio: f64,
  /// the rank of the demands of the runs for it, where it holds one
  #[serde(default)]
  pub card_rank: Option<u32>,
  /// the road the researches it asks go out on (docs/supervisors.md, 「The road its researches take」)
  #[serde(default)]
  pub research_road: ResearchRoad,
  pub gates: Value,
  pub voice: Option<String>,
  /// whether its live talk is on
  #[serde(default)]
  pub live_on: bool,
  /// the speech-service registration its live talk hears with, none for the default
  #[serde(default)]
  pub live_hearing: Option<i64>,
  /// the speech-service registration its live talk speaks with, none for the default
  #[serde(default)]
  pub live_voice: Option<i64>,
  /// the silence after a line judged finished before it is sent, in milliseconds, the default filled in
  pub live_silence_ms: i64,
  /// the same after a line judged unfinished
  pub live_patience_ms: i64,
  /// the language its messages are held to, none for no one language
  #[serde(default)]
  pub message_language: Option<String>,
  /// the same of its voice messages
  #[serde(default)]
  pub voice_language: Option<String>,
  /// the same of its voice briefings
  #[serde(default)]
  pub briefing_language: Option<String>,
  pub sampling: Option<Value>,
  /// Whether the deployment seeds it: its removal is refused 409 `seeded`.
  #[serde(default)]
  pub seeded: bool,
  /// Whether it serves the platform: it stands on the deployment's machine and carries the platform's rulebooks by
  /// that role, whichever account it is filed under (docs/supervisors.md, 「Serving the platform」).
  #[serde(default)]
  pub serves_platform: bool,
  /// The moment in epoch milliseconds its last reset cut its sends off at, none where it was never reset.
  #[serde(default)]
  pub reset_point: Option<i64>,
}

/// SupervisorRoom: one room a supervisor's sends went into, with its latest run there.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct SupervisorRoom {
  pub room_id: i64,
  /// How many of its runs the ledger holds there.
  pub runs: i64,
  pub last_run_id: i64,
  pub last_run_unit: String,
  /// epoch milliseconds
  pub last_started_at: i64,
  /// epoch milliseconds
  pub last_finished_at: Option<i64>,
}

/// SupervisorRoomList: the rooms a supervisor's sends went into, the latest first.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct SupervisorRoomList {
  pub items: Vec<SupervisorRoom>,
  pub more: bool,
}

/// SupervisorResetPoint: a supervisor's reset point alone.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct SupervisorResetPoint {
  pub supervisor: String,
  /// epoch milliseconds, or null where it was never reset
  pub reset_point: Option<i64>,
}

/// PlatformItems: every app, tool and skill the platform holds, and with an account in reach that account's own
/// skills and MCP servers.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct PlatformItems {
  pub items: Vec<PlatformItem>,
}

/// PlatformItem: one app, tool or skill, where it comes from, and which of the holders the caller reaches use it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct PlatformItem {
  /// `app`, `tool` or `skill`.
  pub kind: String,
  /// An app's key, a tool's full name, `namespace/name`, or the skill's or MCP server's name.
  pub name: String,
  pub title: Option<String>,
  pub titles: BTreeMap<String, String>,
  pub description: Option<String>,
  pub descriptions: BTreeMap<String, String>,
  /// The key of the app it is or belongs to, none where it belongs to none.
  pub app: Option<String>,
  /// `tool-host`, `agency`, `extension`, or `own` and `installed` for the account's own.
  pub source: String,
  /// Who made it: a service, a publisher or an account's id; none where nothing says.
  pub maker: Option<String>,
  /// The repository a built-in app is made in.
  pub repository: Option<String>,
  /// The marketplace's id of a built-in app.
  pub plugin: Option<String>,
  /// The skills and MCP servers a built-in app holds.
  pub holds: Vec<PlatformPart>,
  /// Whether it is for the system alone, which no holder is shown.
  pub system: bool,
  pub users: Vec<PlatformUser>,
  /// Who of all the platform's supervisors have it, reached or not: `all` where one of anyone's has, `administrator`
  /// where the administrator's alone have, none where no supervisor has.
  pub supervisors: Option<String>,
}

/// PlatformPart: one item an app holds.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct PlatformPart {
  /// `skill` or `mcp`.
  pub kind: String,
  pub name: String,
}

/// PlatformUser: a role, a supervisor or a role agent that uses an item; an agent stands only where its role
/// does not use it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct PlatformUser {
  /// `role`, `supervisor` or `agent`.
  pub kind: String,
  pub name: String,
  pub label: Option<String>,
}

/// SupervisorList: every supervisor.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct SupervisorList {
  pub items: Vec<Supervisor>,
  pub more: bool,
}

/// SupervisorAsk: the body that registers a supervisor on its one road.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct SupervisorAsk {
  pub name: String,
  pub label: String,
  /// Its road's provider and model, both named.
  pub provider: String,
  pub model: String,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub effort: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub thinking: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub thinking_budget: Option<i64>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub answer_tokens: Option<i64>,
  /// the model its program may consult, on a provider that takes an advisor
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub advisor: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub repository: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub owner_account: Option<i64>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub fold_ratio: Option<f64>,
}

/// SupervisorRegistered: a supervisor registered, and what became of its brain.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct SupervisorRegistered {
  pub supervisor: Supervisor,
  pub brain: BrainBirth,
}

/// Which road a supervisor's researches take.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub enum ResearchRoadKind {
  /// the research agents' own, as their role and seats give it
  #[default]
  #[serde(rename = "agent")]
  Agent,
  /// the supervisor's own roads, in their order
  #[serde(rename = "supervisor")]
  Supervisor,
  /// the one road `provider` and `model` name
  #[serde(rename = "chosen")]
  Chosen,
}

/// ResearchRoad: the road the researches a supervisor asks go out on (docs/supervisors.md, 「The road its
/// researches take」).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ResearchRoad {
  pub kind: ResearchRoadKind,
  /// the chosen road's provider; on `chosen` alone
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub provider: Option<String>,
  /// the chosen road's account, where the provider holds logins
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub account: Option<String>,
  /// the chosen road's model; on `chosen` alone
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub model: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub effort: Option<String>,
}

/// SupervisorChange: the fields a change of a supervisor names.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct SupervisorChange {
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub label: Option<String>,
  /// The whole list of its call names, at most ten, each 1 to 40 characters with no comma; null or empty for none.
  #[serde(default, skip_serializing_if = "Option::is_none", deserialize_with = "present")]
  pub aliases: Option<Option<Vec<String>>>,
  /// Its name tag, one line of at most 40 characters, an emoji in it as written; null or blank takes it back to
  /// the default.
  #[serde(default, skip_serializing_if = "Option::is_none", deserialize_with = "present")]
  pub name_tag: Option<Option<String>>,
  /// Its road's provider; a changed provider or model drops the road's other fields not named.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub provider: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub model: Option<String>,
  /// null for the provider's own
  #[serde(default, skip_serializing_if = "Option::is_none", deserialize_with = "present")]
  pub effort: Option<Option<String>>,
  /// `on`, `off`, or null for the provider's own
  #[serde(default, skip_serializing_if = "Option::is_none", deserialize_with = "present")]
  pub thinking: Option<Option<String>>,
  /// null for the registration's own
  #[serde(default, skip_serializing_if = "Option::is_none", deserialize_with = "present")]
  pub answer_tokens: Option<Option<i64>>,
  /// the model its program may consult, a model of the provider or a family word; null for none
  #[serde(default, skip_serializing_if = "Option::is_none", deserialize_with = "present")]
  pub advisor: Option<Option<String>>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub warming: Option<BTreeMap<String, bool>>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub fold_ratio: Option<f64>,
  /// the rank of the demands of the runs for it; null for none
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub card_rank: Option<Option<u32>>,
  /// the road the researches it asks go out on; `{"kind": "agent"}` for the research agents' own
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub research_road: Option<ResearchRoad>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub repository: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub gates: Option<BTreeMap<String, bool>>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub sampling: Option<Value>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub voice: Option<String>,
  /// false takes the seeded mark off, the platform's or the administrator's call alone, so the supervisor can be
  /// ended; nothing puts it on.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub seeded: Option<bool>,
  /// Whether the supervisor serves the platform, set by the platform's or the administrator's call alone.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub serves_platform: Option<bool>,
}

/// DeleteSupervisorQuery: what a supervisor's removal is asked with.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct DeleteSupervisorQuery {
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub force: Option<bool>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub forget_brain: Option<bool>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub rooms: Option<String>,
}

/// RoleBundle: one bundle a role may give, with its kebab-case code and its label.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct RoleBundle {
  pub name: String,
  pub code: String,
  pub label: String,
}

/// Role: one role as its row holds it, and what stands of it now.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Role {
  pub name: String,
  pub code: String,
  pub label: String,
  pub prompt: Option<String>,
  pub description: Option<String>,
  pub bundles: Vec<RoleBundle>,
  /// the skills its runs carry, or null where it names none and its runs carry the whole plugin the release
  /// places for it
  #[serde(default)]
  pub skills: Option<Vec<String>>,
  pub line: String,
  /// its agents, in the order a run looks for a free one
  #[serde(default)]
  pub agents: Vec<RoleAgent>,
  /// the most of its runs that go at once: how many of its agents are switched on
  pub max_concurrent: i64,
  /// Whether a run of it a supervisor asks goes out on that supervisor's road: its switched-on agents name no
  /// road, or each follows its asker; a screen shows its road as the supervisor's.
  #[serde(default)]
  pub follows_supervisor: bool,
  /// whether its agents follow the supervisor that asks a run of them, each one's own road standing where no
  /// supervisor's does or that road cannot answer now; an agent's own setting stands over it
  #[serde(default)]
  pub follows_asker: bool,
  /// the unit that declared it, which takes it away as it is removed; null where the policy seeded it or a person
  /// added it (docs/agent-roles.md, 「A role a unit declares」)
  #[serde(default)]
  pub declared_by: Option<String>,
  /// on a read for a supervisor (`askedBy`), that supervisor; its agents are then only the seats its runs may take
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub asked_by: Option<String>,
  /// on a read for a supervisor (`askedBy`), the roads that supervisor's research setting names, which a research
  /// it asks goes out on before any its seats follow or hold; empty where it takes the research agents' own
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub asker_research_roads: Option<Vec<AgentRoad>>,
  /// the text a run of it is given beside its prompt where its program stands on a provider, by provider
  #[serde(default)]
  pub provider_prompts: std::collections::BTreeMap<String, String>,
  /// whether its prompt is the release's, written again at each start, or a person's own, left alone
  #[serde(default)]
  pub prompt_follows_release: bool,
  /// whether its prompt differs from the text the release gives it now; false where the release gives it none
  #[serde(default)]
  pub prompt_differs_from_release: bool,
  /// the providers whose prompt of this role is the release's
  #[serde(default)]
  pub provider_prompts_following: Vec<String>,
  /// the providers whose prompt of this role differs from the text the release gives it now
  #[serde(default)]
  pub provider_prompts_differing: Vec<String>,
  pub running: i64,
  pub waiting: i64,
  /// the provider its next run goes out on, or null where none of its agents' roads can answer or none
  /// names a road
  pub provider: Option<String>,
  pub waiting_for: Option<String>,
  /// on a change, what the change does to the runs of the role going now: `run-to-end`, each finishing as it was
  /// admitted and the change holding from the next admission (docs/change-branches.md); absent where none goes
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub running_work: Option<String>,
}

/// RoleList: every role, every bundle a role may give, every skill a role or an agent may name and every line
/// a role may name.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct RoleList {
  pub roles: Vec<Role>,
  pub bundles: Vec<RoleBundle>,
  /// the name of every skill a plugin of the release carries
  #[serde(default)]
  pub skills: Vec<String>,
  pub lines: Vec<String>,
}

/// DeclaredRolesRemoved: the roles a removed unit had declared, taken away with their agents (docs/agent-roles.md,
/// 「A role a unit declares」).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct DeclaredRolesRemoved {
  pub removed: Vec<String>,
}

/// RoleAsk: the body that adds a role.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct RoleAsk {
  pub name: String,
  pub label: String,
  pub bundles: Vec<String>,
  pub line: String,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub prompt: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub description: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub skills: Option<Vec<String>>,
  /// the text a run of it is given beside its prompt where its program stands on a provider, by provider
  #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
  pub provider_prompts: std::collections::BTreeMap<String, String>,
  /// whether the prompt it is given is the release's, written from its file at once, rather than the text the
  /// body holds
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub prompt_follows_release: Option<bool>,
  /// the providers whose prompt of this role is the release's, written from its file at once
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub provider_prompts_follow_release: Option<Vec<String>>,
  /// whether its agents follow the supervisor that asks a run of them; false where it names none
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub follows_asker: Option<bool>,
  /// the unit declaring it, 1 to 40 lowercase letters, digits and hyphens
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub declared_by: Option<String>,
}

/// RoleChange: the fields a change of a role names; a prompt, a description or the skills given as null clears
/// it.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct RoleChange {
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub label: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub bundles: Option<Vec<String>>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub line: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none", deserialize_with = "present")]
  pub prompt: Option<Option<String>>,
  #[serde(default, skip_serializing_if = "Option::is_none", deserialize_with = "present")]
  pub description: Option<Option<String>>,
  #[serde(default, skip_serializing_if = "Option::is_none", deserialize_with = "present")]
  pub skills: Option<Option<Vec<String>>>,
  /// each provider's prompt set, or taken away where it is given as null; a provider left out stands as it is
  #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
  pub provider_prompts: std::collections::BTreeMap<String, Option<String>>,
  /// put the role's own prompt back to the release's, written into the row at once, or mark what it holds as
  /// the writer's own
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub prompt_follows_release: Option<bool>,
  /// the providers whose prompt of this role is taken back to the release's
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub provider_prompts_follow_release: Option<Vec<String>>,
  /// whether its agents follow the supervisor that asks a run of them
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub follows_asker: Option<bool>,
  /// the unit taking the role over, where no other unit declared it
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub declared_by: Option<String>,
}

/// RoleAgent: one agent of a role as its row holds it (docs/role-agents.md): one seat of the role, on the one
/// road its runs go out on.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct RoleAgent {
  /// its key, which every reference names it by and which never changes
  pub name: String,
  /// the name a screen shows it by, unique among its owner's agents; null where its key stands for it
  #[serde(default)]
  pub label: Option<String>,
  pub role: String,
  /// the login account whose seat it is; null for the deployment's own
  #[serde(default)]
  pub owner_account: Option<i64>,
  /// the organisation unit whose seat it is; null where it is no unit's
  #[serde(default)]
  pub owner_unit: Option<i64>,
  /// its first road's provider, or null where it holds no road and follows the supervisor that asks it
  pub provider: Option<String>,
  /// its first road's account, where the provider holds logins
  #[serde(default)]
  pub account: Option<String>,
  pub model: Option<String>,
  pub effort: Option<String>,
  /// `on`, `off`, or null for the provider's own
  pub thinking: Option<String>,
  /// the most tokens its runs' thinking may spend, where the provider's program reads a cap; null for the
  /// program's own
  #[serde(default)]
  pub thinking_budget: Option<i64>,
  pub answer_tokens: Option<i64>,
  /// the model its program may consult, or null for none
  #[serde(default)]
  pub advisor: Option<String>,
  /// the model its subagents run on, or null for its own
  #[serde(default)]
  pub subagent_model: Option<String>,
  /// an agent switched off takes no run
  pub enabled: bool,
  /// whether the session its last answered run kept is pinged before its cache cools
  pub keeps_cache: bool,
  /// the queue it takes work of its own from, by its name; null for a seat of no place, which asks for nothing and takes only the runs that name it
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub place: Option<String>,
  /// whether it rests: a resting seat asks for no item of its own, and still takes a run that names it
  #[serde(default)]
  pub rest: bool,
  /// whether it rests while the provider of its road is at its peak hours (docs/peak-hours.md)
  #[serde(default)]
  pub peak_rest: bool,
  /// until when, in epoch seconds, it was told to work through the peak; null where it was not
  #[serde(default)]
  pub peak_work_until: Option<i64>,
  /// when it is free of the peak hours it rests for now, in epoch seconds; null where it does not
  #[serde(default)]
  pub peak_rest_until: Option<i64>,
  /// whether it is used in projects: off, it is copied into no project and its copies take no work
  #[serde(default = "project_use_by_default")]
  pub project_use: bool,
  /// a declaration the agents people are given are made from: it names no owner, takes no run and is taken by no launch
  #[serde(default)]
  pub declared: bool,
  /// for a declaration, whether the people given an agent of it may change that agent
  #[serde(default = "editable_by_default")]
  pub editable: bool,
  /// for a declaration, the groups of its settings held fixed on the agents given of it: `roads`, `switch`,
  /// `instructions` and `settings`; empty where it is editable
  #[serde(default)]
  pub fixed: Vec<String>,
  /// for a declaration, whether it locks its role: no link below declares the role, and its link's declarations
  /// stand for every person under it
  #[serde(default)]
  pub locked: bool,
  /// the declaration an agent was given of, null for one given of none
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub declared_from: Option<String>,
  /// the service that brought a declaration, or a seat given of one, and removes it; null for a row of a link or of
  /// a person
  #[serde(default)]
  pub declared_by: Option<String>,
  /// the seat it was copied of into its place, or null where it is no copy
  #[serde(default)]
  pub copied_from: Option<String>,
  /// whether its runs keep their sessions
  pub sessions: RoleSessions,
  /// its compaction threshold, or null where the ratio its provider declares stands
  pub fold_ratio: Option<f64>,
  /// what it lays over its role's preset, each null where the role's own stands
  pub prompt: Option<String>,
  /// by provider, the text in place of its role's provider prompt, an empty one giving none; a provider it does
  /// not name follows its role
  #[serde(default)]
  pub provider_prompts: BTreeMap<String, String>,
  pub bundles: Option<Vec<String>>,
  pub skills: Option<Vec<String>>,
  /// the built-in extensions whose MCP tools it is held off, by name
  #[serde(default)]
  pub mcp_off: Vec<String>,
  /// epoch milliseconds
  pub added_at: i64,
  /// whether it follows its asker, its own road standing where no supervisor's does or that road cannot answer
  /// now, or null where its role's setting stands
  #[serde(default)]
  pub follows_asker: Option<bool>,
  /// whether a run of it a supervisor asks goes out on that supervisor's road: it names no road, or it follows
  /// its asker by its own setting or its role's
  #[serde(default)]
  pub follows_supervisor: bool,
  /// whether a run stands let in on it now
  #[serde(default)]
  pub carries: bool,
  /// its roads in order, a later one asked only where those above it cannot answer for a clear reason
  /// (docs/role-agents.md, 「An agent's roads」)
  #[serde(default)]
  pub roads: Vec<AgentRoad>,
  /// the position in `roads` of the road its runs go out on now, which a run tries first and passes to the next
  /// where it cannot answer for a clear reason (docs/role-agents.md, 「An agent's roads」)
  #[serde(default)]
  pub road_in_use: i64,
  /// on a role read for a supervisor (`askedBy`), that supervisor's roads a run it asks goes out on before this
  /// agent's own: all of them where the agent follows its asker, none where it does not
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub asker_roads: Option<Vec<AgentRoad>>,
  /// for a copy, the settings its project set for itself, which its source's changes do not reach
  #[serde(default)]
  pub overrides: Vec<String>,
  /// for a copy, whether its source is gone: it stays off until its work ends and is then removed
  #[serde(default)]
  pub ending: bool,
  /// on a change, what the change does to the run it carries: `run-to-end`, the run finishing as it was admitted
  /// and the change holding from the next admission (docs/change-branches.md); absent where it carries none
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub running_work: Option<String>,
}

/// RoleAgentPage: the agents, by role and name.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct RoleAgentPage {
  pub items: Vec<RoleAgent>,
}

/// RoleAgentAsk: the body that adds an agent to a role; every field but the role is optional.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct RoleAgentAsk {
  pub role: String,
  /// kebab-case; the role and a number where none is named
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub name: Option<String>,
  #[serde(flatten)]
  pub fields: RoleAgentChange,
}

/// RoleAgentCopyAsk: the body that copies a seat into a place.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct RoleAgentCopyAsk {
  /// the queue the copy takes work of its own from
  pub place: String,
}

/// AgentRoad: one road of a supervisor's or an agent's list (docs/role-agents.md, 「An agent's roads」).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct AgentRoad {
  pub provider: String,
  /// the account it goes out on, where the provider holds logins; null on a provider that holds none, and on a
  /// person's or a unit's road whose supply chooses it
  #[serde(default)]
  pub account: Option<String>,
  pub model: String,
  #[serde(default)]
  pub effort: Option<String>,
  #[serde(default)]
  pub thinking: Option<String>,
  /// the most tokens a run's thinking may spend, where its provider's program reads a cap; null for the
  /// program's own
  #[serde(default)]
  pub thinking_budget: Option<i64>,
  #[serde(default)]
  pub answer_tokens: Option<i64>,
  #[serde(default)]
  pub advisor: Option<String>,
  /// the model an agent's road names for its subagents, or null for the road's own; no supervisor's road names one
  #[serde(default)]
  pub subagent_model: Option<String>,
}

/// RoadAdd: one road added to a supervisor's or an agent's list, at `position` counted from 0, or last where none is
/// named.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct RoadAdd {
  #[serde(flatten)]
  pub road: AgentRoad,
  #[serde(default)]
  pub position: Option<i64>,
}

/// RoadChange: the fields a change of one road of a list names; a field given as null is cleared.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct RoadChange {
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub provider: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none", deserialize_with = "present")]
  pub account: Option<Option<String>>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub model: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none", deserialize_with = "present")]
  pub effort: Option<Option<String>>,
  #[serde(default, skip_serializing_if = "Option::is_none", deserialize_with = "present")]
  pub thinking: Option<Option<String>>,
  #[serde(default, skip_serializing_if = "Option::is_none", deserialize_with = "present")]
  pub thinking_budget: Option<Option<i64>>,
  #[serde(default, skip_serializing_if = "Option::is_none", deserialize_with = "present")]
  pub answer_tokens: Option<Option<i64>>,
  #[serde(default, skip_serializing_if = "Option::is_none", deserialize_with = "present")]
  pub advisor: Option<Option<String>>,
  #[serde(default, skip_serializing_if = "Option::is_none", deserialize_with = "present")]
  pub subagent_model: Option<Option<String>>,
}

/// FallbackMove: the position a road of a list, or a role in the roles' order, moves to, counted from 0.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct FallbackMove {
  pub to: i64,
}

/// RoleAgentChange: the fields a change of an agent names; a field given as null is cleared, which for an
/// override gives the role's own back.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct RoleAgentChange {
  /// the name a screen shows it by, unique among its owner's agents, at most 64 characters; null shows it by its
  /// key. Renaming an agent is changing this; its key never changes.
  #[serde(default, skip_serializing_if = "Option::is_none", deserialize_with = "present")]
  pub label: Option<Option<String>>,
  #[serde(default, skip_serializing_if = "Option::is_none", deserialize_with = "present")]
  pub provider: Option<Option<String>>,
  /// the first road's account, where its provider holds logins
  #[serde(default, skip_serializing_if = "Option::is_none", deserialize_with = "present")]
  pub account: Option<Option<String>>,
  #[serde(default, skip_serializing_if = "Option::is_none", deserialize_with = "present")]
  pub model: Option<Option<String>>,
  #[serde(default, skip_serializing_if = "Option::is_none", deserialize_with = "present")]
  pub effort: Option<Option<String>>,
  #[serde(default, skip_serializing_if = "Option::is_none", deserialize_with = "present")]
  pub thinking: Option<Option<String>>,
  /// the most tokens its runs' thinking may spend; null for the program's own
  #[serde(default, skip_serializing_if = "Option::is_none", deserialize_with = "present")]
  pub thinking_budget: Option<Option<i64>>,
  #[serde(default, skip_serializing_if = "Option::is_none", deserialize_with = "present")]
  pub answer_tokens: Option<Option<i64>>,
  /// the model its program may consult, a model of the provider or a family word; null for none
  #[serde(default, skip_serializing_if = "Option::is_none", deserialize_with = "present")]
  pub advisor: Option<Option<String>>,
  /// the model its subagents run on, a model of the provider or a family word; null for its own
  #[serde(default, skip_serializing_if = "Option::is_none", deserialize_with = "present")]
  pub subagent_model: Option<Option<String>>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub enabled: Option<bool>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub keeps_cache: Option<bool>,
  /// the queue the seat takes work of its own from; null for a seat of no place
  #[serde(default, skip_serializing_if = "Option::is_none", deserialize_with = "present")]
  pub place: Option<Option<String>>,
  /// whether the seat rests: it asks for no item of its own while it does
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub rest: Option<bool>,
  /// whether it rests while the provider of its road is at its peak hours
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub peak_rest: Option<bool>,
  /// true works through the peak it rests for now, false rests again; 409 `not-peak-resting` where it rests for
  /// none
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub peak_work: Option<bool>,
  /// whether the seat is used in projects: off, it is copied into no project and its copies take no work
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub project_use: Option<bool>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub declared: Option<bool>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub editable: Option<bool>,
  /// for a declaration, the groups held fixed on the agents given of it; the editable switch is set with it
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub fixed: Option<Vec<String>>,
  /// for a declaration, whether it locks its role against the links below
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub locked: Option<bool>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub sessions: Option<RoleSessions>,
  #[serde(default, skip_serializing_if = "Option::is_none", deserialize_with = "present")]
  pub fold_ratio: Option<Option<f64>>,
  #[serde(default, skip_serializing_if = "Option::is_none", deserialize_with = "present")]
  pub prompt: Option<Option<String>>,
  /// by provider: a text in place of its role's provider prompt, an empty one for none, or null to give the
  /// role's back; a provider not named stands as it is
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub provider_prompts: Option<BTreeMap<String, Option<String>>>,
  #[serde(default, skip_serializing_if = "Option::is_none", deserialize_with = "present")]
  pub bundles: Option<Option<Vec<String>>>,
  #[serde(default, skip_serializing_if = "Option::is_none", deserialize_with = "present")]
  pub skills: Option<Option<Vec<String>>>,
  /// the built-in extensions whose MCP tools it is held off, by name; null or empty holds none off
  #[serde(default, skip_serializing_if = "Option::is_none", deserialize_with = "present")]
  pub mcp_off: Option<Option<Vec<String>>>,
  /// whether it follows its asker, its own road standing where no supervisor's does or that road cannot answer
  /// now; null gives its role's setting back
  #[serde(default, skip_serializing_if = "Option::is_none", deserialize_with = "present")]
  pub follows_asker: Option<Option<bool>>,
  /// for a copy, the settings handed back to its source's value, by name (`label`, `homeNode`, `roads`,
  /// `followsAsker`, `enabled`, `peakRest`, `prompt`, `providerPrompts`, `bundles`, `skills`, `mcpOff`, `keepsCache`, `sessions`, `foldRatio`)
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub follow: Option<Vec<String>>,
  /// for a copy, the settings marked as the copy's own at the value they have once the request's other fields
  /// are laid, by the same names; none is named in `follow` too
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub own: Option<Vec<String>>,
}

/// RoleSession: one session a role's runs opened, and whether the next run of its key would resume it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct RoleSession {
  pub id: i64,
  pub session_id: String,
  pub path: String,
  pub provider: String,
  pub model: String,
  pub effort: Option<String>,
  pub account: Option<String>,
  /// epoch milliseconds
  pub opened_at: i64,
  /// epoch milliseconds
  pub last_answered_at: Option<i64>,
  pub runs: i64,
  pub context: RoleSessionContext,
  pub valid: bool,
}

/// RoleSessionContext: what a session's last answered send carried.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct RoleSessionContext {
  /// The tokens it carried, or null where none was read.
  pub tokens: Option<i64>,
  /// The share of the window they filled, from 0 to 1, or null.
  pub share: Option<f64>,
}

/// RoleSessionPage: the sessions a role's runs opened, newest first.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct RoleSessionPage {
  pub items: Vec<RoleSession>,
  pub more: bool,
}

/// RoleSessionsQuery: the page of a role's sessions asked for.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct RoleSessionsQuery {
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub before: Option<i64>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub limit: Option<i64>,
}

/// RepositoryPin: a repository's pinned provider and model.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct RepositoryPin {
  pub provider: String,
  pub model: String,
}

/// CheckoutJob: the job holding a checkout.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct CheckoutJob {
  pub job_id: Option<i64>,
  pub item_id: Option<i64>,
  /// the role the job runs as
  pub role: Option<String>,
}

/// RepositoryCheckout: one checkout of a repository.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct RepositoryCheckout {
  pub name: String,
  pub path: String,
  /// The work node it stands on, or null for this machine.
  pub node_name: Option<String>,
  /// `base`, `support` or `node`
  pub kind: String,
  /// The job holding it, or null where it is free.
  pub job: Option<CheckoutJob>,
}

/// RepositoryRemoval: what a repository removal's first call answers, 428 `confirmation-required`: what the
/// removal would take and the token its second call names.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct RepositoryRemoval {
  /// `confirmation-required`
  pub code: String,
  pub error: String,
  /// the step that removes it
  pub next: String,
  pub repository_name: String,
  /// every checkout the removal takes, base, support and node
  pub checkouts: Vec<RepositoryCheckout>,
  /// the token the second call names as its `confirmation`
  pub confirmation: String,
  /// when the token lapses, in epoch milliseconds
  pub expires_at: i64,
}

/// SamplingSetting: one setting a sampling may hold, with its bounds; a switch has none.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct SamplingSetting {
  pub name: String,
  /// Whether it takes on or off rather than a number.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub switch: Option<bool>,
  /// Whether the chat template reads it.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub template: Option<bool>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub min: Option<f64>,
  /// the most it takes, or null where it is held below the registration's window
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub max: Option<f64>,
  /// Whether the least value itself is refused.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub above_min: Option<bool>,
  /// Whether only whole numbers are taken.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub whole: Option<bool>,
}

/// NodeCheckoutAsk: one checkout on a work node a repository's change names.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct NodeCheckoutAsk {
  pub node_name: String,
  /// written from the node's home or absolute; null for the default beside the base's folder
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub path: Option<String>,
}

/// WorkNode: one node the node service keeps, with whether it takes jobs.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct WorkNode {
  pub name: String,
  pub label: String,
  /// `ssh`, or `jake` for a node reached through a hub
  pub kind: String,
  /// the services the node service reserves it for, or null
  pub role: Option<String>,
  pub state: String,
  /// epoch seconds
  pub checked_at: Option<i64>,
  pub takes_jobs: bool,
  /// why it takes no jobs, or null where it takes them
  pub jobs_refusal: Option<String>,
}

/// WorkNodeList: the nodes the node service keeps, in its list's order.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct WorkNodeList {
  pub items: Vec<WorkNode>,
  pub more: bool,
}

/// PersonNode: one owned node an account is an owner of.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct PersonNode {
  pub owner_account: String,
  pub node: String,
  /// Whether the node is co-owned with other accounts for the account.
  pub co_owned: bool,
  /// Whether this is the account's own machine.
  #[serde(default)]
  pub own: bool,
  /// Whether this is the account's default node, the one its runs are placed on; one an account at most.
  #[serde(default, rename = "default")]
  pub is_default: bool,
  /// epoch milliseconds
  pub set_at: i64,
  /// Whether the node's link is up now: connected and heard from in the last twenty seconds.
  #[serde(default)]
  pub linked: bool,
}

/// PersonNodeList: every account's node, by account.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct PersonNodeList {
  pub items: Vec<PersonNode>,
  pub more: bool,
}

/// PersonGround: the folders of an account's own ground that agency keeps: the home its isolation node
/// runs as, and the work folder kept for every agent whose owner account it is.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct PersonGround {
  pub account: i64,
  pub folders: Vec<String>,
}

/// RunGround: the ground the job running now on a worker stands on: the ground of the account its run acts
/// for, then the worker's own work folder and its workbench folder.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct RunGround {
  pub worker: String,
  pub job: i64,
  /// The item the job works.
  pub item: i64,
  pub account: i64,
  pub folders: Vec<String>,
}

/// UnitGround: the folders of an organisation unit's own ground that agency keeps: the work folder kept for
/// every agent filed under the unit.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct UnitGround {
  pub unit: i64,
  pub folders: Vec<String>,
}

/// One entry of a personal app, by its full name, as the tool host holds it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct PersonalAppEntry {
  pub name: String,
  #[serde(default)]
  pub title: Option<String>,
  pub description: String,
}

/// What a personal app's manifest asks for beyond its own folders.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct PersonalAppPermissions {
  pub network: Vec<String>,
  pub secrets: Vec<String>,
}

/// PersonalApp: one of an account's personal apps: the version in place, when it was put, its entries, its
/// permissions, and the versions its PC keeps older than the one in place, newest first, null where the PC was not
/// reached.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct PersonalApp {
  pub name: String,
  /// `mcp` for an MCP server, `app` for every other.
  pub kind: String,
  pub version: String,
  pub put_at: i64,
  pub entries: Vec<PersonalAppEntry>,
  pub permissions: PersonalAppPermissions,
  pub kept: Option<Vec<String>>,
}

/// PersonalAppList: an account's personal apps, and whether its PC was reached for the versions it keeps.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct PersonalAppList {
  pub items: Vec<PersonalApp>,
  pub reached: bool,
}

/// PersonalAppBack: the version a personal app is sent back to, the newest kept older than the current where none
/// is named.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct PersonalAppBack {
  #[serde(default)]
  pub version: Option<String>,
}

/// PersonalAppDone: what a put, a going back or a removal of a personal app came to: the version now in place,
/// none after a removal, the entries the account's sessions reach, and what the tool host and the build said.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct PersonalAppDone {
  pub name: String,
  pub version: Option<String>,
  pub entries: Vec<PersonalAppEntry>,
  pub said: Vec<String>,
}

/// ScreenSession: a short-lived tool session a console reads and calls a person's personal screens under: the token
/// the tool host issued, and when it lapses, in epoch milliseconds.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ScreenSession {
  pub token: String,
  pub expires_at: u64,
}

/// CatalogueVersion: one version of a shared app: when it was shared, its source hash, what it asks for beyond its
/// CatalogueExtension: the newest version's extension manifest as the tool host read it (the tool host's
/// `docs/catalogue.md`, 「The extension manifest」), its texts standing as the entry's title and description.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct CatalogueExtension {
  #[serde(default)]
  pub publisher: Option<String>,
  #[serde(default)]
  pub version: Option<String>,
  /// The icon's SVG text, where the manifest names one.
  #[serde(default)]
  pub icon_svg: Option<String>,
  /// An icon the showing screen draws by name, where the item carries no icon file of its own.
  #[serde(default)]
  pub icon_name: Option<String>,
  #[serde(default)]
  pub categories: Vec<String>,
  #[serde(default)]
  pub repository: Option<String>,
  #[serde(default)]
  pub engines: BTreeMap<String, String>,
  #[serde(default)]
  pub dependencies: Vec<String>,
  /// The members of a pack: other extensions installed with this one, each `<publisher>.<name>`.
  #[serde(default)]
  pub pack: Vec<String>,
  /// What it contributes, by contribution point: each a list of its bundle's paths.
  #[serde(default)]
  pub contributes: BTreeMap<String, Vec<String>>,
  /// What each contributed thing is, by contribution point and then by the name it stands under in `contributes`,
  /// as the tool host read it off the item's own files; a thing it could not tell is left out.
  #[serde(default)]
  pub about: BTreeMap<String, BTreeMap<String, String>>,
}

/// own folders, and its review report's state and text.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct CatalogueVersion {
  pub version: String,
  pub shared_at: i64,
  pub source_hash: String,
  pub permissions: PersonalAppPermissions,
  /// Its memory pack, empty where it carries none.
  #[serde(default)]
  pub memories: Vec<CatalogueLesson>,
  pub review: CatalogueReview,
  /// The items it holds.
  #[serde(default)]
  pub parts: Vec<CataloguePart>,
  /// What its bundle holds that is neither installed nor run.
  #[serde(default)]
  pub left_out: Vec<CatalogueLeftOut>,
}

/// CataloguePart: one item a plugin's version holds: its kind (`app`, `skill`, `mcp`, `persona`, `system-prompt` or
/// `memory-pack`), its folder in the bundle (empty where it is the whole bundle), its texts by locale, what it asks
/// for, the tools it serves and the events a skill runs commands on.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct CataloguePart {
  pub kind: String,
  pub name: String,
  #[serde(default)]
  pub path: String,
  #[serde(default)]
  pub titles: BTreeMap<String, String>,
  #[serde(default)]
  pub descriptions: BTreeMap<String, String>,
  pub permissions: PersonalAppPermissions,
  #[serde(default)]
  pub tools: Vec<CataloguePartTool>,
  #[serde(default)]
  pub hooks: Vec<String>,
  /// How an MCP server is reached, told for the newest version's alone.
  #[serde(default)]
  pub server: Option<CatalogueServer>,
}

/// CataloguePartTool: one tool an item serves.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct CataloguePartTool {
  pub name: String,
  #[serde(default)]
  pub title: Option<String>,
  #[serde(default)]
  pub description: String,
}

/// CatalogueLeftOut: something a bundle holds that there is no place for, so it is neither installed nor run:
/// a `hook`, a `command`, an `agent`, an `mcp` or an `lsp` server declaration.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct CatalogueLeftOut {
  pub kind: String,
  pub name: String,
  #[serde(default)]
  pub path: String,
}

/// CatalogueListing: how a plugin presents itself beside its name and one-line description.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct CatalogueListing {
  /// What it is used for, none where its publisher names no category.
  #[serde(default)]
  pub category: Option<String>,
  /// The long description by locale.
  #[serde(default)]
  pub details: BTreeMap<String, String>,
  #[serde(default)]
  pub icon: Option<CatalogueIcon>,
  #[serde(default)]
  pub links: CatalogueLinks,
  #[serde(default)]
  pub developer: Option<String>,
}

/// CatalogueIcon: an SVG's text, or the name of an icon the screen draws; one of the two.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct CatalogueIcon {
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub svg: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub name: Option<String>,
}

/// CatalogueLinks: the `https` addresses a listing names.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct CatalogueLinks {
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub documentation: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub support: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub website: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub privacy: Option<String>,
}

// A key that stands in the body, `null` included, as against one left out.
fn given<'de, D: serde::Deserializer<'de>, T: Deserialize<'de>>(
  from: D,
) -> Result<Option<Option<T>>, D::Error> {
  Option::deserialize(from).map(Some)
}

/// CatalogueListingEdit: what a publisher sets of a plugin's listing, texts in one language: a key left out stays as
/// it is, `null` takes away what may be empty, and `links` replaces the links whole. What it names is the
/// publisher's from then on, so only what they set or changed is sent.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CatalogueListingEdit {
  /// The locale the texts are written in, the record's own where left out.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub language: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub title: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub description: Option<String>,
  #[serde(default, deserialize_with = "given", skip_serializing_if = "Option::is_none")]
  pub details: Option<Option<String>>,
  #[serde(default, deserialize_with = "given", skip_serializing_if = "Option::is_none")]
  pub category: Option<Option<String>>,
  #[serde(default, deserialize_with = "given", skip_serializing_if = "Option::is_none")]
  pub icon: Option<Option<CatalogueIcon>>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub links: Option<CatalogueLinks>,
  #[serde(default, deserialize_with = "given", skip_serializing_if = "Option::is_none")]
  pub developer: Option<Option<String>>,
}

/// CatalogueOrigin: what the store installed of a company from a GitHub repository: the ref and commit the
/// installed version was pinned to, and the newest commit the store has seen upstream, with whether that makes an
/// update wait (`docs/person-nodes.md`, 「Installing from a repository」).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct CatalogueOrigin {
  pub repository: String,
  pub git_ref: String,
  pub commit: String,
  #[serde(default)]
  pub upstream: Option<String>,
  #[serde(default)]
  pub waiting: bool,
}

/// CatalogueLesson: one lesson of a version's memory pack as its maker wrote it, which stands in the brain of every
/// agent a holder of a copy owns.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct CatalogueLesson {
  pub key: String,
  /// `tip` or `check`.
  #[serde(rename = "type")]
  pub kind: String,
  /// The instruction.
  pub text: String,
  /// The situation that calls for it.
  pub recall_condition: String,
  /// 1 to 10, where the maker gave one.
  #[serde(default)]
  pub importance: Option<i64>,
}

/// CatalogueReview: a version's review report: `pending`, `written` with its text, or `failed` with why.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct CatalogueReview {
  pub state: String,
  #[serde(default)]
  pub report: Option<String>,
  #[serde(default)]
  pub at: Option<i64>,
}

/// CatalogueApproval: whether a head must approve the newest version before anybody installs it, and whether one did.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct CatalogueApproval {
  pub required: bool,
  pub approved: bool,
}

/// CatalogueCopy: the reader's copy of a shared app: the version it stands on, and how it came (`self` or `unit`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct CatalogueCopy {
  pub version: String,
  pub how: String,
}

/// CatalogueMay: what the reader may do with a shared app; `recall` and `turnOn` name the links they may do it at,
/// `unit:<id>` for a unit they head and `platform` for the administrator.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct CatalogueMay {
  pub install: bool,
  pub update: bool,
  pub uninstall: bool,
  pub clone: bool,
  pub withdraw: bool,
  pub approve: bool,
  pub promote: bool,
  /// Whether the reader sets the listing and a locale's text: its owner, by relation.
  #[serde(default)]
  pub text: bool,
  /// Whether the reader asks for the other languages to be filled: the maker, the owner and a head of the maker's
  /// home unit.
  #[serde(default)]
  pub translate: bool,
  pub recall: Vec<String>,
  pub turn_on: Vec<String>,
  /// Whether the reader switches an item off and on for themselves at their own link: a built-in's own switch.
  #[serde(default)]
  pub turn_on_own: bool,
}

/// CatalogueServer: how a shared MCP server is reached, read off its newest version's `mcp.toml`: `local`, its
/// `command`; or `remote`, its `url`, its `auth` (`none`, `bearer` or `header`), the `header` it is sent in and the
/// name of the `secret` each receiver holds, never its value.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct CatalogueServer {
  pub transport: String,
  #[serde(default)]
  pub url: Option<String>,
  #[serde(default)]
  pub auth: Option<String>,
  #[serde(default)]
  pub header: Option<String>,
  #[serde(default)]
  pub secret: Option<String>,
  #[serde(default)]
  pub command: Option<Vec<String>>,
}

/// CatalogueApp: a shared app as its reader sees it in their company's catalogue.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct CatalogueApp {
  pub id: String,
  /// The kind of the one item it holds, `plugin` where it holds several.
  pub kind: String,
  pub key: String,
  pub name: String,
  /// The maker's language's title and description.
  pub title: String,
  pub description: String,
  /// The maker's language, where the item names one.
  #[serde(default)]
  pub language: Option<String>,
  /// The text by locale, each locale it is written in.
  #[serde(default)]
  pub titles: BTreeMap<String, String>,
  #[serde(default)]
  pub descriptions: BTreeMap<String, String>,
  /// The locales whose text a translation wrote.
  #[serde(default)]
  pub machine: Vec<String>,
  /// How an MCP server is reached; none for any other kind.
  #[serde(default)]
  pub server: Option<CatalogueServer>,
  /// The items the newest version holds.
  #[serde(default)]
  pub parts: Vec<CataloguePart>,
  /// What the newest version's bundle holds that is neither installed nor run.
  #[serde(default)]
  pub left_out: Vec<CatalogueLeftOut>,
  #[serde(default)]
  pub listing: CatalogueListing,
  /// When it was first shared, or when a built-in was registered; 0 where that is not recorded.
  #[serde(default)]
  pub shared_at: i64,
  /// The newest version's extension manifest, null where it carries none.
  #[serde(default)]
  pub extension: Option<CatalogueExtension>,
  /// Whether the entry is one of the platform's own built-in extensions, which no one installs or uninstalls.
  #[serde(default)]
  pub built_in: bool,
  /// For a built-in, whether its app stands on for the reader; null where the entry is no built-in's, since a
  /// shared item's standing is told by its `installed` copy.
  #[serde(default)]
  pub on: Option<bool>,
  pub maker: String,
  pub owner: String,
  pub targets: Vec<Value>,
  pub version: String,
  pub versions: Vec<CatalogueVersion>,
  pub permissions: PersonalAppPermissions,
  /// The newest version's memory pack, empty where it carries none.
  #[serde(default)]
  pub memories: Vec<CatalogueLesson>,
  pub review: CatalogueReview,
  pub approval: CatalogueApproval,
  pub installs: i64,
  #[serde(default)]
  pub withdrawn: Option<i64>,
  #[serde(default)]
  pub promotion: Option<Value>,
  #[serde(default)]
  pub installed: Option<CatalogueCopy>,
  /// Where the store installed the item from outside the catalogue, null for one a person shared.
  #[serde(default)]
  pub origin: Option<CatalogueOrigin>,
  /// Where the store installed the item from an outside skill registry, null for any other.
  #[serde(default)]
  pub registry_origin: Option<CatalogueRegistryOrigin>,
  pub update_waiting: bool,
  pub permissions_grown: bool,
  pub may: CatalogueMay,
}

/// CatalogueNotice: what the reader is told of: an app shared with them since they last looked (`shared`), a copy
/// waiting for them to confirm what it asks for (`update`), or a version waiting for their approval (`approval`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct CatalogueNotice {
  pub kind: String,
  pub app: String,
  pub at: i64,
}

/// CatalogueList: the reader's company's catalogue as they see it: the targets they may share with, the apps, their
/// notices, and when they last looked.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct CatalogueList {
  pub company: String,
  pub ceiling: Vec<String>,
  pub apps: Vec<CatalogueApp>,
  pub notices: Vec<CatalogueNotice>,
  #[serde(default)]
  pub seen_at: Option<i64>,
}

/// CatalogueSource: a version's source, checked against the hash recorded as it was shared, every file by its path.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct CatalogueSource {
  pub version: String,
  pub source_hash: String,
  pub files: BTreeMap<String, String>,
}

/// CataloguePartRef: one of the reader's own items a share names, `app` and `mcp` of their PC's 'my apps' and
/// `skill` of their skills at home.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct CataloguePartRef {
  pub kind: String,
  pub name: String,
}

/// CatalogueShare: a plugin of the reader's own items shared under its name, with whom: each target `{"team": true}`,
/// `{"heads": true}`, `{"company": true}`, `{"person": <user>}`, `{"group": <id>}` or `{"unit": <id>}`; none shares
/// with the team and the heads. Naming no `parts`, it holds the one item of that name and `kind`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct CatalogueShare {
  pub name: String,
  #[serde(default)]
  pub parts: Vec<CataloguePartRef>,
  #[serde(default)]
  pub listing: Option<CatalogueListingEdit>,
  #[serde(default)]
  pub targets: Vec<Value>,
  /// `app` where left out, for an app or an MCP server of the PC's 'my apps'; `skill` for an own skill at home.
  #[serde(default)]
  pub kind: Option<String>,
  /// The language its plain text is written in, one of `ko`, `en`, `ja` and `zh-CN`; `en` where left out.
  #[serde(default)]
  pub language: Option<String>,
}

/// CatalogueGithub: an item the store is asked to install from a GitHub repository: its address, with the ref to
/// pin where the address names none, and the language its plain text is written in where the item names none.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct CatalogueGithub {
  /// `https://github.com/<owner>/<name>`, its `/tree/<ref>` part, or the short `<owner>/<name>@<ref>`.
  pub url: String,
  #[serde(default)]
  pub language: Option<String>,
}

/// CatalogueRegistry: an outside skill registry the store is attached to: its id, its name and its site.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct CatalogueRegistry {
  pub id: String,
  pub title: String,
  pub site: String,
}

/// CatalogueRegistries: the registries attached to the store for a reader.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct CatalogueRegistries {
  pub items: Vec<CatalogueRegistry>,
}

/// CatalogueRegistryHit: one skill a registry lists, under its publisher, with its canonical page.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct CatalogueRegistryHit {
  pub publisher: String,
  pub slug: String,
  pub title: String,
  pub summary: String,
  /// The newest version, where the registry's listing says it.
  #[serde(default)]
  pub version: Option<String>,
  pub page: String,
}

/// CatalogueRegistryHits: a page of a registry's skills, with the cursor of the next where one stands.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct CatalogueRegistryHits {
  pub items: Vec<CatalogueRegistryHit>,
  #[serde(default)]
  pub next_cursor: Option<String>,
}

/// CatalogueRegistryPick: a skill of a registry the store is asked to show or install. An install names the
/// publisher, version and source hash its reader was shown.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct CatalogueRegistryPick {
  pub publisher: String,
  pub slug: String,
  #[serde(default)]
  pub version: Option<String>,
  #[serde(default)]
  pub source_hash: Option<String>,
  #[serde(default)]
  pub language: Option<String>,
}

/// CatalogueRegistryVerdict: what the registry's own scan says of a version: `clean`, `suspicious`, `malicious`
/// or `unscanned`, with its words and the page they stand on.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct CatalogueRegistryVerdict {
  pub state: String,
  pub summary: String,
  pub page: String,
}

/// CatalogueRegistryPreview: what the store shows of a registry's skill before it installs anything: the item as
/// its own manifest gives it, the version and source hash it would be pinned to, and the registry's verdict.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct CatalogueRegistryPreview {
  pub registry: String,
  pub publisher: String,
  pub slug: String,
  pub version: String,
  pub source_hash: String,
  pub page: String,
  pub verdict: CatalogueRegistryVerdict,
  pub file_count: i64,
  #[serde(default)]
  pub readme: Option<String>,
  pub kind: String,
  pub name: String,
  /// The texts as the item writes them: one string, or the text of each locale it is written in.
  pub title: Value,
  pub description: Value,
  pub language: Value,
  pub permissions: PersonalAppPermissions,
  pub memories: Vec<CatalogueLesson>,
  #[serde(default)]
  pub extension: Option<CatalogueExtension>,
}

/// CatalogueRegistryOrigin: what the store installed of a company from an outside registry: the pinned version and
/// source hash, the verdict, and the newest version seen upstream, with whether that makes an update wait.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct CatalogueRegistryOrigin {
  pub registry: String,
  pub publisher: String,
  pub slug: String,
  pub version: String,
  pub source_hash: String,
  pub verdict: String,
  #[serde(default)]
  pub upstream: Option<String>,
  #[serde(default)]
  pub waiting: bool,
}

/// CataloguePreview: what the store shows of a repository before it installs anything — the item as its own manifest
/// gives it, what it contributes and asks for, the publisher and icon, the commit it would be pinned to, and its
/// README where the repository carries one.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct CataloguePreview {
  pub repository: String,
  #[serde(default)]
  pub git_ref: Option<String>,
  pub commit: String,
  pub file_count: i64,
  #[serde(default)]
  pub readme: Option<String>,
  pub kind: String,
  pub name: String,
  /// The texts as the item writes them: one string, or the text of each locale it is written in.
  pub title: Value,
  pub description: Value,
  pub language: Value,
  pub permissions: PersonalAppPermissions,
  pub memories: Vec<CatalogueLesson>,
  #[serde(default)]
  pub extension: Option<CatalogueExtension>,
  #[serde(default)]
  pub parts: Vec<CataloguePart>,
  #[serde(default)]
  pub left_out: Vec<CatalogueLeftOut>,
  #[serde(default)]
  pub listing: CatalogueListing,
}

/// CatalogueBuiltin: a built-in extension switched off or on: for the reader themselves where `unit` is left out.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct CatalogueBuiltin {
  pub on: bool,
  #[serde(default)]
  pub unit: Option<i64>,
}

/// CatalogueText: one locale's title and description set on a shared item, or the locale cleared where both are
/// null.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct CatalogueText {
  pub locale: String,
  #[serde(default)]
  pub title: Option<String>,
  #[serde(default)]
  pub description: Option<String>,
}

/// PersonalSkill: one of an account's skills at home: its front matter's text, its version, whether it is the
/// person's own or an installed copy, the catalogue id a copy is of, and the holders it is attached to.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct PersonalSkill {
  pub name: String,
  pub description: String,
  #[serde(default)]
  pub title: Option<String>,
  #[serde(default)]
  pub summary: Option<String>,
  #[serde(default)]
  pub titles: BTreeMap<String, String>,
  #[serde(default)]
  pub summaries: BTreeMap<String, String>,
  #[serde(default)]
  pub language: Option<String>,
  pub version: String,
  pub origin: String,
  #[serde(default)]
  pub app: Option<String>,
  #[serde(default)]
  pub attached_to: Vec<String>,
}

/// PersonalSkillList: an account's skills at home.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct PersonalSkillList {
  pub skills: Vec<PersonalSkill>,
}

/// PersonalSkillFiles: one skill's files, by path, with its version and origin.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct PersonalSkillFiles {
  pub name: String,
  pub version: String,
  pub origin: String,
  pub files: BTreeMap<String, String>,
}

/// PersonalSkillSave: an own skill's files, by path, `SKILL.md` among them, saved whole.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct PersonalSkillSave {
  pub files: BTreeMap<String, String>,
}

/// PersonalSkillRemoved: the skill removed.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct PersonalSkillRemoved {
  pub name: String,
}

/// AttachmentTakes: whether a holder's line takes attached skills, and attached MCP servers.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct AttachmentTakes {
  pub skills: bool,
  pub mcp: bool,
}

/// AttachmentHolder: one of an account's holders — a `supervisor` or a role's `agent` — its line, what that line
/// takes, and the skills and MCP servers attached to it, by name.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct AttachmentHolder {
  pub kind: String,
  pub name: String,
  #[serde(default)]
  pub label: Option<String>,
  #[serde(default)]
  pub role: Option<String>,
  pub line: String,
  pub takes: AttachmentTakes,
  pub skills: Vec<String>,
  pub mcp: Vec<String>,
  /// The skills and MCP tools the system hands it of its own, each with whether it uses it.
  #[serde(default)]
  pub built_in: AttachmentBuiltIns,
  /// Whether its built-ins are held by the declaration it is given of, which its person may not change.
  #[serde(default)]
  pub built_in_fixed: bool,
}

/// AttachmentBuiltIn: a skill or an MCP tool set the system hands a holder of its own — a skill of its role or of
/// agency, or a built-in extension's tools — its name, its texts, and whether the holder uses it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct AttachmentBuiltIn {
  pub name: String,
  #[serde(default)]
  pub title: Option<String>,
  #[serde(default)]
  pub titles: BTreeMap<String, String>,
  #[serde(default)]
  pub description: Option<String>,
  pub on: bool,
}

/// AttachmentBuiltIns: the built-in skills and MCP tool sets a holder's line hands it, none of a kind its line
/// hands none of.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct AttachmentBuiltIns {
  #[serde(default)]
  pub skills: Vec<AttachmentBuiltIn>,
  #[serde(default)]
  pub mcp: Vec<AttachmentBuiltIn>,
}

/// AttachmentMay: whether the account's person may change the skills and MCP servers their agents are handed, and
/// the link of the delegation chain that said so, none where none did.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct AttachmentMay {
  pub allowed: bool,
  #[serde(default)]
  pub from: Option<String>,
}

/// AttachmentBuiltInSet: the built-in skills and MCP tool sets a holder uses, by name, set whole; every other one it
/// is handed is held off.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct AttachmentBuiltInSet {
  #[serde(default)]
  pub skills: Vec<String>,
  #[serde(default)]
  pub mcp: Vec<String>,
}

/// AttachableItem: a skill or an MCP server of an account's that may be attached: its name, its title and titles
/// where it has them, and whether it is the person's own or an installed copy.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct AttachableItem {
  pub name: String,
  #[serde(default)]
  pub title: Option<String>,
  #[serde(default)]
  pub titles: BTreeMap<String, String>,
  pub origin: String,
}

/// AttachmentList: an account's holders and what is attached to each, and the skills and MCP servers that may be.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct AttachmentList {
  pub holders: Vec<AttachmentHolder>,
  pub skills: Vec<AttachableItem>,
  pub mcp: Vec<AttachableItem>,
  /// Whether the person may change them, none where the delegation chain did not answer.
  #[serde(default)]
  pub may: Option<AttachmentMay>,
}

/// AttachmentSet: one holder's attached skills and MCP servers, by name, set whole.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct AttachmentSet {
  #[serde(default)]
  pub skills: Vec<String>,
  #[serde(default)]
  pub mcp: Vec<String>,
  /// The built-ins it uses, set whole; left as they stand where none is named.
  #[serde(default)]
  pub built_in: Option<AttachmentBuiltInSet>,
}

/// CatalogueUnitSwitch: a shared app turned on or off for a unit, locked for those under it where `lock` says so.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct CatalogueUnitSwitch {
  pub on: bool,
  #[serde(default)]
  pub lock: bool,
}

/// CatalogueRecall: the unit a head recalls a shared app at; none for the administrator's recall at the platform.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct CatalogueRecall {
  #[serde(default)]
  pub unit: Option<i64>,
}

/// CatalogueApprove: the version a head approves.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct CatalogueApprove {
  pub version: String,
}

/// CataloguePromote: the request to make a shared app a platform app, with a note for the administrator.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct CataloguePromote {
  #[serde(default)]
  pub note: String,
}

/// CataloguePromotion: one request to make a shared app a platform app.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct CataloguePromotion {
  pub company: String,
  pub id: String,
  pub title: String,
  pub maker: String,
  pub by: String,
  pub at: i64,
  pub note: String,
}

/// CataloguePromotions: every company's requests to make a shared app a platform app, newest first.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct CataloguePromotions {
  pub items: Vec<CataloguePromotion>,
}

/// CatalogueSeen: when the reader last looked at what was shared with them.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct CatalogueSeen {
  pub at: i64,
}

/// A Claude account's sign-in started from the console: a directory account there by its id, or a new account by
/// its name, at most one of the two; naming neither starts a new account agency names.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ClaudeLoginStart {
  #[serde(default)]
  pub account: Option<String>,
  #[serde(default)]
  pub name: Option<String>,
}

/// A sign-in under way: its identifier, the address the owner approves it at, and the name of the account it signs
/// in, the one agency gave a new login whose start named none.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ClaudeLoginStarted {
  pub login: String,
  pub url: String,
  pub name: String,
}

/// The code the sign-in page showed, handed to the sign-in.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ClaudeLoginCode {
  pub code: String,
}

/// The body that sets one node of an account: a node the node service keeps that it reserves for no
/// service, a hub node or one reached over SSH alike, and the record's marks, each false where left out.
/// The `own` and `default` marks place a run, so they stand where a hub link can carry it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct PersonNodeAsk {
  pub node: String,
  /// Whether the node is co-owned with other accounts for the account.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub co_owned: Option<bool>,
  /// The co-owned mark under its older name, read the same.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub shared: Option<bool>,
  /// Whether the node is the account's own machine.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub own: Option<bool>,
  /// Whether the node is the account's default node, clearing the mark on its others.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub default: Option<bool>,
}

/// UnitNode: one node an organisation unit holds.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct UnitNode {
  pub unit: i64,
  pub node: String,
  /// epoch milliseconds
  pub set_at: i64,
}

/// UnitNodeList: every unit's nodes, by unit and node.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct UnitNodeList {
  pub items: Vec<UnitNode>,
  pub more: bool,
}

/// The body that gives a unit a node.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct UnitNodeAsk {
  pub node: String,
}

/// NodeReach: the nodes one account reaches, which a service above reads in one call instead of restating
/// the rule: the nodes its records name, and the platform's shared nodes besides where the account is the
/// administrator's.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct NodeReach {
  pub account: String,
  /// The node names the account reaches, in the node service's own order.
  pub nodes: Vec<String>,
}

/// NodeAccess: whether a caller reaches a node, as the node service's tool asks it before it runs a command there.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct NodeAccess {
  pub node: String,
  /// The accounts whose record names the node, or whose isolation node it is.
  pub owners: Vec<String>,
  /// The account the machine belongs to, which answers for what is changed on it: the one whose record marks the
  /// node its own machine, else the one owner where a single account owns it; null otherwise.
  #[serde(default)]
  pub machine_owner: Option<String>,
  /// Whether the node is shared: no account's record and no unit's names it.
  #[serde(default)]
  pub shared: bool,
  /// The units holding the node, by id.
  #[serde(default)]
  pub units: Vec<i64>,
  pub agent: String,
  /// The account the caller acts for; null for the deployment's own.
  pub account: Option<String>,
  /// Whether the caller holds the administrator's grant, which a supervisor of the administrator's own account
  /// holds: where it is true, `account` names that account.
  pub administrator: bool,
  pub reaches: bool,
  /// The node path of the caller's account's workplace root where its record names the node co-owned; null
  /// otherwise.
  pub root: Option<String>,
}

/// Repository: one repository as its row holds it, with its checkouts.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Repository {
  pub name: String,
  pub label: Option<String>,
  pub icon: Option<String>,
  pub owner_account: Option<i64>,
  /// The organisation unit it belongs to in place of an account, whose people's agents alone work on it.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub owner_unit: Option<i64>,
  pub path: String,
  pub node_name: Option<String>,
  pub prefix_documents: Vec<String>,
  pub preamble: Option<String>,
  pub rules: Option<String>,
  pub dev_command: Option<String>,
  pub pin: Option<RepositoryPin>,
  /// a folder holding other repositories' checkouts below it, whose own tree its jobs never write
  #[serde(default)]
  pub umbrella: bool,
  /// the one repository host work goes to, an item naming no repository
  #[serde(default)]
  pub host: bool,
  pub downgrade_heal: bool,
  /// each setting it holds by name: a number or a switch; a setting left out is the engine's own default
  pub sampling: Option<BTreeMap<String, Value>>,
  /// every setting its sampling may hold, with its bounds
  pub sampling_settings: Vec<SamplingSetting>,
  pub checkouts: Vec<RepositoryCheckout>,
}

/// RepositoryList: every repository.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct RepositoryList {
  pub items: Vec<Repository>,
  pub more: bool,
}

/// RepositoryAsk: the body that adds a repository, or the fields a change names.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct RepositoryAsk {
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub name: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub label: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub owner_account: Option<i64>,
  /// The organisation unit an added repository is filed under in place of an account, by a head of the unit.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub owner_unit: Option<i64>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub path: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub node_name: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub prefix_documents: Option<Vec<String>>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub preamble: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub rules: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub dev_command: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none", deserialize_with = "present")]
  pub pin: Option<Option<RepositoryPin>>,
  /// an umbrella, which takes no support checkouts and no node checkouts
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub umbrella: Option<bool>,
  /// the one repository host work goes to; marking it takes the mark off the row that held it
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub host: Option<bool>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub downgrade_heal: Option<bool>,
  /// each setting by name, a number, a switch, or null to leave it to the engine
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub sampling: Option<BTreeMap<String, Value>>,
  /// the checkouts on the work nodes, the list whole; a change only
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub node_checkouts: Option<Vec<NodeCheckoutAsk>>,
  /// ready the repository's bench; a change only
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub bench: Option<bool>,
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
  /// the card demand a slot on a registration the arbiter stands asks, or null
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

/// ProviderModel: one model an order's entry may name on a provider.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ProviderModel {
  pub id: String,
  /// the levels it takes; null in the list stands for the provider's own default
  pub efforts: Vec<Option<String>>,
  /// whether it costs nothing, where the catalogue prices it
  pub free: Option<bool>,
  /// whether it is served rather than superseded, where the catalogue tells them apart
  pub in_service: Option<bool>,
  /// its window, for a gateway road's member or a registration
  pub context_tokens: Option<i64>,
  /// its answer ceiling, for a gateway road's member or a registration
  pub answer_tokens: Option<i64>,
  /// its thinking default, for a gateway road's member or a registration
  pub thinking: Option<bool>,
}

/// ProviderModels: the models an order's entry may name on a provider.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ProviderModels {
  pub provider: String,
  pub models: Vec<ProviderModel>,
  /// the moment of a stale read in epoch seconds, or null
  pub stale_read_at: Option<f64>,
}

/// RelayAsk: one BMO hands another person's BMO a line, or opens a chat into that person's room.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct RelayAsk {
  /// the sending BMO's name
  pub from: String,
  /// the receiving BMO's name
  pub to: String,
  pub text: String,
  /// the room the line is said in
  pub room: i64,
  /// the receiving person's account id, where the sender names one
  pub person: Option<i64>,
}

/// Relay: one line handed to another person's BMO, and what came of it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Relay {
  pub id: i64,
  pub from: String,
  pub to: String,
  pub room: i64,
  /// `relay`, a line handed over, or `chat`, a chat opened
  pub kind: String,
  pub line: String,
  /// `delivered`, `refused` or `failed`
  pub state: String,
  pub answer: Option<String>,
  pub reason: Option<String>,
  /// epoch milliseconds
  pub created_at: i64,
}

/// RelayPage: the relays one BMO sent or received, the latest first.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct RelayPage {
  pub items: Vec<Relay>,
  pub more: bool,
}

/// Whether a person may make one kind of change over the agents supplied to them, and the link that said so.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct OwnPermission {
  pub allowed: bool,
  /// `platform` or `unit:<id>`, none where the default stands.
  pub from: Option<String>,
}

/// One agent of a person's: the agent where it stands, the seat supplied where it is one, and whether the person's
/// own changes stand over that seat.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct OwnAgent {
  pub name: String,
  /// The agent's row as the role agents' routes answer it; none for a seat supplied that no longer stands.
  pub agent: Option<RoleAgent>,
  /// The seat supplied: its `road` (`provider`, `model`, `effort`, or null to follow the asker) and `from`, the link
  /// whose composition supplied it, null for the platform's own rule. None for an agent of the person's own.
  pub supplied: Option<Value>,
  /// the groups a declaration holds fixed on it: `roads`, `switch`, `instructions`, `extensions`, `settings`
  pub fixed: Vec<String>,
  /// where each of its settings comes from
  pub origins: OwnOrigins,
  /// Whether a supplied agent stands otherwise than supplied in any group.
  pub changed: bool,
}

/// Where a setting of a person's agent comes from: `role`, it follows its role; `default`, it stands as an added
/// agent starts, its role holding no value for it; `supplied`, the organisation's value; `own`, set for this agent.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum OwnOrigin {
  Role,
  Default,
  Supplied,
  Own,
}

/// Where each setting of a person's agent comes from, by the setting's name.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct OwnOrigins {
  pub prompt: OwnOrigin,
  /// by provider, for the providers the agent names; one it does not name follows its role
  pub provider_prompts: BTreeMap<String, OwnOrigin>,
  pub bundles: OwnOrigin,
  pub skills: OwnOrigin,
  pub follows_asker: OwnOrigin,
  pub mcp_off: OwnOrigin,
  pub sessions: OwnOrigin,
  pub keeps_cache: OwnOrigin,
  pub fold_ratio: OwnOrigin,
}

/// What an agent of a role follows where it lays nothing of its own, as it holds for the person.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct OwnPreset {
  pub prompt: Option<String>,
  pub provider_prompts: BTreeMap<String, String>,
  /// The bundles' names.
  pub bundles: Vec<String>,
  pub skills: Vec<String>,
  pub follows_asker: bool,
}

/// One role as it stands for a person, with their agents of it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct OwnRole {
  pub role: String,
  pub label: String,
  pub description: Option<String>,
  pub line: String,
  pub off: bool,
  /// The link that turned the role off, where one did.
  pub off_from: Option<String>,
  /// The most agents of the role a person holds.
  pub most: i64,
  pub preset: OwnPreset,
  pub agents: Vec<OwnAgent>,
}

/// A provider a person's road may name: every provider the build carries, each standing off for the person
/// where the owner's switch or their chain says so.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct OwnProvider {
  pub name: String,
  pub label: String,
  pub lines: Vec<String>,
  /// null while its sources stand open for the person; `owner` where the owner's switch stands it off,
  /// `chain` where the person's chain holds `provider.<code>.offered` off.
  #[serde(default)]
  pub off: Option<String>,
  /// The link that closed it, where the chain did.
  #[serde(default)]
  pub from: Option<String>,
}

/// The agents supplied to a person and their own changes over them.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct OwnAgents {
  pub account: i64,
  /// Whether they may add agents of their own and switch a supplied one off.
  pub add: OwnPermission,
  /// Whether they may choose their agents' roads.
  pub road: OwnPermission,
  /// Whether they may write their agents' prompts, provider prompts and bundles.
  pub own_roles: OwnPermission,
  /// Whether they may change their agents' skills and MCP tools.
  pub extensions: OwnPermission,
  pub roles: Vec<OwnRole>,
  pub providers: Vec<OwnProvider>,
  /// The bundles an agent may be given.
  pub bundles: Vec<RoleBundle>,
  /// The skills an agent may be given.
  pub skills: Vec<String>,
}

/// An agent of a person's own asked for: its role, the name it is shown by and its road where they name them.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct OwnAgentAsk {
  pub role: String,
  /// The name a screen shows it by, at most 64 characters; none to show it by its role.
  #[serde(default)]
  pub label: Option<String>,
  #[serde(default)]
  pub provider: Option<String>,
  #[serde(default)]
  pub model: Option<String>,
  #[serde(default)]
  pub effort: Option<String>,
}

/// A change of a person's agent: its road, a provider with a model or both null to follow the asker, its switch,
/// whether it is used in projects, what it does at its provider's peak hours, and the settings it lays over its
/// role's. A field left out stands. `prompt`, `bundles`, `skills` and `followsAsker` given as null follow the role
/// again, and `foldRatio` and `mcpOff` take their default; `sessions` and `keepsCache` take no null.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct OwnAgentChange {
  #[serde(default, skip_serializing_if = "Option::is_none", deserialize_with = "present")]
  pub provider: Option<Option<String>>,
  #[serde(default, skip_serializing_if = "Option::is_none", deserialize_with = "present")]
  pub model: Option<Option<String>>,
  #[serde(default, skip_serializing_if = "Option::is_none", deserialize_with = "present")]
  pub effort: Option<Option<String>>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub enabled: Option<bool>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub project_use: Option<bool>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub peak_rest: Option<bool>,
  /// true works through the peak it rests for now, false rests again
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub peak_work: Option<bool>,
  #[serde(default, skip_serializing_if = "Option::is_none", deserialize_with = "present")]
  pub follows_asker: Option<Option<bool>>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub sessions: Option<RoleSessions>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub keeps_cache: Option<bool>,
  #[serde(default, skip_serializing_if = "Option::is_none", deserialize_with = "present")]
  pub fold_ratio: Option<Option<f64>>,
  #[serde(default, skip_serializing_if = "Option::is_none", deserialize_with = "present")]
  pub prompt: Option<Option<String>>,
  /// by provider: a text in place of its role's provider prompt, an empty one for none, or null to give the
  /// role's back; a provider not named stands as it is
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub provider_prompts: Option<BTreeMap<String, Option<String>>>,
  #[serde(default, skip_serializing_if = "Option::is_none", deserialize_with = "present")]
  pub bundles: Option<Option<Vec<String>>>,
  #[serde(default, skip_serializing_if = "Option::is_none", deserialize_with = "present")]
  pub skills: Option<Option<Vec<String>>>,
  /// the built-in extensions whose MCP tools it is held off, by name; null or empty holds none off
  #[serde(default, skip_serializing_if = "Option::is_none", deserialize_with = "present")]
  pub mcp_off: Option<Option<Vec<String>>>,
}

/// A model a person may stand an agent on.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct OwnModel {
  pub id: String,
  /// The levels it takes, null in the list for the provider's own default.
  pub efforts: Vec<Option<String>>,
  pub in_service: Option<bool>,
  /// Whether the person's supply carries it now.
  pub supplied: bool,
}

/// The models of a provider a person may stand an agent on.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct OwnModels {
  pub provider: String,
  pub models: Vec<OwnModel>,
}

/// A person's own instructions, whether they may give any, the agents they may give one to, and the organisation's,
/// which stand before them.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct OwnInstructions {
  pub allowed: OwnPermission,
  /// The text every agent of theirs is given.
  pub all: Option<String>,
  /// One agent's own text, by its name.
  pub agents: BTreeMap<String, String>,
  /// The agents an instruction may name, each `name`, `label`, `kind` (`supervisor` or `agent`) and `role`.
  pub named: Vec<Value>,
  /// The organisation's instructions, outermost first, each `from`, its link, and `text`.
  pub organisation: Vec<Value>,
  pub most_characters: i64,
}

/// A person's own instructions written whole.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct OwnInstructionsAsk {
  #[serde(default)]
  pub all: Option<String>,
  #[serde(default)]
  pub agents: Option<BTreeMap<String, String>>,
}

/// What one person lays over a role of the platform's; a field none keeps the role's value.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct OwnRoleLayer {
  pub prompt: Option<String>,
  pub description: Option<String>,
  pub bundles: Option<Vec<String>>,
  pub skills: Option<Vec<String>>,
}

/// A role of the platform's as a person reads it: its own values, what they lay over it, whether it is off for them
/// and what keeps them from changing it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct OwnPlatformRole {
  pub name: String,
  pub label: String,
  pub line: String,
  pub prompt: Option<String>,
  pub description: Option<String>,
  /// The bundles' names.
  pub bundles: Vec<String>,
  pub skills: Option<Vec<String>>,
  /// None where they lay nothing over it.
  pub layer: Option<OwnRoleLayer>,
  pub off: bool,
  /// The link that turned the role off: `platform`, `unit:<id>` or the person's own `person:<id>`.
  pub off_from: Option<String>,
  /// Whether their jobs run on it, so they may not switch it off.
  pub needed: bool,
  /// The link above them that locks it, so they may change nothing of it.
  pub locked: Option<String>,
  /// The groups, `instructions` and `extensions`, a declaration standing for them holds fixed.
  pub fixed: Vec<String>,
}

/// A role of a person's own.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct OwnMadeRole {
  /// Its key: the name they gave it with their mark.
  pub name: String,
  pub label: String,
  pub line: String,
  pub prompt: Option<String>,
  pub description: Option<String>,
  /// The bundles' names.
  pub bundles: Vec<String>,
  pub skills: Option<Vec<String>>,
  pub follows_asker: bool,
}

/// The platform's roles as a person reads them, their own, whether they may change any, and what an editor offers.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct OwnRoleList {
  pub account: i64,
  /// Whether they may make roles of their own and lay changes over the platform's.
  pub change: OwnPermission,
  pub roles: Vec<OwnPlatformRole>,
  pub own: Vec<OwnMadeRole>,
  /// The most roles of their own they hold.
  pub most: i64,
  /// The most characters the name of a role of their own holds.
  pub name_most: i64,
  pub bundles: Vec<RoleBundle>,
  pub skills: Vec<String>,
  pub lines: Vec<String>,
}

/// A role of a person's own asked for.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct OwnRoleAsk {
  /// kebab-case, at most the list's `nameMost` characters
  pub name: String,
  pub label: String,
  pub line: String,
  pub bundles: Vec<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub prompt: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub description: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub skills: Option<Vec<String>>,
  /// true where none is named
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub follows_asker: Option<bool>,
}

/// A change of a role. Of a person's own: any field but `off`. Of one of the platform's: `prompt`, `description`,
/// `bundles`, `skills` and `off`, a field given as null following the role again. A field left out stands.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct OwnRoleChange {
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub label: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub line: Option<String>,
  #[serde(default, deserialize_with = "present", skip_serializing_if = "Option::is_none")]
  pub prompt: Option<Option<String>>,
  #[serde(default, deserialize_with = "present", skip_serializing_if = "Option::is_none")]
  pub description: Option<Option<String>>,
  #[serde(default, deserialize_with = "present", skip_serializing_if = "Option::is_none")]
  pub bundles: Option<Option<Vec<String>>>,
  #[serde(default, deserialize_with = "present", skip_serializing_if = "Option::is_none")]
  pub skills: Option<Option<Vec<String>>>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub follows_asker: Option<bool>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub off: Option<bool>,
}

/// The role a change left: one of the platform's, or one of the person's own.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(untagged)]
pub enum OwnRoleShown {
  Platform(Box<OwnPlatformRole>),
  Own(OwnMadeRole),
}

/// One road added to an agent's list (docs/role-agents.md, 「An agent's roads」).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct AddRoad {
  /// the agent's name
  pub agent: String,
  #[serde(flatten)]
  pub road: AgentRoad,
  /// where it stands, counted from 0; last where none is named
  #[serde(default)]
  pub position: Option<i64>,
}

/// One road of an agent's list changed.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct SetRoad {
  /// the agent's name
  pub agent: String,
  /// the road's position, counted from 0
  pub position: i64,
  #[serde(flatten)]
  pub change: RoadChange,
}

/// One road of an agent's list removed.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct RemoveRoad {
  /// the agent's name
  pub agent: String,
  /// the road's position, counted from 0
  pub position: i64,
}

/// One road of an agent's list moved.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct MoveRoad {
  /// the agent's name
  pub agent: String,
  /// the road's position, counted from 0
  pub position: i64,
  /// the position it moves to, counted from 0
  pub to: i64,
}

/// A supervisor's accounts on chat services read (docs/supervisors.md, 「Its accounts on chat services」).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ListSupervisorAccounts {
  /// the supervisor's name
  pub supervisor: String,
}

/// A supervisor's account on one chat service stood whole.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct AddSupervisorAccount {
  /// the supervisor's name
  pub supervisor: String,
  /// the chat service's key
  pub service: String,
  /// the account's number on the service, one line of 1 to 200 characters
  pub number: String,
  /// the name of the saved secret its sign-in is kept in, never its value; one line of 1 to 200 characters
  pub secret: String,
}

/// The fields given of a supervisor's account on one chat service changed.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct SetSupervisorAccount {
  /// the supervisor's name
  pub supervisor: String,
  /// the chat service's key
  pub service: String,
  #[serde(flatten)]
  pub change: SupervisorAccountChange,
}

/// A supervisor's account on one chat service removed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct RemoveSupervisorAccount {
  /// the supervisor's name
  pub supervisor: String,
  /// the chat service's key
  pub service: String,
}

// A declaration lets its people change the agents given of it unless it says otherwise.
fn editable_by_default() -> bool {
  true
}

// An agent is used in projects unless it says otherwise.
fn project_use_by_default() -> bool {
  true
}

/// WorkspaceFile: one file an item's branch changes against the main it was cut from, the lines added and removed
/// (none for a binary or untracked file), and whether the change stands open in the checkout rather than committed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct WorkspaceFile {
  pub path: String,
  pub added: Option<i64>,
  pub removed: Option<i64>,
  pub open: bool,
}

/// WorkspaceDevServer: the dev server of the checkout standing on an item's branch: the checkout whose server it
/// is, whether it runs, the addresses its processes listen on and its log file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct WorkspaceDevServer {
  pub checkout: String,
  pub running: bool,
  pub addresses: Vec<String>,
  pub log: String,
  /// The last lines of its log.
  pub log_tail: Vec<String>,
}

/// WorkspaceBranch: an item's branch in one repository.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct WorkspaceBranch {
  pub repository: String,
  pub branch: String,
  /// The checkout standing on the branch, by its name where agency holds it.
  pub checkout: Option<String>,
  /// The folder standing on the branch, none where no worktree has it checked out.
  pub path: Option<String>,
  /// The main it is read against: the remote's where git here knows it, else the base's own.
  pub main: String,
  /// Commits on the branch that main lacks.
  pub ahead: i64,
  /// Commits on main that the branch lacks.
  pub behind: i64,
  /// Whether main holds the whole branch and nothing stands open on it.
  pub landed: bool,
  pub files: Vec<WorkspaceFile>,
  /// The branch's diff against main with what stands open in its checkout, cut where `patchCut` says.
  pub patch: String,
  pub patch_cut: bool,
  pub dev_server: Option<WorkspaceDevServer>,
}

/// WorkspaceOverlap: files two items at work both change in one repository, `clash` those git cannot merge.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct WorkspaceOverlap {
  pub repository: String,
  pub items: Vec<i64>,
  pub files: Vec<String>,
  pub clash: Vec<String>,
}

/// WorkspaceJob: one job of an item, newest first.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct WorkspaceJob {
  pub id: i64,
  pub state: String,
  pub worker_name: String,
  /// Whether it is under review at the last stage of its plan, which a pass hands to its close.
  pub last_stage: bool,
}

/// Workspace: an item's job branch in every repository it stands in, its jobs, and the overlaps with other items
/// at work.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Workspace {
  pub item_id: i64,
  pub branch: String,
  /// Whether a job of the item is at work, which holds a clean.
  pub at_work: bool,
  pub jobs: Vec<WorkspaceJob>,
  pub branches: Vec<WorkspaceBranch>,
  pub overlaps: Vec<WorkspaceOverlap>,
}

/// WorkspaceOverlaps: every overlap between items at work.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct WorkspaceOverlaps {
  pub overlaps: Vec<WorkspaceOverlap>,
}

/// WorkspaceCleaned: what a clean of an item's workspace did, one line each.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct WorkspaceCleaned {
  pub lines: Vec<String>,
}
