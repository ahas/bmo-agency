//! The agent-session contract: the twelve operations every backend answers, and their request and answer
//! types (docs/api.md, 「Sessions」). A caller reaches an agent's session through this contract alone and
//! names no backend; herdr is one backend of it, implemented by the server over its door, places and
//! lines.
//!
//! What a send carries, whom an agent answers and which model it stands on are the caller's and the
//! agent's row's, decided above this contract; a backend supplies, carries and controls, and judges
//! none of it. The shapes a send's end, a question and its answer are written in on the wire are part of
//! the contract, so they are declared here with their names as a caller reads them.

use std::collections::BTreeMap;
use std::fmt;
use std::future::Future;

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// What a session is known by, as the backend that started it named it.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct SessionId(pub String);

impl fmt::Display for SessionId {
  fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
    formatter.write_str(&self.0)
  }
}

/// The scope a session is kept for, the caller's declaration: one harness session is kept per scope
/// (docs/agents.md, 「The session's scope」).
// A scope is made once as a session starts and read by reference after, so the size of its largest variant
// costs no copy worth boxing it against.
#[allow(clippy::large_enum_variant)]
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Scope {
  /// One session across every room the agent answers.
  Agent,
  /// One session for each room, named by the room's id.
  Room(String),
  /// The session of a room whose sends stand on a program of their own beside the agent's other rooms, named
  /// by the room's id; it keeps the shape of the agent's own scope (docs/supervisors.md, 「A room with a program
  /// of its own」).
  OwnRoom(String),
  /// The session that answers a room's live talk apart from the agent's own, named by the room's id
  /// (docs/supervisors.md, 「The live talk」).
  LiveTalk(String),
  /// A worker's session, kept for the work it is given.
  Worker,
  /// A session apart: a co-work branch's or a runner line's, ended by its caller; a branch's send opens a
  /// session of its own, and a runner line's goes on the session its agent's role gives it.
  Apart(Apart),
  /// A conversation the caller opened on a provider and model of its own, kept for it until it ends.
  Conversation(Conversation),
}

/// What a thrown-away session is started on: the provider, the model, the effort and the folder its sends go
/// out on,
/// the item and role a co-work branch's place labels its run with, none for any other. Its sends carry no
/// clock: each lasts until it ends or is stopped. A session on a runner line names the line and hands its
/// instructions in whole, with the labels its record carries — a JSON object's text — and the capabilities
/// that record keeps, none keeping every one the line and its agent's role give; a session naming no
/// instructions goes out on the worker line.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct Apart {
  pub provider: String,
  pub model: String,
  /// The effort its slot was let in on, where its order names one.
  pub effort: Option<String>,
  pub cwd: String,
  pub todo: Option<i64>,
  pub role: Option<String>,
  pub line: Option<String>,
  pub system_prompt: Option<String>,
  pub labels: Option<String>,
  pub tools_allowed: Option<Vec<String>>,
  /// A granted demand of the caller's own, which each send stands on with no other asked for it.
  pub demand: Option<i64>,
  /// The caller's granted demand each send's own is asked within.
  pub within: Option<i64>,
  /// The rank a demand its sends ask stands at, where its caller or the supervisor that asked its slot names one.
  pub card_rank: Option<u32>,
  /// The pool a demand its sends ask stands in, its key and its limit, where its caller names one.
  pub card_pool: Option<(String, u32)>,
  /// The supervisor that asked its slot, whose entry for the road each send goes out on where its role follows
  /// the supervisor that asks it (docs/role-slots.md, 「A role that follows its supervisor」).
  pub asked_by: Option<String>,
  /// The agent its run goes out as, named outright by a start that holds no slot (docs/role-agents.md, 「Which
  /// agent a run takes」): each send is composed as that agent and stands where its home node stands. None where
  /// its slot names its seat, which is read off the slot each send goes, and none for a run of a road no agent
  /// of the role stands on.
  pub seat: Option<String>,
  /// The harness session its sends continue, named by its caller, where the caller names one: resumed while its
  /// record stands, whatever the role keeps, and a new one opened where it does not (docs/sessions.md, 「A
  /// role's session」).
  pub resume: Option<String>,
  /// Whether a run naming no session opens a new one rather than resuming the session its agent kept: a job's
  /// first send, so one job's work never opens on another's (docs/sessions.md, 「A role's session」).
  pub fresh: bool,
  /// The words the send goes out with instead where the session `resume` names cannot be resumed or, on Claude
  /// Code's own road, its cache cannot be read, so a new session opens on what that one held.
  pub resume_else: Option<String>,
  /// The command key the session `resume` names last went out under, where its caller kept it: a send whose own
  /// command stands under another key is put back to its caller before anything goes in, its prefix having moved
  /// under the session, or, on Claude Code's own road, goes out on
  /// `resume_else` where its tools moved (docs/sessions.md, 「The handoff a
  /// job's session leaves」).
  pub resume_prefix: Option<String>,
  /// The parts of its road its caller resolved for it, where it resolved them: each send then goes out on these
  /// rather than on what its role's order holds for its provider and model (docs/sessions.md, 「A role's
  /// session」).
  pub road: Option<RoadParts>,
}

