//! A job's review (docs/job-review.md): every answered turn of a job is a report its orderer examines, one check
//! at a time, before the job goes on to its next stage or ends; every move written onto the item's review in the
//! job service.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use axum::http::{Method, StatusCode};
use axum::response::Response;
use bmo_agency_client::{JobReviewAsk, JobReviewed, JobState, Mended, ReviewPosition};
use policy::fill_marks;
use policy::job_review::JOB_REVIEW;
use sea_orm::DatabaseConnection;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use store::{all, one, run};

use crate::watches::{closes, deploy_flush};

use crate::control::item_plans;
use crate::control::work::{SPENT_ADDED, carry_review_turn, job, publish, written_end};
use crate::control::{Call, Refused, Route, answer};
use crate::job_notices::instruction;
use crate::outbox::{self, Keep, Notice, Receiver};
use crate::places::Ground;
use crate::queue::holds::JOB_HOLDER;
use crate::queue::orderer::JobService;
use crate::road::Road;
use crate::run_ledger::Spent;

/// The kinds of turn a review runs: the work of a stage or a rework, a question, the close, and the final report.
const WORK: &str = "work";

/// The turn the review asks for once its examination reached the close: the job runs its own close, and the
/// permission the review wrote for the commit it passed is what lets it merge
/// (docs/job-review.md, 「The close's turn」).
const CLOSE: &str = "close";

/// What a review under way waits on before its next turn goes out: the close turn whose permission is yet to be
/// written or handed over, or the stage that works on the live system whose item is yet to go live.
const WAIT_CLOSE: &str = "close";
const WAIT_LIVE: &str = "live";
const QUESTION: &str = "question";
const FINAL: &str = "final";

/// The stage of the item's work order a job's next turn works, as its row stands (docs/run-records.md, 「The
/// run ledger」): the stage under way, which every turn the review asks for keeps, the rework, the answer to a
/// question, the correction's work and the close's turn among them; the final report's turn stands past every
/// stage and works the plan's last one, or its one where the item holds no plan of steps. None where the row
/// stands at no stage and no final report, which no turn going out does.
pub async fn stage_worked(db: &DatabaseConnection, id: i64) -> Option<i64> {
  let Ok(Some(row)) = one(
    db,
    r#"SELECT "review_stage" AS "stage", "review_turn" AS "turn", "review_stages" AS "stages"
         FROM "jobs" WHERE "id" = $1"#,
    vec![id.into()],
  )
  .await
  else {
    return None;
  };

  match row.try_get::<Option<i64>>("", "stage").ok().flatten() {
    Some(stage) => Some(stage),
    None if row.try_get::<Option<String>>("", "turn").ok().flatten().as_deref() == Some(FINAL) => {
      let stages: Vec<String> = row
        .try_get::<Option<String>>("", "stages")
        .ok()
        .flatten()
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default();

      Some(i64::try_from(stages.len()).unwrap_or_default().max(1))
    }
    None => None,
  }
}

/// The session a job's last turn answered on, the road it stands on, the effort it answered at and the key of
/// the command it went out under, where its line read one.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Resumed {
  pub provider: String,
  /// The account the session was opened on, where its provider holds logins.
  #[serde(default)]
  pub account: Option<String>,
  pub model: String,
  pub session: String,
  #[serde(default)]
  pub effort: Option<String>,
  #[serde(default)]
  pub prefix: Option<String>,
}

impl Resumed {
  /// Whether a turn going out on `taken` at `effort` can continue it: the same provider and model, and the same
  /// effort where both name one. A moved prefix is told by the turn's own line, which puts the turn back.
  pub fn on(&self, taken: &Road, effort: Option<&str>) -> bool {
    let same_effort = match (self.effort.as_deref(), effort) {
      (Some(held), Some(asked)) => held == asked,
      _ => true,
    };

    self.provider == taken.provider && self.model == taken.model && same_effort
  }
}

/// A turn the review asks for: its words, and the session it continues.
pub struct Turn {
  pub words: String,
  pub resume: Option<Resumed>,
}

/// Where a job's review stands, as its row keeps it.
#[derive(Clone, Debug, Default)]
struct Standing {
  item: i64,
  worker: String,
  state: String,
  stages: Vec<String>,
  stage: Option<i64>,
  round: i64,
  check: Option<String>,
  rejections: i64,
  question: Option<i64>,
  parked: bool,
  words: Option<String>,
  session: Option<Resumed>,
  turn: Option<String>,
  waits: Option<String>,
  assignment: i64,
  /// What was found where a stage that was to run on came short, told with the check its report owes.
  found: Vec<String>,
}

const STANDING: &str = r#"SELECT "item_id", "worker_name", "state", "review_stages", "review_stage", "review_round",
  "review_check", "rejections", "review_question", "review_parked", "review_words", "review_session",
  "review_turn", "review_waits", "assignment_id" FROM "jobs" WHERE "id" = $1"#;

async fn standing(db: &DatabaseConnection, id: i64) -> Result<Standing, Refused> {
  let Some(row) = one(db, STANDING, vec![id.into()]).await? else {
    return Err(Refused::new(StatusCode::NOT_FOUND, format!("no job {id} stands")).with_code("no-job"));
  };
  let text = |column: &str| row.try_get::<Option<String>>("", column).ok().flatten();

  Ok(Standing {
    item: row.try_get("", "item_id")?,
    worker: row.try_get("", "worker_name")?,
    state: row.try_get("", "state")?,
    stages: text("review_stages")
      .and_then(|text| serde_json::from_str(&text).ok())
      .unwrap_or_default(),
    stage: row.try_get("", "review_stage")?,
    round: row.try_get("", "review_round")?,
    check: text("review_check"),
    rejections: row.try_get("", "rejections")?,
    question: row.try_get("", "review_question")?,
    parked: row.try_get("", "review_parked")?,
    words: text("review_words"),
    session: text("review_session").and_then(|text| serde_json::from_str(&text).ok()),
    turn: text("review_turn"),
    waits: text("review_waits"),
    assignment: row.try_get::<Option<i64>>("", "assignment_id")?.unwrap_or_default(),
    found: Vec::new(),
  })
}

/// Where a job's review stands, as every read of the job answers it (docs/api.md, 「assignments and jobs」).
pub fn value(row: &sea_orm::QueryResult) -> Result<Value, sea_orm::DbErr> {
  let stages: Vec<String> = row
    .try_get::<Option<String>>("", "review_stages")?
    .and_then(|text| serde_json::from_str(&text).ok())
    .unwrap_or_default();

  Ok(json!({
    "stages": stages,
    "stage": row.try_get::<Option<i64>>("", "review_stage")?,
    "round": row.try_get::<i64>("", "review_round")?,
    "check": row.try_get::<Option<String>>("", "review_check")?,
    "rejections": row.try_get::<i64>("", "rejections")?,
    "question": row.try_get::<Option<i64>>("", "review_question")?,
    "parked": row.try_get::<bool>("", "review_parked")?,
    "waits": row.try_get::<Option<String>>("", "review_waits")?,
  }))
}

/// The columns `value` reads, for a job's read to name.
pub const COLUMNS: &str = r#""review_stages", "review_stage", "review_round", "review_check", "rejections",
  "review_question", "review_parked", "review_waits""#;

// The reference every entry of a job's review is written under.
fn reference(id: i64) -> String {
  format!("job:{id}")
}

// Where the work stands in the plan, as the head of every word agency hands out names it.
fn stands(stage: Option<i64>, stages: &[String]) -> String {
  match (stages.len(), stage) {
    (0 | 1, _) => JOB_REVIEW.stage_one.clone(),
    (count, Some(stage)) => fill_marks(
      &JOB_REVIEW.stage_of,
      &[
        ("stage", &stage.to_string()),
        ("stages", &count.to_string()),
        (
          "step",
          usize::try_from(stage - 1)
            .ok()
            .and_then(|at| stages.get(at))
            .map(String::as_str)
            .unwrap_or_default(),
        ),
      ],
    ),
    (_, None) => JOB_REVIEW.stage_final.clone(),
  }
}

/// The head every word agency hands to a worker, an orderer or the owner opens with, made here and nowhere else:
/// the item's number and what its work is to reach, and where the work stands in the plan (docs/job-review.md,
/// 「The head every word opens with」). The goal is said on the head's one line as it stands, and an item raised
/// before a goal was a field is said with the one text it was written with. Where neither can be read the head
/// names the number alone.
pub async fn head(
  vars: &BTreeMap<String, String>,
  item: i64,
  stage: Option<i64>,
  stages: &[String],
) -> String {
  let stands = stands(stage, stages);

  match item_goal(vars, item).await {
    Some(goal) => fill_marks(
      &JOB_REVIEW.turn_head,
      &[
        ("item", &item.to_string()),
        ("goal", &crate::item_words::one_line(&goal)),
        ("stage", stands.as_str()),
      ],
    ),
    None => fill_marks(
      &JOB_REVIEW.turn_head_untitled,
      &[("item", &item.to_string()), ("stage", stands.as_str())],
    ),
  }
}

/// The head of the words handed to a job already working, read from its own row: what a note carried to it opens
/// with, where only its id and item are at hand.
pub async fn head_of_job(
  vars: &BTreeMap<String, String>,
  db: &DatabaseConnection,
  job: i64,
  item: i64,
) -> String {
  let standing = standing(db, job).await.unwrap_or_default();

  head(vars, item.max(standing.item), standing.stage, &standing.stages).await
}

// The head above the words that go out with it.
fn under(head: String, words: String) -> String {
  format!("{head}\n\n{words}")
}

// What the item says its work is to reach, read from its record: its goal, or the one text of an item raised
// before a goal was a field. Nothing where the record cannot be read, or says nothing at all.
async fn item_goal(vars: &BTreeMap<String, String>, item: i64) -> Option<String> {
  let service = service_of(vars)?;
  let body = call(&service, reqwest::Method::GET, &format!("/items/{item}"), None).await.ok()?;
  let goal = crate::item_words::goal(&body);

  (!goal.is_empty()).then(|| goal.to_owned())
}

fn step_of(standing: &Standing, stage: i64) -> &str {
  usize::try_from(stage - 1)
    .ok()
    .and_then(|at| standing.stages.get(at))
    .map_or("", String::as_str)
}

fn plan_of(stages: &[String]) -> String {
  stages
    .iter()
    .enumerate()
    .map(|(at, step)| format!("{}. {step}", at + 1))
    .collect::<Vec<_>>()
    .join("\n")
}

// The job service a review writes to, where the deployment names one.
fn service_of(vars: &BTreeMap<String, String>) -> Option<JobService> {
  JobService::of(vars)
}

pub(crate) async fn call(
  service: &JobService,
  method: reqwest::Method,
  path: &str,
  body: Option<&Value>,
) -> Result<Value, String> {
  let mut request = crate::transport_road::client(&service.url)
    .request(method, format!("{}{path}", service.url))
    .bearer_auth(&service.token);

  if let Some(body) = body {
    request = request.json(body);
  }

  let answer = request.send().await.map_err(|why| why.to_string())?;
  let status = answer.status();

  if status == reqwest::StatusCode::NOT_FOUND {
    return Ok(Value::Null);
  }

  if !status.is_success() {
    let said = answer.text().await.unwrap_or_default();

    return Err(format!("the job service answered {} to {path}: {said}", status.as_u16()));
  }

  Ok(answer.json().await.unwrap_or(Value::Null))
}

// One entry of the item's review, written as the move is made; one that could not be written is said and
// stops nothing.
async fn entry(
  vars: &BTreeMap<String, String>,
  id: i64,
  standing: &Standing,
  kind: &str,
  body: &str,
  actor: &str,
  labels: Value,
) {
  entry_at(vars, id, standing, standing.stage, kind, body, actor, labels).await;
}

/// One entry of the item's review written under one stage rather than the stage the review stands in: the step a
/// rejection names, which need not be the step under way.
#[allow(clippy::too_many_arguments)]
async fn entry_at(
  vars: &BTreeMap<String, String>,
  id: i64,
  standing: &Standing,
  stage: Option<i64>,
  kind: &str,
  body: &str,
  actor: &str,
  labels: Value,
) {
  let Some(service) = service_of(vars) else {
    return;
  };
  let body = json!({
    "kind": kind,
    "body": if body.trim().is_empty() { "-" } else { body },
    "actorName": actor,
    "ref": reference(id),
    "stage": stage,
    "round": standing.round.max(1),
    "labels": labels,
  });

  if let Err(why) = call(
    &service,
    reqwest::Method::POST,
    &format!("/items/{}/reviews", standing.item),
    Some(&body),
  )
  .await
  {
    eprintln!("job {id}: its review's {kind} was not written onto item #{}: {why}", standing.item);
  }
}

// The work order's task of a stage moved to `state`, where the item's work order holds one.
async fn task_moved(vars: &BTreeMap<String, String>, item: i64, stage: i64, state: &str) {
  let Some(service) = service_of(vars) else {
    return;
  };
  let path = format!("/items/{item}/work-order/tasks");
  let tasks = match call(&service, reqwest::Method::GET, &path, None).await {
    Ok(tasks) => tasks,
    Err(why) => {
      eprintln!("item #{item}: its work order's tasks were not read: {why}");
      return;
    }
  };
  let Some(task) = tasks["items"]
    .as_array()
    .into_iter()
    .flatten()
    .find(|task| task["stage"].as_i64() == Some(stage))
    .and_then(|task| task["id"].as_i64())
  else {
    return;
  };

  if let Err(why) = call(
    &service,
    reqwest::Method::PATCH,
    &format!("{path}/{task}"),
    Some(&json!({ "state": state })),
  )
  .await
  {
    eprintln!("item #{item}: the task of stage {stage} was not moved to {state}: {why}");
  }
}

/// The mark a stage that is not examined is asked to end its turn with, alone on its last line, where its step
/// is done whole (docs/job-review.md, 「A stage that is not examined runs on」).
pub const RUNS_ON: &str = "<<RUN ON>>";

/// What a stage's task says of the work it stands for: the one repository its work changes, or none, and whether
/// its work is examined as it ends (the job service's `docs/api.md`, 「Work orders and tasks」).
struct Worked {
  repository: Option<String>,
  examined: bool,
}

// The task of one stage, as the item's work order holds it: none where the service holds no caller, cannot be
// read, or answers no task for the stage.
async fn worked(vars: &BTreeMap<String, String>, item: i64, stage: i64) -> Option<Worked> {
  let service = service_of(vars)?;
  let tasks = call(&service, reqwest::Method::GET, &format!("/items/{item}/work-order/tasks"), None)
    .await
    .ok()?;

  tasks["items"]
    .as_array()?
    .iter()
    .find(|task| task["stage"].as_i64() == Some(stage))
    .map(|task| Worked {
      repository: task["repository"].as_str().map(str::to_owned),
      examined: task["examined"].as_bool().unwrap_or(true),
    })
}

/// Whether the turn of a stage is asked for the mark of a step whose work is not examined.
pub async fn asks_mark(vars: &BTreeMap<String, String>, item: i64, stage: i64) -> bool {
  worked(vars, item, stage).await.is_some_and(|step| !step.examined)
}

