//! The run log (docs/run-records.md): one line for everything an agent did, written to the store as it
//! happens, so a run killed from outside leaves everything up to the kill. This writer is the one a job's
//! turns read out of a Claude Code program's record are logged by: the job's lines keep their detail
//! whole, are numbered in the job's own order, and leave out every credential they would carry.

pub mod codex;
pub mod json;
pub mod lines;
pub mod pane_calls;
pub mod prune;
pub mod reads;
pub mod secrets;
pub mod spans;

use std::path::Path;

use axum::http::StatusCode;
use policy::deployment::DEPLOYMENT;
use sea_orm::{DatabaseConnection, TransactionTrait};
use sha2::Digest;
use store::{one, run};

use self::codex::rollout_lines;
use self::json::Json;
use self::lines::{Line, record_lines};
use self::pane_calls::PaneCalls;
use self::secrets::{MASKED_VALUE, mask_secrets, reads_secret_file};
use self::spans::{JobSpan, SpanTally};
use crate::rooms::{Stays, Unmoved};
use crate::{Refusal, now_ms};

crate::room_stays!(Stays {
  table: "agent_log",
  stays: r#""job_id" IS NOT NULL"#,
  why: "a job's turns are logged under its room but belong to the job, which outlives the room",
});

crate::room_unmoved!(Unmoved {
  table: "agent_log",
  why: "a room's log runs to millions of lines no index finds by room, and a line is read by its run's name",
});

/// What a tool's line may carry in its list preview.
pub const MAX_TOOL_CHARS: usize = 2000;
/// What a prompt's line may carry in its list preview.
pub const MAX_PROMPT_CHARS: usize = 4000;
/// What a job's line may carry in its list preview, its whole text kept as its detail.
pub const MAX_JOB_PREVIEW_CHARS: usize = 4000;

// A run writes as it goes and may never reach an end, so its agent's lines are pruned with the writing.
const PRUNE_EVERY_LINES: u64 = 200;
/// The lock a job's line is numbered and filed under, held to the end of its transaction: a class of the store's
/// own for the job's lines and the job's id folded into the second key, where two jobs that fold alike only wait on each
/// other.
const JOB_LINES_LOCK: &str =
  "SELECT pg_advisory_xact_lock(hashtext('agent_log_job_sequence'), ($1 % 2147483647)::int)";

// The name a run's system prompt line goes under.
const SYSTEM_PROMPT_LINE: &str = "system";

/// The kind of place a record's agent names. A supervisor's name and a repository's are two name spaces, so a
/// record says which its agent is (docs/agents.md, 「Two axes」; docs/run-records.md).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum AgentKind {
  Supervisor,
  Checkout,
  Role,
  /// A name the writer does not know the kind of: a gate's work key, a thrown-away run's own name.
  #[default]
  Unnamed,
}

impl AgentKind {
  /// What the record's `agent_kind` column holds of it.
  pub fn column(self) -> Option<&'static str> {
    match self {
      Self::Supervisor => Some("supervisor"),
      Self::Checkout => Some("checkout"),
      Self::Role => Some("role"),
      Self::Unnamed => None,
    }
  }

  /// A job's lines are opened under the checkout it runs in; any other writer's are of the kind it names.
  pub fn of_job_or(job: Option<i64>, otherwise: Self) -> Self {
    if job.is_some() { Self::Checkout } else { otherwise }
  }
}

/// The condition a supervisor's own runs are read by beside their name: no checkout's run of the same name.
pub const NOT_A_CHECKOUT: &str = r#""agent_kind" IS DISTINCT FROM 'checkout'"#;

/// The condition a supervisor's own log lines are read by beside their name: no job's line, which is never a
/// supervisor's, and no checkout's line of the same name.
pub const SUPERVISORS_OWN_LINE: &str = r#""job_id" IS NULL AND "agent_kind" IS DISTINCT FROM 'checkout'"#;

/// Whose lines these are: the agent and the kind of place it is, the run they belong to, its room and its job.
#[derive(Clone, Debug)]
pub struct Target {
  pub agent: String,
  pub kind: AgentKind,
  pub run: String,
  pub chat_id: Option<i64>,
  pub job_id: Option<i64>,
}