/// The parts of a road a caller resolved for a role's session: its answer ceiling, whether it thinks, the most its
/// thinking may spend, the model its subagents run on, and the accounts its send walks, in order.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct RoadParts {
  pub answer_tokens: Option<u64>,
  pub thinking: Option<bool>,
  pub thinking_budget: Option<i64>,
  pub subagent_model: Option<String>,
  pub accounts: Vec<String>,
}

impl Apart {
  /// Whether its sends go out on a runner line with the instructions its caller handed in, rather than on
  /// the worker line.
  pub fn on_runner_line(&self) -> bool {
    self.system_prompt.is_some()
  }
}

/// What a conversation the caller opened stands on: the provider, the model and the folder its sends go
/// out on. A send on a provider's road that keeps a session resumes what its last answered send left;
/// one on a road that keeps none carries each send afresh.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Conversation {
  pub provider: String,
  pub model: String,
  pub cwd: String,
}

/// A session asked for: the agent, by its stable name, and the scope it is kept for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Start {
  pub agent: String,
  pub scope: Scope,
}

/// A session as a list or a start answers it: what it is known by, whose it is and its scope.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Session {
  pub id: SessionId,
  pub agent: String,
  pub scope: Scope,
}

/// One send: the session it goes into, its prompt, and the context its caller composed around it; the
/// session keeps the conversation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Send {
  pub session: SessionId,
  pub prompt: String,
  pub context: SendContext,
}

/// A room's block as the caller composed it for a send: the room it is, its text, and the mark the send's
/// answer carries.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RoomBlock {
  pub chat_id: i64,
  pub text: String,
  pub mark: String,
}

/// What the caller composed around a send's prompt, every part of it optional: the room it answers, which a
/// session across rooms needs; the road it answers on where that is not the room's own; the persona that
/// follows the line's system prompt where the agent's brain gives none; the messages it answers; the moment
/// it took its words, in epoch milliseconds, which is the moment it is sent where none is named; the round
/// of the room it belongs to, as the caller names it; the job a worker's send is of; a work send's parts; a
/// gate's one send; the key its caller re-attaches to it by, which the backend keeps with the send across its own
/// restart and names on its end; the files of this machine its prompt hands over, which a backend whose
/// program stands elsewhere lays where that program reads them; and whether it is one of the sends of a handoff
/// the caller was asked for. A backend carries each part as the line
/// declares and judges none of it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SendContext {
  pub key: Option<String>,
  pub files: Vec<String>,
  pub room: Option<RoomBlock>,
  pub round: Option<String>,
  pub via: Option<String>,
  pub base_persona: Option<String>,
  pub answers: Vec<i64>,
  pub began: Option<i64>,
  pub job: Option<JobMark>,
  pub work: Option<WorkParts>,
  pub gate: Option<GateAsk>,
  pub handoff: bool,
}

/// A gate's one send as its caller names it: the gate's instructions as the program's whole system prompt,
/// whether the run thinks, and the model, effort and answer room the gate's mapping resolved to.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct GateAsk {
  pub system: Option<String>,
  pub thinking: Option<bool>,
  pub model: Option<String>,
  pub effort: Option<String>,
  pub answer_tokens: Option<i64>,
}

