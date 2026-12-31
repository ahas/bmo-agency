#![allow(
  dead_code,
  unused_imports,
  unused_variables,
  clippy::needless_lifetimes,
  clippy::let_and_return,
  clippy::unnecessary_to_owned
)]
//! The run log across the boundary (docs/api.md, 「log-lines」): a run's lines after the last one a reader
//! has, each with the ledger's run it was written under, a job's lines and its last one, and a note written
//! by whoever carries the run.

use std::collections::HashMap;

use axum::http::{Method, StatusCode};
use axum::response::Response;
use sea_orm::{DatabaseConnection, QueryResult};
use serde::Deserialize;
use serde_json::{Value, json};
use store::{all, one};

use super::{Call, Refused, Route, answer, bad, read_body};
use crate::door::tool_clock::ClockNote;
use crate::places::Ground;
use crate::run_ledger;
use crate::run_log::lines::{LINE_STATES, Line};
use crate::run_log::{RunLog, Target};

// The most lines one read answers.
pub(super) const PAGE: i64 = 500;

// One line as every log route reads it.
const LINE_COLUMNS: &str = r#""id", "agent", "run", "chat_id", "at", "kind", "name", "parent", "ref",
  "text", "job_id", "state", "truncated", "detail", "metadata", "stage""#;

/// The agent names a member's log read keeps: a member's read carries the agents it reaches, and the
/// platform's read carries none, which asks no reached-names condition of any query. The condition stands
/// inside every query so a page and its counts keep their cursors whole (docs/api.md,
/// 「Who a caller acts for」).
struct Reached {
  names: Option<Vec<String>>,
}

impl Reached {
  /// The platform's read: every line reached, nothing added to the queries.
  fn whole() -> Self {
    Self { names: None }
  }

  /// A member's read: the names it reaches, and nothing else's lines.
  fn only(names: Vec<String>) -> Self {
    Self { names: Some(names) }
  }

  /// Whether nothing the read could meet stands in the reader's reach; only a member's read is ever empty.
  fn is_empty(&self) -> bool {
    self.names.as_ref().is_some_and(Vec::is_empty)
  }

  /// The condition written onto a whole WHERE text, standing on the parameter `at`.
  fn appended(&self, at: usize) -> String {
    match &self.names {
      Some(_) => format!(" AND {}", Self::condition(at)),
      None => String::new(),
    }
  }

  /// The condition joined onto a page walk's base filter as one condition.
  fn filter(&self, base: &str, at: usize) -> String {
    match (self.names.is_some(), base.is_empty()) {
      (false, _) => base.to_owned(),
      (true, true) => Self::condition(at),
      (true, false) => format!("{base} AND {}", Self::condition(at)),
    }
  }

  /// The array the condition reads, pushed last among the query's parameters where the read is narrowed.
  fn push(&self, params: &mut Vec<sea_orm::Value>) {
    if let Some(names) = &self.names {
      params.push(serde_json::to_string(names).unwrap_or_else(|_| "[]".to_owned()).into());
    }
  }

