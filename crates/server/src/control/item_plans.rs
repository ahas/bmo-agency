//! The steps of an item that its work has not begun, written by its orderer (docs/job-review.md, 「Stages」,
//! `docs/api.md`, 「assignments and jobs」): the steps that follow the work, saved as the item's work order behind
//! the steps it has reached, with the marks of the plan in the same save. The pass that passes a stage writes a
//! plan the same way, in its own call (`crate::job_review`).

use axum::http::{Method, StatusCode};
use axum::response::Response;
use bmo_agency_client::{ItemPlanAsk, ItemPlanned, PlanStep};
use serde_json::{Value, json};

use super::{Call, Refused, Route, answer};
use crate::places::Ground;
use crate::queue::orderer::JobService;
use crate::turn_marks;

/// One step of the plan as its task holds it: where it stands, its words, the repository it changes, whether its
/// work is examined as it ends, and whether the work has reached it.
struct Task {
  stage: i64,
  words: String,
  repository: Option<String>,
  examined: bool,
  reached: bool,
}

/// The item's plan and its tasks as they stand: where the item holds no work order, its own title and brief, which
/// are what a new order is made of.
pub(super) struct Standing {
  order: Option<Value>,
  item: Value,
  /// How many steps the standing plan holds: where it holds none, no stage of it has been reached and nothing
  /// lies behind it to be written.
  holds: i64,
  steps: Vec<Task>,
}

impl Standing {
  /// The stage of the plan the work has reached: the last of its steps whose task is `done`, `skipped` or
  /// `current`, and none where no step holds work. Every step behind it is not begun and may be written.
  pub(super) fn reached(&self) -> i64 {
    self
      .steps
      .iter()
      .filter(|task| task.reached)
      .map(|task| task.stage)
      .max()
      .unwrap_or_default()
  }

  /// The step at `stage`, whole as its task holds it.
  fn kept(&self, stage: i64) -> Option<PlanStep> {
    self
      .steps
      .iter()
      .find(|task| task.stage == stage)
      .map(|task| PlanStep::whole(&task.words, task.repository.clone(), task.examined))
  }

  /// The purpose and directive a save is written with: the standing order's own, or, where the order is being
  /// made, the item's title and what its work is to reach — its goal, or the one text of an item raised before a
  /// goal was a field. These two are written once, as the order is made: a later rewrite of the item's goal leaves
  /// the order's directive standing (bmo-job's `docs/api.md`, 「Work orders and tasks」).
  fn head(&self) -> (String, String) {
    let order = self.order.clone().unwrap_or_else(|| self.item.clone());

    (
      order["purpose"]
        .as_str()
        .or_else(|| order["title"].as_str())
        .unwrap_or_default()
        .to_owned(),
      order["directive"]
        .as_str()
        .filter(|said| !said.trim().is_empty())
        .map(str::to_owned)
        .unwrap_or_else(|| crate::item_words::goal(&self.item).to_owned()),
    )
  }
}

/// What an orderer names for a plan: the steps that follow the work and the plan's two marks, each left out standing
/// as it stands.
pub struct Given {
  /// None where the orderer named no steps, which leaves every step standing and moves only the marks it names;
  /// `Some` of an empty list takes every step behind the work out.
  pub steps: Option<Vec<PlanStep>>,
  pub open: Option<bool>,
  pub live_stage: Option<Option<i64>>,
}

impl Given {
  /// A call that names neither steps nor marks, which would save the plan exactly as it stands.
  pub fn empty(&self) -> bool {
    self.steps.is_none() && self.open.is_none() && self.live_stage.is_none()
  }

  /// The steps as the orderer named them, each trimmed and none left standing without words.
  pub fn taken(steps: Option<Vec<PlanStep>>) -> Option<Vec<PlanStep>> {
    steps.map(|given| given.iter().filter_map(PlanStep::trimmed).collect())
  }
}

/// The plan as this save leaves it: the steps the work has reached, whole as their tasks hold them, then the steps
/// the orderer named. None where no steps were named, which saves the marks alone over the plan that stands.
pub(super) fn whole(standing: &Standing, through: i64, given: &Given) -> Option<Vec<PlanStep>> {
  let tail = given.steps.clone()?;
  let mut plan: Vec<PlanStep> = (1..=through).filter_map(|stage| standing.kept(stage)).collect();

  plan.extend(tail);

  Some(plan)
}