/// The job a worker's send is of, as its caller names it, and the item that job works, where it names one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct JobMark {
  pub job: i64,
  pub item: Option<i64>,
}

/// A work send's parts, as a job's runner names them (docs/api.md, 「Sessions」, a work send's parts): the
/// harness and the model its session record is kept under, the line it is laid on, which session it goes
/// on, the folder its program works in, the run's name and what a person watching reads over it, the room
/// its run's lines stand under, the unit it runs under, the user and the work key its logins are offered
/// by, whether words pushed into the session reach it, and the variables its program is started with
/// beside its own. The parts read by the boundary's camelCase names, the snake_case spellings of the two
/// that differ accepted as well.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct WorkParts {
  pub provider: String,
  pub model: String,
  pub mapping: Mapping,
  pub resume: Resume,
  pub cwd: String,
  pub name: String,
  pub title: String,
  pub chat: i64,
  #[serde(default)]
  pub unit: Option<String>,
  #[serde(default)]
  pub user: Option<String>,
  #[serde(rename = "workKey", alias = "work_key")]
  pub work_key: String,
  #[serde(default, rename = "hearsWords", alias = "hears_words")]
  pub hears_words: bool,
  #[serde(default)]
  pub variables: BTreeMap<String, String>,
  /// The accounts its send walks, in order, where its road names them: the account of the road it goes out on,
  /// then those of the roads after it that are one run's to walk with it; empty where its supply orders them
  /// (docs/provider-order.md, 「A row's roads, in their order」).
  #[serde(default)]
  pub accounts: Vec<String>,
}

/// The line a work send is laid on: its model, and the effort, the tier and the answer ceiling it names
/// where it names them, and the most tokens its thinking may spend and the model its subagents run on where the
/// road names them.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct Mapping {
  pub model: String,
  #[serde(default)]
  pub effort: Option<String>,
  #[serde(default)]
  pub tier: Option<String>,
  #[serde(default)]
  pub answer_tokens: Option<u64>,
  /// Whether the run thinks, where its road names a switch; none for the provider's own.
  #[serde(default)]
  pub thinking: Option<bool>,
  #[serde(default, alias = "thinkingBudget")]
  pub thinking_budget: Option<i64>,
  #[serde(default)]
  pub subagent_model: Option<String>,
}

/// Which session a work send goes on: the one kept for its model and login, a fresh one, or the one named.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Resume {
  Auto,
  Fresh,
  Session { id: String },
}

/// Whether the program took a send's words.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Delivery {
  /// The program took the words.
  Taken,
  /// The program is waiting on a person and refused the words with its pane left as it was; not a
  /// failure.
  Blocked,
}

/// How a send ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Outcome {
  Answered,
  Blocked,
  /// Ended from outside.
  Stopped,
  Failed,
  /// A worker's send put back to its caller before anything went in: the session it settled on is not
  /// the one the caller composed its prompt for.
  Reprepared,
}

/// The error an engine ended a send with: its kind as the program names it, `rate_limit`, `overloaded`,
/// `max_output_tokens` and the rest of its list, or none where it named none.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EngineError {
  pub kind: Option<String>,
}

/// What a send went out on once its line was settled.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WentOut {
  pub provider: String,
  pub model: String,
  pub effort: Option<String>,
  pub tier: Option<String>,
}

/// A send's answer as the program's record reported it, carried on unjudged.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Reply {
  pub mode: String,
  pub model: Option<String>,
  pub effort: Option<String>,
  pub text: String,
  /// The harness session the send answered on.
  pub session_id: Option<String>,
  pub account: Option<String>,
  pub context_ratio: Option<f64>,
  pub context_tokens: Option<i64>,
  /// The session usage the run reported, as it stands.
  pub session_usage: Option<Value>,
  pub spend: Vec<Spend>,
  pub live_tasks: Vec<LiveTask>,
  pub workflows: Vec<Workflow>,
  /// The upstream a routed model's request went to.
  pub upstream: Option<String>,
  pub request_usages: Option<Vec<RequestUsage>>,
}