  // The condition alone, standing on the parameter named by `at`.
  fn condition(at: usize) -> String {
    format!(r#""agent" IN (SELECT jsonb_array_elements_text(${at}::jsonb))"#)
  }
}

/// One line of the log in the shape every read answers: its own fields, and the ledger's run it was
/// written under where the ledger holds one.
async fn line_of(
  db: &sea_orm::DatabaseConnection,
  row: sea_orm::QueryResult,
  held: &mut HashMap<(String, String), Option<run_ledger::Run>>,
) -> Result<Value, Refused> {
  let text = |name: &str| row.try_get::<Option<String>>("", name);
  let number = |name: &str| row.try_get::<Option<i64>>("", name);

  let run: String = row.try_get("", "run")?;
  let agent: String = row.try_get("", "agent")?;
  let ledger = match held.get(&(agent.clone(), run.clone())) {
    Some(ledger) => ledger,
    None => {
      let read = run_ledger::of_unit(db, &agent, &run).await?;

      held.entry((agent.clone(), run.clone())).or_insert(read)
    }
  };

  let kind: String = row.try_get("", "kind")?;
  let words: String = row.try_get("", "text")?;
  let metadata = text("metadata")?.and_then(|held| serde_json::from_str::<Value>(&held).ok());
  // A clock note filed before its fields were kept is answered with them read back out of its sentence
  // (docs/agent-control.md, 「A run's tool calls are held to a clock」).
  let metadata = match metadata {
    None if kind == "note" => ClockNote::read(&words).map(|note| note.fields()),
    held => held,
  };

  Ok(json!({
    "id": row.try_get::<i64>("", "id")?,
    "runId": ledger.as_ref().map_or_else(|| run.parse::<i64>().unwrap_or(0), |ledger| ledger.id),
    "roomId": ledger.as_ref().and_then(|ledger| ledger.chat_id),
    "round": ledger.as_ref().and_then(|ledger| ledger.round.clone()),
    "messageId": ledger.as_ref().and_then(|ledger| ledger.message_id),
    "jobId": number("job_id")?,
    "stage": number("stage")?,
    "agentName": row.try_get::<String>("", "agent")?,
    "kind": kind,
    "text": words,
    "at": row.try_get::<i64>("", "at")?,
    "fields": {
      "run": run,
      "chatId": number("chat_id")?,
      "name": text("name")?,
      "parent": text("parent")?,
      "reference": text("ref")?,
      "state": text("state")?,
      "truncated": row.try_get::<i64>("", "truncated")? != 0,
      "detail": text("detail")?,
    },
    "metadata": metadata.unwrap_or(Value::Null),
  }))
}

// A query parameter read as a whole number, none where it is left out or reads as none.
fn query_number(call: &Call, name: &str) -> Option<i64> {
  call.query(name).and_then(|value| value.parse::<i64>().ok())
}

/// Log lines across runs (docs/api.md, 「log-lines」): a run's, a job's or an agent's, of the kinds named and the
/// stage named, the page after an id or the page before one.
pub struct RunLogLines;

impl Route for RunLogLines {
  const METHOD: Method = Method::GET;
  const PATH: &'static str = "/log-lines";

