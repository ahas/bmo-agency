//! A supervisor's background work as room state (docs/api.md, 「background-work」): what every supervisor's
//! program still runs after the send that launched it, read from the background records as they stand; one task
//! of it stopped outside any send, and what one task has written.

use axum::http::{Method, StatusCode};
use axum::response::Response;
use bmo_agency_client::BackgroundWorkStopAsk;
use policy::background_work::BACKGROUND_WORK;
use serde_json::json;

use super::{Call, Refused, Route, answer};
use crate::background_tasks::{
  OutputRefused, StopRefused, Want, programs_temp_root, read_output, stop_task,
};
use crate::watches::background_work::running_work;

/// The background work still running, of one room where the call names one.
pub struct BackgroundWorkList;

impl Route for BackgroundWorkList {
  const METHOD: Method = Method::GET;
  const PATH: &'static str = "/background-work";

  async fn answer(&self, call: Call) -> Result<Response, Refused> {
    let room = match call.query("roomId") {
      None => None,
      Some(room) => Some(
        room
          .trim()
          .parse::<i64>()
          .map_err(|_| Refused::new(StatusCode::BAD_REQUEST, "roomId is a whole number"))?,
      ),
    };
    let work = running_work(&call.data_root(), room);

    Ok(answer(StatusCode::OK, json!({ "items": work, "more": false })))
  }
}

crate::moved!(BackgroundWorkList);

fn task_of(call: &Call) -> Result<String, Refused> {
  call
    .param("task")
    .map(str::to_owned)
    .ok_or_else(|| Refused::new(StatusCode::BAD_REQUEST, "the path names a task").with_code("bad-request"))
}

/// One task still running stopped, with whatever its stop cannot leave running.
pub struct BackgroundWorkStop;

impl Route for BackgroundWorkStop {
  const METHOD: Method = Method::POST;
  const PATH: &'static str = "/background-work/{task}/stop";

  async fn answer(&self, mut call: Call) -> Result<Response, Refused> {
    let task = task_of(&call)?;
    let ask: BackgroundWorkStopAsk = serde_json::from_value(call.body().await?).map_err(|why| {
      Refused::new(StatusCode::BAD_REQUEST, format!("a background task's stop: {why}"))
        .with_code("bad-request")
    })?;

    match stop_task(&call.data_root(), &task, ask.reason.as_deref()).await {
      Ok(stopped) => Ok(answer(StatusCode::OK, json!(stopped))),
      Err(StopRefused::NotFound) => Err(
        Refused::new(
          StatusCode::NOT_FOUND,
          format!("no supervisor's program runs a background task {task}"),
        )
        .with_code("not-found"),
      ),
      Err(StopRefused::RunWorking(agent)) => Err(
        Refused::new(
          StatusCode::CONFLICT,
          format!(
            "{agent} is in a run, and task {task} is reached only by ending its program, which would cut it"
          ),
        )
        .with_code("run-working"),
      ),
    }
  }
}

crate::moved!(BackgroundWorkStop);

/// What one task has written: its last lines, or the whole of it within a bound.
pub struct BackgroundWorkOutputRead;

impl Route for BackgroundWorkOutputRead {
  const METHOD: Method = Method::GET;
  const PATH: &'static str = "/background-work/{task}/output";

  async fn answer(&self, call: Call) -> Result<Response, Refused> {
    let task = task_of(&call)?;
    let bad = |why: &str, field: &str| {
      Refused::new(StatusCode::BAD_REQUEST, why.to_owned())
        .with_code("bad-request")
        .with_field(field)
    };
    let all = match call.query("all").as_deref().map(str::trim) {
      None | Some("false") => false,
      Some("true") => true,
      Some(_) => return Err(bad("all is true or false", "all")),
    };
    let lines = match call.query("lines") {
      None => BACKGROUND_WORK.output_lines,
      Some(lines) => lines
        .trim()
        .parse::<i64>()
        .map_err(|_| bad("lines is a whole number", "lines"))?
        .clamp(1, BACKGROUND_WORK.output_most_lines as i64) as usize,
    };
    let want = if all { Want::All } else { Want::Last(lines) };

    match read_output(&call.data_root(), &programs_temp_root(), &task, want) {
      Ok(output) => Ok(answer(StatusCode::OK, json!(output))),
      Err(OutputRefused::NotFound) => Err(
        Refused::new(StatusCode::NOT_FOUND, format!("no background record launched a task {task}"))
          .with_code("not-found"),
      ),
      Err(OutputRefused::NoOutput) => Err(
        Refused::new(
          StatusCode::NOT_FOUND,
          format!("the output of task {task} cannot be reached from here"),
        )
        .with_code("no-output"),
      ),
    }
  }
}

crate::moved!(BackgroundWorkOutputRead);