/// One send's answer among those a round spanned (docs/agent-control.md, 「The round's answer」): its last
/// response, what opened the send and when it ended.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SpannedAnswer {
  pub text: String,
  pub opened: Opened,
  /// When the send wrote its end, in epoch milliseconds, where its record stamps it.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub ended_at: Option<i64>,
}

/// What opened a send of a round.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Opened {
  /// Words handed over: the round's own prompt, or words pushed into it.
  Handed,
  /// The program on its own: a background task's notice.
  Program,
}

/// What one model of a send spent: `tokens` the kinds it reported together, and each kind none where the
/// model did not report it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Spend {
  pub mode: Option<String>,
  pub model: String,
  pub tokens: i64,
  pub input_tokens: Option<i64>,
  pub output_tokens: Option<i64>,
  pub cache_read_tokens: Option<i64>,
  pub cache_write_tokens: Option<i64>,
  pub cost: Option<f64>,
}

/// A background task of the run's own, still running when the send ended.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LiveTask {
  pub id: String,
  pub description: String,
}

/// A workflow the run launched, with how it ended where it did.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Workflow {
  pub call: String,
  pub name: String,
  pub status: Option<String>,
}

/// What one model request of a send spent.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RequestUsage {
  pub input_tokens: i64,
  pub output_tokens: i64,
  pub cache_read_tokens: i64,
  pub cache_write_tokens: i64,
}

/// Why a send did not answer, as its backend read it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Failure {
  /// A limit reached: the login's window full, or, where `model` is named, that model's own limit on the
  /// login, which rests that model alone; where none of the logins answers, the rest closed the road.
  Limit {
    resets_at: Option<i64>,
    account: Option<String>,
    silenced: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    model: Option<String>,
  },
  /// What the login said of itself rather than of the work.
  Account {
    failure: AccountFailure,
    detail: String,
  },
  /// The run's process ended under it.
  Died {
    ending: RunEnding,
    said: Option<String>,
    message: String,
  },
  /// The program waits on a person.
  Person,
  /// The program would not get past the folder-trust question.
  Untrusted { folder: String, config: String },
  /// Ended from outside.
  Stopped,
  /// The way to the harness failed.
  Transport { message: String },
  /// The harness refused the send.
  Refused { message: String },
  /// Nothing may carry the send: its provider is off for the scope.
  Unavailable {
    scope: String,
    mode: String,
    reason: String,
  },
  /// Anything else, by its name and its words.
  Error { name: String, message: String },
  /// Nothing answers on the send's road now: why, as a room is told it, and the epoch second it ends where that
  /// is known. `sent` says whether the words went out before the model's side refused them.
  Closed {
    why: String,
    until: Option<i64>,
    sent: bool,
    reason: String,
  },
}

impl Failure {
  /// The failure in a sentence, as a send's end gives it as its reason.
  pub fn words(&self) -> String {
    match self {
      Self::Limit {
        resets_at,
        model: Some(model),
        ..
      } => match resets_at {
        Some(at) => format!("the login's {model} limit is reached until {at}"),
        None => format!("the login's {model} limit is reached until its next usage reading"),
      },
      Self::Limit { resets_at, .. } => match resets_at {
        Some(at) => format!("the login's window is full until {at}"),
        None => "the login's window is full".to_owned(),
      },
      Self::Account { detail, .. } => detail.clone(),
      Self::Died { message, .. }
      | Self::Transport { message }
      | Self::Refused { message }
      | Self::Error { message, .. } => message.clone(),
      Self::Person => "the program waits on a person".to_owned(),
      Self::Untrusted { folder, .. } => format!("the program would not trust {folder}"),
      Self::Stopped => "the send was stopped".to_owned(),
      Self::Unavailable { reason, .. } | Self::Closed { reason, .. } => reason.clone(),
    }
  }
}

/// What a failed send's login said of itself.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AccountFailure {
  Limit,
  Login,
  Outage,
  NodeToken,
}

/// How a run that died ended.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum RunEnding {
  Exit { code: i64 },
}

/// Where one part of a send's time or spending went.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Span {
  pub kind: String,
  pub name: String,
  pub seconds: f64,
  pub times: i64,
  pub tokens: Option<i64>,
  pub input_tokens: Option<i64>,
  pub output_tokens: Option<i64>,
  pub cache_read_tokens: Option<i64>,
  pub cache_write_tokens: Option<i64>,
}

