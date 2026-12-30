//! The shells jobs left running past their ends, across the boundary (docs/api.md, 「kept runs」).

use agent_host::identity::ProcessIdentity;
use axum::http::{Method, StatusCode};
use axum::response::Response;
use bmo_agency_client::{KeptRun, KeptRunList};
use serde_json::json;

use super::{Call, Refused, Route, answer, query_text};
use crate::run_groups::{KeptShell, kept_records};

/// The kept shells as their records stand, of one run where `run` names it.
pub struct ReadKeptRuns;

impl Route for ReadKeptRuns {
  const METHOD: Method = Method::GET;
  const PATH: &'static str = "/kept-runs";

  async fn answer(&self, call: Call) -> Result<Response, Refused> {
    let run = query_text(&call, "run");
    let mut items: Vec<KeptRun> = kept_records(&call.ground().roots.data)
      .into_iter()
      .flat_map(|(_, shells)| shells)
      .filter(|shell| run.as_ref().is_none_or(|run| *run == shell.run))
      .map(told)
      .collect();

    items.sort_by(|a, b| (a.kept_at, &a.run, &a.task).cmp(&(b.kept_at, &b.run, &b.task)));

    Ok(answer(StatusCode::OK, json!(KeptRunList { items })))
  }
}

crate::moved!(ReadKeptRuns {
  id: "listKeptRuns",
  summary: "The shells jobs left running past their ends.",
  params: [
    Param {
      name: "run",
      place: "query",
      required: false,
      kind: "string",
      description: "the run's name whose kept shells are read, every run's without it",
    },
  ],
  answers: [200: KeptRunList],
});

fn told(shell: KeptShell) -> KeptRun {
  KeptRun {
    pid: shell.processes.first().map(|process| process.pid),
    running: shell.processes.iter().any(ProcessIdentity::alive),
    run: shell.run,
    job: shell.job,
    task: shell.task,
    command: shell.command,
    description: shell.description,
    backgrounded_at: shell.backgrounded_at,
    kept_at: shell.kept_at,
    output: shell.output,
    log: shell.log,
  }
}