// One line filed with the values its writer read, in the order the columns stand here; its id.
async fn filed<C: sea_orm::ConnectionTrait>(db: &C, values: Vec<sea_orm::Value>) -> Result<i64, Refusal> {
  let row = one(
    db,
    r#"INSERT INTO "agent_log"
         ("agent", "run", "chat_id", "at", "kind", "name", "parent", "ref", "truncated", "text",
          "job_id", "sequence", "source", "source_event", "source_block", "source_id", "state",
          "upstream_truncated", "detail_complete", "detail_length", "metadata_length", "detail", "metadata",
          "agent_kind", "stage")
       VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, $16, $17, $18, $19, $20, $21, $22, $23,
         $24, $25)
       RETURNING "id""#,
    values,
  )
  .await?;

  Ok(row.map_or(Ok(0), |row| row.try_get::<i64>("", "id"))?)
}

/// The writer of one run's lines.
pub struct RunLog {
  target: Target,
  tally: SpanTally,
  opened_secrets: std::collections::HashSet<String>,
  appended: u64,
  source_event: i64,
  // The record a job's Codex run writes its changes into, once its stream has named its thread.
  // Whether the log keeps what each run was launched with whole, its prompts uncut.
  keeps_launch: bool,
  // The calls a pane program's record says began and has not yet said settled.
  pane_calls: PaneCalls,
  // Whether what a job's row says of its lines, the agent its item names and the stage it works, was read, once
  // before its first line.
  job_read: bool,
  stage: Option<i64>,
}

/// What a line keeps of its text: the first `limit` characters, counted as the store counts them, and
/// whether it was cut.
pub fn preview(text: &str, limit: Option<usize>) -> (String, bool) {
  match limit.and_then(|limit| text.char_indices().nth(limit)) {
    Some((end, _)) => (text[..end].to_owned(), true),
    None => (text.to_owned(), false),
  }
}

impl RunLog {
  pub fn new(target: Target) -> Self {
    Self {
      target,
      tally: SpanTally::default(),
      opened_secrets: std::collections::HashSet::new(),
      appended: 0,
      source_event: 0,
      keeps_launch: false,
      pane_calls: PaneCalls::default(),
      job_read: false,
      stage: None,
    }
  }

  /// The same log keeping what each run was launched with whole: a supervisor's turn, whose screen reads every
  /// prompt it was handed.
  pub fn keeping_launch(mut self) -> Self {
    self.keeps_launch = true;
    self
  }

  /// The run these lines are kept under.
  pub fn run(&self) -> &str {
    &self.target.run
  }

  /// The job these lines are a run of, where they are a job's.
  pub fn job(&self) -> Option<i64> {
    self.target.job_id
  }

  /// One line written, answering its id; a line the store would not take is said in the machine's log
  /// and lost, which never ends the run.
  pub async fn write(&mut self, db: &DatabaseConnection, line: Line) -> Option<i64> {
    match self.kept(db, &line).await {
      Ok(id) => {
        self.appended += 1;

        if self.appended.is_multiple_of(PRUNE_EVERY_LINES)
          && let Err(why) = prune(db, &self.target.agent).await
        {
          eprintln!("{}: the log prune: {}", self.target.agent, why.detail);
        }

        Some(id)
      }
      Err(why) => {
        eprintln!("{}: a {} line: {}", self.target.agent, line.kind, why.detail);
        None
      }
    }
  }