/// A send's end, as its send answers it and `session.changed` carries it (docs/api.md, 「Sessions」, a
/// send's end): a part a scope's send does not carry is none or empty.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SendEnd {
  pub delivery: Delivery,
  pub run: String,
  pub outcome: Outcome,
  /// The word the send's wait ended on, typed (docs/api.md, 「sessions」): for a send put into a program's
  /// pane, the door's ending — `answered`, `silent`, `errored`, `vanished`, `program-lost`, `silent-peer`
  /// and the rest; for any other, the outcome's own word.
  pub ending: Option<String>,
  pub answer: Option<String>,
  /// Each send's answer the round spanned, in order, which `answer` was built from; empty where the send's
  /// road reads no such sends.
  pub answers: Vec<SpannedAnswer>,
  pub reason: Option<String>,
  #[serde(rename = "engineError")]
  pub engine_error: Option<EngineError>,
  pub went_out: Option<WentOut>,
  pub reply: Option<Box<Reply>>,
  pub failure: Option<Failure>,
  pub spans: Vec<Span>,
  pub compacted: bool,
  /// The session a send put back to its caller would continue, none for a fresh one.
  pub continues: Option<String>,
  /// The key of the command the send went out under, where its line reads one: every word of it but its
  /// session's, the system prompt's text standing for its file, so a later send tells a moved prefix by it.
  /// The caller in agency's own process reads it; it is no part of the end a send's event carries.
  #[serde(skip_serializing, default)]
  pub prefix: Option<String>,
}

impl SendEnd {
  /// A send's end with only its run and outcome told; the program took the words unless it is blocked.
  pub fn of(run: impl Into<String>, outcome: Outcome) -> Self {
    Self {
      delivery: if outcome == Outcome::Blocked { Delivery::Blocked } else { Delivery::Taken },
      run: run.into(),
      outcome,
      ending: None,
      answer: None,
      answers: Vec::new(),
      reason: None,
      engine_error: None,
      went_out: None,
      reply: None,
      failure: None,
      spans: Vec::new(),
      compacted: false,
      continues: None,
      prefix: None,
    }
  }

  /// A send that answered with its text.
  pub fn answered(run: impl Into<String>, text: impl Into<String>) -> Self {
    Self {
      answer: Some(text.into()),
      ..Self::of(run, Outcome::Answered)
    }
  }

  /// A send that answered with its text, built from the answers of the sends its round spanned.
  pub fn answered_of(run: impl Into<String>, text: impl Into<String>, answers: Vec<SpannedAnswer>) -> Self {
    Self {
      answers,
      ..Self::answered(run, text)
    }
  }

  /// A send that failed, with why and the engine's error where its engine ended it with one.
  pub fn failed(
    run: impl Into<String>,
    reason: impl Into<String>,
    engine_error: Option<EngineError>,
  ) -> Self {
    Self {
      reason: Some(reason.into()),
      engine_error,
      ..Self::of(run, Outcome::Failed)
    }
  }
}

/// What became of words pushed into the send a session is working.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Aside {
  /// The working send took them.
  Delivered,
  /// The program is waiting on a person, and the words stayed out.
  Waiting,
  /// They did not go in: no send was working, its program takes no words mid-send, or it ended first.
  Refused,
}

/// A run, and the numbers of the room messages pushed into it that its program has not read.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Unread {
  pub run: String,
  pub messages: Vec<i64>,
}

/// A question a send's program stopped on at the door, put to the send's caller: its id and what it
/// asks. A choice among options is no part of this shape, which is why the program's own question tool
/// is kept off the worker line (`docs/launch-lines.md`, 「Worker line」).
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Question {
  pub id: String,
  #[serde(flatten)]
  pub asks: Asks,
}

/// What a question asks: leave to run a command or make a request, with whether the program takes words
/// with a refusal; or something the reading does not know, with the last rows the screen shows.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Asks {
  Permission { text: String, amendable: bool },
  Unknown { screen: String },
}