/// Why a plan is refused where two of its steps are written alike: the job service takes a repeated title once, at
/// its first place, since a step's title names its task, so the second of the two would stand nowhere in the plan
/// the orderer thinks it saved.
pub(super) fn refuse_repeated(steps: &[PlanStep]) -> Option<Refused> {
  let mut seen: Vec<&str> = Vec::new();

  let repeated = steps.iter().map(PlanStep::words).find(|words| {
    let twice = seen.contains(words);

    if !twice {
      seen.push(words);
    }

    twice
  });

  repeated.map(|words| {
    Refused::new(
      StatusCode::BAD_REQUEST,
      format!(
        "Two steps of the plan are written alike ({words}). A step's title names its task, and the job service \
         takes a repeated title once: write one of the two in other words."
      ),
    )
    .with_code("bad-request")
  })
}

/// The item's plan, its tasks and, where it holds no plan yet, the item itself (docs/job-review.md, 「Stages」).
/// A read that cannot be made is the service's failure, never a plan of none.
pub(super) async fn standing(service: &JobService, item: i64) -> Result<Standing, Refused> {
  let read = |why: String| upstream(format!("item #{item}'s plan was not read: {why}"));
  let order = service.work_order(item).await.map_err(read)?;
  let steps = match &order {
    Some(order) => {
      let tasks = service
        .read(&format!("/items/{item}/work-order/tasks"), &[])
        .await
        .map_err(|why| upstream(format!("item #{item}'s tasks were not read: {why}")))?;
      // The plan the order answers bounds what a task reaches: a task standing beyond it belongs to no step.
      let held = order["steps"].as_array().map_or(0, Vec::len) as i64;

      tasks["items"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|task| {
          let stage = task["stage"].as_i64()?;

          (stage <= held).then(|| Task {
            stage,
            words: task["title"].as_str().unwrap_or_default().to_owned(),
            repository: task["repository"].as_str().map(str::to_owned),
            examined: task["examined"].as_bool().unwrap_or(true),
            reached: matches!(task["state"].as_str(), Some("done") | Some("skipped") | Some("current")),
          })
        })
        .collect()
    }
    None => vec![],
  };
  let holds = order.as_ref().and_then(|order| order["steps"].as_array()).map_or(0, Vec::len) as i64;
  let item_body = match &order {
    Some(_) => Value::Null,
    None => service.item(item).await.map_err(read)?.ok_or_else(|| no_item(item))?,
  };

  Ok(Standing {
    order,
    item: item_body,
    holds,
    steps,
  })
}

/// The plan saved: the steps the work has reached stand before those the orderer named, and `open` and `liveStage`
/// go with them in the same save (docs/job-review.md, 「Stages」). `through` is the stage the named steps follow:
/// the last one the work reached where the caller does not name one, or the one a pass is letting go of. The job
/// service is asked on the supervisors' own caller, since a leased item's steps move only from a caller its
/// settings mark as supervising the work.
pub async fn save(
  ground: &Ground,
  item: i64,
  through: Option<i64>,
  given: Given,
) -> Result<ItemPlanned, Refused> {
  let Some(service) = JobService::of_supervisor(ground.vars()) else {
    return Err(no_caller(item));
  };
  let standing = standing(&service, item).await?;
  let through = through.unwrap_or_else(|| standing.reached());

  // A write follows a stage the plan holds. Over an item holding no plan there is no such stage, and the steps
  // named would take places the job's turns do not count: that plan is written by `agency/plan_steps` first.
  if standing.holds < through {
    return Err(
      Refused::new(
        StatusCode::BAD_REQUEST,
        format!(
          "item #{item} holds no step at stage {through}, so no step follows it: its plan is written by \
           `agency/plan_steps` first."
        ),
      )
      .with_code("bad-request"),
    );
  }

  let plan = whole(&standing, through, &given);

  if given.empty() {
    return Err(unsaid(item));
  }

  if plan.is_none() && standing.order.is_none() {
    return Err(no_order(item));
  }

  let mut body = json!({});

  if let Some(plan) = &plan {
    if let Some(repeated) = refuse_repeated(plan) {
      return Err(repeated);
    }

    body["steps"] = json!(plan);
  }

  if let Some(open) = given.open {
    body["open"] = json!(open);
  }

  if let Some(live_stage) = given.live_stage {
    body["liveStage"] = match live_stage {
      Some(stage) => json!(stage),
      None => Value::Null,
    };
  }

  // Where the item holds no work order the plan named is its whole plan, under the item's own title and brief as
  // its purpose and directive, and the order is made `saved`; where one stands the plan is changed as a merge
  // patch, which is what lets a call name its steps, or its marks, alone.
  let (method, path) = if standing.order.is_some() {
    (Method::PATCH, format!("/items/{item}/work-order"))
  } else {
    let (purpose, directive) = standing.head();

    body["purpose"] = json!(purpose);
    body["directive"] = json!(directive);
    body["state"] = json!("saved");

    (Method::PUT, format!("/items/{item}/work-order"))
  };
  let (status, answered) = service
    .asked(method, &path, Some(&body))
    .await
    .map_err(|why| upstream(format!("item #{item}'s plan was not saved: {why}")))?;

  if !(200..=299).contains(&status) {
    // The service keeps the plan, so its status, its code and its sentence are what the orderer has to work with:
    // it names the step the work reached, the field a plan may not end on, or the mark naming no step.
    let said = answered["error"].as_str().map_or_else(|| status.to_string(), str::to_owned);
    let refused = Refused::new(StatusCode::from_u16(status).unwrap_or(StatusCode::BAD_GATEWAY), said);

    return Err(match answered["code"].as_str() {
      Some(code) => refused.with_code(code),
      None => refused.with_code("upstream-failed"),
    });
  }

  Ok(planned(item, &answered))
}

