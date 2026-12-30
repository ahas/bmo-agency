//! How a job's reports are examined by its orderer before the job goes on or ends (docs/job-review.md).

use serde::{Deserialize, Serialize};

/// Who rules on a node's report as its send ends (docs/job-review.md, 「Stages」): nobody, the job running on on
/// its word that it is done; the verifier, whose own verdict is the ruling; or the orderer, whose review of the
/// report is the ruling.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Examiner {
  None,
  Verifier,
  Orderer,
}

/// One pipeline: a named and versioned graph of nodes and the edges a job goes along between them.
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Pipeline {
  pub name: String,
  pub version: i64,
  pub node: Vec<Node>,
  pub edge: Vec<Edge>,
}

impl Pipeline {
  /// The node `key` names.
  pub fn find(&self, key: &str) -> Option<&Node> {
    self.node.iter().find(|node| node.key == key)
  }
}

/// One node: the key its labels name it by, the name it is shown by, what it does, the role its run holds, and
/// the words its send works by.
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Node {
  pub key: String,
  pub name: String,
  pub kind: NodeKind,
  /// The role the node's run holds; empty for a node that takes the seat of the node before it or runs no send.
  #[serde(default)]
  pub agent: String,
  /// The words the node's send works by; empty for a `tool` node, whose step is the tool it calls.
  #[serde(default)]
  pub instruction: String,
  /// The tool a `tool` node calls; none for every other node.
  #[serde(default)]
  pub tool: Option<NodeTool>,
  /// What the node runs once for each of; none for a node that runs once.
  pub repeat: Option<Repeat>,
  /// Whether the node's work ends in commits; such a node runs beside no other.
  #[serde(default)]
  pub commits: bool,
  /// An agent of the deployment the node's run takes, by its key or label (docs/role-agents.md, 「Which agent a
  /// run takes」); none for a node that takes the role's own.
  #[serde(default)]
  pub seat: Option<String>,
  /// An agent the node declares in itself, which the pipeline registers with the agency as its own declaration;
  /// none for a node that declares none. A node names a `seat` or declares one, never both.
  #[serde(default)]
  pub declare: Option<NodeAgent>,
  /// Whether a `review` node stands aside: a job whose work before it passes cleanly runs on past it, and only a
  /// report that falls short is put to the orderer at it, so it holds no stage of its own.
  #[serde(default)]
  pub aside: bool,
}

/// An agent declared inside a node: the instructions it takes beside its role's, and the road it runs on.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct NodeAgent {
  pub prompt: String,
  pub provider: String,
  pub model: String,
  #[serde(default)]
  pub effort: Option<String>,
}

/// The tool a `tool` node calls and the arguments it calls it with: the tool's namespace and name as `bmo use`
/// names them, and its input as a table.
#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct NodeTool {
  pub namespace: String,
  pub name: String,
  #[serde(default)]
  pub input: toml::Table,
}

impl Node {
  /// Whether the node's run holds a seat of its own, which the labels `agent-<key>` and `model-<key>` name an
  /// agent and a model for: a `work` or `check` node, and an `instruction` node that names an `agent`.
  pub fn holds_seat(&self) -> bool {
    match self.kind {
      NodeKind::Work | NodeKind::Check => true,
      NodeKind::Instruction => !self.agent.is_empty(),
      NodeKind::Tool | NodeKind::Review | NodeKind::Join => false,
    }
  }

  pub fn examiner(&self) -> Examiner {
    match self.kind {
      NodeKind::Work | NodeKind::Instruction | NodeKind::Tool | NodeKind::Join => Examiner::None,
      NodeKind::Check => Examiner::Verifier,
      NodeKind::Review => Examiner::Orderer,
    }
  }
}

/// What a node does: works, carries out an instruction on the report before it, calls a tool, has the report before
/// it reviewed by the orderer, rules on the work before it, or waits for every branch that leads into it.
#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum NodeKind {
  Work,
  Instruction,
  Tool,
  Review,
  Check,
  Join,
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum Repeat {
  /// Once for each part the investigation divided the work into.
  Parts,
}