// The words a stage is handed with, asked for the mark where that stage's step is not examined.
async fn asked_on(vars: &BTreeMap<String, String>, item: i64, stage: i64, words: String) -> String {
  if asks_mark(vars, item, stage).await {
    return format!("{words}{}", JOB_REVIEW.run_on_ask);
  }

  words
}

/// Where a turn ended on the mark of a stage that runs on: its last line holding nothing else.
fn marked(words: &str) -> bool {
  words
    .lines()
    .rev()
    .find(|line| !line.trim().is_empty())
    .is_some_and(|last| last.trim() == RUNS_ON)
}

/// What the end of a stage's turn came to where the stage may be one that is not examined
/// (docs/job-review.md, 「A stage that is not examined runs on」).
enum Ran {
  /// The stage is examined, or the job runs no plan of steps: its report is examined as any other.
  Examined,
  /// The step is done whole: stage `next` of the plan `stages` goes out at once, in the same session.
  On { next: i64, stages: Vec<String> },
  /// The work is not whole, or the way on is not agency's to take: what was found, told with the report.
  Short(Vec<String>),
}

// The judgement a report is made on before it is owed an examination: what the stage's task says it examines,
// whether the turn ended on the mark, what the job's checkouts hold, and the plan as it stands now. A stage whose
// task cannot be read is examined, as is one whose next stage the plan does not leave for agency to hand over.
async fn runs_on(ground: &Ground, id: i64, standing: &Standing, words: &str, carries: bool) -> Ran {
  let Some(stage) = standing.stage else {
    return Ran::Examined;
  };

  // A job running no plan of steps has one stage examined whole: no step stands behind it to run on.
  if standing.stages.is_empty() {
    return Ran::Examined;
  }

  let Some(step) = worked(ground.vars(), standing.item, stage).await else {
    return Ran::Short(vec![JOB_REVIEW.run_on_unread.clone()]);
  };

  if step.examined {
    return Ran::Examined;
  }

  let mut found = Vec::new();

  if !marked(words) {
    found.push(JOB_REVIEW.run_on_unmarked.clone());
  }

  found.extend(open_work(ground, id, standing, step.repository.as_deref()).await);

  // The plan is read as it stands now, as a pass reads it: what runs on hands over the plan's next step, and the
  // plan's own marks decide whether that step is agency's to hand at all.
  let plan = match service_of(ground.vars()) {
    Some(service) => match work_order(ground, &service, id, standing.item, Asking::Passing).await {
      Read::Plan(plan) => plan,
      Read::Unread(_) => {
        found.push(JOB_REVIEW.run_on_unread.clone());

        return Ran::Short(found);
      }
      Read::CalledOff => return Ran::Examined,
    },
    None => {
      found.push(JOB_REVIEW.run_on_unread.clone());

      return Ran::Short(found);
    }
  };
  let stages = i64::try_from(plan.steps.len()).unwrap_or(1);

  if plan.finished || stage >= stages {
    found.push(JOB_REVIEW.run_on_finished.clone());
  } else if plan.live == Some(stage + 1) {
    found.push(JOB_REVIEW.run_on_live.clone());
  } else if !carries {
    found.push(JOB_REVIEW.run_on_unplaced.clone());
  }

  if !found.is_empty() {
    return Ran::Short(found);
  }

  Ran::On {
    next: stage + 1,
    stages: plan.steps,
  }
}

// What the job's checkouts hold that the step does not: files no commit took, and commits standing in a repository
// other than the one the step changes. Where the step names no repository, the checkout the job was launched on is
// the only one its work may stand in. A git reading that cannot be made says nothing of its own.
async fn open_work(ground: &Ground, id: i64, standing: &Standing, named: Option<&str>) -> Vec<String> {
  use crate::watches::deploy_flush::Deployments as _;

  let held = held_checkouts(&ground.db, id, standing.assignment).await;
  let own = held.first().map(|(repository, _)| repository.clone());
  let mut found = Vec::new();

  for (repository, checkout) in held {
    if let Ok(files) = open_files(&checkout).await
      && !files.is_empty()
    {
      found.push(fill_marks(
        &JOB_REVIEW.run_on_uncommitted,
        &[("checkout", &repository), ("files", &files.join(", "))],
      ));
    }

    let stands_here = Some(repository.as_str()) == named
      || (named.is_none() && Some(repository.as_str()) == own.as_deref());

    if stands_here {
      continue;
    }

    let Ok(head) = read_head(&checkout).await else { continue };
    let Ok(main) = deploy_flush::Testbed.main_commit(&checkout).await else { continue };

    if crate::watches::machine_turn::held_by(&checkout, &head, &main).await == Some(true) {
      continue;
    }

    found.push(fill_marks(
      &JOB_REVIEW.run_on_foreign,
      &[
        ("checkout", &repository),
        ("repository", named.unwrap_or("the repository the job was launched on")),
        ("commit", &head.chars().take(8).collect::<String>()),
      ],
    ));
  }

  found
}

/// The files a checkout holds outside any commit, by the path each stands at.
async fn open_files(checkout: &std::path::Path) -> Result<Vec<String>, String> {
  let output = tokio::process::Command::new("git")
    .args(["status", "--porcelain", "-z"])
    .current_dir(checkout)
    .stdin(std::process::Stdio::null())
    .output()
    .await
    .map_err(|why| format!("git did not run: {why}"))?;

  if !output.status.success() {
    return Err(String::from_utf8_lossy(&output.stderr).trim().to_owned());
  }

  // Each record is `XY <path>` ended by a null, so a name is told whole; a moved or copied file names where it
  // came from in the record that follows its own, which is no file of its own.
  let said = String::from_utf8_lossy(&output.stdout);
  let mut records = said.split('\0').filter(|record| !record.is_empty());
  let mut files = Vec::new();

  while let Some(record) = records.next() {
    files.push(record.get(3..).unwrap_or(record).to_owned());

    if matches!(record.chars().next(), Some('R') | Some('C')) {
      records.next();
    }
  }

  Ok(files)
}

/// The next stage of a job that ran on, kept on its row and handed to the caller that stands the places to carry
/// it: the words of its turn and the session its last turn worked in.
pub struct Handover {
  /// The words the next stage's turn goes out with.
  pub words: String,
  /// The session the job's last turn worked in, where its row keeps one.
  pub session: Option<Resumed>,
}

/// Where the writing that runs a stage on came to.
enum RanOut {
  /// The row moved: the next stage is handed to the caller that stands the places to carry its turn.
  Handed(Handover),
  /// The job no longer stood `starting` or `running`: nothing was written, nothing is told and no task moved.
  Stopped,
  /// The store would not take the writing: the report goes on to its examination, as an examined stage's would.
  Unwritten,
}

// The report of a stage that ran on written with the next stage handed over, in one writing: the row stands at the
// next stage, its turn kept with its words and the report and spend of the turn that ended, so a restart between
// this writing and the turn going out leaves a job the pass over uncarried turns carries, and no report is heard
// twice and no orderer told twice (docs/job-review.md, 「A stage that is not examined runs on」).
async fn ran_out(
  ground: &Ground,
  id: i64,
  standing: &Standing,
  words: &str,
  spent: Option<Spent>,
  next: i64,
  stages: &[String],
) -> RanOut {
  let moved = Standing {
    stage: Some(next),
    stages: stages.to_vec(),
    round: 1,
    waits: None,
    check: None,
    ..standing.clone()
  };
  let handed = fill_marks(&JOB_REVIEW.next_stage, &[("step", step_of(&moved, next))]);
  let turned = asked_on(ground.vars(), standing.item, next, handed).await;
  let turned = under(head(ground.vars(), standing.item, Some(next), stages).await, turned);

  let written = run(
    &ground.db,
    &format!(
      r#"UPDATE "jobs" SET "review_stages" = $1, "review_stage" = $2, "review_round" = 1, "review_waits" = NULL,
           "review_turn" = 'work', "review_check" = NULL, "review_words" = NULL, "review_told" = NULL,
           "turn_words" = $3, "report" = $5, "state" = 'running', {SPENT_ADDED}
         WHERE "id" = $6 AND "state" IN ('starting', 'running')"#
    ),
    vec![
      serde_json::to_string(stages).unwrap_or_default().into(),
      next.into(),
      turned.clone().into(),
      spent.as_ref().map_or(0, Spent::total).into(),
      words.to_owned().into(),
      id.into(),
      spent.and_then(|spent| spent.input_tokens).into(),
      spent.and_then(|spent| spent.output_tokens).into(),
      spent.and_then(|spent| spent.cache_read_tokens).into(),
      spent.and_then(|spent| spent.cache_write_tokens).into(),
    ],
  )
  .await;

  match written {
    Err(why) => {
      eprintln!("job {id}: its report ran on no further: {}", why.detail);

      return RanOut::Unwritten;
    }
    // No row changed: the job was stopped while its turn's end was being heard, so it is handed no next stage,
    // its tasks stand where they stood, and nobody is told of a run-on that did not happen.
    Ok(0) => return RanOut::Stopped,
    Ok(_) => {}
  }

  crate::control::work::add_job_cost(&ground.db, id, spent, None).await;
  entry(
    ground.vars(),
    id,
    standing,
    "report",
    words,
    &standing.worker,
    ran_on_labels(&ground.db, id, standing).await,
  )
  .await;

  if standing.stages.len() > 1 {
    task_moved(ground.vars(), standing.item, standing.stage.unwrap_or_default(), "done").await;
    task_moved(ground.vars(), standing.item, next, "current").await;
  }

  println!("job {id}: stage {} ran on to stage {next}", standing.stage.unwrap_or_default());

  RanOut::Handed(Handover {
    words: turned,
    session: moved.session,
  })
}

// The words a check is told with: the report, and what was found where a stage that was to run on could not.
fn told_with(words: &str, found: &[String]) -> String {
  if found.is_empty() {
    return words.to_owned();
  }

  format!("{words}{}{}", JOB_REVIEW.run_on_heading, found.join("\n"))
}

/// The turn a stage that ran on handed over, carried on in the task that heard the report it answers, so a chain
/// of stages that run on goes out turn after turn in one carrying task. Carrying a turn ends in hearing its
/// report, which is where the next stage of such a chain is handed over: the road back is walked through a box,
/// which is what keeps each task's own size finite
/// (docs/job-review.md, 「A stage that is not examined runs on」).
pub fn carried_on<S: agent_session::Sessions + Send + Sync + 'static>(
  ground: Arc<Ground>,
  sessions: Arc<S>,
  id: i64,
  handed: Handover,
) -> std::pin::Pin<Box<dyn std::future::Future<Output = ()> + Send>> {
  let turn = Turn {
    words: handed.words,
    resume: handed.session,
  };

  Box::pin(async move {
    crate::control::work::carry_review_turn(ground, Some(sessions), id, turn).await;
  })
}

/// The review opened as a job is launched: its stages read from the item's work order and kept on the job, the
/// first stage's task made current, the `opened` entry written, and the words the first prompt closes with. A
/// review already opened, by the launch of a process before this one, is opened no second time: the words are
/// those of the stages it kept. None where the job was stopped while its work order could not be read.
pub async fn opened(ground: &Ground, id: i64) -> Option<String> {
  let Ok(standing) = standing(&ground.db, id).await else {
    return Some(JOB_REVIEW.one_stage.clone());
  };

  if standing.stage.is_some() || standing.turn.is_some() {
    let ask = match standing.stage {
      Some(stage) => asks_mark(ground.vars(), standing.item, stage).await,
      None => false,
    };

    return Some(opening(ground.vars(), &standing, ask).await);
  }

  let stages = match service_of(ground.vars()) {
    Some(service) => match work_order(ground, &service, id, standing.item, Asking::Opening).await {
      Read::Plan(plan) => plan.steps,
      Read::Unread(_) | Read::CalledOff => return None,
    },
    None => vec![],
  };

  // A job launched again over an item whose earlier stages already passed opens on the first stage not
  // passed, not on the first stage again (docs/job-review.md, 「Stages」).
  let seed = open_stage(ground.vars(), standing.item, i64::try_from(stages.len()).unwrap_or(1)).await;

  if let Err(why) = run(
    &ground.db,
    r#"UPDATE "jobs" SET "review_stages" = $1, "review_stage" = $4, "review_round" = 1, "review_turn" = $2
       WHERE "id" = $3"#,
    vec![
      serde_json::to_string(&stages).unwrap_or_default().into(),
      WORK.into(),
      id.into(),
      seed.into(),
    ],
  )
  .await
  {
    eprintln!("job {id}: where its review stands was not written: {}", why.detail);
  }

  let standing = Standing {
    stages: stages.clone(),
    stage: Some(seed),
    round: 1,
    ..standing
  };
  let shown = if stages.is_empty() {
    plan_of(std::slice::from_ref(&JOB_REVIEW.stage_one))
  } else {
    plan_of(&stages)
  };

  entry(
    ground.vars(),
    id,
    &standing,
    "opened",
    &fill_marks(&JOB_REVIEW.opened, &[("stages", &stages.len().max(1).to_string()), ("plan", &shown)]),
    &JOB_REVIEW.actor,
    json!({}),
  )
  .await;

  if stages.len() > 1 {
    task_moved(ground.vars(), standing.item, seed, "current").await;
  }

  let ask = asks_mark(ground.vars(), standing.item, seed).await;

  Some(opening(ground.vars(), &standing, ask).await)
}

// The words a job's first prompt closes with, from the stages its review keeps, asked for the mark of a step that
// is not examined only where that is the step its first turn works.
async fn opening(vars: &BTreeMap<String, String>, standing: &Standing, ask: bool) -> String {
  let stage = standing.stage.unwrap_or(1);
  let head = head(vars, standing.item, Some(stage), &standing.stages).await;

  if standing.stages.len() < 2 {
    return under(head, JOB_REVIEW.one_stage.clone());
  }

  let words = under(
    head,
    fill_marks(
      &JOB_REVIEW.first_stage,
      &[("plan", &plan_of(&standing.stages)), ("step", step_of(standing, stage))],
    ),
  );

  if ask {
    return format!("{words}{}", JOB_REVIEW.run_on_ask);
  }

  words
}

/// The variable a deployment names the first pause in milliseconds before a work order is asked again in, in
/// place of the policy's.
pub const WORK_ORDER_PAUSE: &str = "BMO_WORK_ORDER_PAUSE_MS";

/// The item's plan as its work order answers it, which is what a stage's pass is judged on: its steps in order,
/// whether steps are still to be written behind its last one, the stage that first works on the live system, and whether the order itself
/// has finished (docs/job-review.md, 「Stages」).
struct Plan {
  steps: Vec<String>,
  open: bool,
  live: Option<i64>,
  finished: bool,
}

/// How a plan is asked for where it cannot be read: while the review opens, however long it takes; as a stage
/// passes, up to the policy's number of asks, since a pass is made again rather than a plan that cannot be read
/// ending a job.
#[derive(Clone, Copy, PartialEq)]
enum Asking {
  Opening,
  Passing,
}