/// The caller's answer to a question: let it go on, leave it standing for a person, or refuse it with the
/// words given.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Answer {
  Allow,
  Leave,
  Refuse {
    #[serde(default)]
    words: Option<String>,
  },
}

/// What a session's send now going, or its last one, has written so far, and what the send waits for while
/// nothing holds it back but that wait.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Output {
  pub run: String,
  pub running: bool,
  pub text: String,
  pub waiting: Option<Waiting>,
}

/// What a running send waits for before its program is put to work, typed.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Waiting {
  /// What it waits for.
  #[serde(rename = "for")]
  pub kind: WaitKind,
  /// The service whose grant it waits on, or the node whose program it waits on.
  pub service: String,
  /// Why it waits, as it stands now.
  pub reason: String,
  /// The moment the wait began, in epoch milliseconds.
  pub since: i64,
}

/// The kinds of thing a send waits for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum WaitKind {
  /// A card the card master has not yet granted the run on a registration naming a card service.
  Card,
  /// A program on a node that has stood past its notice without taking the send.
  NodeProgram,
  /// A person's node whose link is not heard, which a send of its account waits on before it starts.
  NodeLink,
  /// A seat on the model server, whose registration already runs as many requests at once as it serves: the
  /// gateway holds the send's request in its line until one ends.
  ServerConcurrency,
}

/// The context a session's last request carried against the window of the registration it stands on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Context {
  pub carried: u64,
  pub window: u64,
}

/// A session's state, read to show it; a caller builds no run from it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct State {
  pub session: SessionId,
  pub provider: String,
  pub model: String,
  /// Where the session's program stands, as its backend names the place.
  pub place: String,
  /// How many times the session has been opened afresh: a reset or a hand-over opens a new generation.
  pub generation: u64,
  /// Nothing before the session's first request has been read.
  pub context: Option<Context>,
  /// The run of the send going now, none between sends.
  pub run: Option<String>,
  /// What the send going now went out on, once its line is settled.
  pub went_out: Option<WentOut>,
  /// The question the send going now stands on, put to its caller.
  pub question: Option<Question>,
  /// The harness session a conversation's next send, or a worker's on the model the read names, would
  /// continue, none for a fresh one or where the read names none.
  pub continues: Option<String>,
}

impl State {
  /// A session's state between sends, with nothing continued.
  pub fn standing(
    session: SessionId,
    provider: String,
    model: String,
    place: String,
    generation: u64,
    context: Option<Context>,
  ) -> Self {
    Self {
      session,
      provider,
      model,
      place,
      generation,
      context,
      run: None,
      went_out: None,
      question: None,
      continues: None,
    }
  }
}

/// Why an operation was not carried out.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FaultKind {
  /// No session is known by the id named.
  Unknown,
  /// No run is going in the session to take the words.
  NoRun,
  /// The run the session carried has ended.
  RunEnded,
  /// The session is in a run and takes no other operation until it ends.
  Busy,
  /// The backend did not answer.
  Unreachable,
  /// The backend answered with a refusal of its own, told in the message.
  Refused,
}

impl FaultKind {
  /// The kebab-case outcome code the fault is answered with.
  pub fn code(self) -> &'static str {
    match self {
      Self::Unknown => "unknown-session",
      Self::NoRun => "no-run",
      Self::RunEnded => "run-ended",
      Self::Busy => "session-busy",
      Self::Unreachable => "backend-unreachable",
      Self::Refused => "backend-refused",
    }
  }
}

/// An operation not carried out: its kind and an English sentence saying why.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Fault {
  pub kind: FaultKind,
  pub message: String,
}

impl Fault {
  pub fn new(kind: FaultKind, message: impl Into<String>) -> Self {
    Self {
      kind,
      message: message.into(),
    }
  }
}

impl fmt::Display for Fault {
  fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
    write!(formatter, "{}: {}", self.kind.code(), self.message)
  }
}

impl std::error::Error for Fault {}

/// What a file of this machine is placed for on a session's node.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum FileUse {
  Read,
  Write,
}

/// The twelve operations every backend answers.
pub trait Sessions: std::marker::Send + Sync {
  /// A session started for an agent at a scope, or the one already kept for that scope.
  fn start(&self, request: Start) -> impl Future<Output = Result<Session, Fault>> + std::marker::Send;