  async fn answer(&self, call: Call) -> Result<Response, Refused> {
    let run = call.query("runId").or_else(|| call.query("run"));
    let job = query_number(&call, "jobId").or_else(|| query_number(&call, "job"));
    let agent = call
      .query("agentName")
      .map(|agent| agent.trim().to_owned())
      .filter(|agent| !agent.is_empty());
    let kinds: Vec<String> = call
      .query("kinds")
      .map(|kinds| {
        kinds
          .split(',')
          .map(str::trim)
          .filter(|kind| !kind.is_empty())
          .map(str::to_owned)
          .collect()
      })
      .unwrap_or_default();
    let after = query_number(&call, "after");
    let before = query_number(&call, "before");
    let stage = query_number(&call, "stage");
    let limit = query_number(&call, "limit").unwrap_or(PAGE).clamp(1, PAGE);

    if run.is_none() && job.is_none() && agent.is_none() {
      return Err(bad("runId, jobId or agentName is required"));
    }

    // A run of the ledger named by its id reads the lines written under its unit, beside the lines written
    // under that name itself.
    let unit = match run.as_deref().map(str::parse::<i64>) {
      Some(Ok(id)) => run_ledger::read(call.store(), id).await?.map(|held| held.work_unit),
      _ => None,
    };
    // Whose lines the reader reaches: a member reads the log only of agents they reach, and the reached names
    // stand inside the query itself, so a page keeps its cursors whole (docs/api.md, 「Who a caller acts for」).
    let acting = crate::access::Acting::of(&call).await?;
    let reached = match acting {
      crate::access::Acting::Service => Reached::whole(),
      crate::access::Acting::Person(_) => {
        let chain = crate::organisation::resources::chain(call.ground());
        let mut reach = crate::organisation::resources::Reach::new(call.ground(), &chain, acting);
        let met = store::all(
          call.store(),
          r#"SELECT DISTINCT "agent" FROM "agent_log"
             WHERE ($1::text IS NULL OR "run" IN ($1, $2))
               AND ($3::bigint IS NULL OR "job_id" = $3)
               AND ($4::text IS NULL OR "agent" = $4)
             LIMIT 500"#,
          vec![
            run.clone().into(),
            unit.clone().or_else(|| run.clone()).into(),
            job.into(),
            agent.clone().into(),
          ],
        )
        .await?;
        let names = met
          .iter()
          .map(|row| row.try_get::<String>("", "agent"))
          .collect::<Result<Vec<_>, _>>()?;
        let reached = Reached::only(reach.reached_agents(&names).await?);

        if reached.is_empty() {
          return Ok(answer(StatusCode::OK, json!({ "items": [], "more": false })));
        }

        reached
      }
    };
    let reached_sql = reached.appended(10);
    // Before a cursor with none after it, the nearest lines are the newest of the older ones, so they are read
    // downward and turned back to stand oldest first.
    let downward = before.is_some() && after.is_none();
    let mut params = vec![
      run.clone().into(),
      unit.or(run).into(),
      job.into(),
      agent.into(),
      serde_json::to_string(&kinds).unwrap_or_else(|_| "[]".to_owned()).into(),
      after.unwrap_or(0).into(),
      before.into(),
      (limit + 1).into(),
      stage.into(),
    ];

    reached.push(&mut params);

    let rows = all(
      call.store(),
      &format!(
        r#"SELECT {LINE_COLUMNS} FROM "agent_log"
           WHERE ($1::text IS NULL OR "run" IN ($1, $2))
             AND ($3::bigint IS NULL OR "job_id" = $3)
             AND ($4::text IS NULL OR "agent" = $4)
             AND ($5::jsonb = '[]'::jsonb OR "kind" IN (SELECT jsonb_array_elements_text($5::jsonb)))
             AND "id" > $6
             AND ($7::bigint IS NULL OR "id" < $7)
             AND ($9::bigint IS NULL OR "stage" = $9){reached_sql}
           ORDER BY "id" {} LIMIT $8"#,
        if downward { "DESC" } else { "ASC" }
      ),
      params,
    )
    .await?;
    let more = rows.len() as i64 > limit;
    let mut lines = Vec::with_capacity(rows.len());
    let mut held = HashMap::new();

    for row in rows.into_iter().take(limit as usize) {
      lines.push(line_of(call.store(), row, &mut held).await?);
    }

    if downward {
      lines.reverse();
    }

    Ok(answer(StatusCode::OK, json!({ "items": lines, "more": more })))
  }
}

crate::moved!(RunLogLines {
  id: "listLogLines",
  summary: "Log lines across runs: by run, job or agent, kinds, stage, before or after.",
  params: [
    Param {
      name: "runId",
      place: "query",
      required: false,
      kind: "integer",
      description: "",
    },
    Param {
      name: "jobId",
      place: "query",
      required: false,
      kind: "integer",
      description: "",
    },
    Param {
      name: "stage",
      place: "query",
      required: false,
      kind: "integer",
      description: "only the lines of this stage of the job's plan, counted from 1",
    },
    AGENT_NAME_IN_QUERY,
    KINDS_IN_QUERY,
    AFTER_IN_QUERY,
    BEFORE_IN_QUERY,
    LIMIT_IN_QUERY,
  ],
  answers: [200: LogLinePage],
});

// The lines that are one agent's: those standing under its name, and, for a role, those of every agent of the role
// (docs/run-records.md, 「Agent log」). As one filter it suits a read another index already narrows, such as the
// moment's; a read by id goes through `own_lines`.
const OWN_LINES: &str =
  r#"("agent" = $1 OR "agent" IN (SELECT "name" FROM "role_agents" WHERE "role" = $1))"#;

// The agents whose lines are one agent's, the agent's name being the query's first parameter.
const OWN_AGENTS: &str =
  r#"SELECT $1::text AS "name" UNION SELECT "name" FROM "role_agents" WHERE "role" = $1"#;

// Which way a read by id goes through the log.
#[derive(Clone, Copy)]
enum Toward {
  Newer,
  Older,
}

impl Toward {
  fn order(self) -> &'static str {
    match self {
      Toward::Newer => "ASC",
      Toward::Older => "DESC",
    }
  }
}

