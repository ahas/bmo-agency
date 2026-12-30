//! A supervisor's background work as room state (docs/api.md, 「background-work」): what every supervisor's
//! program still runs after the send that launched it, read from the background records as they stand; one task
//! of it stopped outside any send, what one task has written, and a subagent's record as log lines.

use axum::http::{Method, StatusCode};
use axum::response::Response;
use bmo_agency_client::{AgentLogPage, BackgroundWorkStopAsk, LogLine};
use policy::background_work::BACKGROUND_WORK;
use serde_json::{Value, json};
use session_temps::programs_temp_root;

use super::run_log::PAGE;
use super::{Call, Refused, Route, answer};
use crate::access::Acting;
use crate::background_tasks::{
  Cursor, LinesRefused, OutputRefused, StopRefused, Want, read_lines, read_output, stop_task,
};
use crate::organisation::resources::{Reach, chain};
use crate::run_ledger;
use crate::watches::background_work::{find_task, running_work};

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

crate::moved!(BackgroundWorkList {
  id: "listBackgroundWork",
  summary: "The background work supervisors' programs still run.",
  params: [ROOM_ID_IN_QUERY],
  answers: [200: BackgroundWorkPage],
  codes: ["bad-request"],
});

fn task_of(call: &Call) -> Result<String, Refused> {
  call
    .param("task")
    .map(str::to_owned)
    .ok_or_else(|| Refused::new(StatusCode::BAD_REQUEST, "the path names a task").with_code("bad-request"))
}

fn bad_query(why: impl Into<String>, field: &str) -> Refused {
  Refused::new(StatusCode::BAD_REQUEST, why).with_code("bad-request").with_field(field)
}

fn unlaunched(task: &str) -> Refused {
  Refused::new(StatusCode::NOT_FOUND, format!("no background record launched a task {task}"))
    .with_code("not-found")
}