/// A way from one node to another, gone when the first ends as `when` says.
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Edge {
  pub from: String,
  pub to: String,
  pub when: Condition,
  /// The most times a `fail` edge may be taken; the failed verdict after that goes to the supervisor as a question.
  pub max: Option<i64>,
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum Condition {
  Always,
  Pass,
  Fail,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct JobReview {
  /// How many times the work is sent back before it may be put to the owner.
  pub escalate_after: i64,
  /// How long the owner's question waits before the job gives its checkout up.
  pub owner_wait_seconds: i64,
  /// How long a job may stand under review with no send running before its orderer is told again.
  pub review_retell_seconds: i64,
  /// How long a job may stand under review with no send running before the owner's room is told as well.
  pub review_raise_seconds: i64,
  /// How long a job may stand under review with no send running before it gives its checkout and seat up.
  pub review_park_seconds: i64,
  /// How long a stage waits for its busy agent before it is told and offered to a free seat.
  pub busy_seat_offer_seconds: i64,
  /// The name the record's own entries are written under.
  pub actor: String,
  /// The name the owner's own pass from the console is written under.
  pub owner_name: String,
  /// The words the owner's own pass hands on.
  pub owner_pass_words: String,
  /// The check every report is examined by, with what it requires.
  pub check: Check,
  /// What the orderer is told of the check due now: `{item}`, `{job}`, `{stage}`, `{round}`, `{check}` and `{note}`.
  pub review_order: String,
  /// The stage a review line names: `{stage}` and `{stages}`; that of a job of one stage; that after the last.
  pub stage_mark: String,
  pub stage_mark_one: String,
  pub stage_mark_final: String,
  /// What a review line says of an answer under review, and of the owner's word.
  pub review_note_answer: String,
  pub review_note_ruling: String,
  /// What a report standing at a check the policy holds not is passed with: `{check}`.
  pub unheld_pass: String,
  /// The stage of a job of one stage.
  pub stage_one: String,
  /// A stage of a job of several: `{stage}`, `{stages}` and `{step}`.
  pub stage_of: String,
  /// The final report of a job of several stages.
  pub stage_final: String,
  /// What a stage handed over is told of the stage before it: `{report}`.
  pub stage_report: String,
  /// What the verification is told of the plan the work was to follow, the investigation's report: `{plan}`.
  pub plan_told: String,
  /// What the verification is told of what the supervisor said of the work since the plan: `{words}`.
  pub orderer_said: String,
  /// One thing the supervisor said: `{index}` and `{words}`.
  pub orderer_said_one: String,
  /// What the verification stage is told of the change so far, one section per repository: `{repository}` and
  /// `{diff}`.
  pub stage_diff: String,
  /// The most bytes the diffs of all the repositories may hold together to stand in that instruction.
  pub stage_diff_most: usize,
  /// What the verification stage is told of a change past that bound, handed as a file for each repository:
  /// `{files}`.
  pub stage_diff_files: String,
  /// One of those files: `{repository}`, `{path}`, `{lines}`, `{bytes}` and `{checkout}`.
  pub stage_diff_file: String,
  /// What a re-verification is told of the stage's last verdict, pass or fail, and how far it checks again:
  /// `{verdict}`, `{commits}` and `{files}`.
  pub last_verdict: String,
  /// One repository of those commits: `{repository}`, `{judged}` and `{now}`.
  pub last_verdict_commit: String,
  /// What a re-verification is told of the change since the verdict, one section per repository: `{repository}`,
  /// `{conflicted}` and `{diff}`.
  pub stage_since: String,
  /// What that section says of the files a rebase could not carry the judged change onto: `{files}`.
  pub stage_since_conflicted: String,
  /// What it is told of a change since the verdict too large to stand in its instruction: `{conflicted}` and
  /// `{files}`.
  pub stage_since_files: String,
  /// One of those files: `{repository}`, `{path}`, `{lines}`, `{bytes}` and `{checkout}`.
  pub stage_since_file: String,
  /// What it is told where the work has not changed since the verdict.
  pub stage_since_none: String,
  /// What the verification is told of the checks run when the coder said the work was done: `{checks}`.
  pub stage_checks: String,
  /// One of those checks: `{label}`, `{repository}` and `{outcome}`.
  pub stage_checks_one: String,
  /// A check's outcome where it passed.
  pub stage_checks_passed: String,
  /// A check's outcome where it failed: `{words}`.
  pub stage_checks_failed: String,
  /// One thing the supervisor said after the last verdict: `{index}` and `{words}`.
  pub orderer_said_since_one: String,
  /// The head every word agency hands out opens with, the item's goal read.
  pub job_head: String,
  /// The head every word agency hands out opens with, where the item's goal could not be read.
  pub job_head_untitled: String,
  /// A job that gave its checkout up while the owner's question waits.
  pub parked_order: String,
  /// The owner's question.
  pub question_text: String,
  /// The owner's choice to send the work back.
  pub send_back: String,
  /// The owner's choice to take it.
  pub take_it: String,
  /// Why taking the work as it stands is the question's recommendation.
  pub take_it_why: String,
  /// The review opened.
  pub opened: String,
  /// The review opened on a job resumed from an earlier one.
  pub resumed: String,
  /// The plan taken from another item's finished investigation: `{item}`, `{job}`, `{said}` and `{report}`.
  pub planned_finding: String,
  /// The review opened on such a plan: `{stage}` and `{plan}`.
  pub opened_on_plan: String,
  /// What the first send of a job of several stages is told.
  pub first_stage: String,
  /// What every send of a job of one stage is told.
  pub one_stage: String,
  /// A stage handed over.
  pub next_stage: String,
  /// What a part's send is told in place of `next_stage`: `{index}`, `{count}` and `{part}`.
  pub next_part: String,
  /// What a part's send is told last, after the ask to run on: `{part}`, the part it was handed.
  pub part_done_ask: String,
  /// A stage that goes on from where an earlier job left off.
  pub resumed_stage: String,
  /// The send asking for the close, once the examination reached it: `{permitted}` each repository and the commit
  /// the review permitted, joined by a semicolon.
  pub close_ask: String,
  /// What the close's send carries behind `close_ask` of the notes written while the job was verified: `{notes}`,
  /// each as `close_note` gives it, a paragraph each, the first one's blank line with it.
  pub close_notes: String,
  /// One such note: `{actor}` and `{note}`.
  pub close_note: String,
  /// What the send of a stage that is not examined is told: that the step runs on once the send said, with `bmo
  /// job done`, that it is done whole.
  pub run_on_ask: String,
  /// The heading of what was found where a stage that was to run on could not.
  pub run_on_heading: String,
  /// Its send did not say that the step is done.
  pub run_on_unsaid: String,
  /// The report of a `tool` node whose tool failed or was refused: `{tool}` and `{why}`.
  pub tool_failed: String,
  /// Its send said that the step is done, and a checkout moved after it.
  pub run_on_moved: String,
  /// A checkout holds files no commit took: `{checkout}` and `{files}`.
  pub run_on_uncommitted: String,
  /// A checkout that stands could not be read for files no commit took: `{checkout}` and `{why}`.
  pub run_on_unreadable: String,
  /// The stage's task, or its plan, could not be read.
  pub run_on_unread: String,
  /// The work order has finished, so no stage stands behind this one.
  pub run_on_finished: String,
  /// The next stage works on the live system, which the review holds.
  pub run_on_live: String,
  /// No places stood to carry the next stage's send on.
  pub run_on_unplaced: String,
  /// The investigation's report holds no body of its steps to hand on.
  pub run_on_no_plan: String,
  /// What the send of a stage the verifier rules on is told: how it says the result passes, and what it does
  /// where it fails (docs/job-review.md, 「Stages」).
  pub verifier_ask: String,
  /// What stands where the plan goes when the investigation's report did not reach the send.
  pub plan_missing: String,
  /// What closes every question and rework the investigation is sent (docs/job-review.md, 「Parts」).
  pub plan_again: String,
  /// Why a pass over a plan with no steps sends the work back.
  pub plan_sent_back: String,
  /// The `{why}` of the blocked question once the work was sent back its most and the plan still has no steps.
  pub plan_unsettled: String,
  /// The pattern a line of a plan's text is matched by where it opens with a step's number.
  pub plan_step_line: String,
  /// The plan followed by a later, shorter text holding steps: `{plan}` and `{later}`.
  pub plan_amended: String,
  /// The share of the plan's length at which a later text holding steps replaces it.
  pub plan_whole_share: f64,
  /// The work sent back to the implementation on the verifier's failed verdict: `{words}`.
  pub verifier_rejection: String,
  /// The question put to the supervisor where a send said its work is blocked on what only the supervisor can
  /// settle: `{why}`, `{words}`, the job's report, and `{job}`.
  pub blocked_question: String,
  /// The `{why}` of that question where the review holds back a close it already handed over, with no work
  /// since: `{permitted}`.
  pub close_repeated: String,
  /// The `{why}` of that question where a report sent back for the word came again with nothing moved.
  pub stood_still: String,
  /// The choice of that question that has the job go on as the answer says.
  pub blocked_go_on: String,
  /// How long a blocked job's question stands before its supervisor is told of it again.
  pub blocked_retell_seconds: i64,
  /// What the supervisor is told then: `{item}`, `{job}`, `{question}` and `{minutes}`.
  pub blocked_waiting: String,
  /// What a job blocked so is sent once answered: `{words}`, the answer.
  pub blocked_answered: String,
  /// A question of the review.
  pub question_ask: String,
  /// The product's own sentences the examiner would have put in word for word.
  pub correction_ask: String,
  /// The work sent back.
  pub rejection_ask: String,
  /// The work sent back by agency where a pass would carry it past its last stage over files no commit took:
  /// `{found}`, a line for each checkout naming its files.
  pub uncommitted_ask: String,
  /// A send's prompt where the job's session could not be resumed.
  pub carried: String,
  /// The commits of the work so far, for a send without the session that made them: `{checkouts}`.
  pub carried_commits: String,
  /// One repository of those commits: `{repository}`, `{branch}` and `{commits}`, a line each.
  pub carried_checkout: String,
  /// The pipeline every job runs in (docs/job-review.md, 「Stages」).
  pub pipeline: Pipeline,
  /// Whether a job's report is examined by its orderer; where not, agency asks the worker itself whether anything
  /// is left and passes the work once the worker says nothing is.
  pub orderer_examines: bool,
  /// What agency asks the worker about its report, or sends its answer back with, where the orderer examines
  /// nothing and the send did not say that the work is done.
  pub self_question: String,
  /// What the send of an examined stage, and the close's, is told: that it says with `bmo job done` that nothing of
  /// its work is left.
  pub done_ask: String,
  /// What the close's send is told after its words: that it says with `bmo job done` that the close merged, naming
  /// no check, since those owed once it is live were named as the work ended.
  pub close_done_ask: String,
  /// What a review line says of words whose send said that the work is done and named checks owed once it is live:
  /// `{checks}`, joined by a semicolon.
  pub self_handed_live: String,
  /// The checks owed once the change is live, written under the final report in the job's record: `{checks}`, a
  /// line each.
  pub live_checks_told: String,
  /// The paid calls made on the job's permits, written under its report in the job's record: `{permits}`, a
  /// line each.
  pub paid_calls_told: String,
  /// One permit's line there: `{permit}`, `{model}`, `{key_file}`, `{used}`, `{calls}`, `{spent}`, `{limit}`
  /// and `{unknown}`.
  pub stage_times_told: String,
  pub stage_time_one: String,
  pub stage_time_target: String,
  pub stage_time_why: String,
  pub stage_time_causes: [String; 5],
  pub stage_time_close: String,
  pub paid_call_one: String,
  /// What that line says of a permit's money bound: `{usd}`.
  pub paid_call_limit: String,
  /// What that line says of calls with no known cost: `{calls}`.
  pub paid_call_unknown: String,
  /// How many checks owed once the change is live one word that the work is done may name.
  pub live_checks_most: usize,
  /// How many characters one such check may hold.
  pub live_check_chars: usize,
  /// How many result files one word that the work is done may name.
  pub results_most: usize,
  /// How many parts one investigation may name.
  pub parts_most: usize,
  /// The share of the window less the answer ceiling a session may hold when a part's first send goes on in it.
  pub part_room_share: f64,
  /// The most seats one job holds at once for branches that run side by side.
  pub branch_seats_most: usize,
  /// How many characters one part's words may hold.
  pub part_chars: usize,
  /// What the investigation is told of naming the parts its work divides into, `{parts_most}` of them, and the
  /// files its steps change.
  pub part_ask: String,
  /// The step of one part's implementation: `{index}`, `{count}` and `{part}`.
  pub part_work: String,
  /// The record entry written where the investigation divided the work: `{count}` and `{parts}`.
  pub parts_planned: String,
  /// One line of that entry: `{part}`.
  pub parts_planned_line: String,
  /// What a word that names one part only says: the work still runs as one line, `{part}` its words.
  pub part_alone: String,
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
}

impl JobReview {
  /// Whether this policy holds the check named. A job's record keeps the check its report stood on, and a job
  /// under review outlives the policy that check was read from.
  pub fn holds(&self, name: &str) -> bool {
    self.check.name == name
  }
}

crate::part!(pub JOB_REVIEW: JobReview = "job-review.toml");