  async fn kept(&mut self, db: &DatabaseConnection, line: &Line) -> Result<i64, Refusal> {
    let job_id = self.target.job_id;

    // A job's lines stand under the agent its item names, the one doing the work, not the checkout it runs in
    // (docs/run-records.md, 「Agent log」); a job that names none keeps the name it was opened under.
    // Each also carries the stage of the item's plan this writer's turn works, by the run ledger's rule.
    if let (Some(job), false) = (job_id, self.job_read) {
      let named = crate::job_facts::agent_of(db, job).await?.filter(|agent| !agent.trim().is_empty());

      if let Some(agent) = named {
        self.target.agent = agent;
        self.target.kind = AgentKind::Role;
      }

      self.stage = crate::job_facts::stage_worked(db, job)
        .await
        .map_err(|why| Refusal::new(StatusCode::INTERNAL_SERVER_ERROR, "store-failed", why))?;
      self.job_read = true;
    }

    let own = match line.kind {
      "tool" | "tool-result" => Some(MAX_TOOL_CHARS),
      "prompt" if !self.keeps_launch => Some(MAX_PROMPT_CHARS),
      _ => None,
    };
    let cap = if job_id.is_some() {
      Some(own.map_or(MAX_JOB_PREVIEW_CHARS, |own| own.min(MAX_JOB_PREVIEW_CHARS)))
    } else {
      own
    };
    let text = self.without_secrets(line);
    let (clipped, cut) = preview(&text, cap);
    let keeps_detail = job_id.is_some();
    let detail = (keeps_detail && cut).then(|| text.clone());
    let metadata = if keeps_detail {
      line.metadata.clone()
    } else {
      line.metadata.as_ref().and_then(request_only)
    };
    let metadata = metadata.as_ref().map(Json::stringify);
    let detail_length = detail.as_deref().unwrap_or(&clipped).chars().count() as i64;
    let metadata_length = metadata.as_deref().map_or(0, |held| held.chars().count() as i64);
    let values = |sequence: Option<i64>| {
      vec![
        self.target.agent.clone().into(),
        self.target.run.clone().into(),
        self.target.chat_id.into(),
        now_ms().into(),
        line.kind.into(),
        line.name.clone().into(),
        line.parent.clone().into(),
        line.reference.clone().into(),
        i64::from(cut).into(),
        clipped.clone().into(),
        job_id.into(),
        sequence.into(),
        Some(line.source.clone().unwrap_or_else(|| DEPLOYMENT.agent_key.clone())).into(),
        line.source_event.into(),
        line.source_block.into(),
        line.source_id.clone().into(),
        line.state.map(str::to_owned).into(),
        i64::from(line.upstream_truncated).into(),
        i64::from(keeps_detail || !cut).into(),
        detail_length.into(),
        metadata_length.into(),
        detail.clone().into(),
        metadata.clone().into(),
        self.target.kind.column().into(),
        self.stage.into(),
      ]
    };

    // A job's lines are numbered in order within the job whichever of its writers files them: the number is
    // read and the line filed under the job's own lock, so two writers of one job never take the same number
    // (docs/run-records.md, 「Agent log」).
    let Some(job) = job_id else {
      return filed(db, values(None)).await;
    };
    let held = db.begin().await.map_err(store::Fault::from)?;

    run(&held, JOB_LINES_LOCK, vec![job.into()]).await?;

    let last = one(
      &held,
      r#"SELECT COALESCE(MAX("sequence"), 0) AS "sequence" FROM "agent_log" WHERE "job_id" = $1"#,
      vec![job.into()],
    )
    .await?
    .map_or(Ok(0), |row| row.try_get::<i64>("", "sequence"))?;
    let id = filed(&held, values(Some(last + 1))).await?;

    held.commit().await.map_err(store::Fault::from)?;

    Ok(id)
  }

  // A line's text with no credential left in it: a tool's arguments and what a tool handed back are the
  // two that carry one, and a result of a call that opened a file of credentials keeps nothing at all.
  fn without_secrets(&mut self, line: &Line) -> String {
    if line.kind == "tool" {
      if let Some(reference) = &line.reference
        && reads_secret_file(&line.text)
      {
        self.opened_secrets.insert(reference.clone());
      }

      return mask_secrets(&line.text);
    }

    if line.kind != "tool-result" {
      return line.text.clone();
    }

    match &line.reference {
      Some(reference) if self.opened_secrets.contains(reference) => MASKED_VALUE.to_owned(),
      _ => mask_secrets(&line.text),
    }
  }

  /// The record lines a turn wrote, each read as the stream event it is — or, out of a Codex rollout, as the
  /// response item it is — and filed under the road it went out on; a line that is not JSON is no event. The
  /// lines written, for whoever watches the run go.
  pub async fn feed(&mut self, db: &DatabaseConnection, records: &[String], source: &str) -> Vec<Line> {
    let mut written = vec![];

    for record in records {
      let trimmed = record.trim();

      if !trimmed.starts_with('{') {
        continue;
      }

      let Some(event) = Json::parse(trimmed) else { continue };

      // Only what the run said and did is a stream's event; the program's own bookkeeping is not. A pane
      // program's record is its own shape: its turn's progress and the answer it ended on are filed as the
      // lines they are, for the room that reads the run as it goes, and a call it says began or settled as
      // the call's own line beside them.
      let lines = match event.get("type").and_then(Json::as_str) {
        Some("assistant" | "user") => {
          self.tally.see(&event);
          record_lines(&event)
        }
        Some("response_item") => rollout_lines(&event),
        None => match event.get("kind").and_then(Json::as_str) {
          Some(kind @ ("progress" | "answer")) => {
            let kind: &'static str = if kind == "progress" { "progress" } else { "answer" };
            let calls = if kind == "progress" { self.pane_calls.lines(&event) } else { vec![] };

            std::iter::once(Line {
              kind,
              text: trimmed.to_owned(),
              ..Line::default()
            })
            .chain(calls)
            .collect()
          }
          _ => continue,
        },
        _ => continue,
      };

      self.source_event += 1;

      for line in lines {
        let line = Line {
          source: Some(source.to_owned()),
          source_event: Some(self.source_event),
          ..line
        };

        self.write(db, line.clone()).await;
        written.push(line);
      }
    }

    written
  }