/// The plan as the job service answered it, its steps by their words.
pub fn planned(item: i64, order: &Value) -> ItemPlanned {
  ItemPlanned {
    item,
    steps: order["steps"]
      .as_array()
      .into_iter()
      .flatten()
      .filter_map(Value::as_str)
      .map(str::to_owned)
      .collect(),
    open: order["open"].as_bool().unwrap_or(false),
    live_stage: order["liveStage"].as_i64(),
  }
}

/// The job service could not be reached, or answered without a code of its own to keep.
pub(super) fn upstream(why: String) -> Refused {
  Refused::new(StatusCode::BAD_GATEWAY, why).with_code("upstream-failed")
}

/// Why no plan can be saved where the deployment names no caller that supervises the work: a leased item's steps
/// move only from that caller, so the deployment's shared token is never put in its place.
pub(super) fn no_caller(item: i64) -> Refused {
  Refused::new(
    StatusCode::BAD_GATEWAY,
    format!(
      "item #{item}'s plan waits: no supervisors' token is named to save it — name BMO_JOB_CHAT_TOKEN, or \
       BMO_JOB_CHAT_TOKEN_FILE holding a file that does. A leased item's steps move only from that caller."
    ),
  )
  .with_code("upstream-failed")
}

fn no_item(item: i64) -> Refused {
  Refused::new(
    StatusCode::NOT_FOUND,
    format!("no item {item} is filed, so no plan of it is to be written"),
  )
  .with_code("no-item")
  .with_recourse(
    None,
    Some("Read the item again; a plan is written only over an item the job service holds.".to_owned()),
  )
}

fn unsaid(item: i64) -> Refused {
  Refused::new(
    StatusCode::BAD_REQUEST,
    format!(
      "item #{item}'s plan: name the steps that follow the work, or its `open` or `liveStage`; naming nothing \
       saves the plan as it stands."
    ),
  )
  .with_code("bad-request")
  .with_recourse(
    None,
    Some("Name `steps` whole, each its words or an object of `title`, `repository` and `examined`.".to_owned()),
  )
}

/// Why a plan's marks alone are not saved over an item holding no work order: such an order is made whole, with
/// its steps, so naming a mark alone there would ask for an order of no steps.
fn no_order(item: i64) -> Refused {
  Refused::new(
    StatusCode::BAD_REQUEST,
    format!(
      "item #{item} holds no work order, which is made whole with its steps: name `steps` beside the marks, and \
       their places follow the steps the work reached."
    ),
  )
  .with_code("bad-request")
}

/// An item's steps that the work has not begun, written for the turn its orderer is carrying now.
pub struct WritePlan;

impl Route for WritePlan {
  const METHOD: Method = Method::POST;
  const PATH: &'static str = "/item-plans";

  async fn answer(&self, mut call: Call) -> Result<Response, Refused> {
    let ask: ItemPlanAsk = serde_json::from_value(call.body().await?).map_err(|why| {
      Refused::new(StatusCode::BAD_REQUEST, format!("an item's plan: {why}")).with_code("bad-request")
    })?;

    if turn_marks::of_caller(&ask.agent_name, ask.place.as_deref()).is_none() {
      return Err(
        Refused::new(
          StatusCode::CONFLICT,
          format!("{} is carrying no turn to write a plan for", ask.agent_name),
        )
        .with_code("no-turn"),
      );
    }

    let given = Given {
      steps: Given::taken(ask.steps),
      open: ask.open,
      live_stage: ask.live_stage,
    };

    if given.empty() {
      return Err(unsaid(ask.item_id));
    }

    let planned = save(call.ground(), ask.item_id, None, given).await?;

    Ok(answer(StatusCode::OK, serde_json::to_value(planned).unwrap_or_default()))
  }
}

crate::moved!(WritePlan);