/// Where a plan's reading came to.
enum Read {
  /// The plan as the order stands.
  Plan(Plan),
  /// The asks ran out without a reading: the words are what the read came to.
  Unread(String),
  /// The job was stopped while it waited for the read.
  CalledOff,
}

// The item's plan, read from the job service (docs/job-review.md, 「Stages」): none of an item that holds no work
// order, and asked again after a pause that doubles from the policy's first to its longest, the job held with the
// wait meanwhile and let go of it once the plan reads.
async fn work_order(ground: &Ground, service: &JobService, id: i64, item: i64, asking: Asking) -> Read {
  let path = format!("/items/{item}/work-order");
  let first = ground
    .vars()
    .get(WORK_ORDER_PAUSE)
    .and_then(|ms| ms.trim().parse().ok())
    .unwrap_or(JOB_REVIEW.work_order_first_ms);
  let mut pause = std::time::Duration::from_millis(first);
  let longest = std::time::Duration::from_millis(JOB_REVIEW.work_order_longest_ms.max(first));
  let mut asked = 0;
  let mut held = false;

  loop {
    asked += 1;
    let order = match call(service, reqwest::Method::GET, &path, None).await {
      Ok(order) => order,
      Err(why) => {
        eprintln!("job {id}: its item's work order was not read, so it is asked again: {why}");

        if !held {
          let wait = fill_marks(&JOB_REVIEW.work_order_wait, &[("item", &item.to_string()), ("why", &why)]);

          crate::control::work::hold_job(
            ground,
            id,
            Some(crate::job_waits::Hold::bare(crate::job_waits::WORK_ORDER, wait)),
            true,
          )
          .await;
          held = true;
        }

        if crate::control::work::called_off(ground, id).await {
          crate::control::work::hold_job(ground, id, None, false).await;

          return Read::CalledOff;
        }

        // The pass asks a bounded number of times and then gives the reading up, the wait it took while asking
        // let go with it: the pass is made again rather than the job held on a service that stays quiet.
        if asking == Asking::Passing && asked >= JOB_REVIEW.work_order_pass_asks {
          crate::control::work::hold_job(ground, id, None, false).await;

          return Read::Unread(why);
        }

        tokio::time::sleep(pause).await;
        pause = (pause * 2).min(longest);

        continue;
      }
    };

    if held {
      crate::control::work::hold_job(ground, id, None, false).await;
    }

    return Read::Plan(plan_of_order(&order));
  }
}

// The plan a work order answers: its steps, its two marks and whether it has finished. Of an item holding no work
// order, a plan of no steps, not open, unmarked and unfinished.
fn plan_of_order(order: &Value) -> Plan {
  Plan {
    steps: steps_of(order),
    open: order["open"].as_bool().unwrap_or(false),
    live: order["liveStage"].as_i64(),
    finished: order["state"].as_str() == Some("done"),
  }
}

// The stage a review opens on: the lowest of the item's stages whose work order holds a task not yet done
// or skipped, so a job launched again over an item whose earlier stages already passed takes up the first
// of what stays instead of redoing what passed. The first stage where nothing reads or nothing is passed,
// which is where every first launch stands.
async fn open_stage(vars: &BTreeMap<String, String>, item: i64, stages: i64) -> i64 {
  let Some(service) = service_of(vars) else { return 1 };
  let Ok(tasks) =
    call(&service, reqwest::Method::GET, &format!("/items/{item}/work-order/tasks"), None).await
  else {
    return 1;
  };
  let Some(items) = tasks["items"].as_array() else { return 1 };
  let passed = |state: Option<&str>| matches!(state, Some("done") | Some("skipped"));

  for stage in 1..=stages.max(1) {
    let held: Vec<&Value> = items.iter().filter(|task| task["stage"].as_i64() == Some(stage)).collect();

    if held.is_empty() || held.iter().any(|task| !passed(task["state"].as_str())) {
      return stage;
    }
  }

  stages.max(1)
}

// The steps a work order holds, in order, each trimmed and none empty; none of a work order that is not there.
fn steps_of(order: &Value) -> Vec<String> {
  order["steps"]
    .as_array()
    .into_iter()
    .flatten()
    .filter_map(Value::as_str)
    .map(str::trim)
    .filter(|step| !step.is_empty())
    .map(str::to_owned)
    .collect()
}

/// The session a job's turn answered on, kept so the review's next turn continues it.
pub async fn session_left(db: &DatabaseConnection, id: i64, taken: &Road, end: &agent_session::TurnEnd) {
  let Some(session) = end.reply.as_ref().and_then(|reply| reply.session_id.clone()) else {
    return;
  };
  let resumed = Resumed {
    provider: taken.provider.clone(),
    account: end
      .reply
      .as_ref()
      .and_then(|reply| reply.account.clone())
      .or_else(|| taken.account.clone()),
    model: taken.model.clone(),
    session,
    effort: end.went_out.as_ref().and_then(|went| went.effort.clone()),
    prefix: end.prefix.clone(),
  };

  if let Err(why) = run(
    db,
    r#"UPDATE "jobs" SET "review_session" = $1 WHERE "id" = $2"#,
    vec![serde_json::to_string(&resumed).unwrap_or_default().into(), id.into()],
  )
  .await
  {
    eprintln!("job {id}: the session its turn answered on was not kept: {}", why.detail);
  }
}

/// The session the job's review holds to continue, as its row keeps it; none where it holds none or it cannot be
/// read.
async fn held_session(db: &DatabaseConnection, id: i64) -> Option<Resumed> {
  one(db, r#"SELECT "review_session" FROM "jobs" WHERE "id" = $1"#, vec![id.into()])
    .await
    .ok()
    .flatten()
    .and_then(|row| row.try_get::<Option<String>>("", "review_session").ok().flatten())
    .and_then(|text| serde_json::from_str::<Resumed>(&text).ok())
}

/// The session a job's turn picked up across agency's restart worked in, kept for the review's next turn exactly
/// as `session_left` keeps the one an end read here names (docs/sessions.md, 「A restart hands the session
/// over」; docs/job-review.md, 「The turns the review asks for」). `worked` is what the turn's own record says:
/// the session its program worked in, on the road and at the effort that program ran at. The account and the
/// command key of the session the row holds carry over, since no record of a program states either and the turn
/// went out on that road; where the row holds no session, `worked` answers the road whole. The name it gives
/// stands in the row in place of any earlier one, and every end of a picked-up turn keeps it, answered or failed,
/// so the next turn goes on in the conversation that turn carried.
pub async fn session_picked_up(db: &DatabaseConnection, id: i64, worked: &Resumed) {
  if worked.session.is_empty() {
    return;
  }

  let said = |read: &str, held: String| if read.is_empty() { held } else { read.to_owned() };
  let resumed = match held_session(db, id).await {
    Some(held) => Resumed {
      provider: said(&worked.provider, held.provider),
      account: worked.account.clone().or(held.account),
      model: said(&worked.model, held.model),
      session: worked.session.clone(),
      effort: worked.effort.clone().or(held.effort),
      prefix: worked.prefix.clone().or(held.prefix),
    },
    None => worked.clone(),
  };

  if let Err(why) = run(
    db,
    r#"UPDATE "jobs" SET "review_session" = $1 WHERE "id" = $2"#,
    vec![serde_json::to_string(&resumed).unwrap_or_default().into(), id.into()],
  )
  .await
  {
    eprintln!("job {id}: the session its picked-up turn worked in was not kept: {}", why.detail);
  }
}

/// A job whose turn's program did not outlive agency's restart made ready to go out again in a new program
/// (docs/sessions.md, 「A restart hands the session over」): the session it resumes is the one that program was
/// working in, `written`, on the road, account and prefix of the session its last answered turn left where it
/// holds one, which is the session the program resumed, else on `written`'s own; and the words of its turn carry
/// `ahead` before them, once however many restarts it is resumed across.The job, keeping a session to continue, is launched again as a turn its review asks for.
pub async fn keep_resumption(db: &DatabaseConnection, id: i64, written: &Resumed, ahead: &str) {
  let resumed = match held_session(db, id).await {
    Some(held) => Resumed {
      session: written.session.clone(),
      ..held
    },
    None => written.clone(),
  };

  if let Err(why) = run(
    db,
    r#"UPDATE "jobs" SET "review_session" = $1,
         "turn_words" = CASE WHEN starts_with("turn_words", $2) THEN "turn_words"
                             ELSE $2 || E'\n\n' || "turn_words" END
       WHERE "id" = $3 AND "turn_words" IS NOT NULL"#,
    vec![serde_json::to_string(&resumed).unwrap_or_default().into(), ahead.into(), id.into()],
  )
  .await
  {
    eprintln!("job {id}: the session its program left was not kept to resume: {}", why.detail);
  }
}

/// The prompt a turn of the review goes out with where the job's session cannot be continued: the job's own
/// prompt, its review so far read from the job service, and the turn's words.
pub async fn carried(ground: &Ground, member: &Value, prompt: &str, words: &str) -> String {
  let id = member["id"].as_i64().unwrap_or_default();
  let item = member["itemId"].as_i64().unwrap_or_default();
  let record = match service_of(ground.vars()) {
    Some(service) => call(
      &service,
      reqwest::Method::GET,
      &format!("/items/{item}/reviews?ref={}&limit=500", reference(id)),
      None,
    )
    .await
    .map(|page| {
      page["items"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|entry| {
          format!(
            "### {} (round {}, by {})\n\n{}",
            entry["kind"].as_str().unwrap_or_default(),
            entry["round"],
            entry["actorName"].as_str().unwrap_or_default(),
            entry["body"].as_str().unwrap_or_default()
          )
        })
        .collect::<Vec<_>>()
        .join("\n\n")
    })
    .unwrap_or_default(),
    None => String::new(),
  };

  format!(
    "{}\n\n{words}",
    fill_marks(&JOB_REVIEW.carried, &[("prompt", prompt), ("record", &record)])
  )
}

// The orderer of the job's item, as every notice of the job finds it.
async fn orderer_of(
  db: &DatabaseConnection,
  vars: &BTreeMap<String, String>,
  id: i64,
) -> Option<(Value, crate::queue::orderer::Orderer)> {
  let (member, _) = job(db, id).await.ok()?;
  let orderer = crate::job_end::orderer(vars, &member).await;

  Some((member, orderer))
}

/// The language a job's run writes its results for a person in, as the order to its orderer names it, read off
/// the road its last turn answered on (docs/job-review.md, 「The checks」): on a registration that names the
/// languages it writes, the goal's where it is one of them and English otherwise; on every other road, or where
/// the registry cannot be read, the goal's.
pub async fn result_language(db: &DatabaseConnection, road: Option<&Resumed>) -> String {
  let held = match road {
    Some(road) if road.provider == crate::control::registry::PROVIDER => {
      crate::control::registry::registration(db, &road.model).await.unwrap_or_else(|why| {
        eprintln!("the registration {} was not read for its languages: {}", road.model, why.error);

        None
      })
    }
    _ => None,
  };

  match held.filter(|held| !held.languages.is_empty()) {
    Some(held) => fill_marks(
      &JOB_REVIEW.result_language_listed,
      &[("model", &held.name), ("languages", &crate::text::listed(&held.languages))],
    ),
    None => JOB_REVIEW.result_language_goal.clone(),
  }
}

/// The prefix of the key a job's check is owed under, its item's number after it.
pub const CHECK_OWED: &str = "job-review:";

/// What the words a check is told with are: the report, the worker's answer to the orderer's question, or the
/// owner's word (docs/job-review.md, 「The checks」).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
enum Heard {
  Report,
  Answer,
  Ruling,
}

impl Heard {
  fn heading(self) -> &'static str {
    match self {
      Self::Report => &JOB_REVIEW.report_heading,
      Self::Answer => &JOB_REVIEW.answer_heading,
      Self::Ruling => &JOB_REVIEW.ruling_heading,
    }
  }
}

/// The words a due check is told with, kept on the job as the check comes due, so the sender owes the check where
/// a stop cut its row off (docs/job-review.md, 「The checks」).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct Told {
  heard: Heard,
  words: String,
  /// When the check came due, in epoch milliseconds.
  at: i64,
}

impl Told {
  fn now(heard: Heard, words: &str) -> String {
    let told = Self {
      heard,
      words: words.to_owned(),
      at: crate::now_ms(),
    };

    serde_json::to_string(&told).unwrap_or_default()
  }
}

/// One step of the bundle an examined report brings: what became of it, the report it ended on and the commits
/// standing in the repository its work changes (docs/job-review.md, 「A bundle and its one verdict」).
struct Bundled {
  stage: i64,
  ran_on: bool,
  report: String,
  /// The commits its own report added, each as the policy writes one.
  commits: Vec<String>,
  /// Where the commit the report before it stood at no longer stands in the branch, so what lies outside the main
  /// branch is told in its place.
  rebased: bool,
  /// Whether the repository its step names and the commit its report was written at were both read.
  known: bool,
}

// The report as its step ended it: the mark a turn that ran on closed with is no part of what the orderer
// reads of the work.
fn whole(report: &str) -> String {
  let lines: Vec<&str> = report.lines().collect();

  match lines.iter().rposition(|line| !line.trim().is_empty()) {
    Some(last) if lines[last].trim() == RUNS_ON => lines[..last].join("\n").trim_end().to_owned(),
    _ => report.to_owned(),
  }
}

/// The steps one examination covers.
struct Bundle {
  /// The step whose report stands under examination now, as the orderer is told it; none where only the bundle's
  /// numbers are asked for, which is what a `pass` writes on the record.
  under: Option<i64>,
  /// The plan's steps by their number, as the job runs them.
  titles: BTreeMap<usize, String>,
  steps: Vec<Bundled>,
  /// The steps the last verdict of this bundle sent back, empty where none did.
  sent: BTreeSet<i64>,
}

impl Bundle {
  /// What the verdict before the orderer settles: every step of the bundle, and every step sent back from behind
  /// it, which that same verdict covers (docs/job-review.md, 「A bundle and its one verdict」).
  fn settled(&self) -> Vec<i64> {
    let mut stages: Vec<i64> =
      self.steps.iter().map(|step| step.stage).chain(self.sent.iter().copied()).collect();

    stages.sort_unstable();
    stages.dedup();
    stages
  }