  /// The start of a run apart (docs/agents.md, 「Runs apart」), which its record says nowhere: the model it went
  /// out on, filed under the road it went out on.
  pub async fn apart_started(&mut self, db: &DatabaseConnection, source: &str, model: &str) {
    let line = Line {
      kind: "start",
      text: model.to_owned(),
      source: Some(source.to_owned()),
      ..Line::default()
    };

    self.write(db, line).await;
  }

  /// The end of a run apart, which its record says nowhere either: its answer where it gave one, and otherwise
  /// what ended it, filed under the road it went out on — the line a run's spend is shown against.
  pub async fn apart_ended(&mut self, db: &DatabaseConnection, source: &str, answer: Result<&str, &str>) {
    let (text, state) = match answer {
      Ok(text) if text.trim().is_empty() => ("done".to_owned(), "succeeded"),
      Ok(text) => (format!("done\n{}", text.trim()), "succeeded"),
      Err(why) => (format!("error\n{why}"), "failed"),
    };
    let line = Line {
      kind: "end",
      text,
      state: Some(state),
      source: Some(source.to_owned()),
      ..Line::default()
    };

    self.write(db, line).await;
  }

  /// What a run was handed as it was launched: its system prompt where it differs from the last one the agent's
  /// log holds, read off the file the program reads, its prompt, and what went into that prompt without the
  /// session asking for anything, in the order it entered it, by where it came from.
  pub async fn launched(
    &mut self,
    db: &DatabaseConnection,
    system: Option<&Path>,
    prompt: &str,
    context: &[(String, String)],
  ) {
    let context: Vec<(String, String, Option<&'static str>)> =
      context.iter().map(|(source, text)| (source.clone(), text.clone(), None)).collect();

    self.launched_holding(db, system, prompt, &context).await;
  }

  /// What a run was launched with, each piece of what went into its prompt with how it went in where it says:
  /// held, where the session already holds that version, or attached in full.
  pub async fn launched_holding(
    &mut self,
    db: &DatabaseConnection,
    system: Option<&Path>,
    prompt: &str,
    context: &[(String, String, Option<&'static str>)],
  ) {
    if let Some(text) = system.and_then(|path| std::fs::read_to_string(path).ok()) {
      let version = format!("{:x}", sha2::Sha256::digest(text.as_bytes()));
      let latest = one(
        db,
        r#"SELECT "ref" FROM "agent_log" WHERE "agent" = $1 AND "kind" = 'prompt' AND "name" = $2 ORDER BY "id" DESC LIMIT 1"#,
        vec![self.target.agent.clone().into(), SYSTEM_PROMPT_LINE.into()],
      )
      .await
      .ok()
      .flatten()
      .and_then(|row| row.try_get::<Option<String>>("", "ref").ok().flatten());

      if latest.as_deref() != Some(version.as_str()) {
        let line = Line {
          kind: "prompt",
          name: Some(SYSTEM_PROMPT_LINE.to_owned()),
          reference: Some(version),
          text,
          ..Line::default()
        };

        self.write(db, line).await;
      }
    }

    self
      .write(
        db,
        Line {
          kind: "prompt",
          text: prompt.to_owned(),
          ..Line::default()
        },
      )
      .await;

    for (source, text, state) in context {
      let line = Line {
        kind: "context",
        name: Some(source.clone()),
        text: text.clone(),
        state: *state,
        ..Line::default()
      };

      self.write(db, line).await;
    }
  }

  /// Where the run's time went, as far as its lines have got.
  pub fn spans(&self) -> Vec<JobSpan> {
    self.tally.spans()
  }
}

// What a line that is no job's keeps of its writer's metadata: the request its message answers, which a reader of
// the run as it goes counts its spend by (docs/run-records.md, 「Agent log」); none where the line names none.
fn request_only(metadata: &Json) -> Option<Json> {
  let request = metadata.get("request")?;

  Some(Json::Object(vec![("request".to_owned(), request.clone())]))
}

// One agent's own lines held to the run log's bounds.
async fn prune(db: &DatabaseConnection, agent: &str) -> Result<(), Refusal> {
  prune::agent_run_log(db, agent, now_ms()).await.map(|_| ())
}
