//! The service's own bodies: errors, health, quiet, events, settings, hooks, checks, rooms and translations.

use super::*;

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
  /// The share of the machine's physical cores the background work is bound to, in percent.
  #[serde(default)]
  pub background_processor_percent: Option<u64>,
  /// The share of the machine's memory the background work is capped at, in percent.
  #[serde(default)]
  pub background_memory_percent: Option<u64>,
  /// How many hours an ended session's temporary folder stays past the latest change in it.
  #[serde(default)]
  pub session_temp_keep_hours: Option<u64>,
  /// The size in GB past which such a folder is told to the owner.
  #[serde(default)]
  pub session_temp_large_gb: Option<u64>,
  /// The unit name patterns spared from the background work's bounds beside the policy's own.
  #[serde(default)]
  pub background_spared_units: Vec<String>,
  /// The unit name patterns never swapped out beside the policy's own.
  #[serde(default)]
  pub unswapped_units: Vec<String>,
  /// The public plugin lists read and what is left out of them: the owner's, else the policy's.
  pub catalogue_indexes: CatalogueIndexes,
  /// Whether a job or a deployment running past its target time is watched.
  #[serde(default)]
  pub overrun_watch: bool,
  /// The target time of every kind of work.
  #[serde(default)]
  pub overrun_limits: Vec<OverrunLimit>,
  /// Whether ended live talks are reviewed, for the platform's supervisors and the administrators'.
  #[serde(default)]
  pub live_review: bool,
}

/// OverrunLimit: the target time of one kind of work.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct OverrunLimit {
  pub kind: String,
  /// The policy's minutes.
  pub default_minutes: u64,
  /// The owner's minutes, or null for the default.
  pub minutes: Option<u64>,
  /// Minutes by repository name, standing before the kind's.
  pub repositories: BTreeMap<String, u64>,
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

/// The body that registers a hook's address at a point.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct HookRegistration {
  pub url: String,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub token: Option<String>,
}

/// A room's block as a send's body names it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct RoomBlockAsk {
  pub chat_id: i64,
  pub text: Option<String>,
  pub mark: Option<String>,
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
  /// The share of the machine's physical cores the background work is bound to, in percent, 100 or more being
  /// every processor: a positive whole number, or null for the policy's.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub background_processor_percent: Option<Value>,
  /// The share of the machine's memory the background work is capped at, in percent, 100 or more being no cap: a
  /// positive whole number, or null for the policy's.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub background_memory_percent: Option<Value>,
  /// How many hours an ended session's temporary folder stays past the latest change in it: a positive whole
  /// number, or null for the policy's.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub session_temp_keep_hours: Option<Value>,
  /// The size in GB past which such a folder is told to the owner: a positive whole number, or null for the
  /// policy's.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub session_temp_large_gb: Option<Value>,
  /// Unit name patterns spared from the background work's bounds beside the policy's own, each matching a whole
  /// unit name: a list, or null for none.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub background_spared_units: Option<Value>,
  /// Unit name patterns never swapped out beside the policy's own, each matching a whole unit name: a list, or
  /// null for none.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub unswapped_units: Option<Value>,
  /// Whether overruns are watched: true or false.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub overrun_watch: Option<Value>,
  /// The target times, a list of kinds that replaces what was set, or null for the policy's.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub overrun_limits: Option<Value>,
  /// Whether ended live talks are reviewed: true or false.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub live_review: Option<Value>,
  /// The public plugin lists, `{lists: [{address, on}], blocked: [...]}`, or null for the policy's.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub catalogue_indexes: Option<Value>,
}

/// GithubDeliveryTaken: a GitHub delivery taken, to be acted on after the answer.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct GithubDeliveryTaken {
  pub taken: bool,
}

/// TranslationRunAsk: one text to translate on the `translate` road: what it is for (`document`, `worker`,
/// `record` or `aloud`), the language to render or say it in and the text.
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

/// GreetingRunAsk: the greeting of a supervisor about to be registered: the name it is shown by, its road, its
/// persona where it has one and the language to say it in.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct GreetingRunAsk {
  pub label: String,
  pub provider: String,
  pub model: String,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub effort: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub persona: Option<String>,
  /// An installed persona of the asking account's to greet in, over `persona`.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub persona_item: Option<String>,
  pub language: String,
}

/// GreetingRun: the greeting as it was said, with the road it went out on.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct GreetingRun {
  pub text: String,
  pub provider: String,
  pub model: String,
}
