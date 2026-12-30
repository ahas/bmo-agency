#![allow(
  dead_code,
  unused_imports,
  unused_variables,
  clippy::needless_lifetimes,
  clippy::let_and_return,
  clippy::unnecessary_to_owned
)]
//! The run ledger across the boundary (docs/api.md, 「Runs and log lines」): a run opened, read by its id,
//! listed by the search it carried or by agent, room, round and names, closed or given the message its
//! answer went out as, and its runner launched. A run the ledger holds no row of is
//! answered in the base chat library's code for nothing kept at the address a path names.

use axum::http::{Method, StatusCode};
use axum::response::{IntoResponse, Response};
use bmo_chat::{ErrorCode, WireError};
use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use store::{all, one};

use super::supervisor_reset::to_its_end;
use super::{Call, Refused, Route, answer, bad, query_flag, query_number, query_text, read_body};
use crate::run_ledger::{self, Closing, Launch, NotClosed, NotLaunched, Opening, SearchId};

/// One run as the boundary answers it.
fn member(run: &run_ledger::Run) -> Value {
  json!({
    "id": run.id,
    "name": format!("{}:{}", run.agent, run.work_unit),
    "agentName": run.agent.clone(),
    "unitName": run.work_unit.clone(),
    "ownerAccount": run.owner_account,
    "ownerUnit": run.owner_unit,
    "title": run.title.clone(),
    "workerName": Value::Null,
    "jobId": Value::Null,
    "state": if run.finished_at.is_some() { "closed" } else { "open" },
    "startedAt": run.started_at,
    "endedAt": run.finished_at,
    "outcome": run.outcome.clone(),
    "capEndsAt": Value::Null,
    "keptUntil": Value::Null,
    "contextTokens": run.context_tokens,
    "spentTokens": run.spent.as_ref().map(run_ledger::Spent::total),
    "usage": run.spent.as_ref().map(|spent| json!({
      "inputTokens": spent.input_tokens,
      "outputTokens": spent.output_tokens,
      "cacheReadTokens": spent.cache_read_tokens,
      "cacheWriteTokens": spent.cache_write_tokens,
    })),
    "counts": run.tools.map_or_else(|| json!({}), |tools| json!({ "tools": tools })),
    "roomId": run.chat_id,
    "stage": run.stage,
    "round": run.round.clone(),
    "messageId": run.message_id,
  })
}

// The run the path names by its id.
fn id_of(call: &Call) -> Result<i64, Refused> {
  call
    .param("runId")
    .and_then(|id| id.parse().ok())
    .ok_or_else(|| bad("the run's id is a whole number"))
}

fn nothing_held(id: i64) -> Response {
  WireError::new(ErrorCode::NotFound, format!("the ledger holds no run {id}")).into_response()
}

/// A run opened.
pub struct OpenRun;

impl Route for OpenRun {
  const METHOD: Method = Method::POST;
  const PATH: &'static str = "/runs";

  async fn answer(&self, mut call: Call) -> Result<Response, Refused> {
    let opening: Opening = read_body(&mut call, "a run's opening").await?;
    let id = run_ledger::start(call.ground(), &opening).await?;
    let run = run_ledger::read(call.store(), id)
      .await?
      .ok_or_else(|| Refused::failed("the run was opened but not read"))?;

    Ok(answer(StatusCode::CREATED, member(&run)))
  }
}

crate::moved!(OpenRun {
  id: "createRuns",
  summary: "Open a run in the ledger.",
  body: RunOpen,
  answers: [201: Run],
});

/// The runs that carried a search, or the runs a list narrows to by agent, room, round and names. Only the runs
/// the caller reaches are answered: the platform's call, every one; a member's, the runs whose agent sits on
/// their own account or on a unit they head, narrowed further by the list's `ownerAccount`, `unit` and
/// `unitSubtree` parameters (docs/api.md, 「Who a caller acts for」).
pub struct SearchRuns;

impl Route for SearchRuns {
  const METHOD: Method = Method::GET;
  const PATH: &'static str = "/runs";