  // The bundle as the orderer is shown it: each step by its number with its state and the commits its own report
  // added. One turn works the steps a rejection named, so its words are told once, named as the report of the steps
  // it worked; those steps stand without the words they were rejected for, and every step left alone keeps the
  // report it had, the step under examination among them. `now` is the report standing under examination, told
  // with what was found where a step that was to run on came short.
  fn body(&self, now: &str) -> String {
    let mut parts = vec![JOB_REVIEW.bundle_heading.clone()];
    let worked = fill_marks(
      &JOB_REVIEW.bundle_worked,
      &[(
        "steps",
        crate::text::listed(&self.sent.iter().map(|stage| stage.to_string()).collect::<Vec<_>>()).as_str(),
      )],
    );

    for step in &self.steps {
      let sent = self.sent.contains(&step.stage);
      let under = Some(step.stage) == self.under;
      let state = if under {
        &JOB_REVIEW.bundle_now
      } else if step.ran_on && !sent {
        &JOB_REVIEW.bundle_ran_on
      } else {
        &JOB_REVIEW.bundle_mended
      };

      let mut told = String::new();

      if !self.sent.is_empty() {
        if under {
          told = format!("{worked}\n\n{now}");
        } else if !sent {
          told = whole(&step.report);
        }
      } else if under {
        told = now.to_owned();
      } else {
        told = whole(&step.report);
      }

      let commits = if !step.known {
        String::new()
      } else if step.commits.is_empty() && !step.rebased {
        JOB_REVIEW.bundle_no_commits.clone()
      } else {
        let mut line =
          fill_marks(&JOB_REVIEW.bundle_commits, &[("commits", step.commits.join(", ").as_str())]);

        if step.rebased {
          line.push_str(&JOB_REVIEW.bundle_rebased);
        }

        line
      };

      let title = self.title(step.stage);
      let mut section = fill_marks(
        &JOB_REVIEW.bundle_step,
        &[("stage", &step.stage.to_string()), ("step", title.as_str()), ("state", state)],
      );

      for part in [told.as_str(), commits.as_str()] {
        if !part.is_empty() {
          section.push_str("\n\n");
          section.push_str(part);
        }
      }

      parts.push(section);
    }

    // A rejection of the final report worked steps of the plan the job has left behind: its words are told as the
    // report of those steps over the bundle that carries them.
    if self.under.is_none() && !self.sent.is_empty() {
      parts.push(format!("{worked}\n\n{now}"));
    }

    // The steps a rework did not name are said to stand, so the orderer is not left wondering where they went.
    let left: Vec<String> = self
      .steps
      .iter()
      .filter(|step| !self.sent.contains(&step.stage) && Some(step.stage) != self.under)
      .map(|step| step.stage.to_string())
      .collect();

    if !self.sent.is_empty() && !left.is_empty() {
      parts.push(fill_marks(
        &JOB_REVIEW.bundle_unchanged,
        &[("steps", crate::text::listed(&left).as_str())],
      ));
    }

    parts.join("\n\n").trim().to_owned()
  }

  fn title(&self, stage: i64) -> String {
    self.titles.get(&(stage as usize)).cloned().unwrap_or_default()
  }
}

// The bundle a report stands under: every step of the job's plan since the last one examined, read off the item's
// own review record whole — whichever run wrote it, since a `pass` ends a bundle wherever it was written and every
// report behind that pass belongs to the bundle now before the orderer. Each step's report is the last entry written
// of it, a step that ran on carries the mark of it, and the steps sent back are the rejections written after that
// pass, of the newest verdict among them. Where the record cannot be read there is no bundle to bring: the report
// stands alone (docs/job-review.md, 「A bundle and its one verdict」).
async fn bundle_of(
  db: &DatabaseConnection,
  vars: &BTreeMap<String, String>,
  id: i64,
  standing: &Standing,
) -> Option<Bundle> {
  use crate::watches::deploy_flush::Deployments as _;

  if standing.stages.is_empty() {
    return None;
  }

  let plan = i64::try_from(standing.stages.len()).unwrap_or_default();
  let current = standing.stage.unwrap_or(plan);
  let service = service_of(vars)?;
  let record = match call(
    &service,
    reqwest::Method::GET,
    &format!("/items/{}/reviews?limit=500", standing.item),
    None,
  )
  .await
  {
    Ok(page) => page["items"].as_array().cloned().unwrap_or_default(),
    Err(why) => {
      eprintln!("job {id}: the bundle of its report was not read: {why}");
      return None;
    }
  };
  let ended = record.iter().rposition(|entry| entry["kind"].as_str() == Some("pass"));
  let behind = ended.map(|at| at + 1).unwrap_or_default();
  let settled = ended.and_then(|at| record[at]["stage"].as_i64()).unwrap_or_default();
  let last_round = record[behind..]
    .iter()
    .filter(|entry| entry["kind"].as_str() == Some("rejection"))
    .filter_map(|entry| entry["round"].as_i64())
    .max();
  let sent: BTreeSet<i64> = record[behind..]
    .iter()
    .filter(|entry| entry["kind"].as_str() == Some("rejection"))
    .filter(|entry| entry["round"].as_i64() == last_round)
    .filter_map(|entry| entry["stage"].as_i64())
    .collect();
  let orders = call(
    &service,
    reqwest::Method::GET,
    &format!("/items/{}/work-order/tasks", standing.item),
    None,
  )
  .await
  .unwrap_or(Value::Null);
  let tasks = orders["items"].as_array().cloned().unwrap_or_default();
  let checkouts: BTreeMap<String, std::path::PathBuf> =
    held_checkouts(db, id, standing.assignment).await.into_iter().collect();
  let mut stages: Vec<i64> = ((settled + 1)..=current).collect();

  // A step sent back from behind the last pass, or from the final report, is settled and told with the rest.
  stages.extend(sent.iter().copied());
  stages.sort_unstable();
  stages.dedup();

  let mut steps = Vec::new();

  for stage in stages {
    let at = record.iter().rposition(|entry| {
      entry["kind"].as_str() == Some("report") && entry["stage"].as_i64() == Some(stage)
    });
    let entry = at.map(|at| &record[at]);
    let repository = tasks
      .iter()
      .find(|task| task["stage"].as_i64() == Some(stage))
      .and_then(|task| task["repository"].as_str());
    let checkout = repository.and_then(|name| checkouts.get(name));
    let head = entry.and_then(|entry| head_of(entry, repository.unwrap_or_default()));
    let base = at.filter(|_| repository.is_some()).and_then(|at| {
      record[..at].iter().rev().find_map(|entry| {
        entry["kind"]
          .as_str()
          .is_some_and(|kind| kind == "report")
          .then_some(head_of(entry, repository.unwrap_or_default()))
          .flatten()
      })
    });
    let mut commits = Vec::new();
    let mut rebased = false;
    let mut read = false;

    if let (Some(checkout), Some(head)) = (checkout, head.as_deref()) {
      let main = deploy_flush::Testbed.main_commit(checkout).await.ok();

      if let Some((listed, fell)) = added(checkout, base.as_deref(), head, main.as_deref()).await {
        rebased = fell;
        commits = listed
          .iter()
          .map(|sha| {
            fill_marks(
              &JOB_REVIEW.bundle_commit,
              &[("repository", repository.unwrap_or_default()), ("commit", sha)],
            )
          })
          .collect();
        read = true;
      }
    }

    steps.push(Bundled {
      stage,
      ran_on: entry.is_some_and(|entry| entry["labels"]["ran_on"].is_string()),
      report: entry.and_then(|entry| entry["body"].as_str()).unwrap_or_default().to_owned(),
      commits,
      rebased,
      known: read,
    });
  }

  if steps.is_empty() {
    return None;
  }

  Some(Bundle {
    under: standing.stage,
    titles: standing.stages.iter().enumerate().map(|(at, title)| (at + 1, title.clone())).collect(),
    steps,
    sent,
  })
}

/// The key a report entry's commit for one repository stands under. An entry's labels are the job service's
/// metadata of strings, which refuses any other value, so what the review holds per repository takes a key of its
/// own rather than a structure (docs/job-review.md, 「The record」).
const HEAD_LABEL: &str = "head.";

fn head_key(repository: &str) -> String {
  format!("{HEAD_LABEL}{repository}")
}

/// Writes where each checkout stood as one string label per repository.
fn tell_heads(labels: &mut Value, heads: BTreeMap<String, String>) {
  let held = labels.as_object_mut().expect("the review writes its labels as an object");

  for (repository, head) in heads {
    held.insert(head_key(&repository), Value::String(head));
  }
}

// The commit a report entry holds for one repository: where its checkout stood as that report was written.
fn head_of(entry: &Value, repository: &str) -> Option<String> {
  entry["labels"][head_key(repository)].as_str().map(str::to_owned)
}

// The commits a step added: those between where its repository stood at the report before it and where its own
// report was written. Where that earlier commit no longer stands in the branch, as after a rebase, everything
// outside the main branch is told instead, and said to be so.
async fn added(
  checkout: &std::path::Path,
  base: Option<&str>,
  head: &str,
  main: Option<&str>,
) -> Option<(Vec<String>, bool)> {
  if let Some(base) = base
    && let Some(shas) = shown(checkout, &format!("{base}..{head}")).await
  {
    return Some((shas, false));
  }

  let main = main?;

  shown(checkout, &format!("{main}..{head}")).await.map(|shas| (shas, base.is_some()))
}

// What git answers for a range of commits, oldest first; nothing where the range answers it no range.
async fn shown(checkout: &std::path::Path, range: &str) -> Option<Vec<String>> {
  let output = tokio::process::Command::new("git")
    .args(["log", "--reverse", "--format=%h", range])
    .current_dir(checkout)
    .stdin(std::process::Stdio::null())
    .output()
    .await
    .ok()?;

  if !output.status.success() {
    return None;
  }

  Some(
    String::from_utf8_lossy(&output.stdout)
      .lines()
      .filter(|sha| !sha.trim().is_empty())
      .map(|sha| sha.trim().to_owned())
      .collect(),
  )
}

// What a stage that ran on whole is entered with: the mark, and where each checkout stood.
async fn ran_on_labels(db: &DatabaseConnection, id: i64, standing: &Standing) -> Value {
  let mut labels = json!({ "ran_on": "whole" });
  let heads = held_heads(db, id, standing).await;

  tell_heads(&mut labels, heads);

  labels
}

// Where each checkout the job holds stood as the report was written: the commit the next step's commits are told
// from, and what its own report stands on.
async fn held_heads(db: &DatabaseConnection, id: i64, standing: &Standing) -> BTreeMap<String, String> {
  let mut heads = BTreeMap::new();

  for (repository, checkout) in held_checkouts(db, id, standing.assignment).await {
    if let Ok(head) = read_head(&checkout).await {
      heads.insert(repository, head);
    }
  }

  heads
}

// The check due now owed to the orderer, with the words it examines under their heading: a standing notice, told
// again until the orderer moves (docs/job-review.md, 「The checks」).
async fn tell_check(
  db: &DatabaseConnection,
  vars: &BTreeMap<String, String>,
  id: i64,
  standing: &Standing,
  heard: Heard,
  words: &str,
) {
  let heading = heard.heading();

  // An examined report is told with its bundle: the steps that ran on to it were examined by nobody, and their
  // reports are owed an examination of their own no more than this one's
  // (docs/job-review.md, 「A bundle and its one verdict」).
  let words = match heard {
    Heard::Report => bundle_of(db, vars, id, standing)
      .await
      .and_then(|bundle| (bundle.steps.len() > 1).then(|| bundle.body(words)))
      .unwrap_or_else(|| words.to_owned()),
    _ => words.to_owned(),
  };

  if Receiver::of(vars).is_none() {
    eprintln!("job {id}: its review was not told: no receiver is named");
    return;
  }
  let Some((member, orderer)) = orderer_of(db, vars, id).await else {
    return;
  };
  let check = standing.check.clone().unwrap_or_default();
  let moves = if standing.rejections >= JOB_REVIEW.escalate_after {
    &JOB_REVIEW.moves_open
  } else {
    &JOB_REVIEW.moves_early
  };
  let language = result_language(db, standing.session.as_ref()).await;
  let order = fill_marks(
    &JOB_REVIEW.review_order,
    &[
      ("job", &id.to_string()),
      ("worker", member["workerName"].as_str().unwrap_or_default()),
      ("round", &standing.round.to_string()),
      ("rejections", &standing.rejections.to_string()),
      ("language", &language),
      ("check", &check),
      ("requirement", &JOB_REVIEW.check.requirement),
      ("heading", heading),
      ("words", &words),
      ("moves", moves),
    ],
  );
  let order = under(head(vars, standing.item, standing.stage, &standing.stages).await, order);
  let body = instruction(
    "job-review",
    standing.item,
    &orderer,
    format!("The job of item #{} awaits its review's check {check}", standing.item),
    order,
  );

  if let Err(why) = outbox::owe(db, vars, Notice::instruction(body, Keep::Standing)).await {
    eprintln!("job {id}: its review's check was not owed: {why}");
  }
}

/// The checks owed to an orderer let go where no job of their item stands under review with a check due, no turn
/// going out and no owner's question out, however the job came to move on: what the sender's clock runs before
/// it sends, so no check is told again once it is no longer due.
pub async fn checks_owed(db: &DatabaseConnection, vars: &BTreeMap<String, String>) -> Result<(), String> {
  let owed = outbox::owed(db, CHECK_OWED).await?;

  if owed.is_empty() {
    return Ok(());
  }

  let due: std::collections::BTreeSet<String> = store::all(
    db,
    r#"SELECT DISTINCT "item_id" FROM "jobs" WHERE "state" = 'reviewing' AND "review_check" IS NOT NULL
         AND "review_turn" IS NULL AND "review_question" IS NULL"#,
    vec![],
  )
  .await
  .map_err(|why| why.detail)?
  .iter()
  .filter_map(|row| row.try_get::<i64>("", "item_id").ok())
  .map(|item| item.to_string())
  .collect();

  for (item, row) in owed.iter().filter(|(item, _)| !due.contains(*item)) {
    outbox::let_go_as_read(db, vars, &format!("{CHECK_OWED}{item}"), row).await?;
    println!("job review: the check owed for item #{item} let go, no longer due");
  }

  Ok(())
}

/// The checks due that no row is owed for, owed: each job standing under review with a check due, no turn going
/// out and no owner's question out, whose check came due at least `owe_grace_seconds` ago and whose item has no
/// check owed — a stop of agency's cut its row off, or the store refused it. Answers how many were owed.
pub async fn unowed_checks(
  db: &DatabaseConnection,
  vars: &BTreeMap<String, String>,
) -> Result<usize, String> {
  if Receiver::of(vars).is_none() || !orderer_examines(db).await {
    return Ok(0);
  }

  let grace = crate::notice_settings::NOTICE_OWE_GRACE_SECONDS.millis(db).await;
  let rows = store::all(
    db,
    &format!(
      r#"SELECT "id", "review_told" FROM "jobs" WHERE "state" = 'reviewing' AND "review_check" IS NOT NULL
           AND "review_turn" IS NULL AND "review_question" IS NULL AND "review_told" IS NOT NULL
           AND NOT EXISTS (SELECT 1 FROM "notices" WHERE "route" <> 'withdrawal'
             AND "key" = '{CHECK_OWED}' || "jobs"."item_id"::text)
         ORDER BY "id""#
    ),
    vec![],
  )
  .await
  .map_err(|why| why.detail)?;
  let before = crate::now_ms() - grace;
  let mut owed = 0;

  for row in rows {
    let id: i64 = row.try_get("", "id").map_err(|why| why.to_string())?;
    let told: String = row.try_get("", "review_told").map_err(|why| why.to_string())?;
    let Ok(told) = serde_json::from_str::<Told>(&told) else {
      eprintln!("job {id}: the words its check is told with were not read");
      continue;
    };

    if told.at > before {
      continue;
    }

    let standing = standing(db, id).await.map_err(|why| why.error)?;

    tell_check(db, vars, id, &standing, told.heard, &told.words).await;
    println!(
      "job {id}: its review's check {} owed, no row standing for it",
      standing.check.unwrap_or_default()
    );
    owed += 1;
  }

  Ok(owed)
}