fn unreachable_output(task: &str) -> Refused {
  Refused::new(StatusCode::NOT_FOUND, format!("the output of task {task} cannot be reached from here"))
    .with_code("no-output")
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

crate::moved!(BackgroundWorkStop {
  id: "stopBackgroundWork",
  summary: "Stop one task of a supervisor's background work outside any send: a shell on this machine alone, any other task by ending its program, which takes every task of the program with it.",
  params: [TASK_IN_PATH],
  body: BackgroundWorkStopAsk,
  answers: [200: BackgroundWorkStopped],
  codes: ["bad-request", "not-found", "run-working"],
});

/// What one task has written: its last lines, or the whole of it within a bound.
pub struct BackgroundWorkOutputRead;

impl Route for BackgroundWorkOutputRead {
  const METHOD: Method = Method::GET;
  const PATH: &'static str = "/background-work/{task}/output";

  async fn answer(&self, call: Call) -> Result<Response, Refused> {
    let task = task_of(&call)?;
    let all = match call.query("all").as_deref().map(str::trim) {
      None | Some("false") => false,
      Some("true") => true,
      Some(_) => return Err(bad_query("all is true or false", "all")),
    };
    let lines = match call.query("lines") {
      None => BACKGROUND_WORK.output_lines,
      Some(lines) => lines
        .trim()
        .parse::<i64>()
        .map_err(|_| bad_query("lines is a whole number", "lines"))?
        .clamp(1, BACKGROUND_WORK.output_most_lines as i64) as usize,
    };
    let want = if all { Want::All } else { Want::Last(lines) };

    match read_output(&call.data_root(), &programs_temp_root(), &task, want) {
      Ok(output) => Ok(answer(StatusCode::OK, json!(output))),
      Err(OutputRefused::NotFound) => Err(unlaunched(&task)),
      Err(OutputRefused::NoOutput) => Err(unreachable_output(&task)),
    }
  }
}

crate::moved!(BackgroundWorkOutputRead {
  id: "readBackgroundWorkOutput",
  summary: "What one task of a supervisor's background work has written: its last lines, or the whole of it within a bound.",
  params: [
    TASK_IN_PATH,
    Param {
      name: "lines",
      place: "query",
      required: false,
      kind: "integer",
      description: "how many of the last lines",
    },
    Param {
      name: "all",
      place: "query",
      required: false,
      kind: "boolean",
      description: "the whole output, within a bound",
    },
  ],
  answers: [200: BackgroundWorkOutput],
  codes: ["bad-request", "not-found", "no-output"],
});

// Which lines a read of a subagent's record asks for, and how many at most, as the agent log's query says it.
fn page_of(call: &Call) -> Result<(Option<Cursor>, usize), Refused> {
  let number = |field: &str| {
    call
      .query(field)
      .map(|value| {
        value
          .trim()
          .parse::<i64>()
          .map_err(|_| bad_query(format!("{field} is a whole number"), field))
      })
      .transpose()
  };
  let cursor = match (number("before")?, number("after")?) {
    (Some(_), Some(_)) => return Err(bad_query("before and after are not given together", "before")),
    (Some(before), None) => Some(Cursor::Before(before)),
    (None, Some(after)) => Some(Cursor::After(after)),
    (None, None) => None,
  };
  let limit = number("limit")?.unwrap_or(PAGE).clamp(1, PAGE) as usize;

  Ok((cursor, limit))
}

/// A subagent's own record as log lines, in the shape and by the paging of one agent's log.
pub struct BackgroundWorkLinesRead;

impl Route for BackgroundWorkLinesRead {
  const METHOD: Method = Method::GET;
  const PATH: &'static str = "/background-work/{task}/lines";

  async fn answer(&self, call: Call) -> Result<Response, Refused> {
    let task = task_of(&call)?;
    let (cursor, limit) = page_of(&call)?;
    let data_root = call.data_root();
    // A member reaches the lines as they reach the agent's log; judged first, so no refusal below tells them
    // of a task they do not reach.
    let acting = Acting::of(&call).await?;

    if let Acting::Person(_) = acting {
      let agent = find_task(&data_root, &task).ok_or_else(|| unlaunched(&task))?.agent;
      let chain = chain(call.ground());

      if Reach::new(call.ground(), &chain, acting).reached_agents(&[agent]).await?.is_empty() {
        return Err(unlaunched(&task));
      }
    }

    let page = read_lines(&data_root, &task, cursor, limit).map_err(|why| match why {
      LinesRefused::NotFound => unlaunched(&task),
      LinesRefused::NoOutput => unreachable_output(&task),
      LinesRefused::NotSubagent => {
        Refused::new(StatusCode::NOT_FOUND, format!("task {task} is no subagent, so it keeps no log lines"))
          .with_code("no-lines")
      }
    })?;
    let agent = page.found.agent;
    let launch = page.found.task.launch;
    let ledger = match &launch.run {
      Some(unit) => run_ledger::of_unit(call.store(), &agent, unit).await?,
      None => None,
    };
    let chat = launch.room.as_deref().and_then(|room| room.parse::<i64>().ok());
    let items = page
      .lines
      .into_iter()
      .map(|held| LogLine {
        id: held.id,
        run_id: ledger.as_ref().map_or(0, |run| run.id),
        job_id: None,
        stage: None,
        agent_name: agent.clone(),
        kind: held.line.kind.to_owned(),
        text: held.line.text,
        at: held.at,
        fields: json!({
          "run": launch.run.as_deref().unwrap_or_default(),
          "chatId": chat,
          "name": held.line.name,
          "parent": held.line.parent,
          "reference": held.line.reference,
          "state": held.line.state,
          "truncated": held.truncated,
          "detail": null,
        }),
        metadata: held
          .line
          .metadata
          .and_then(|metadata| serde_json::from_str(&metadata.stringify()).ok())
          .unwrap_or(Value::Null),
        room_id: ledger.as_ref().map_or(chat, |run| run.chat_id),
        round: ledger.as_ref().and_then(|run| run.round.clone()),
        message_id: ledger.as_ref().and_then(|run| run.message_id),
      })
      .collect();

    Ok(answer(
      StatusCode::OK,
      json!(AgentLogPage {
        items,
        has_more: page.more,
        has_older: false,
      }),
    ))
  }
}

crate::moved!(BackgroundWorkLinesRead {
  id: "readBackgroundWorkLines",
  summary: "A background subagent's record as log lines: the newest page, or a page before or after an id.",
  params: [
    TASK_IN_PATH,
    Param {
      name: "before",
      place: "query",
      required: false,
      kind: "integer",
      description: "read the page before this line id",
    },
    Param {
      name: "after",
      place: "query",
      required: false,
      kind: "integer",
      description: "read the page after this line id",
    },
    LIMIT_IN_QUERY,
  ],
  answers: [200: AgentLogPage],
  codes: ["bad-request", "not-found", "no-output", "no-lines"],
});