  async fn answer(&self, call: Call) -> Result<Response, Refused> {
    if let Some(name) = call.query_names().into_iter().find(|name| !FILTERS.contains(&name.as_str())) {
      return Err(bad(format!("the runs are not narrowed by {name}")));
    }

    let chain = crate::organisation::resources::chain(call.ground());
    let mut reach = crate::organisation::resources::Reach::of_call(
      crate::access::Acting::of(&call).await?,
      &call,
      &chain,
    )
    .await?;

    let page = match call.query("search").filter(|search| !search.trim().is_empty()) {
      Some(search) => {
        let mut runs = Vec::new();

        for id in run_ledger::of_search(call.store(), &SearchId::Text(search)).await?.into_iter().rev() {
          runs.extend(run_ledger::read(call.store(), id).await?);
        }

        run_ledger::Page { runs, more: false }
      }
      None => {
        let search = list_search(&call)?;

        run_ledger::search(call.store(), &search).await?
      }
    };
    let mut items: Vec<Value> = Vec::new();

    for run in page.runs.iter() {
      if !reach.reaches_row(run.owner_account, run.owner_unit).await? {
        continue;
      }

      items.push(member(run));
    }

    Ok(answer(StatusCode::OK, json!({ "items": items, "more": page.more })))
  }
}

/// Every name a list of runs is asked by (docs/api.md, 「runs」).
const FILTERS: [&str; 13] = [
  "search",
  "live",
  "agentName",
  "roomId",
  "round",
  "names",
  "after",
  "before",
  "limit",
  "ownerAccount",
  "unit",
  "unitSubtree",
  "platform",
];

// What a list of runs is narrowed by, as the query names it.
fn list_search(call: &Call) -> Result<run_ledger::Search, Refused> {
  let live = query_flag(call, "live")?;

  Ok(run_ledger::Search {
    after: query_number(call, "after")?,
    before: query_number(call, "before")?,
    limit: query_number(call, "limit")?.unwrap_or(50).clamp(1, 500),
    live,
    agent: query_text(call, "agentName"),
    room: query_number(call, "roomId")?,
    round: query_text(call, "round"),
    names: query_text(call, "names")
      .map(|names| {
        names
          .split(',')
          .map(str::trim)
          .filter(|name| !name.is_empty())
          .map(str::to_owned)
          .collect()
      })
      .unwrap_or_default(),
  })
}

crate::moved!(SearchRuns {
  id: "listRuns",
  summary: "Runs newest first, of the owners the caller reaches: open or closed, by agent, room, round, names or the search they carried; with the tokens spent so far.",
  params: [
    Param {
      name: "live",
      place: "query",
      required: false,
      kind: "boolean",
      description: "true the runs still open, false the closed ones",
    },
    Param {
      name: "search",
      place: "query",
      required: false,
      kind: "string",
      description: "the search a run carried; answers every run that carried it, the other filters aside",
    },
    NAMES_IN_QUERY,
    AGENT_NAME_IN_QUERY,
    ROOM_ID_IN_QUERY,
    Param {
      name: "round",
      place: "query",
      required: false,
      kind: "string",
      description: "the round a chat send's context named",
    },
    Param {
      name: "after",
      place: "query",
      required: false,
      kind: "integer",
      description: "a run's id: the runs after it, nearest to it",
    },
    Param {
      name: "before",
      place: "query",
      required: false,
      kind: "integer",
      description: "a run's id: the runs before it",
    },
    Param {
      name: "limit",
      place: "query",
      required: false,
      kind: "integer",
      description: "how many runs a page holds: 50 where none is named, at most 500",
    },
    OWNER_ACCOUNT_IN_QUERY,
    UNIT_IN_QUERY,
    UNIT_SUBTREE_IN_QUERY,
    PLATFORM_IN_QUERY,
  ],
  answers: [200: RunPage],
});

/// A run read by its id.
pub struct ReadRun;

impl Route for ReadRun {
  const METHOD: Method = Method::GET;
  const PATH: &'static str = "/runs/{runId}";

  async fn answer(&self, call: Call) -> Result<Response, Refused> {
    let id = id_of(&call)?;

    let Some(run) = run_ledger::read(call.store(), id).await? else {
      return Ok(nothing_held(id));
    };

    let chain = crate::organisation::resources::chain(call.ground());
    // A run the reader does not reach is answered as the ledger held none, as an unseen account's supply is.
    if !crate::organisation::resources::Reach::new(
      call.ground(),
      &chain,
      crate::access::Acting::of(&call).await?,
    )
    .reaches_row(run.owner_account, run.owner_unit)
    .await?
    {
      return Ok(nothing_held(id));
    }

    Ok(answer(StatusCode::OK, member(&run)))
  }
}

crate::moved!(ReadRun {
  id: "getRun",
  summary: "One run, its clock among its fields.",
  params: [RUN_ID_IN_PATH],
  answers: [200: Run],
  codes: ["not-found"],
});