// The check owed for a job's item as it stood before its orderer's move.
async fn check_owed(db: &DatabaseConnection, item: i64) -> Option<outbox::Owed> {
  outbox::owed(db, &format!("{CHECK_OWED}{item}")).await.ok()?.remove("")
}

// The check owed for a job's item let go once its orderer's move is made, as it stood before the move: a move that
// owed a check afresh leaves that one standing.
async fn check_moved(
  db: &DatabaseConnection,
  vars: &BTreeMap<String, String>,
  item: i64,
  owed: Option<outbox::Owed>,
) {
  let Some(owed) = owed else { return };

  if let Err(why) = outbox::let_go_as_read(db, vars, &format!("{CHECK_OWED}{item}"), &owed).await {
    eprintln!("job review: the check owed for item #{item} was not let go: {why}");
  }
}

/// A job's answered turn written into its review (docs/job-review.md, 「The checks」): the report or the answer
/// written as its entry, the job standing `reviewing` with what the turn spent added, its slot given back, and its
/// orderer told the check due now.
pub async fn reported(
  ground: &Ground,
  id: i64,
  words: &str,
  spent: Option<Spent>,
  carries: bool,
) -> Option<Handover> {
  let db = &ground.db;
  let Ok(mut standing) = standing(db, id).await else {
    return None;
  };
  let asked = standing.turn.as_deref() == Some(QUESTION);
  let heard = if asked { Heard::Answer } else { Heard::Report };

  if !asked {
    // A stage whose work is not examined runs on where its turn ended whole over work that stands where the step
    // belongs: its report is written, its task done and the next stage handed over, with no check owed and nobody
    // told. Where it cannot, what was found is told of it with its report
    // (docs/job-review.md, 「A stage that is not examined runs on」).
    match runs_on(ground, id, &standing, words, carries).await {
      Ran::Examined => {}
      Ran::Short(why) => standing.found = why,
      Ran::On { next, stages } => match ran_out(ground, id, &standing, words, spent, next, &stages).await {
        RanOut::Handed(handed) => return Some(handed),
        // A job stopped meanwhile is examined by nobody and its report was not written: the turn ends here.
        RanOut::Stopped => return None,
        // The row would not move: the report is examined as an examined stage's would, and the orderer is told.
        RanOut::Unwritten => {}
      },
    }

    standing.check = Some(JOB_REVIEW.check.name.clone());
    standing.words = Some(told_with(words, &standing.found));
  }

  let report = if asked { standing.words.clone() } else { Some(words.to_owned()) };
  // The words the check is told with are the ones it examines: the report as it stands, or the answer this turn
  // brought to the question, never the report again in the answer's place (docs/job-review.md, 「The checks」).
  let told = if asked { words.to_owned() } else { standing.words.clone().unwrap_or_default() };
  let written = run(
    db,
    &format!(
      r#"UPDATE "jobs" SET "state" = 'reviewing', "review_turn" = NULL, "review_check" = $1,
           "review_words" = $2, "report" = $3, "review_told" = $11, {SPENT_ADDED}
         WHERE "id" = $6 AND "state" IN ('starting', 'running')"#
    ),
    vec![
      standing.check.clone().into(),
      standing.words.clone().into(),
      report.into(),
      spent.as_ref().map_or(0, Spent::total).into(),
      Option::<i64>::None.into(),
      id.into(),
      spent.and_then(|spent| spent.input_tokens).into(),
      spent.and_then(|spent| spent.output_tokens).into(),
      spent.and_then(|spent| spent.cache_read_tokens).into(),
      spent.and_then(|spent| spent.cache_write_tokens).into(),
      Told::now(heard, &told).into(),
    ],
  )
  .await;

  match written {
    Ok(0) => return None,
    Ok(_) => crate::control::work::add_job_cost(db, id, spent, None).await,
    Err(why) => {
      eprintln!("job {id}: its report was not written into its review: {}", why.detail);
      return None;
    }
  }

  println!(
    "job {id}: reviewing, {} of round {}",
    if asked { "an answer" } else { "a report" },
    standing.round
  );
  let mut labels = json!({});
  let heads = held_heads(db, id, &standing).await;

  tell_heads(&mut labels, heads);

  entry(
    ground.vars(),
    id,
    &standing,
    if asked { "answer" } else { "report" },
    words,
    &standing.worker,
    labels,
  )
  .await;

  // Where agency examines the work itself, no orderer is told of the check (`self_review` takes it up).
  if orderer_examines(&ground.db).await {
    tell_check(&ground.db, ground.vars(), id, &standing, heard, &told).await;
  }

  if let Ok((member, _)) = job(db, id).await {
    publish(ground, "job.changed", member);
  }

  None
}

// What the orderer may do with a report under review, and the one move agency's own review makes beside them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Action {
  Ask,
  Correct,
  Reject,
  Pass,
  Escalate,
  /// Agency's own review sends the worker on with what its answer said was left: no orderer's word reads as it.
  GoOn,
}

impl Action {
  fn read(word: &str) -> Option<Self> {
    match word {
      "ask" => Some(Self::Ask),
      "correct" => Some(Self::Correct),
      "reject" => Some(Self::Reject),
      "pass" => Some(Self::Pass),
      "escalate" => Some(Self::Escalate),
      _ => None,
    }
  }
}

fn refused(status: StatusCode, code: &str, sentence: String) -> Refused {
  Refused::new(status, sentence).with_code(code)
}

/// A job's report examined by its orderer (docs/job-review.md, 「What the orderer may do」).
pub struct ReviewJob;

impl Route for ReviewJob {
  const METHOD: Method = Method::POST;
  const PATH: &'static str = "/job-reviews";

  async fn answer(&self, mut call: Call) -> Result<Response, Refused> {
    let bad = |why: String| refused(StatusCode::BAD_REQUEST, "bad-request", why);
    let ask: JobReviewAsk =
      serde_json::from_value(call.body().await?).map_err(|why| bad(format!("a job's review: {why}")))?;
    let Some(action) = Action::read(ask.action.trim()) else {
      return Err(bad(format!(
        "a job's review takes ask, correct, reject, pass or escalate, not {}",
        ask.action
      )));
    };
    let text = ask.text.as_deref().map(str::trim).unwrap_or_default().to_owned();

    if action != Action::Pass && text.is_empty() {
      return Err(bad(format!("a job's review: {} names its words in text", ask.action.trim())));
    }

    // A report written again belongs to the pass that ends the examination of it: nothing else carries a verdict
    // that lets the work's own words stand as they were (docs/job-review.md, 「The checks」).
    let corrected = ask.report.as_deref().map(str::trim).unwrap_or_default().to_owned();

    if !corrected.is_empty() && action != Action::Pass {
      return Err(bad(format!(
        "a job's review: only `pass` carries a `report` written again; {} names its verdict in text",
        ask.action.trim()
      )));
    }

    if crate::turn_marks::of_caller(&ask.agent_name, ask.place.as_deref()).is_none() {
      return Err(refused(
        StatusCode::CONFLICT,
        "no-turn",
        format!("{} is carrying no turn to review a job for", ask.agent_name),
      ));
    }

    let ground = call.shared_ground();
    let sessions = call.sessions();
    if !ask.mends.is_empty() && action != Action::Reject {
      return Err(bad(format!(
        "a job's review: only reject names the steps it sends back, not {}",
        ask.action.trim()
      )));
    }

    // The steps behind a stage belong to the pass that lets that stage go: no other verdict writes the plan, and
    // a `pass` naming none leaves the plan as it stands (docs/job-review.md, 「Stages」).
    let naming = ask.steps.is_some() || ask.open.is_some() || ask.live_stage.is_some();

    if naming && action != Action::Pass {
      return Err(bad(format!(
        "a job's review: only `pass` writes the steps behind the stage it passes, not {}",
        ask.action.trim()
      )));
    }

    let behind = naming.then(|| item_plans::Given {
      steps: item_plans::Given::taken(ask.steps),
      open: ask.open,
      live_stage: ask.live_stage,
    });

    let id = ask.job_id;
    let standing = acted(
      ground,
      sessions,
      &ask.agent_name,
      id,
      action,
      Handed {
        text: &text,
        corrected: &corrected,
        mends: ask.mends,
        behind,
      },
    )
    .await?;

    Ok(answer(StatusCode::OK, json!(answered(id, &standing))))
  }
}

/// The move the orderer's call made, as that call answers it (docs/job-review.md, 「What the orderer may do」):
/// the job's id and item, the state its own writing left it in and the review's position as that one writing put
/// it, with nothing of its report, its steps or its spend, which the review's instruction told or a read of the
/// job answers. The turn a move asks for goes out apart from this answer, so what that turn brings back, or an end
/// it came to, is told by the next instruction or by the job's own end and moves nothing of it.
fn answered(id: i64, standing: &Standing) -> JobReviewed {
  JobReviewed {
    id,
    item_id: standing.item,
    state: if standing.state == "ended" { JobState::Ended } else { JobState::Reviewing },
    review: ReviewPosition {
      stage: standing.stage,
      stages: (standing.stages.len() as i64).max(1),
      round: standing.round,
      check: standing.check.clone(),
      rejections: standing.rejections,
      question: standing.question,
    },
  }
}

crate::moved!(ReviewJob);

/// The words a move hands on: its own, the report the examiner wrote again where the move is a pass, the steps a
/// rejection sends back each with what is to be mended there, and the plan the pass writes behind the stage under
/// way where the pass names one.
struct Handed<'a> {
  text: &'a str,
  corrected: &'a str,
  mends: Vec<Mended>,
  behind: Option<item_plans::Given>,
}

// The move made: refused where it does not fit the job, else written in one statement and answered as that
// writing put the review, with the turn it asks for started apart
// from the answer.
async fn acted(
  ground: Arc<Ground>,
  sessions: Option<crate::herdr_backend::Shared>,
  agent: &str,
  id: i64,
  action: Action,
  handed: Handed<'_>,
) -> Result<Standing, Refused> {
  let Handed {
    text,
    corrected,
    mends,
    behind,
  } = handed;
  let db = &ground.db;
  let mut standing = standing(db, id).await?;

  if standing.state != "reviewing" {
    return Err(refused(
      StatusCode::CONFLICT,
      "not-reviewing",
      format!("job {id} is {}, not under review", standing.state),
    ));
  }

  // A turn the review asked for is going out, its checkout being taken again first: nothing is examined until
  // its words come back.
  if standing.turn.is_some() {
    return Err(refused(
      StatusCode::CONFLICT,
      "not-reviewing",
      format!("job {id}'s review has a turn going out, and its words are not back yet"),
    ));
  }

  if let Some(question) = standing.question {
    return Err(refused(
      StatusCode::CONFLICT,
      "awaits-owner",
      format!("job {id} waits on the owner's question #{question}"),
    ));
  }

  let check = standing.check.clone().unwrap_or_default();
  let owed = check_owed(db, standing.item).await;
  let item = standing.item;

  match action {
    Action::Ask => {
      let words = fill_marks(&JOB_REVIEW.question_turn, &[("check", &check), ("words", text)]);
      let told = standing.clone();

      carried_out(ground.clone(), sessions, id, &standing, QUESTION, words).await?;

      // The record follows the row: a question the store refused is entered nowhere and asked once.
      entry(ground.vars(), id, &told, "question", text, agent, json!({ "check": check })).await;
    }
    // A correction is the examiner's own sentence put into the work's hands: the round moves on and a turn goes
    // out, and the count of times the work was sent back does not (docs/job-review.md, 「The checks」).
    Action::Correct => {
      let told = standing.clone();
      standing.round += 1;
      standing.check = None;
      let words = fill_marks(&JOB_REVIEW.correction_turn, &[("words", text)]);

      carried_out(ground.clone(), sessions, id, &standing, WORK, words).await?;

      // The correction stands under the round it was made in, and only once the row moved.
      entry(ground.vars(), id, &told, "correction", text, agent, json!({ "corrects": "sentences" })).await;
    }
    // The worker's answer to agency's own question left work undone, so it goes on with it: a turn of its own that
    // names no sentence to put in, recorded as the question it follows from, the round moved on and the count of
    // times the work was sent back left where it stood (docs/job-review.md, 「The checks」).
    Action::GoOn => {
      let told = standing.clone();
      standing.round += 1;
      standing.check = None;

      carried_out(ground.clone(), sessions, id, &standing, WORK, text.to_owned()).await?;

      entry(
        ground.vars(),
        id,
        &told,
        "question",
        text,
        agent,
        json!({ "check": check, "continues": "unfinished" }),
      )
      .await;
    }
    Action::Reject => {
      // A rejection names the steps that are wrong, each with what is to be mended there, and one turn works those
      // alone: nothing of the steps it does not name is begun again, and no stage is reopened and made to wait
      // (docs/job-review.md, 「A bundle and its one verdict」).
      let plain = mends.is_empty();
      let named = sent_back(id, &standing, mends, text)?;
      let told = standing.clone();

      standing.rejections += 1;
      standing.round += 1;
      standing.check = None;
      let words = if plain {
        fill_marks(&JOB_REVIEW.rejection_turn, &[("words", text)])
      } else {
        fill_marks(
          &JOB_REVIEW.rejection_steps_turn,
          &[
            ("words", text),
            ("count", &named.len().to_string()),
            (
              "steps",
              &named
                .iter()
                .map(|(step, mend)| {
                  fill_marks(
                    &JOB_REVIEW.rejection_step,
                    &[
                      ("stage", &step.unwrap_or_default().to_string()),
                      ("step", step_of(&standing, step.unwrap_or_default())),
                      ("mend", mend),
                    ],
                  )
                })
                .collect::<Vec<_>>()
                .join("\n"),
            ),
          ],
        )
      };

      carried_out(ground.clone(), sessions, id, &standing, WORK, words).await?;

      // The count of sendings back stands on each step named, in the record as on the item's work order — written
      // once the row has moved, so a rejection the store refused counts nowhere twice.
      for (step, mend) in &named {
        let mut labels = json!({ "check": check });

        if !plain {
          labels["reason"] = json!(text);
        }

        entry_at(ground.vars(), id, &told, *step, "rejection", mend, agent, labels).await;

        if let Some(step) = step {
          task_moved(ground.vars(), item, *step, "current").await;
        }
      }
    }
    Action::Pass => {
      // The plan the pass goes on with is read, and written where the pass names the steps behind this stage, and
      // judged here, before anything of the verdict is written: a pass the plan refuses, or whose plan cannot be
      // saved, leaves no verdict beside the report it did not carry out (docs/job-review.md, 「Stages」).
      if let Some(plan) = plan_for(&ground, id, &mut standing, behind).await? {
        // The examiner's rewriting of the report stands in the record beside the worker's own words, which are kept
        // whole, and moves onto the job's own line, which is what a screen and a room are told
        // (docs/job-review.md, 「The checks」).
        if !corrected.is_empty() {
          run(
            db,
            r#"UPDATE "jobs" SET "report" = $1 WHERE "id" = $2 AND "state" = 'reviewing'"#,
            vec![corrected.to_owned().into(), id.into()],
          )
          .await?;
          entry(
            ground.vars(),
            id,
            &standing,
            "correction",
            corrected,
            agent,
            json!({ "corrects": "report" }),
          )
          .await;

          // What the job is ended with is the report its line carries, which the examiner just wrote again.
          standing.words = Some(corrected.to_owned());
        }

        // What one verdict settled stands on the record, and every step of the bundle stands done on the item's
        // work order once the pass carried the job on (docs/job-review.md, 「A bundle and its one verdict」).
        let settled = bundle_of(db, ground.vars(), id, &standing)
          .await
          .map(|bundle| bundle.settled())
          .unwrap_or_default();
        let under = standing.stage;
        let mut labels = json!({ "check": check });

        if !settled.is_empty() {
          let numbers: Vec<String> = settled.iter().map(i64::to_string).collect();
          labels["bundle"] = json!(numbers.join(","));
        }

        let told = standing.clone();
        standing = passed(ground.clone(), sessions, agent, id, standing, plan).await?;

        // A pass the store refused leaves no verdict on the record, so the same pass made again reads the very
        // bundle it was refused on.
        entry(ground.vars(), id, &told, "pass", text, agent, labels).await;

        for step in settled.iter().filter(|step| **step != under.unwrap_or_default()) {
          task_moved(ground.vars(), item, *step, "done").await;
        }
      }
    }
    Action::Escalate => {
      if standing.rejections < JOB_REVIEW.escalate_after {
        return Err(refused(
          StatusCode::CONFLICT,
          "escalation-early",
          format!(
            "job {id}'s work was sent back {} times; it is put to the owner only once it was sent back {} times",
            standing.rejections, JOB_REVIEW.escalate_after
          ),
        ));
      }

      standing.question = Some(escalated(&ground, agent, id, &standing, text).await?);
    }
  }

  check_moved(db, ground.vars(), item, owed).await;

  let (member, _) = job(db, id).await?;

  publish(&ground, "job.changed", member);

  Ok(standing)
}

