//! How a job's reports are examined by its orderer before the job goes on or ends (docs/job-review.md).

use serde::Deserialize;

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct JobReview {
  /// How many times the work is sent back before it may be put to the owner.
  pub escalate_after: i64,
  /// How long the owner's question waits before the job gives its checkout up.
  pub owner_wait_seconds: i64,
  /// The name the record's own entries are written under.
  pub actor: String,
  /// The first pause before a work order that could not be read is asked again, in milliseconds.
  pub work_order_first_ms: u64,
  /// The longest the pause doubles to.
  pub work_order_longest_ms: u64,
  /// How many times a stage's pass asks for a work order it cannot read.
  pub work_order_pass_asks: u64,
  /// The refusal of a pass whose plan could not be read: `{item}` and `{why}`.
  pub work_order_unread: String,
  /// The refusal of a pass of the plan's last step where steps are still to be written behind it: `{item}`,
  /// `{stage}` and
  /// `{stages}`.
  pub plan_open: String,
  /// The job's wait while its work order cannot be read: `{item}` and `{why}`.
  pub work_order_wait: String,
  /// The check every report is examined by, with what it requires.
  pub check: Check,
  /// What the orderer is told of the check due now.
  pub review_order: String,
  /// The result language an order names for a run on a registration that names its languages: `{model}` and
  /// `{languages}`.
  pub result_language_listed: String,
  /// The result language an order names for a run on any other road: its item's goal's.
  pub result_language_goal: String,
  /// The moves an order names before the work may be put to the owner.
  pub moves_early: String,
  /// The moves an order names once it may be.
  pub moves_open: String,
  /// The heading of a report under review.
  pub report_heading: String,
  /// What a report standing at a check the policy holds not is passed with: `{check}`.
  pub unheld_pass: String,
  /// The heading of an answer under review.
  pub answer_heading: String,
  /// The heading of the owner's word under review.
  pub ruling_heading: String,
  /// The stage of a job of one stage.
  pub stage_one: String,
  /// A stage of a job of several: `{stage}`, `{stages}` and `{step}`.
  pub stage_of: String,
  /// The final report of a job of several stages.
  pub stage_final: String,
  /// The head every word agency hands out opens with, the item's goal read.
  pub turn_head: String,
  /// The head every word agency hands out opens with, where the item's goal could not be read.
  pub turn_head_untitled: String,
  /// A job that gave its checkout up while the owner's question waits.
  pub parked_order: String,
  /// The owner's question.
  pub question_text: String,
  /// The owner's choice to send the work back.
  pub send_back: String,
  /// The owner's choice to take it.
  pub take_it: String,
  /// The review opened.
  pub opened: String,
  /// What the first turn of a job of several stages is told.
  pub first_stage: String,
  /// What every turn of a job of one stage is told.
  pub one_stage: String,
  /// A stage handed over.
  pub next_stage: String,
  /// The turn asking for the final report.
  pub final_turn: String,
  /// The turn asking for the close, once the examination reached it: `{permitted}` each repository and the commit
  /// the review permitted, joined by a semicolon.
  pub close_turn: String,
  /// The stage that works on the live system, handed over once the item's commits stand live: `{stage}`,
  /// `{stages}` and `{step}`.
  pub live_turn: String,
  /// The review ends on a close that finished: `{stage}` the stage that last passed.
  pub closed_over: String,
  /// What the turn of a stage that is not examined is asked to end with, alone on its last line, where its step
  /// is done whole.
  pub run_on_ask: String,
  /// The heading of what was found where a stage that was to run on could not.
  pub run_on_heading: String,
  /// Its turn ended with nothing of the mark on its last line.
  pub run_on_unmarked: String,
  /// A checkout holds files no commit took: `{checkout}` and `{files}`.
  pub run_on_uncommitted: String,
  /// A checkout holds a commit outside the repository the step changes: `{checkout}`, `{repository}`, `{commit}`.
  pub run_on_foreign: String,
  /// The stage's task, or its plan, could not be read.
  pub run_on_unread: String,
  /// The work order has finished, so no stage stands behind this one.
  pub run_on_finished: String,
  /// The next stage works on the live system, which the review holds.
  pub run_on_live: String,
  /// No places stood to carry the next stage's turn on.
  pub run_on_unplaced: String,
  /// A question of the review.
  pub question_turn: String,
  /// The product's own sentences the examiner would have put in word for word.
  pub correction_turn: String,
  /// The work sent back.
  pub rejection_turn: String,
  /// The turn that works the steps a rejection named.
  pub rejection_steps_turn: String,
  /// One step of the steps a rejection named.
  pub rejection_step: String,
  /// The heading of the bundle an examined report brings.
  pub bundle_heading: String,
  /// One step of the bundle.
  pub bundle_step: String,
  /// The bundle's step whose work stands under examination now.
  pub bundle_now: String,
  /// The bundle's step whose work ran on unexamined.
  pub bundle_ran_on: String,
  /// The bundle's step that was sent back and worked again.
  pub bundle_mended: String,
  /// The commits standing in a bundle step's repository.
  pub bundle_commits: String,
  /// One commit of a bundle step's repository.
  pub bundle_commit: String,
  /// Where a bundle step's repository holds no commit outside its main branch.
  pub bundle_no_commits: String,
  /// What is said of the bundle's steps a rework did not name.
  pub bundle_unchanged: String,
  /// What names the report of the turn that worked the steps a rejection named.
  pub bundle_worked: String,
  /// What is said of a step's commits where the commit the report before it stood at is gone from the branch.
  pub bundle_rebased: String,
  /// A turn's prompt where the job's session could not be resumed.
  pub carried: String,
  /// What a supervisor filing an item is answered with before the item is filed.
  pub steps_check: String,
  /// What a list of the steps check names where it holds nothing.
  pub steps_check_none: String,
  /// The first of the two stages every item's job runs in: the investigation, which runs on to the work.
  pub plan_investigate: String,
  /// The second stage: the work, built on the investigation and examined as it ends.
  pub plan_work: String,
  /// Whether a job's report is examined by its orderer; where not, agency asks the worker itself whether anything
  /// is left and passes the work once the worker says nothing is.
  pub orderer_examines: bool,
  /// What agency asks the worker about its report where the orderer examines nothing.
  pub self_question: String,
  /// The turn agency hands the worker where its answer leaves work undone, recorded as no correction.
  pub self_go_on_turn: String,
  /// How many such turns one stage takes before an answer that still leaves work undone goes to the orderer.
  pub self_go_on_limit: i64,
  /// The line an answer ends on where nothing is left and every check is done.
  pub done_mark: String,
  /// What opens a line of an answer naming what only the owner can settle, which sends the answer to the orderer.
  pub owner_mark: String,
  /// What opens a line of an answer naming what waits only on an event outside the worker's reach, which sends
  /// the answer to the orderer.
  pub waits_mark: String,
  /// What the orderer is told above an answer that still leaves work undone past the turns a stage takes:
  /// `{turns}`.
  pub self_handed_turns: String,
  /// What the orderer is told above an answer that leaves only what waits outside the worker's reach.
  pub self_handed_waits: String,
  /// What a further instruction is answered with: the three judgements its save leaves to the orderer, `{goal}`.
  pub rewrite_owes: String,
  /// What a supervisor filing or launching an item that names no agent is answered with: `{item}`, the item it
  /// is for, `{role}` and `{agents}`, the role's agents a line each.
  pub agent_unnamed: String,
  /// What a supervisor filing or launching an item whose model no agent of its role runs is answered with:
  /// `{item}`, `{model}`, `{role}` and `{agents}`, the role's agents a line each.
  pub no_candidate: String,
  /// What it is answered with where agents of the role run the model and none is one the launch may take:
  /// `{item}`, `{model}`, `{role}`, `{untaken}`, each such agent a line with why, and `{agents}`.
  pub no_candidate_untaken: String,
}

/// The check every report is examined by.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Check {
  /// Its name, as the record and the orderer read it.
  pub name: String,
  /// What it requires.
  pub requirement: String,
}

impl JobReview {
  /// Whether this policy holds the check named. A job's record keeps the check its report stood on, and a job
  /// under review outlives the policy that check was read from.
  pub fn holds(&self, name: &str) -> bool {
    self.check.name == name
  }
}

crate::part!(pub JOB_REVIEW: JobReview = "job-review.toml");
