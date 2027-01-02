//! Agents, their sessions, sends, runs and what a run reads and writes.

use super::*;

/// One of the values the API accepts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub enum SessionScope {
  #[serde(rename = "room")]
  Room,
  #[serde(rename = "own-room")]
  OwnRoom,
  #[serde(rename = "live-talk")]
  LiveTalk,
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
  /// On the answer to a live talk's start, whether it went on in the session it kept rather than opening one.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub resumed: Option<bool>,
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
  /// Whether no send has yet opened the harness session of a supervisor's or a room's session.
  #[serde(default)]
  pub unopened: bool,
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

/// What an interrupt names; with nothing named it interrupts the run the session is carrying.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct InterruptAsk {
  /// The key of the send to stop, which stops that send alone, one picked up across a restart too.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub key: Option<String>,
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
  /// What it waits for: `card`, a card the card master has not yet granted, `node-program`, a program on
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

/// WordsUnread: the words pushed into a session's run that its program has not read.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct WordsUnread {
  pub run: String,
  /// the numbers of the room messages those words carry
  pub unread: Vec<i64>,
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

/// SessionRest:
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct SessionRest {
  pub session_id: String,
  /// epoch milliseconds
  pub at: i64,
}

/// The first words asked of a live talk: the system prompt of the program that says them, the words put to it and
/// how long the caller waits for their text.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct FirstWordsAsk {
  pub system: String,
  pub prompt: String,
  /// milliseconds; 0 only sends, and answers at once
  pub within_ms: u64,
}

/// What an ask of a live talk's first words came to.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct FirstWords {
  /// the words, null where there are none
  pub text: Option<String>,
  /// why there are no words: `late`, `busy`, `not-standing` or `failed`; null beside words
  pub why: Option<String>,
  /// epoch milliseconds
  pub asked_at: i64,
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

/// AgentPage:
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct AgentPage {
  pub items: Vec<Agent>,
  pub more: bool,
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

/// The body that records the item a session serves.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct SessionWorkChange {
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub item_id: Option<i64>,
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
  /// The room whose settings a live talk reads in place of its own room's; a talk's start without it reads its own.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub settings_room_id: Option<i64>,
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
  /// A granted demand of the caller's own on the card master, which each send of a thrown-away session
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
  /// Whether agency ends the session once this send has ended, however it ended and whether or not its sender
  /// still waits.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub ends_session: Option<bool>,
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

/// What a file of this machine is placed for on a session's node.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub enum SessionFileUse {
  #[serde(rename = "read")]
  Read,
  #[serde(rename = "write")]
  Write,
}

/// The body that asks where a session's program opens one file of this machine.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct SessionFileAsk {
  /// The file's path on this machine.
  pub path: String,
  /// `read` lays a copy there now; `write` makes its folder for the program to write it.
  #[serde(rename = "use")]
  pub usage: SessionFileUse,
}

/// Where a session's program opens a file of this machine, or why it cannot be given.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct SessionFilePlace {
  pub path: Option<String>,
  pub why: Option<String>,
}

/// What a session's program wrote where it opens a file of this machine, or why it cannot be read.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct SessionFileText {
  pub text: Option<String>,
  pub why: Option<String>,
}

/// The query that names the file read back.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct GetSessionsFilesQuery {
  pub path: String,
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

/// A person's typed line: when it began, and the account that alone reaches the pane it was typed into, or
/// null where no one account does.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct TypedLine {
  pub started_at: i64,
  pub typed_by: Option<i64>,
}

/// The body that keeps a session's loads.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct SessionLoadsAsk {
  pub documents: Vec<Value>,
}
