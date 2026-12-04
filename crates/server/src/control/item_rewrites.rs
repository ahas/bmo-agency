//! A further instruction put on an item filed already (docs/api.md, 「assignments and jobs」): its own words
//! rewritten, the words of the turn the instruction arrived in added to its conversation, and the steps its work
//! has not begun written again — asked of the job service once, so no reader ever sees a goal rewritten over a
//! plan that was not. The words a rewrite takes out of the item become one row of its history there, answered
//! where no job is launched from, and the save stops nothing that runs: what it leaves to the orderer's judgement
//! is answered with it.

use axum::http::{Method, StatusCode};
use axum::response::Response;
use bmo_agency_client::{ConversationPiece, ItemRewriteAsk, ItemRewritten, PlanStep};
use policy::fill_marks;
use policy::job_review::JOB_REVIEW;
use serde_json::{Value, json};

use super::item_filings::turn_words;
use super::item_plans::{Given, no_caller, planned, refuse_repeated, standing, upstream, whole};
use super::{Call, Refused, Route, answer};
use crate::queue::orderer::JobService;
use crate::turn_marks;

/// Why a rewrite naming neither an item's own word nor anything of its plan is refused: it would save the item
/// exactly as it stands, and steps alone are written by the plan's own road.
pub fn unsaid(item: i64) -> Refused {
  Refused::new(
    StatusCode::BAD_REQUEST,
    format!(
      "item #{item}'s instruction: name the goal or the background it rewrites, or the steps it writes behind the \
       work; naming nothing saves the item as it stands."
    ),
  )
  .with_code("bad-request")
  .with_recourse(
    None,
    Some(
      "Where only the plan moves, write it with `agency/plan_steps`; where the words move with it, name them here."
        .to_owned(),
    ),
  )
}

/// The job service's refusal of a save, kept as it came: its status, its code and its sentence, since the item
/// stands exactly where it stood and the orderer has the service's own words to work from.
fn refused(status: u16, answered: &Value, item: i64) -> Refused {
  let said = answered["error"].as_str().map_or_else(|| status.to_string(), str::to_owned);
  let refused = Refused::new(StatusCode::from_u16(status).unwrap_or(StatusCode::BAD_GATEWAY), said);

  match answered["code"].as_str() {
    Some(code) => refused.with_code(code),
    None => refused.with_code("upstream-failed").with_recourse(
      None,
      Some(format!("item #{item} stands as it stood; ask again once the job service answers.")),
    ),
  }
}

/// The body the job service is asked to save with: the words the instruction names, the pieces this turn added,
/// and the plan whole behind the work where the instruction names steps. A field the instruction leaves out is
/// written nowhere, which is what lets it stand; `liveStage` given null is written as null, and that clears the
/// mark (docs/api.md, 「assignments and jobs」).
pub fn save_of(
  actor: &str,
  ask: &ItemRewriteAsk,
  pieces: &[ConversationPiece],
  steps: &Option<Vec<PlanStep>>,
) -> Value {
  let mut body = json!({ "actorName": actor });

  if let Some(goal) = ask.goal.as_deref() {
    body["goal"] = json!(goal);
  }

  if let Some(background) = ask.background.as_deref() {
    body["background"] = json!(background);
  }

  if !pieces.is_empty() {
    body["conversation"] = json!(pieces);
  }

  if let Some(steps) = steps {
    body["steps"] = json!(steps);
  }

  if let Some(open) = ask.open {
    body["open"] = json!(open);
  }

  if let Some(live_stage) = ask.live_stage {
    body["liveStage"] = match live_stage {
      Some(stage) => json!(stage),
      None => Value::Null,
    };
  }

  body
}

/// A further instruction on an item, for the turn its orderer is carrying now.
pub struct RewriteItem;

impl Route for RewriteItem {
  const METHOD: Method = Method::POST;
  const PATH: &'static str = "/item-rewrites";

  async fn answer(&self, mut call: Call) -> Result<Response, Refused> {
    let ask: ItemRewriteAsk = serde_json::from_value(call.body().await?).map_err(|why| {
      Refused::new(StatusCode::BAD_REQUEST, format!("an item's further instruction: {why}"))
        .with_code("bad-request")
    })?;
    let Some(mark) = turn_marks::of_caller(&ask.agent_name, ask.place.as_deref()) else {
      return Err(
        Refused::new(
          StatusCode::CONFLICT,
          format!("{} is carrying no turn to put an instruction on an item for", ask.agent_name),
        )
        .with_code("no-turn"),
      );
    };

    let plan = Given {
      steps: Given::taken(ask.steps.clone()),
      open: ask.open,
      live_stage: ask.live_stage,
    };

    if ask.goal.is_none() && ask.background.is_none() && ask.conversation.is_empty() && plan.empty() {
      return Err(unsaid(ask.item_id));
    }

    let vars = call.ground().vars();

    // The words of this instruction's turn are read before anything is asked, so the item takes them with the
    // rewrite rather than a later reader guessing which turn asked for it.
    let (pieces, words_refused) = turn_words(vars, &ask.conversation, &mark).await;

    // An instruction that arrived as room words and whose words could not be read has nothing left to save: the
    // item is left standing and the orderer is told which reading failed.
    let nothing_else = pieces.is_empty() && ask.goal.is_none() && ask.background.is_none();

    if let (Some(why), true) = (words_refused.as_deref(), nothing_else) {
      return Err(
        Refused::new(
          StatusCode::BAD_GATEWAY,
          format!("item #{}'s instruction was not saved: {why}", ask.item_id),
        )
        .with_code("upstream-failed"),
      );
    }

    let Some(service) = JobService::of_supervisor(vars) else {
      return Err(no_caller(ask.item_id));
    };

    // The plan whole: every step the work has reached, whole as its task holds it, then those the instruction
    // names behind them (docs/job-review.md, 「Stages」).
    let standing = standing(&service, ask.item_id).await?;
    let steps = whole(&standing, standing.reached(), &plan);

    if let Some(steps) = &steps
      && let Some(repeated) = refuse_repeated(steps)
    {
      return Err(repeated);
    }

    let body = save_of(&ask.agent_name, &ask, &pieces, &steps);

    let path = format!("/items/{}/rewrites", ask.item_id);
    let (status, answered) = service
      .asked(Method::POST, &path, Some(&body))
      .await
      .map_err(|why| upstream(format!("item #{}'s instruction was not saved: {why}", ask.item_id)))?;

    if !(200..=299).contains(&status) {
      return Err(refused(status, &answered, ask.item_id));
    }

    // The plan is read back rather than answered from what was sent: the answer says what the item's work runs in
    // as the job service saved it, marks and all.
    let order = service
      .work_order(ask.item_id)
      .await
      .map_err(|why| upstream(format!("item #{}'s plan was not read: {why}", ask.item_id)))?
      .unwrap_or_default();
    let goal = crate::item_words::goal(&answered).to_owned();
    let owes = fill_marks(&JOB_REVIEW.rewrite_owes, &[("goal", goal.as_str())]);

    let rewritten = ItemRewritten {
      item: ask.item_id,
      title: answered["title"].as_str().unwrap_or_default().to_owned(),
      conversation: serde_json::from_value(answered["conversation"].clone()).unwrap_or_default(),
      plan: planned(ask.item_id, &order),
      background: crate::item_words::background(&answered).map(str::to_owned),
      running_work: answered["runningWork"].as_str().map(str::to_owned),
      words_refused,
      goal,
      owes,
    };

    Ok(answer(StatusCode::OK, serde_json::to_value(rewritten).unwrap_or_default()))
  }
}

crate::moved!(RewriteItem);