// The steps a rejection sends back, each with what is to be mended there: the ones it names, in the order it
// named them, or the step under way where it names none. A step the job has not reached and a step named twice are
// the orderer's own mistake, and the job stays at the stage it had reached either way
// (docs/job-review.md, 「A bundle and its one verdict」). The final report stands past every step, so each of them
// is one a rejection of it may name.
fn sent_back(
  id: i64,
  standing: &Standing,
  named: Vec<Mended>,
  text: &str,
) -> Result<Vec<(Option<i64>, String)>, Refused> {
  let reached = standing.stage.unwrap_or(standing.stages.len() as i64);

  if named.is_empty() {
    return Ok(vec![(standing.stage, text.to_owned())]);
  }

  let mut steps: Vec<(Option<i64>, String)> = Vec::new();

  for mend in named {
    if mend.stage < 1 || mend.stage > reached {
      return Err(refused(
        StatusCode::BAD_REQUEST,
        "bad-request",
        format!(
          "job {id}'s work goes back only to a step it has reached, 1 to {reached}, not {}",
          mend.stage
        ),
      ));
    }

    if steps.iter().any(|(step, _)| *step == Some(mend.stage)) {
      return Err(refused(
        StatusCode::BAD_REQUEST,
        "bad-request",
        format!("job {id}'s rejection names step {} twice; a step is sent back once", mend.stage),
      ));
    }

    let words = if mend.words.trim().is_empty() {
      text.to_owned()
    } else {
      mend.words.trim().to_owned()
    };
    steps.push((Some(mend.stage), words));
  }

  Ok(steps)
}

// The report's check passed, and with it the stage: the next stage, the close the examination reached, the wait
// for the live system, the final report or the job's end following.
async fn passed(
  ground: Arc<Ground>,
  sessions: Option<crate::herdr_backend::Shared>,
  agent: &str,
  id: i64,
  mut standing: Standing,
  plan: Plan,
) -> Result<Standing, Refused> {
  // Nothing is written here: the check the report stood on is let go by the writing that carries the job on —
  // the turn going out, the wait standing, or the end — so a way on the store refuses leaves the check due and
  // told again rather than a row standing under review with nothing owed on it (docs/job-review.md,
  // 「The checks」). Every branch of a pass lets that check go: only a question's turn leaves it standing.
  standing.check = None;
  let stages = plan.steps.len() as i64;

  // What this round answered is not kept as a mark on the turn, which the report itself lets go: what is owed
  // next is read from what stands owed — the job's checkouts against their mains, the item's record of closes,
  // and the plan's own mark (docs/job-review.md, 「The close's turn」).
  match standing.stage {
    Some(stage) if stages > 1 => {
      task_moved(ground.vars(), standing.item, stage, "done").await;

      // Once the item's work order has finished, no stage turn goes out: the plan holds no stage left
      // to work (docs/job-review.md, Stages).
      if plan.finished {
        return end_on_close(&ground, id, &mut standing, stage).await.map(|()| standing);
      }

      let next = (stage < stages).then_some(stage + 1);
      let live = plan.live;

      // The examination reached the close: what lies ahead of the stage that passed is the first stage that
      // works on the live system, or nothing lies ahead of it.
      if next.is_none_or(|next| Some(next) == live)
        && close_turned(ground.clone(), sessions.clone(), id, &mut standing).await?
      {
        return Ok(standing);
      }

      // The examination has reached the stage the plan marks for the live system: the stage before it passed, or
      // the marked stage's own round was answered. That stage goes out only once nothing of the change still waits
      // to go live; the wait is written here, and the pass that reads the deployment hands the turn
      // (docs/job-review.md, 「A stage that works on the live system」).
      if let Some(live) = live.filter(|live| *live <= stages && next.is_none_or(|next| next >= *live))
        && live_owed(ground.clone(), sessions.clone(), id, &mut standing, live).await?
      {
        return Ok(standing);
      }

      // Every stage is handed over in order; only the last stage's pass asks for the final report.
      if let Some(next) = next {
        standing.stage = Some(next);
        standing.round = 1;
        standing.waits = None;
        task_moved(ground.vars(), standing.item, next, "current").await;
        let words = fill_marks(&JOB_REVIEW.next_stage, &[("step", step_of(&standing, next))]);

        let words = asked_on(ground.vars(), standing.item, next, words).await;

        return carried_out(ground.clone(), sessions, id, &standing, WORK, words)
          .await
          .map(|()| standing);
      }

      standing.stage = None;
      standing.round = 1;
      standing.waits = None;

      // The final report is asked only while the work order still stands open: once it has finished,
      // the review ends on it (docs/job-review.md, Stages).
      if plan.finished {
        return end_on_close(&ground, id, &mut standing, stage).await.map(|()| standing);
      }

      carried_out(ground.clone(), sessions, id, &standing, FINAL, JOB_REVIEW.final_turn.clone())
        .await
        .map(|()| standing)
    }
    Some(_) => {
      // A job of one stage reaches its close with its one stage passed, and ends once the close's report
      // passed (docs/job-review.md, 「The close's turn」).
      if close_turned(ground.clone(), sessions.clone(), id, &mut standing).await? {
        return Ok(standing);
      }

      // A plan of one stage that marks that stage for the live system holds it the same way: the record says
      // whether anything of the change still waits to go live.
      if let Some(live) = plan.live.filter(|live| *live <= stages.max(1))
        && live_owed(ground.clone(), sessions.clone(), id, &mut standing, live).await?
      {
        return Ok(standing);
      }

      ending(ground, id, &mut standing, agent).await.map(|()| standing)
    }
    None => ending(ground, id, &mut standing, agent).await.map(|()| standing),
  }
}

/// The plan a pass goes on with, read as it stands now rather than as the launch kept it: what the launch kept
/// says where the work reached, not how far the plan reaches, and a step the orderer split, added or took out
/// ahead of the work reaches the job at this pass. Where the pass names the steps that follow the stage, they are
/// saved first and the plan answered is the plan as that save left it. It is read, written and judged before the
/// verdict is written, so a pass that goes nowhere records none, and it answers `None` where the job was called off
/// while the plan was asked (docs/job-review.md, 「Stages」).
async fn plan_for(
  ground: &Ground,
  id: i64,
  standing: &mut Standing,
  behind: Option<item_plans::Given>,
) -> Result<Option<Plan>, Refused> {
  let mut plan = match service_of(ground.vars()) {
    Some(service) => match work_order(ground, &service, id, standing.item, Asking::Passing).await {
      Read::Plan(plan) => plan,
      Read::CalledOff => return Ok(None),
      Read::Unread(why) => {
        return Err(refused(
          StatusCode::BAD_GATEWAY,
          "upstream-failed",
          fill_marks(&JOB_REVIEW.work_order_unread, &[("item", &standing.item.to_string()), ("why", &why)]),
        ));
      }
    },
    None => Plan {
      steps: standing.stages.clone(),
      open: false,
      live: None,
      finished: false,
    },
  };

  // Where the pass writes the steps behind the stage it passes, the plan is saved before anything else of the
  // verdict is made: what the stage hands over and what this pass is judged on are the plan as that save leaves it,
  // and where the job service refuses the save the pass changes nothing of the review (docs/job-review.md,
  // 「Stages」).
  if let Some(given) = behind {
    let through = standing.stage.ok_or_else(|| {
      refused(
        StatusCode::BAD_REQUEST,
        "bad-request",
        format!("job {id} stands past every stage of its plan, where no step follows to be written"),
      )
    })?;
    let saved = item_plans::save(ground, standing.item, Some(through), given).await?;

    plan = Plan {
      steps: saved.steps,
      open: saved.open,
      live: saved.live_stage,
      finished: plan.finished,
    };
  }

  // An item holding no work order is no plan handed over: the job keeps the plan it stands on, so a reading that
  // came back with nothing is never the work's end. The plan as it now stands is what the job's turns name their
  // steps from, and the writing that carries the job on keeps it with the stage it hands over.
  if plan.steps.is_empty() {
    plan.steps = std::mem::take(&mut standing.stages);
  }

  standing.stages.clone_from(&plan.steps);

  // A plan with steps still to be written behind it ends nothing at its last step: its next steps are the orderer's to write, or
  // the plan to end, and the job stays under review with its check due and its worker given no turn.
  let stages = plan.steps.len() as i64;

  if plan.open && standing.stage == Some(stages) {
    return Err(refused(
      StatusCode::CONFLICT,
      "plan-open",
      fill_marks(
        &JOB_REVIEW.plan_open,
        &[
          ("item", &standing.item.to_string()),
          ("stage", &stages.to_string()),
          ("stages", &stages.to_string()),
        ],
      ),
    ));
  }

  Ok(Some(plan))
}

// The report of the last turn taken whole, and the job's end following.
async fn ending(ground: Arc<Ground>, id: i64, standing: &mut Standing, agent: &str) -> Result<(), Refused> {
  let words = standing.words.clone().unwrap_or_default();

  standing.state = "ended".to_owned();

  entry(ground.vars(), id, standing, "accepted", &words, agent, json!({})).await;
  println!("job {id}: its review took the work after {} rejections", standing.rejections);
  written_end(&ground, id, "ended", None, Some(words), None).await;

  Ok(())
}

/// What the examination owes the stage the plan marks for the live system, standing where it stands. While the
/// item's record still holds a commit waiting to go live, the wait is written and the pass that reads what is live
/// hands the turn. Where nothing waits, a stage that still lies ahead goes out at once; a stage whose own round
/// was just answered, or one the work has already passed, is owed nothing further and the examination goes on past
/// it (docs/job-review.md, 「A stage that works on the live system」). Answers whether it took the round.
async fn live_owed(
  ground: Arc<Ground>,
  sessions: Option<crate::herdr_backend::Shared>,
  id: i64,
  standing: &mut Standing,
  live: i64,
) -> Result<bool, Refused> {
  // The work stands at the marked stage or past it: a step written behind the mark passing does not hand the marked
  // stage over again, which would send the job back and forth between the two.
  let worked = standing.stage.is_some_and(|stage| stage >= live);
  let waiting = match standing_record(ground.vars(), standing.item).await {
    Ok(closes) => !closes.is_empty(),
    // A record that cannot be read is no proof that anything went live: the wait stands, and the pass that
    // reads the item again hands the turn once the service answers.
    Err(_) => true,
  };

  if waiting {
    standing.stage = Some(live);
    standing.round = 1;
    standing.waits = Some(WAIT_LIVE.to_owned());
    standing.check = None;

    run(
      &ground.db,
      r#"UPDATE "jobs" SET "review_stages" = $1, "review_stage" = $2, "review_round" = 1,
           "review_waits" = $3, "review_check" = NULL WHERE "id" = $4"#,
      vec![
        serde_json::to_string(&standing.stages).unwrap_or_default().into(),
        live.into(),
        WAIT_LIVE.into(),
        id.into(),
      ],
    )
    .await?;
    task_moved(ground.vars(), standing.item, live, "current").await;
    println!(
      "job {id}: stage {live} works on the live system; it waits for item #{}'s deployment",
      standing.item
    );

    return Ok(true);
  }

  if worked {
    return Ok(false);
  }

  standing.stage = Some(live);
  standing.round = 1;

  live_turn(ground, sessions, id, standing).await.map(|()| true)
}

/// Hands over the stage that works on the live system, said to be the review's own turn and told that the
/// item's commits stand live. The job's row is brought to that stage by the same writing, since its stage column
/// is what says which stage is under way (docs/api.md, 「assignments and jobs」): the examination reads it from
/// there again when this stage's report passes, and a row left at the stage before would hand this one over again
/// instead of going on.
async fn live_turn(
  ground: Arc<Ground>,
  sessions: Option<crate::herdr_backend::Shared>,
  id: i64,
  standing: &mut Standing,
) -> Result<(), Refused> {
  // The stage the turn works is the one its caller set on the standing row: the waiting writing set it there with
  // the wait, and the examination that reached the mark sets it before handing the turn. The writing that carries
  // the turn stands it on the row with it.
  let stage = standing.stage.unwrap_or_default();
  let words = fill_marks(&JOB_REVIEW.live_turn, &[("step", step_of(standing, stage))]);

  let words = asked_on(ground.vars(), standing.item, stage, words).await;

  standing.waits = None;
  task_moved(ground.vars(), standing.item, stage, "current").await;

  if let Err(why) = carried_out(ground.clone(), sessions, id, standing, WORK, words).await {
    eprintln!("job {id}: the live stage's turn was not carried to its seat: {}", why.error);
    // The stage stands owed again: the pass that reads the waiting reviews hands it once the seat takes it.
    standing.waits = Some(WAIT_LIVE.to_owned());
    stands_waiting(&ground.db, id, WAIT_LIVE).await?;
  }

  Ok(())
}