  /// A session moved to another provider and model, each left as it stands where the caller names only
  /// the other. A scope whose provider and model are its agent's refuses; a session in a run refuses
  /// until it ends.
  fn switch(
    &self,
    session: &SessionId,
    provider: Option<&str>,
    model: Option<&str>,
  ) -> impl Future<Output = Result<Session, Fault>> + std::marker::Send;

  /// One send into a session and carried until it ends, answered with its end.
  fn send(&self, send: Send) -> impl Future<Output = Result<SendEnd, Fault>> + std::marker::Send;

  /// Words pushed into the run a session is working, with the files of this machine they hand
  /// over, as a send's context names them, and the numbers of the room messages they carry; `now` asks the
  /// working program to read them at once rather than at its next step. A backend that
  /// cannot put words into a working run refuses them, which changes nothing.
  fn push(
    &self,
    _session: &SessionId,
    _words: &str,
    _files: &[String],
    _answers: &[i64],
    _now: bool,
  ) -> impl Future<Output = Result<Aside, Fault>> + std::marker::Send {
    async { Ok(Aside::Refused) }
  }

  /// The words pushed into the run a session is working that its program holds queued and has not read. A
  /// backend that cannot tell names none.
  fn unread(
    &self,
    _session: &SessionId,
  ) -> impl Future<Output = Result<Unread, Fault>> + std::marker::Send {
    async { Ok(Unread::default()) }
  }

  /// Where the program of a session opens `path`, a file of this machine: the path itself where the program
  /// stands on this machine, else a place on its node, holding a copy with `FileUse::Read` and only its folder
  /// with `FileUse::Write`; the inner error says why it cannot be given. A backend that places no file refuses.
  fn place_file(
    &self,
    _session: &SessionId,
    _path: &str,
    _usage: FileUse,
  ) -> impl Future<Output = Result<Result<String, String>, Fault>> + std::marker::Send {
    async { Err(Fault::new(FaultKind::Refused, "this backend places no file")) }
  }

  /// What the program of a session on a node wrote where it opens `path`, a file of this machine; the inner error
  /// says why it cannot be read. A backend that places no file refuses.
  fn fetch_file(
    &self,
    _session: &SessionId,
    _path: &str,
  ) -> impl Future<Output = Result<Result<String, String>, Fault>> + std::marker::Send {
    async { Err(Fault::new(FaultKind::Refused, "this backend places no file")) }
  }

  /// A session's state as it stands; a worker's names the session its next send on the model named would
  /// continue, and a conversation's the one its next send would.
  fn read_state(
    &self,
    session: &SessionId,
    model: Option<&str>,
  ) -> impl Future<Output = Result<State, Fault>> + std::marker::Send;

  /// The caller's answer to the question a session's run stands on. A backend whose runs put no
  /// question to their caller refuses it.
  fn answer(
    &self,
    _session: &SessionId,
    _question: &str,
    _answer: Answer,
  ) -> impl Future<Output = Result<(), Fault>> + std::marker::Send {
    async { Err(Fault::new(FaultKind::Refused, "this backend puts no question to a send's caller")) }
  }

  /// What the run going now, or the session's last run, has written so far.
  /// A backend that keeps no record of a run refuses it.
  fn output(
    &self,
    _session: &SessionId,
  ) -> impl Future<Output = Result<Output, Fault>> + std::marker::Send {
    async { Err(Fault::new(FaultKind::Refused, "this backend keeps no record of a run to read")) }
  }

  /// The run a session is carrying, cut short; the session stands.
  fn interrupt(&self, session: &SessionId) -> impl Future<Output = Result<(), Fault>> + std::marker::Send;

  /// A full session carried past its window, as its provider declares.
  fn fold(&self, session: &SessionId) -> impl Future<Output = Result<(), Fault>> + std::marker::Send;

  /// A session ended and its program taken down.
  fn end(&self, session: &SessionId) -> impl Future<Output = Result<(), Fault>> + std::marker::Send;

  /// Every session the backend keeps.
  fn list(&self) -> impl Future<Output = Result<Vec<Session>, Fault>> + std::marker::Send;
}