/// A read of one agent's lines by id: the `columns` of its lines meeting `filter`, going `toward` one end of the
/// log, `limit` of them at most. `columns` holds `"id"`. One filter over the whole log walks every line other agents
/// wrote since the agent's own, so each of its agents' lines is walked apart along that agent's own index, stopped
/// at the limit, and the walks merged by id (docs/api.md, 「log-lines」).
fn own_lines(columns: &str, filter: &str, toward: Toward, limit: &str) -> String {
  let order = toward.order();
  let filter = if filter.is_empty() { String::new() } else { format!(" AND {filter}") };

  format!(
    r#"SELECT "line".* FROM ({OWN_AGENTS}) AS "own" CROSS JOIN LATERAL (
       SELECT {columns} FROM "agent_log" WHERE "agent" = "own"."name"{filter} ORDER BY "id" {order} LIMIT {limit}
     ) AS "line" ORDER BY "line"."id" {order} LIMIT {limit}"#
  )
}

// How long after the moment named a line may stand for the run a screen opens on: a gate works its start
// back from its verdict and can be a second or two out.
const ANCHOR_WINDOW_MS: i64 = 120_000;

// The lines of the agent the reader reaches, none where they reach no agent its name covers.
async fn reached_agent(
  ground: &Ground,
  acting: crate::access::Acting,
  agent: &str,
) -> Result<Option<Reached>, Refused> {
  // A role's lines stand under its name and the names of its agents; a member reads only the lines of the
  // agents they reach, and those names alone go into the queries (docs/api.md, 「Who a caller acts for」).
  Ok(match acting {
    crate::access::Acting::Service => Some(Reached::whole()),
    crate::access::Acting::Person(_) => {
      let chain = crate::organisation::resources::chain(ground);
      let mut reach = crate::organisation::resources::Reach::new(ground, &chain, acting);
      let own = all(
        &ground.db,
        &format!(r#"SELECT "name" FROM ({OWN_AGENTS}) AS "own""#),
        vec![agent.to_owned().into()],
      )
      .await?;
      let names = own.iter().map(|row| row.try_get::<String>("", "name")).collect::<Result<Vec<_>, _>>()?;
      let reached = Reached::only(reach.reached_agents(&names).await?);

      if reached.is_empty() {
        // Nothing the path names stands in this reader's log: it answers as none stands there. A role's name
        // carries no owner of its own, so the page goes on where any one of its agents is reached.
        return Ok(None);
      }

      Some(reached)
    }
  })
}

// Which page of an agent's log is asked for.
struct PageAsked {
  limit: i64,
  before: Option<i64>,
  after: Option<i64>,
  at: Option<i64>,
  chat: Option<i64>,
}

impl PageAsked {
  fn of(call: &Call) -> PageAsked {
    let limit = call
      .query("limit")
      .and_then(|limit| limit.parse::<i64>().ok())
      .unwrap_or(PAGE)
      .clamp(1, PAGE);
    let before = call.query("before").and_then(|before| before.parse::<i64>().ok());
    let after = call.query("after").and_then(|after| after.parse::<i64>().ok());
    let at = call.query("at").and_then(|at| at.parse::<i64>().ok());
    let chat = call.query("chat").and_then(|chat| chat.parse::<i64>().ok());

    PageAsked {
      limit,
      before,
      after,
      at,
      chat,
    }
  }
}

// The rows of a page, whether they stand newest first, and whether lines stand before a page opened at a moment.
struct Page {
  rows: Vec<QueryResult>,
  reversed: bool,
  has_older: bool,
}

impl Page {
  fn newest_first(rows: Vec<QueryResult>) -> Page {
    Page {
      rows,
      reversed: true,
      has_older: false,
    }
  }

  fn oldest_first(rows: Vec<QueryResult>, has_older: bool) -> Page {
    Page {
      rows,
      reversed: false,
      has_older,
    }
  }
}

// One page of an agent's lines being read.
struct OwnPage<'a> {
  db: &'a DatabaseConnection,
  agent: &'a str,
  reached: Reached,
  window: i64,
}

