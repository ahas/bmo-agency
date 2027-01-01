//! The queue's minute pass and the ordered take (docs/agent-control.md, 「A free seat asks for the top item of
//! its place」).

use serde::Deserialize;

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct QueueIdle {
  /// How often the queue is looked at, in seconds.
  pub check_seconds: u64,
  /// What the supervisor is told of a draft awaiting approval: `{item}`, `{raised_by}` and `{repository}`.
  pub draft_order: String,
  /// How long an item keeps the free agents of a role and model from work before their receiver is told, in seconds.
  pub unused_seconds: i64,
  /// What a receiver is told of its agents kept from work: `{agents}`, each as `agents_unused_agent` gives it, and
  /// `{items}`, each as `agents_unused_item` gives it.
  pub agents_unused_order: String,
  /// The agents of one role and model: `{count}`, `{role}` and `{model}`.
  pub agents_unused_agent: String,
  /// One item they cannot take: `{item}` and `{minutes}`.
  pub agents_unused_item: String,
  /// What is told of a take that cannot work its items, or of a look that has stood stopped: `{items}`,
  /// each as `take_failed_item` or `take_failed_look` gives it.
  pub take_failed_order: String,
  /// One item the take could not work: `{item}` and `{why}`.
  pub take_failed_item: String,
  /// The look that could not run whole at all: `{why}`, the sentence of the cause.
  pub take_failed_look: String,
  /// How long the ordered take's look must have stood stopped before the platform owner is told of it, in seconds: one
  /// restart of what the queue reads stops a look or two and tells nobody (docs/agent-control.md, 「A take that
  /// cannot work an item says so」).
  pub take_stall_seconds: i64,
  /// How long an open item stands under one reason that someone outside the queue must mend before its orderer is
  /// told of it, in seconds.
  pub room_wait_seconds: i64,
  /// What its orderer is told: `{item}`, `{minutes}` and `{why}`, the reason as the standing says it.
  pub room_order: String,
  /// How often the ordered take looks at the queue, in seconds: the seats that freed, the answers that came and
  /// the waits that filled move it, and this is how long a seat waits for its turn at asking otherwise.
  pub take_seconds: u64,
  /// How long an open ask stands before the supervisor is told of it again, in seconds.
  pub ask_again_seconds: i64,
  /// How long a seat's last `wait` stands for its run of asks before its next ask carries no answer, in seconds.
  pub run_answer_seconds: i64,
  /// What the supervisor is told of an ask: `{agent}`, `{role}`, `{model}`, `{item}` and `{asked}`, the question
  /// the answer is given on.
  pub ask_order: String,
  /// What the supervisor is told of an answer that could not be carried out: `{agent}`, `{item}` and `{said}`.
  pub ask_refused_order: String,
  /// What the supervisor is told of a stage waiting for a seat: `{agent}`, `{role}`, `{model}`, `{item}`, `{key}`
  /// and `{asked}`.
  pub ask_stage_order: String,
  /// The question a stage waiting for a seat puts to the supervisor: `{agent}`, `{role}`, `{provider}`, `{model}`,
  /// `{place}`, `{item}`, `{key}`, `{asked}` and `{goes}`.
  pub ask_stage_question: String,
  /// `{goes}` of a stage that names no agent.
  pub ask_stage_held: String,
  /// `{goes}` of a stage that waits for its busy agent: `{busy}`.
  pub ask_stage_busy: String,
  /// The question an ask puts to the supervisor: `{agent}`, `{role}`, `{provider}`, `{model}`, `{place}`, `{item}`,
  /// `{title}`, `{priority}`, `{position}`, `{orderer}`, `{repository}`, `{running}`, `{limit}`, `{waiting}`,
  /// `{road}`, the road the seat's run would go out on now as `ask_road_open` or `ask_road_closed` gives it,
  /// `{asked}` and `{answered}`, the answer standing for the seat's run as `ask_run_answer` gives it, nothing
  /// where none stands.
  pub ask_question: String,
  /// The answer that stands for the seat's run of asks: `{item}` and `{why}`.
  pub ask_run_answer: String,
  /// The sentence an ask says the seat's road in where one of its roads answers now: `{road}`.
  pub ask_road_open: String,
  /// The sentence an ask says where none of the seat's roads answers now: `{why}`, the first road's refusal.
  pub ask_road_closed: String,
  /// One job of the same repository already running, as `{running}` lists it: `{job}`, `{agent}` and `{state}`.
  pub ask_running_job: String,
  /// One of those jobs that stands resting, so the seat asks while it holds it: `{job}`,
  /// `{agent}`, `{state}` and `{wait}`, the last one of the `[reasons.why]` resting lines.
  pub ask_running_resting: String,
  /// The paths the same-file order passes over, as glob patterns over a path from a repository's root: files
  /// a tool writes with no mark saying so. A settings row `same_files_passed` replaces them.
  pub same_files_passed: Vec<String>,
  /// Regular expressions, read without case, that mark a file as written by a tool where its first line with words,
  /// comment marks taken off, matches one; the same-file order passes over such a file.
  pub same_files_generated_marks: Vec<String>,
  /// Why a job waits for another that changes the same files: `{item}`, that one, and `{files}`.
  pub same_files_held: String,
  /// What the orderer of a job waiting long for the same files is told: `{item}`, `{minutes}` and `{why}`.
  pub same_files_told_order: String,
  /// The ask's two answers, as the notice gives them.
  pub ask_choices: [String; 2],
}

crate::part!(pub QUEUE_IDLE: QueueIdle = "queue-idle.toml");
