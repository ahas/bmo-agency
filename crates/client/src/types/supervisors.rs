//! Supervisors, their accounts and research roads.

use super::*;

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
  /// why no send would go out, as a room is told it, null where one would
  #[serde(default)]
  pub closed: Option<SupervisorClosed>,
}

/// SupervisorClosed: why nothing answers on a supervisor's road now.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct SupervisorClosed {
  /// the reason's word (docs/supply.md, 「Why none is left」)
  pub why: String,
  /// the epoch second it ends, null where that is not known
  #[serde(default)]
  pub until: Option<i64>,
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
  /// `liveAnswer`, `liveRoad`, `liveExchange`,
  /// `liveHearing`, `liveVoice`, `liveSilenceMs`, `livePatienceMs`,
  /// `liveForwardness`, `liveEffort`, `liveThinking`, `liveAdvisor`, `messageLanguage`, `voiceLanguage`, `briefingLanguage`, `generation`, `updatedAt` and `updatedBy`.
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
  /// What its separate live talk session takes as the settings stand.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub live_taken: Option<LiveTaken>,
}

/// What a supervisor's separate live talk session takes, the defaults filled in and whatever its model does not
/// take left out.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct LiveTaken {
  pub provider: String,
  pub model: String,
  /// Null where the model takes no level.
  pub effort: Option<String>,
  pub thinking: bool,
  pub advisor: Option<String>,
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

/// The provider and model a supervisor's separate live talk session takes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct LiveRoad {
  pub provider: String,
  pub model: String,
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
  /// Which session answers its live talk, `separate` or `working`, or null for `separate`.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub live_answer: Option<Value>,
  /// The provider and model its separate live talk session takes, or null to follow the supervisor's.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub live_road: Option<Value>,
  /// Whether its two sessions pass words during a live talk, or null for on.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub live_exchange: Option<Value>,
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
  /// How forward it is in a talk of several, `asked`, `pauses` or `free`, or null for `asked`.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub live_forwardness: Option<Value>,
  /// The effort of its separate live talk session, or null for the lowest its model takes.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub live_effort: Option<Value>,
  /// Whether that session thinks, or null for the default, off.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub live_thinking: Option<Value>,
  /// The advisor of that session, or null for none.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub live_advisor: Option<Value>,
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
  /// the voice it speaks in: the one chosen for it, else its own
  pub voice: Option<String>,
  /// its own voice, which a choice leaves as written
  #[serde(default)]
  pub own_voice: Option<String>,
  /// whether its live talk is on
  #[serde(default)]
  pub live_on: bool,
  /// which session answers its live talk, `separate` or `working`, the default filled in
  pub live_answer: String,
  /// the provider and model its separate live talk session takes, none to follow the supervisor's
  #[serde(default)]
  pub live_road: Option<LiveRoad>,
  /// whether its two sessions pass words during a live talk, the default filled in
  pub live_exchange: bool,
  /// how forward it is in a talk of several, `asked`, `pauses` or `free`, the default filled in
  pub live_forwardness: String,
  /// the effort its separate live talk session runs at, none for the lowest its model takes
  #[serde(default)]
  pub live_effort: Option<String>,
  /// whether that session thinks, none for the default
  #[serde(default)]
  pub live_thinking: Option<bool>,
  /// the advisor of that session, none for none
  #[serde(default)]
  pub live_advisor: Option<String>,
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
  /// the one room it answers; null for one that answers any room it is put in
  #[serde(default)]
  pub bound_room: Option<i64>,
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

/// SupervisorLiveReview: whether a supervisor's ended live talks are reviewed.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct SupervisorLiveReview {
  pub supervisor: String,
  pub live_review: bool,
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
  /// The persona it starts with, as its settings keep it; none where it has none.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub persona: Option<String>,
  /// An installed persona of the owner's chosen for it as it is registered.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub persona_item: Option<String>,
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

/// Where a setting of a room's session comes from: `supervisor`, it follows the supervisor; `own`, set for the
/// room.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum OwnRoomOrigin {
  Supervisor,
  Own,
}

/// Where each setting of a room's session comes from.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct OwnRoomOrigins {
  pub instructions: OwnRoomOrigin,
  pub model: OwnRoomOrigin,
  pub effort: OwnRoomOrigin,
  pub skills: OwnRoomOrigin,
  pub mcp: OwnRoomOrigin,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct OwnRoomModelChoice {
  pub provider: String,
  pub model: String,
}

/// The supervisor's model and the one the room's sessions go out on first.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct OwnRoomModelValue {
  pub supervisor: Option<OwnRoomModelChoice>,
  pub value: Option<OwnRoomModelChoice>,
}

/// The supervisor's effort level and the one the room's sessions go out on, null for the model's default.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct OwnRoomEffort {
  pub supervisor: Option<String>,
  pub value: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum OwnRoomChange {
  Added,
  Removed,
}