impl OwnPage<'_> {
  async fn read(&self, asked: &PageAsked) -> Result<Page, Refused> {
    match (asked.at, asked.after, asked.before) {
      (Some(at), ..) => self.at_moment(at, asked.chat).await,
      (None, Some(after), _) => Ok(Page::oldest_first(self.newer(after).await?, false)),
      (None, None, Some(before)) => Ok(Page::newest_first(self.older(before).await?)),
      (None, None, None) => Ok(Page::newest_first(self.newest().await?)),
    }
  }

  async fn newer(&self, after: i64) -> Result<Vec<QueryResult>, Refused> {
    let OwnPage {
      db,
      agent,
      reached,
      window,
    } = self;
    let (db, window) = (*db, *window);
    let mut params = vec![(*agent).into(), after.into(), window.into()];

    reached.push(&mut params);
    Ok(
      all(
        db,
        &own_lines(LINE_COLUMNS, &reached.filter(r#""id" > $2"#, 4), Toward::Newer, "$3"),
        params,
      )
      .await?,
    )
  }

  async fn older(&self, before: i64) -> Result<Vec<QueryResult>, Refused> {
    let mut params = vec![self.agent.into(), before.into(), self.window.into()];

    self.reached.push(&mut params);

    Ok(
      all(
        self.db,
        &own_lines(LINE_COLUMNS, &self.reached.filter(r#""id" < $2"#, 4), Toward::Older, "$3"),
        params,
      )
      .await?,
    )
  }

  async fn newest(&self) -> Result<Vec<QueryResult>, Refused> {
    let mut params = vec![self.agent.into(), self.window.into()];

    self.reached.push(&mut params);

    Ok(
      all(
        self.db,
        &own_lines(LINE_COLUMNS, &self.reached.filter("", 3), Toward::Older, "$2"),
        params,
      )
      .await?,
    )
  }

  // The page that opens on the run standing at a moment.
  async fn at_moment(&self, at: i64, chat: Option<i64>) -> Result<Page, Refused> {
    let first = self.first_line_at(at, chat).await?;

    // A moment already pruned out of the log, or before its first line: the newest page stands in.
    if first == 0 {
      return Ok(Page::newest_first(self.newest().await?));
    }

    let rows = self.newer(first - 1).await?;
    let mut params = vec![self.agent.into(), first.into()];

    self.reached.push(&mut params);

    let has_older = one(
      self.db,
      &own_lines(r#""id""#, &self.reached.filter(r#""id" < $2"#, 3), Toward::Older, "1"),
      params,
    )
    .await?
    .is_some();

    Ok(Page::oldest_first(rows, has_older))
  }

  // The head of the run's stretch at the moment, 0 where none stands there.
  async fn first_line_at(&self, at: i64, chat: Option<i64>) -> Result<i64, Refused> {
    let OwnPage {
      db, agent, reached, ..
    } = self;
    let db = *db;
    // The first line written at or shortly after the moment, in the room named where one is, and the head
    // of the unbroken stretch of its run: a run's name is not unique for ever.
    let found = match chat {
      Some(chat) => {
        let mut params = vec![(*agent).into(), at.into(), (at + ANCHOR_WINDOW_MS).into(), chat.into()];

        reached.push(&mut params);
        one(
          db,
          &format!(
            r#"SELECT "id", "run" FROM "agent_log"
               WHERE {OWN_LINES} AND "chat_id" = $4 AND "at" >= $2 AND "at" <= $3{r} ORDER BY "id" ASC LIMIT 1"#,
            r = reached.appended(5)
          ),
          params,
        )
        .await?
      }
      None => {
        let mut params = vec![(*agent).into(), at.into(), (at + ANCHOR_WINDOW_MS).into()];

        reached.push(&mut params);
        one(
          db,
          &format!(
            r#"SELECT "id", "run" FROM "agent_log"
               WHERE {OWN_LINES} AND "at" >= $2 AND "at" <= $3{r} ORDER BY "id" ASC LIMIT 1"#,
            r = reached.appended(4)
          ),
          params,
        )
        .await?
      }
    };

    Ok(match found {
      Some(found) => {
        let id: i64 = found.try_get("", "id")?;
        let run: String = found.try_get("", "run")?;
        let mut params = vec![(*agent).into(), id.into(), run.clone().into()];

        reached.push(&mut params);
        let before_run = one(
          db,
          &own_lines(r#""id""#, &reached.filter(r#""id" < $2 AND "run" <> $3"#, 4), Toward::Older, "1"),
          params,
        )
        .await?
        .and_then(|row| row.try_get::<i64>("", "id").ok())
        .unwrap_or(0);
        let mut params = vec![(*agent).into(), run.into(), before_run.into()];

        reached.push(&mut params);
        let head = one(
          db,
          &own_lines(r#""id""#, &reached.filter(r#""run" = $2 AND "id" > $3"#, 4), Toward::Newer, "1"),
          params,
        )
        .await?
        .and_then(|row| row.try_get::<i64>("", "id").ok());

        head.unwrap_or(id)
      }
      None => 0,
    })
  }
}

/// One agent's log across its runs (docs/api.md, 「log-lines」): its newest page, the page before an id, the
/// pages after one, and the page standing at a moment. The same line shape as a run's log, narrowed to the
/// agent, with `hasMore` for the direction the page was read towards and `hasOlder` for the lines before a
/// page opened at a moment.
pub struct AgentLogLines;

impl Route for AgentLogLines {
  const METHOD: Method = Method::GET;
  const PATH: &'static str = "/log/agents/{agentName}/lines";

  async fn answer(&self, call: Call) -> Result<Response, Refused> {
    let agent = call.param("agentName").unwrap_or_default().trim().to_owned();

    if agent.is_empty() {
      return Err(bad("agentName (an agent's name) is required"));
    }

    let acting = crate::access::Acting::of(&call).await?;
    let Some(reached) = reached_agent(call.ground(), acting, &agent).await? else {
      // Nothing the path names stands in this reader's log: it answers as none stands there. A role's name
      // carries no owner of its own, so the page goes on where any one of its agents is reached.
      return Ok(answer(StatusCode::OK, json!({ "items": [], "hasMore": false, "hasOlder": false })));
    };
    let asked = PageAsked::of(&call);
    let page = OwnPage {
      db: call.store(),
      agent: &agent,
      reached,
      window: asked.limit + 1,
    };
    let Page {
      rows,
      reversed,
      has_older,
    } = page.read(&asked).await?;
    let has_more = rows.len() as i64 > asked.limit;
    let mut rows: Vec<_> = rows.into_iter().take(asked.limit as usize).collect();

    if reversed {
      rows.reverse();
    }
    let mut lines = Vec::with_capacity(rows.len());
    let mut held = HashMap::new();

    for row in rows {
      lines.push(line_of(call.store(), row, &mut held).await?);
    }

    Ok(answer(
      StatusCode::OK,
      json!({ "items": lines, "hasMore": has_more, "hasOlder": has_older }),
    ))
  }
}

crate::moved!(AgentLogLines {
  id: "listAgentLogLines",
  tag: "log-lines",
  summary: "One agent's log across its runs: the newest page, a page before or after an id, or the page at a moment.",
  params: [
    AGENT_NAME_IN_PATH,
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
    Param {
      name: "at",
      place: "query",
      required: false,
      kind: "integer",
      description: "open at a moment, in epoch milliseconds",
    },
    Param {
      name: "chat",
      place: "query",
      required: false,
      kind: "integer",
      description: "with at, the room the moment is read in",
    },
    LIMIT_IN_QUERY,
  ],
  answers: [200: AgentLogPage],
});

/// A note as whoever carries a run writes it.
#[derive(Deserialize)]
struct Note {
  #[serde(alias = "agentName")]
  agent: String,
  #[serde(alias = "runId")]
  run: Value,
  #[serde(alias = "chatId")]
  chat: Option<i64>,
  #[serde(alias = "jobId")]
  job: Option<i64>,
  text: String,
  #[serde(default)]
  kind: Option<String>,
  #[serde(default, alias = "at")]
  at: Option<i64>,
  source: Option<String>,
  state: Option<String>,
}

/// A note in the bot's own words written into a run's log.
pub struct WriteNote;

impl Route for WriteNote {
  const METHOD: Method = Method::POST;
  const PATH: &'static str = "/log-lines";

  async fn answer(&self, mut call: Call) -> Result<Response, Refused> {
    let note: Note = read_body(&mut call, "a note").await?;
    let state = match note.state.as_deref() {
      None => None,
      Some(state) => Some(
        LINE_STATES
          .into_iter()
          .find(|known| *known == state)
          .ok_or_else(|| bad(format!("{state} is none of the states a line stands in")))?,
      ),
    };

    let run = match &note.run {
      Value::String(run) => run.clone(),
      Value::Number(run) => run.to_string(),
      _ => String::new(),
    };

    if note.agent.is_empty() || run.is_empty() {
      return Err(bad("a note names the agent and the run it is kept under"));
    }

    // A note joins the log of an agent the caller reaches; a member writing into another's log is refused,
    // the deployment's own call stands (docs/api.md, 「Who a caller acts for」).
    let acting = crate::access::Acting::of(&call).await?;

    if acting != crate::access::Acting::Service {
      let chain = crate::organisation::resources::chain(call.ground());
      let mut reach = crate::organisation::resources::Reach::new(call.ground(), &chain, acting);

      if reach.reached_agents(std::slice::from_ref(&note.agent)).await?.is_empty() {
        return Err(
          Refused::new(StatusCode::FORBIDDEN, "The signed-in person may not write in that log".to_owned())
            .with_code("forbidden"),
        );
      }
    }

    let agent = note.agent.clone();
    let text = note.text.clone();
    let mut log = RunLog::new(Target {
      agent: agent.clone(),
      kind: crate::run_log::AgentKind::of_job_or(note.job, crate::run_log::AgentKind::Unnamed),
      run: run.clone(),
      chat_id: note.chat,
      job_id: note.job,
    });
    let line = Line {
      source: note.source,
      state,
      ..Line::note(text.clone())
    };

    match log.write(call.store(), line).await {
      Some(id) => Ok(answer(
        StatusCode::CREATED,
        json!({
          "id": id,
          "runId": run.parse::<i64>().unwrap_or(0),
          "jobId": note.job,
          "agentName": agent,
          "kind": note.kind.unwrap_or_else(|| "note".to_owned()),
          "text": text,
          "at": note.at.unwrap_or_else(crate::now_ms),
          "fields": {},
        }),
      )),
      None => Err(Refused::failed("the note could not be written")),
    }
  }
}

crate::moved!(WriteNote {
  id: "createLogLines",
  summary: "Add a note in the bot's own words to a run's log, beside the run's own lines.",
  body: LogLineAsk,
  answers: [201: LogLine],
});