/// The examination reached the close: the commits the job holds outside their main branches are permitted one
/// per repository, under the supervisors' own caller, and the close's turn goes out. Answers whether it handed a
/// turn over or left the wait standing; where the job holds nothing unmerged, nothing is permitted and no turn
/// goes out (docs/job-review.md, 「The close's turn」).
async fn close_turned(
  ground: Arc<Ground>,
  sessions: Option<crate::herdr_backend::Shared>,
  id: i64,
  standing: &mut Standing,
) -> Result<bool, Refused> {
  let owed = unmerged(&ground.db, id, standing.assignment).await;

  if owed.is_empty() {
    return Ok(false);
  }

  let Some(supervisor) = JobService::of_supervisor(ground.vars()) else {
    eprintln!(
      "job {id}: the close waits: no supervisors' token is named to permit the merge — name \
       BMO_JOB_CHAT_TOKEN, or BMO_JOB_CHAT_TOKEN_FILE holding a file that does"
    );
    return Ok(stands_waiting(&ground.db, id, WAIT_CLOSE).await?);
  };

  if let Err(why) = closes::permitted(&supervisor, standing.item, &owed).await {
    eprintln!("job {id}: the merge was not permitted: {why}");
    return Ok(stands_waiting(&ground.db, id, WAIT_CLOSE).await?);
  }

  let listed = owed
    .iter()
    .map(|close| {
      format!(
        "{} at {}",
        close.repository.as_deref().unwrap_or("the repository"),
        close.commit.as_deref().unwrap_or_default()
      )
    })
    .collect::<Vec<_>>()
    .join("; ");
  let words = fill_marks(&JOB_REVIEW.close_turn, &[("permitted", &listed)]);

  standing.turn = Some(CLOSE.to_owned());
  standing.waits = None;
  standing.round = 1;

  if let Err(why) = carried_out(ground.clone(), sessions, id, standing, CLOSE, words).await {
    eprintln!("job {id}: the close's turn was not carried to its seat: {}", why.error);
    // The permission stands, so the close turn is owed again: the pass that reads the waiting reviews hands it.
    standing.turn = None;
    standing.waits = Some(WAIT_CLOSE.to_owned());
    stands_waiting(&ground.db, id, WAIT_CLOSE).await?;

    return Ok(true);
  }

  println!("job {id}: the review permitted {listed} to merge and handed the close over");

  Ok(true)
}

// The wait a review stands in written, and answered as standing: the close turn is then owed by the pass that
// reads the standing jobs again. The examination is behind its report once the wait stands, so the writing lets
// go of the check due with it.
async fn stands_waiting(db: &DatabaseConnection, id: i64, waits: &str) -> Result<bool, store::Fault> {
  run(
    db,
    r#"UPDATE "jobs" SET "review_waits" = $1, "review_check" = NULL WHERE "id" = $2"#,
    vec![waits.into(), id.into()],
  )
  .await?;

  Ok(true)
}

/// Every job standing under review and waiting on a turn it owes: the close turn whose permission could not be
/// written, or the stage that works on the live system whose item is now deployed. Read every few seconds beside
/// the machine's turn, so nothing is sent back by a supervisor's hand
/// (docs/job-review.md, 「The close's turn」 and 「A stage that works on the live system」).
pub async fn owed_turns(ground: Arc<Ground>, sessions: Option<crate::herdr_backend::Shared>) {
  let rows = match all(
    &ground.db,
    r#"SELECT "id" FROM "jobs" WHERE "state" = 'reviewing' AND "review_waits" IN ('close', 'live')"#,
    vec![],
  )
  .await
  {
    Ok(rows) => rows,
    Err(why) => {
      eprintln!("job review: the waiting reviews were not read: {}", why.detail);
      return;
    }
  };

  for row in rows {
    let Ok(id) = row.try_get::<i64>("", "id") else { continue };
    let mut standing = match standing(&ground.db, id).await {
      Ok(standing) if standing.state == "reviewing" => standing,
      _ => continue,
    };

    match standing.waits.as_deref() {
      Some(WAIT_CLOSE) => {
        if let Err(why) = close_turned(ground.clone(), sessions.clone(), id, &mut standing).await {
          eprintln!("job {id}: its close turn was not handed over: {}", why.error);
        }
      }
      Some(WAIT_LIVE) => match standing_record(ground.vars(), standing.item).await {
        Ok(closes) if closes.is_empty() => {
          if let Err(why) = live_turn(ground.clone(), sessions.clone(), id, &mut standing).await {
            eprintln!("job {id}: its live stage was not handed over: {}", why.error);
          }
        }
        Ok(_) => {}
        Err(why) => eprintln!("job {id}: its item's record of closes was not read: {why}"),
      },
      _ => {}
    }
  }
}

/// The settings row that says whether a job's report is examined by its orderer (docs/api.md, 「settings」).
pub const ORDERER_EXAMINES_ROW: &str = "orderer_examines";

/// Whether a job's report is examined by its orderer: the settings row where it says `true` or `false`, else the
/// policy's default.
pub async fn orderer_examines(db: &impl sea_orm::ConnectionTrait) -> bool {
  match crate::queue::settings::get(db, ORDERER_EXAMINES_ROW).await.ok().flatten().as_deref() {
    Some("true") => true,
    Some("false") => false,
    _ => JOB_REVIEW.orderer_examines,
  }
}

/// The review agency makes itself where the orderer examines nothing (docs/job-review.md, 「The checks」): a report is
/// answered with the policy's question to the worker; an answer ending on the done mark, or the owner's ruling,
/// passes the work; an answer naming what only the owner can settle, what waits only outside the worker's reach,
/// or work still left once the stage took every turn of going on the policy allows goes to the orderer; any other
/// answer sends the worker on.
pub async fn self_review(ground: Arc<Ground>, sessions: Option<crate::herdr_backend::Shared>) {
  let db = &ground.db;

  if orderer_examines(db).await {
    return;
  }

  let Ok(rows) = all(
    db,
    &format!(
      r#"SELECT "id", "review_told" FROM "jobs" WHERE "state" = 'reviewing' AND "review_check" IS NOT NULL
           AND "review_turn" IS NULL AND "review_question" IS NULL AND "review_told" IS NOT NULL
           AND NOT EXISTS (SELECT 1 FROM "notices" WHERE "route" <> 'withdrawal'
             AND "key" = '{CHECK_OWED}' || "jobs"."item_id"::text)
         ORDER BY "id""#
    ),
    vec![],
  )
  .await
  else {
    return;
  };

  for row in rows {
    let Ok(id) = row.try_get::<i64>("", "id") else { continue };
    let Ok(told) = row.try_get::<String>("", "review_told") else { continue };
    let Ok(told) = serde_json::from_str::<Told>(&told) else { continue };
    let done = told
      .words
      .trim_end()
      .lines()
      .last()
      .is_some_and(|line| line.trim() == JOB_REVIEW.done_mark);
    let opens = |mark: &str| told.words.lines().any(|line| line.trim_start().starts_with(mark));

    // An answer naming what only the owner can settle goes to the orderer, who settles what it can and puts the
    // rest to him (docs/job-review.md, 「The checks」).
    if matches!(told.heard, Heard::Answer) && opens(&JOB_REVIEW.owner_mark) {
      let Ok(standing) = standing(db, id).await else { continue };

      tell_check(db, ground.vars(), id, &standing, told.heard, &told.words).await;
      println!("job {id}: its answer names what only the owner can settle, so its orderer examines it");
      continue;
    }

    // An answer still leaving work undone is not asked again where what is left waits only on an event outside the
    // worker's reach, or where the stage already took every turn of going on the policy allows: the orderer takes
    // it, told why above the answer (docs/job-review.md, 「The checks」).
    if matches!(told.heard, Heard::Answer) && !done {
      let Ok(standing) = standing(db, id).await else { continue };
      let turns = standing.round - 1;
      let why = if opens(&JOB_REVIEW.waits_mark) {
        Some(JOB_REVIEW.self_handed_waits.clone())
      } else if turns >= JOB_REVIEW.self_go_on_limit {
        Some(fill_marks(&JOB_REVIEW.self_handed_turns, &[("turns", &turns.to_string())]))
      } else {
        None
      };

      if let Some(why) = why {
        tell_check(db, ground.vars(), id, &standing, told.heard, &format!("{why}\n\n{}", told.words)).await;
        println!(
          "job {id}: its answer still leaves work undone and is not asked again, so its orderer examines it"
        );
        continue;
      }
    }

    let (action, text) = match told.heard {
      Heard::Report => (Action::Ask, JOB_REVIEW.self_question.as_str()),
      Heard::Answer if !done => (Action::GoOn, JOB_REVIEW.self_go_on_turn.as_str()),
      Heard::Answer | Heard::Ruling => (Action::Pass, ""),
    };
    let handed = Handed {
      text,
      corrected: "",
      mends: vec![],
      behind: None,
    };

    match acted(ground.clone(), sessions.clone(), &JOB_REVIEW.actor, id, action, handed).await {
      Ok(_) => println!("job {id}: agency's own review made its move ({action:?})"),
      Err(why) => eprintln!("job {id}: agency's own review made no move: {}", why.error),
    }
  }
}

/// The reports whose record stands at a check the policy holds not, passed as they stand (docs/job-review.md,
/// 「The checks」): a job under review outlives the policy its check was read from, and no orderer is told of a
/// check that does not stand. Read at the pace the reviews that wait are read, so a replacement of agency takes
/// them on.
pub async fn pass_unheld_checks(ground: Arc<Ground>, sessions: Option<crate::herdr_backend::Shared>) {
  let db = &ground.db;
  let rows = match all(
    db,
    r#"SELECT "id", "review_check" FROM "jobs" WHERE "state" = 'reviewing' AND "review_check" IS NOT NULL
         AND "review_turn" IS NULL AND "review_question" IS NULL"#,
    vec![],
  )
  .await
  {
    Ok(rows) => rows,
    Err(why) => {
      eprintln!("job review: the checks the reviewing jobs stand on were not read: {}", why.detail);
      return;
    }
  };

  for row in rows {
    let Ok(id) = row.try_get::<i64>("", "id") else { continue };
    let Ok(check) = row.try_get::<String>("", "review_check") else { continue };

    if JOB_REVIEW.holds(&check) {
      continue;
    }

    let Ok(mut standing) = standing(db, id).await else { continue };
    let item = standing.item;
    let owed = check_owed(db, item).await;

    // The plan is read and judged before the pass is recorded, as it is for the orderer's own pass: where it
    // cannot be read or stands open at its last step, this round leaves the row for the next.
    let plan = match plan_for(&ground, id, &mut standing, None).await {
      Ok(Some(plan)) => plan,
      Ok(None) => continue,
      Err(why) => {
        eprintln!(
          "job {id}: its plan was not read for the check {check} the policy holds not: {}",
          why.error
        );

        continue;
      }
    };

    entry(
      ground.vars(),
      id,
      &standing,
      "pass",
      &fill_marks(&JOB_REVIEW.unheld_pass, &[("check", &check)]),
      &JOB_REVIEW.actor,
      json!({ "check": check }),
    )
    .await;

    if let Err(why) = passed(ground.clone(), sessions.clone(), &JOB_REVIEW.actor, id, standing, plan).await
    {
      eprintln!("job {id}: its review's unheld check {check} was not passed over: {}", why.error);

      continue;
    }

    check_moved(db, ground.vars(), item, owed).await;
    println!("job {id}: its review's check {check}, which the policy holds not, passed as it stood");

    if let Ok((member, _)) = job(db, id).await {
      publish(&ground, "job.changed", member);
    }
  }
}

/// The stage of an item's work order that first works on the live system, where the order marks one; none where
/// the order is not saved, marks none, or does not answer.
pub(crate) async fn live_stage(vars: &BTreeMap<String, String>, item: i64) -> Option<i64> {
  let service = service_of(vars)?;
  let order = call(&service, Method::GET, &format!("/items/{item}/work-order"), None)
    .await
    .map_err(|why| {
      eprintln!("item #{item}: its work order was not read for its live stage: {why}");
    })
    .ok()?;

  order["liveStage"].as_i64()
}

// Where the item's closes stand: its record, every entry of it.
async fn standing_record(vars: &BTreeMap<String, String>, item: i64) -> Result<Vec<closes::Close>, String> {
  let service = service_of(vars).ok_or("no job service is named")?;

  call(&service, Method::GET, &format!("/items/{item}"), None)
    .await
    .map(|item| closes::of(&item))
}

// Where the job's change still stands outside the main branch of the repository it belongs to: each checkout it
// holds whose head that main does not hold, by the name its close writes its record under. A git reading that
// cannot be made holds no work back: the close is not owed, and a close the worker asks for is answered by the
// job service's own refusal.
async fn unmerged(db: &DatabaseConnection, job: i64, assignment: i64) -> Vec<closes::Close> {
  use crate::watches::deploy_flush::Deployments as _;

  let mut owed = Vec::new();

  for (repository, checkout) in held_checkouts(db, job, assignment).await {
    let Ok(head) = read_head(&checkout).await else { continue };
    let Ok(main) = deploy_flush::Testbed.main_commit(&checkout).await else { continue };

    if crate::watches::machine_turn::held_by(&checkout, &head, &main).await == Some(true) {
      continue;
    }

    owed.push(closes::Close {
      repository: Some(repository),
      phase: closes::OPEN.to_owned(),
      commit: Some(head),
    });
  }

  owed
}

// The checkouts the job holds, each with the repository name its close writes under: the name its testbed
// declaration gives, else the name of the repository row its path stands on.
async fn held_checkouts(
  db: &DatabaseConnection,
  job: i64,
  assignment: i64,
) -> Vec<(String, std::path::PathBuf)> {
  let mut held = Vec::new();

  for name in checkout_names(db, job, assignment).await {
    let Ok(Some(path)) = crate::worker_session::records::checkout_path(db, &name).await else {
      continue;
    };
    let path = std::path::PathBuf::from(&path);
    let repository = crate::watches::machine_turn::declared_name(&path).unwrap_or_else(|| name.clone());

    held.push((repository, path));
  }

  held
}

/// The names of the checkouts the job holds: the one its own assignment took and every one lent to it while it
/// runs. A loan is read by the job's own holder name, never by the holder of its own assignment — that holder is
/// the seat or a supervisor, which may hold several jobs at the same time, so reading the loans by it would pull
/// in another job's checkout and miss this job's. The two readings `verbs::job_guard::checkouts` and
/// `control::loans` make are these (docs/job-review.md, 「The close's turn」).
pub async fn checkout_names(db: &DatabaseConnection, job: i64, assignment: i64) -> Vec<String> {
  let mut names: Vec<String> = Vec::new();

  let own = one(
    db,
    r#"SELECT "worker_name" FROM "assignments" WHERE "id" = $1"#,
    vec![assignment.into()],
  )
  .await
  .ok()
  .flatten()
  .and_then(|row| row.try_get::<String>("", "worker_name").ok());

  if let Some(name) = own {
    names.push(name);
  }

  match all(
    db,
    r#"SELECT "worker_name" FROM "assignments"
        WHERE "holder_name" = $1 AND "state" IN ('held', 'running')"#,
    vec![format!("{JOB_HOLDER}{job}").into()],
  )
  .await
  {
    Ok(rows) => {
      for row in rows {
        let Ok(name) = row.try_get::<String>("", "worker_name") else { continue };

        if !names.contains(&name) {
          names.push(name);
        }
      }
    }
    Err(why) => eprintln!("job {job}'s loans were not read: {}", why.detail),
  }

  names
}