/// One skill or MCP server as it stands for a room's sessions.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct OwnRoomExtension {
  pub name: String,
  pub built_in: bool,
  /// Whether the supervisor is handed it.
  pub supervisor: bool,
  /// What the room does with it, null where it follows the supervisor.
  pub change: Option<OwnRoomChange>,
}

/// A room's settings of one supervisor, each with the supervisor's value beside the one in use. The text of the
/// supervisor's own instructions is never among them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct OwnRoomSettings {
  pub supervisor: String,
  pub room_id: i64,
  pub origins: OwnRoomOrigins,
  /// What the room adds to the prompt.
  pub instructions: Option<String>,
  pub model: OwnRoomModelValue,
  pub effort: OwnRoomEffort,
  pub skills: Vec<OwnRoomExtension>,
  pub mcp: Vec<OwnRoomExtension>,
  /// Whether the caller may change this supervisor, so may add what it is not handed.
  pub may_add: bool,
}

/// One supervisor a room keeps settings of, with the names of what it sets.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct OwnRoomSummary {
  pub supervisor: String,
  /// Of `instructions`, `model`, `effort`, `skills` and `mcp`.
  pub apart: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct OwnRoomList {
  pub supervisors: Vec<OwnRoomSummary>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct OwnRoomModel {
  pub id: String,
  /// The levels it takes, null in the list for the provider's own default.
  pub efforts: Vec<Option<String>>,
  pub in_service: Option<bool>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct OwnRoomProvider {
  pub provider: String,
  pub models: Vec<OwnRoomModel>,
  /// `catalogue-unread` where the provider's catalogue was not read, so its models are unknown.
  pub unread: Option<String>,
}

/// The models a room may be given: those the supervisor's owner and the caller both may use and are supplied.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct OwnRoomModels {
  pub providers: Vec<OwnRoomProvider>,
}

/// One skill or MCP server a change names.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct OwnRoomItem {
  pub name: String,
  pub built_in: bool,
}

/// The whole of what a room adds to a kind and takes from it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct OwnRoomExtensionsChange {
  #[serde(default)]
  pub added: Vec<OwnRoomItem>,
  #[serde(default)]
  pub removed: Vec<OwnRoomItem>,
}

/// A change of a room's settings of one supervisor: a field left out stands as it is, and null gives it back to
/// the supervisor's. `provider` and `model` are named together.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct OwnRoomSettingsChange {
  #[serde(default, skip_serializing_if = "Option::is_none", deserialize_with = "present")]
  pub instructions: Option<Option<String>>,
  #[serde(default, skip_serializing_if = "Option::is_none", deserialize_with = "present")]
  pub provider: Option<Option<String>>,
  #[serde(default, skip_serializing_if = "Option::is_none", deserialize_with = "present")]
  pub model: Option<Option<String>>,
  #[serde(default, skip_serializing_if = "Option::is_none", deserialize_with = "present")]
  pub effort: Option<Option<String>>,
  #[serde(default, skip_serializing_if = "Option::is_none", deserialize_with = "present")]
  pub skills: Option<Option<OwnRoomExtensionsChange>>,
  #[serde(default, skip_serializing_if = "Option::is_none", deserialize_with = "present")]
  pub mcp: Option<Option<OwnRoomExtensionsChange>>,
}

/// One skill or MCP server a supervisor of one room is handed: one of the system's own, or one of its owner's.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RoomSupervisorItem {
  pub name: String,
  pub built_in: bool,
}

/// What a person may choose for a supervisor of one room.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct RoomSupervisorChoices {
  pub providers: Vec<OwnRoomProvider>,
  pub skills: Vec<RoomSupervisorItem>,
  pub mcp: Vec<RoomSupervisorItem>,
  /// The capabilities a tool limit may name.
  pub capabilities: Vec<String>,
  /// Those of them a supervisor of one room with no tool limit holds.
  pub unlimited: Vec<String>,
}

/// A supervisor of one room to be made, its maker its owner.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct RoomSupervisorCreate {
  pub room: i64,
  pub label: String,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub icon: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub persona: Option<String>,
  pub provider: String,
  pub model: String,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub effort: Option<String>,
  /// Left out or null for everything it may hold.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub tools_allowed: Option<Vec<String>>,
  /// The whole of what it is handed; left out for the system's own alone.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub skills: Option<Vec<RoomSupervisorItem>>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub mcp: Option<Vec<RoomSupervisorItem>>,
}