/// A run closed.
pub struct CloseRun;

impl Route for CloseRun {
  const METHOD: Method = Method::PATCH;
  const PATH: &'static str = "/runs/{runId}";

  async fn answer(&self, mut call: Call) -> Result<Response, Refused> {
    let id = id_of(&call)?;
    let asked = call.body().await?;
    let closes = ["finishedAt", "finished_at", "outcome", "state", "contextTokens", "context_tokens"]
      .iter()
      .any(|field| asked.get(field).is_some_and(|value| !value.is_null()));

    // The message the run's answer went out as, attached apart from the closing.
    if let Some(message) = asked.get("messageId").filter(|value| !value.is_null()) {
      let message = message.as_i64().ok_or_else(|| bad("messageId is a whole number"))?;

      if !run_ledger::attach_message(call.store(), id, message).await? {
        return Ok(nothing_held(id));
      }

      if !closes {
        return Ok(match run_ledger::read(call.store(), id).await? {
          Some(run) => answer(StatusCode::OK, member(&run)),
          None => nothing_held(id),
        });
      }
    }

    let closing = Closing {
      finished_at: asked
        .get("finishedAt")
        .or_else(|| asked.get("finished_at"))
        .and_then(Value::as_i64)
        .unwrap_or_else(crate::now_ms),
      outcome: asked
        .get("outcome")
        .and_then(Value::as_str)
        .map(str::to_owned)
        .or_else(|| {
          asked.get("state").and_then(Value::as_str).map(|state| match state {
            "stopping" | "stopped" => "stopped".to_owned(),
            _ => "closed".to_owned(),
          })
        })
        .unwrap_or_else(|| "closed".to_owned()),
      context_tokens: asked
        .get("contextTokens")
        .or_else(|| asked.get("context_tokens"))
        .and_then(Value::as_i64),
      spent: None,
    };

    match run_ledger::end(call.ground(), id, &closing).await {
      Ok(()) => Ok(match run_ledger::read(call.store(), id).await? {
        Some(run) => answer(StatusCode::OK, member(&run)),
        None => nothing_held(id),
      }),
      Err(NotClosed::Unknown) => Ok(nothing_held(id)),
      Err(NotClosed::Closed) => Err(Refused::new(
        StatusCode::CONFLICT,
        format!("run {id} is closed already and keeps its closing"),
      )),
      Err(NotClosed::Store(why)) => Err(why.into()),
    }
  }
}

crate::moved!(CloseRun {
  id: "changeRun",
  summary: "Close a run, or stop it, or attach the message its answer went out as.",
  params: [RUN_ID_IN_PATH],
  body: RunClose,
  answers: [200: Run],
  codes: ["not-found"],
});

/// A run's runner launched in its agent's host.
pub struct LaunchRun;

impl Route for LaunchRun {
  const METHOD: Method = Method::POST;
  const PATH: &'static str = "/executions";

  async fn answer(&self, mut call: Call) -> Result<Response, Refused> {
    let launch: Launch = read_body(&mut call, "a run's launch").await?;
    let id = launch.run_id.ok_or_else(|| bad("runId (a number) is required"))?;

    if launch.command.program.trim().is_empty() {
      return Err(bad("a run's launch names the program its runner is"));
    }
    let program = launch.command.program.clone();

    // Carried to its end apart from the request, so a runner the host refused never leaves its run open.
    let ground = call.shared_ground();
    let launched = to_its_end(async move { Ok(run_ledger::launch(&ground, id, launch).await) }).await?;

    match launched {
      Ok(()) => Ok(answer(
        StatusCode::CREATED,
        json!({
          "id": id,
          "runId": id,
          "command": program,
          "state": "launched",
          "cancelled": false,
        }),
      )),
      Err(NotLaunched::Unknown) => Ok(nothing_held(id)),
      Err(NotLaunched::Closed) => Err(Refused::new(
        StatusCode::CONFLICT,
        format!("run {id} is closed already, so no runner is started for it"),
      )),
      Err(NotLaunched::Refused(code)) => Err(Refused::new(
        StatusCode::SERVICE_UNAVAILABLE,
        format!("run {id}'s runner did not start ({code}), and the run is closed as an error"),
      )),
      Err(NotLaunched::Store(why)) => Err(why.into()),
    }
  }
}

crate::moved!(LaunchRun {
  id: "createExecutions",
  summary: "Launch a run's program in the agent host.",
  body: ExecutionLaunch,
  answers: [201: Execution],
});