// The commit a checkout stands at.
async fn read_head(checkout: &std::path::Path) -> Result<String, String> {
  let output = tokio::process::Command::new("git")
    .args(["rev-parse", "HEAD"])
    .current_dir(checkout)
    .stdin(std::process::Stdio::null())
    .output()
    .await
    .map_err(|why| format!("git did not run: {why}"))?;

  if !output.status.success() {
    return Err(String::from_utf8_lossy(&output.stderr).trim().to_owned());
  }

  Ok(String::from_utf8_lossy(&output.stdout).trim().to_owned())
}

// The review ended on a work order that finished: the item's review keeps the line, the stage column is
// let go, and the job ends told to its orderer as any review's end is, with nothing further to ask a turn
// for (docs/job-review.md, Stages).
async fn end_on_close(
  ground: &Ground,
  id: i64,
  standing: &mut Standing,
  stage: i64,
) -> Result<(), Refused> {
  let words = fill_marks(&JOB_REVIEW.closed_over, &[("stage", &stage.to_string())]);

  standing.state = "ended".to_owned();
  standing.stage = None;

  run(
    &ground.db,
    r#"UPDATE "jobs" SET "review_stage" = NULL, "review_round" = 1 WHERE "id" = $1"#,
    vec![id.into()],
  )
  .await?;
  entry(ground.vars(), id, standing, "accepted", &words, &JOB_REVIEW.actor, json!({})).await;
  println!("job {id}: {}", words.trim());
  written_end(ground, id, "ended", None, Some(words), None).await;

  Ok(())
}

/// The writing that carries a job on from one report to its next turn: its row stands at the review's position as
/// `standing` holds it — the plan it runs on, the stage under way or none for the final report, its round, the
/// count of times its work went back, what the review waits on — and the turn goes out with all of it, in one
/// statement. A verdict cut off between the two would leave the job standing at a stage whose report still owed
/// its examination, at a round its turn already left behind, or with its work counted as sent back and no rework
/// going out (docs/job-review.md, 「The checks」). Only a question's turn leaves the check due standing: the same
/// report is examined again once its answer comes back, where every other verdict lets go of it and the report the
/// turn brings comes with a check of its own.
async fn carried_out(
  ground: Arc<Ground>,
  sessions: Option<crate::herdr_backend::Shared>,
  id: i64,
  standing: &Standing,
  kind: &str,
  words: String,
) -> Result<(), Refused> {
  let words = under(head(ground.vars(), standing.item, standing.stage, &standing.stages).await, words);

  run(
    &ground.db,
    r#"UPDATE "jobs" SET "review_stages" = $1, "review_stage" = $2, "review_round" = $3, "rejections" = $4,
         "review_waits" = $5, "review_turn" = $6,
         "review_check" = CASE WHEN $6 = 'question' THEN "review_check" END, "turn_words" = $7
       WHERE "id" = $8"#,
    vec![
      serde_json::to_string(&standing.stages).unwrap_or_default().into(),
      standing.stage.into(),
      standing.round.into(),
      standing.rejections.into(),
      standing.waits.clone().into(),
      kind.into(),
      words.clone().into(),
      id.into(),
    ],
  )
  .await?;

  carry(ground, sessions, id, standing, words).await;

  Ok(())
}

// The turn the review asked for, carried apart from the answer.
async fn carry(
  ground: Arc<Ground>,
  sessions: Option<crate::herdr_backend::Shared>,
  id: i64,
  standing: &Standing,
  words: String,
) {
  let turn = Turn {
    words,
    resume: standing.session.clone(),
  };
  let standing = standing.clone();

  tokio::spawn(async move { gone_out(ground, sessions, id, &standing, turn).await });
}

// A turn the review asked for carried: the job's checkout taken again first where it gave it up, the job written
// running, and the turn carried as the job's first turn is.
async fn gone_out<S: agent_session::Sessions + 'static>(
  ground: Arc<Ground>,
  sessions: Option<Arc<S>>,
  id: i64,
  standing: &Standing,
  turn: Turn,
) {
  if standing.parked && !reclaimed(&ground, id, standing.assignment, &standing.worker).await {
    return;
  }

  if let Err(why) = run(
    &ground.db,
    r#"UPDATE "jobs" SET "state" = 'running' WHERE "id" = $1 AND "state" = 'reviewing'"#,
    vec![id.into()],
  )
  .await
  {
    eprintln!("job {id}: its review's turn was not started: {}", why.detail);
    return;
  }

  carry_review_turn(ground, sessions, id, turn).await;
}

/// A turn the review asked for that had not gone out when agency restarted, carried again from the words the job
/// keeps (docs/api.md, 「assignments and jobs」): its checkout taken again where the job had still to take it,
/// and the turn carried on the session the job's last turn left, as it would have gone out.
pub async fn resumed_turn<S: agent_session::Sessions + 'static>(
  ground: Arc<Ground>,
  sessions: Option<Arc<S>>,
  id: i64,
) {
  let words = store::one(&ground.db, r#"SELECT "turn_words" FROM "jobs" WHERE "id" = $1"#, vec![id.into()])
    .await
    .ok()
    .flatten()
    .and_then(|row| row.try_get::<Option<String>>("", "turn_words").ok().flatten());
  let (Ok(standing), Some(words)) = (standing(&ground.db, id).await, words) else {
    eprintln!("job {id}: the turn its review asked for could not be read again");
    return;
  };
  let turn = Turn {
    words,
    resume: standing.session.clone(),
  };

  gone_out(ground, sessions, id, &standing, turn).await;
}

// How often a job that gave its checkout up looks again whether the checkout is free.
const RECLAIM_LOOK: std::time::Duration = std::time::Duration::from_secs(5);

// The checkout a parked job gave up taken again for it, once no other hold or job stands on it, however long
// that takes (docs/job-review.md, 「The owner's word」). False where the job was stopped while it waited.
async fn reclaimed(ground: &Ground, id: i64, assignment: i64, worker: &str) -> bool {
  let db = &ground.db;

  loop {
    if crate::control::work::called_off(ground, id).await {
      return false;
    }

    let taken = run(
      db,
      r#"UPDATE "assignments" SET "state" = 'running', "changed_at" = $1
         WHERE "id" = $2
           AND NOT EXISTS (SELECT 1 FROM "assignments" a
                 WHERE a."worker_name" = $3 AND a."id" <> $2 AND a."state" IN ('held', 'running'))
           AND NOT EXISTS (SELECT 1 FROM "jobs" j
                 WHERE j."worker_name" = $3 AND j."id" <> $4
                   AND (j."state" IN ('starting', 'running') OR (j."state" = 'reviewing' AND NOT j."review_parked")))"#,
      vec![crate::now_ms().into(), assignment.into(), worker.to_owned().into(), id.into()],
    )
    .await;

    match taken {
      Ok(1..) => break,
      Ok(0) => {}
      Err(why) => eprintln!("job {id}: its checkout {worker} could not be taken again yet: {}", why.detail),
    }

    tokio::time::sleep(RECLAIM_LOOK).await;
  }

  if let Err(why) =
    run(db, r#"UPDATE "jobs" SET "review_parked" = false WHERE "id" = $1"#, vec![id.into()]).await
  {
    eprintln!("job {id}: its checkout was taken again but not marked: {}", why.detail);
  }

  println!("job {id}: took its checkout {worker} again");

  true
}

// The work put to the owner: the escalation written and the owner's question asked on the item.
async fn escalated(
  ground: &Ground,
  agent: &str,
  id: i64,
  standing: &Standing,
  text: &str,
) -> Result<i64, Refused> {
  let check = standing.check.clone().unwrap_or_default();
  // The escalation is the supervisor's own move, so it asks the owner under the supervisors' token, the one the job
  // service lets ask a person. The deployment's shared token names no caller and is never put in its place: asked
  // with it, the service would open the question for the supervisor instead, which answers nobody.
  let Some(service) = JobService::of_supervisor(ground.vars()) else {
    return Err(refused(
      StatusCode::BAD_GATEWAY,
      "upstream-failed",
      "no supervisors' token is named to put the work to the owner: name BMO_JOB_CHAT_TOKEN, or \
       BMO_JOB_CHAT_TOKEN_FILE holding a file that does"
        .to_owned(),
    ));
  };
  let ask = fill_marks(
    &JOB_REVIEW.question_text,
    &[
      ("words", text),
      ("job", &id.to_string()),
      ("rejections", &standing.rejections.to_string()),
    ],
  );
  let question = json!({
    "askerName": JOB_REVIEW.actor,
    "itemId": standing.item,
    "addressee": "person",
    "text": under(head(ground.vars(), standing.item, standing.stage, &standing.stages).await, ask),
    "choices": [JOB_REVIEW.send_back, JOB_REVIEW.take_it],
    "waitMs": JOB_REVIEW.owner_wait_seconds * 1000,
  });
  let upstream = |why| refused(StatusCode::BAD_GATEWAY, "upstream-failed", why);
  let number = match waiting_question(&service, &question).await.map_err(upstream)? {
    Some(number) => number,
    None => call(&service, reqwest::Method::POST, "/questions", Some(&question))
      .await
      .map_err(upstream)?["id"]
      .as_i64()
      .ok_or_else(|| upstream("the job service answered the owner's question with no number".to_owned()))?,
  };

  entry(
    ground.vars(),
    id,
    standing,
    "escalation",
    text,
    agent,
    json!({ "check": check, "question": number.to_string() }),
  )
  .await;
  run(
    &ground.db,
    r#"UPDATE "jobs" SET "review_question" = $1 WHERE "id" = $2"#,
    vec![number.into(), id.into()],
  )
  .await?;
  println!("job {id}: its work was put to the owner as question #{number}");

  Ok(number)
}

// The question on the item still waiting for an answer that asks what `question` asks — the same asker, words
// and choices — where one stands: an escalation made again after its question landed but its answer did not
// takes that one, so the owner is asked once and told once.
async fn waiting_question(service: &JobService, question: &Value) -> Result<Option<i64>, String> {
  let Some(item) = question["itemId"].as_i64() else {
    return Ok(None);
  };
  let page =
    call(service, reqwest::Method::GET, &format!("/questions?itemId={item}&limit=500"), None).await?;
  let asks_the_same = |standing: &&Value| {
    matches!(standing["state"].as_str(), Some("open" | "paused"))
      && ["askerName", "text", "choices"].iter().all(|field| standing[field] == question[field])
  };

  Ok(
    page["items"]
      .as_array()
      .into_iter()
      .flatten()
      .rev()
      .find(asks_the_same)
      .and_then(|one| one["id"].as_i64()),
  )
}

// The job whose work waits on the owner's question, where one does.
async fn waiting_on(db: &DatabaseConnection, question: i64) -> Option<i64> {
  one(
    db,
    r#"SELECT "id" FROM "jobs" WHERE "review_question" = $1 AND "state" = 'reviewing' ORDER BY "id" DESC LIMIT 1"#,
    vec![question.into()],
  )
  .await
  .ok()
  .flatten()
  .and_then(|row| row.try_get::<i64>("", "id").ok())
}

/// The owner's question past its due time (docs/job-review.md, 「The owner's word」): the job whose work waits on
/// it gives its checkout up, and its orderer is told to launch the work that can go now. The same event taken
/// again moves nothing more and owes the notice again, so a stop between the two leaves it owed. Fails only where
/// the notice could not be owed, so the event is taken again.
pub async fn question_due(
  db: &DatabaseConnection,
  vars: &BTreeMap<String, String>,
  question: i64,
) -> Result<(), String> {
  let Some(id) = waiting_on(db, question).await else {
    return Ok(());
  };
  let Ok(standing) = standing(db, id).await else {
    return Ok(());
  };

  if !standing.parked {
    if let Err(why) = run(
      db,
      r#"UPDATE "assignments" SET "state" = 'released', "changed_at" = $1 WHERE "id" = $2 AND "state" IN ('held', 'running')"#,
      vec![crate::now_ms().into(), standing.assignment.into()],
    )
    .await
    {
      eprintln!("job {id}: its checkout was not given up: {}", why.detail);
      return Ok(());
    }

    let _ = run(db, r#"UPDATE "jobs" SET "review_parked" = true WHERE "id" = $1"#, vec![id.into()]).await;
    println!(
      "job {id}: gave its checkout {} up while the owner's question #{question} waits",
      standing.worker
    );
  }

  if Receiver::of(vars).is_none() {
    return Ok(());
  }

  let (member, _) = job(db, id).await.map_err(|why| why.error)?;
  let orderer = crate::job_end::orderer(vars, &member).await;
  let order = fill_marks(
    &JOB_REVIEW.parked_order,
    &[
      ("job", &id.to_string()),
      ("question", &question.to_string()),
      ("worker", &standing.worker),
    ],
  );
  let order = under(head(vars, standing.item, standing.stage, &standing.stages).await, order);
  let body = instruction(
    "job-review-parked",
    standing.item,
    &orderer,
    format!("The job of item #{} gave its checkout up", standing.item),
    order,
  );

  outbox::owe(db, vars, Notice::instruction(body, Keep::Once))
    .await
    .map_err(|why| format!("job {id}: its checkout given up was not owed: {why}"))
}

/// The owner's settling answer to a job's question (docs/job-review.md, 「The owner's word」): written as the
/// round's ruling, and told to the orderer as the check due, with the owner's words.
pub async fn ruled(db: &DatabaseConnection, vars: &BTreeMap<String, String>, reply: &Value) {
  let Some(question) = reply["questionId"].as_i64() else {
    return;
  };
  let Some(id) = waiting_on(db, question).await else {
    return;
  };
  let Ok(mut standing) = standing(db, id).await else {
    return;
  };
  let words = [reply["choice"].as_str(), reply["text"].as_str()]
    .into_iter()
    .flatten()
    .map(str::trim)
    .filter(|said| !said.is_empty())
    .collect::<Vec<_>>()
    .join("\n\n");
  let actor = reply["actorName"].as_str().unwrap_or("owner");

  if let Err(why) = run(
    db,
    r#"UPDATE "jobs" SET "review_question" = NULL, "review_told" = $2 WHERE "id" = $1"#,
    vec![id.into(), Told::now(Heard::Ruling, &words).into()],
  )
  .await
  {
    eprintln!("job {id}: the owner's answer was not taken: {}", why.detail);
    return;
  }

  standing.question = None;
  entry(
    vars,
    id,
    &standing,
    "ruling",
    &words,
    actor,
    json!({ "question": question.to_string() }),
  )
  .await;
  tell_check(db, vars, id, &standing, Heard::Ruling, &words).await;
}