/// A supervisor of one room as it stands.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct RoomSupervisor {
  pub name: String,
  pub bound_room: i64,
  pub label: Option<String>,
  pub icon: Option<String>,
  pub persona: Option<String>,
  pub provider: Option<String>,
  pub model: Option<String>,
  pub effort: Option<String>,
  /// Null for everything it may hold.
  pub tools_allowed: Option<Vec<String>>,
  pub skills: Vec<RoomSupervisorItem>,
  pub mcp: Vec<RoomSupervisorItem>,
  pub live_on: bool,
  /// Whether its nightly sleep is off.
  pub resting: bool,
  /// Whether the caller is its owner, who alone adds to what it is handed.
  pub may_add: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct RoomSupervisorCreated {
  pub supervisor: RoomSupervisor,
  pub brain: BrainBirth,
}

/// A change of a supervisor of one room: a field left out stands as it is. `provider` and `model` are named
/// together; `skills` and `mcp` are each the whole of what it is handed.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct RoomSupervisorChange {
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub label: Option<String>,
  /// Null for the mark a supervisor is given.
  #[serde(default, skip_serializing_if = "Option::is_none", deserialize_with = "present")]
  pub icon: Option<Option<String>>,
  #[serde(default, skip_serializing_if = "Option::is_none", deserialize_with = "present")]
  pub persona: Option<Option<String>>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub provider: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub model: Option<String>,
  /// Null for the provider's own default.
  #[serde(default, skip_serializing_if = "Option::is_none", deserialize_with = "present")]
  pub effort: Option<Option<String>>,
  /// Null for everything it may hold.
  #[serde(default, skip_serializing_if = "Option::is_none", deserialize_with = "present")]
  pub tools_allowed: Option<Option<Vec<String>>>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub skills: Option<Vec<RoomSupervisorItem>>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub mcp: Option<Vec<RoomSupervisorItem>>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub live_on: Option<bool>,
}

/// Whether a supervisor of one room rests.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RoomSupervisorRest {
  pub resting: bool,
}

/// What a supervisor's personas and voices to choose from are, and what is chosen.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct SupervisorChoices {
  pub speech: ChoiceSpeech,
  pub persona: PersonaChoices,
  pub voice: VoiceChoices,
}

/// Whether the speech service answered with its owner's voices.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum ChoiceSpeech {
  Answering,
  Unfilled,
  Unanswered,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct PersonaChoices {
  /// the persona its settings hold; null where it wears its prompt folder's or its brain's
  pub original: Option<String>,
  /// the item chosen; null for its own persona
  pub chosen: Option<String>,
  pub installed: Vec<PersonaChoice>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct PersonaChoice {
  pub item: String,
  /// one string, or one per language
  pub title: Value,
  /// whether its plugin has a picture to read
  pub picture: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct VoiceChoices {
  /// the name of its own voice; null for the speech service's default
  pub original: Option<String>,
  /// the item chosen; null for its own voice
  pub chosen: Option<String>,
  pub installed: Vec<VoiceChoice>,
  /// the voices its owner added themselves
  pub own: Vec<VoiceChoice>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct VoiceChoice {
  pub item: String,
  /// its name at the speech service
  pub voice_name: String,
  /// one string, or one per language
  pub title: Value,
  /// `fetching`, `ready` or `failed`; null where the speech service was not read
  pub state: Option<String>,
  pub failure: Option<String>,
}

/// A change of what is chosen: a kind left out stays, and null returns it to the supervisor's own.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct SupervisorChoicesChange {
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub persona: Option<Option<String>>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub voice: Option<Option<String>>,
}

/// An account's own voices, as the speech service keeps them.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct PersonalVoices {
  pub speech: ChoiceSpeech,
  pub voices: Vec<PersonalVoice>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct PersonalVoice {
  pub name: String,
  /// its name at the speech service
  pub voice_name: String,
  /// one string, or one per language
  pub title: Value,
  pub speaks: String,
  pub source: String,
  pub license: String,
  pub license_url: Option<String>,
  pub repository: String,
  pub commit: String,
  /// what its clip says
  pub reference_words: String,
  /// `fetching`, `ready` or `failed`
  pub state: String,
  pub failure: Option<String>,
}

/// A voice of one's own added by the addresses of its files in a public GitHub repository.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PersonalVoiceSave {
  /// `https://github.com/<owner>/<name>/blob/<ref>/<path>.wav`
  pub address: String,
  /// the same repository and commit, ending `.safetensors`
  #[serde(default)]
  pub adapter: Option<String>,
  pub title: String,
  pub speaks: String,
  pub reference_words: String,
  pub source: String,
  pub license: String,
  #[serde(default)]
  pub license_url: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct PersonalVoiceRemoved {
  pub removed: bool,
}

/// The personas an account's supervisors wear of their own.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct PersonalPersonas {
  pub personas: Vec<PersonalPersona>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct PersonalPersona {
  pub supervisor: String,
  pub label: Option<String>,
  /// the words as written, placeholders and all
  pub text: String,
}
