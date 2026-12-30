//! The word that the step a job's send works is done (docs/job-review.md, 「The worker's word that the work is
//! done」): `bmo job done`, run from the job's own shell, says it to agency's server's `POST /work-done` for the job
//! working in this process's run, with the checks owed once the change is live. It asks with the control token where
//! this process holds one, and with the job's session token otherwise, which is all a job's program is handed.

use std::path::{Path, PathBuf};

use bmo_agency_client::{PlannedChange, ResultFile, WorkDone, WorkDoneAsk};
use policy::job_review::JOB_REVIEW;
use reqwest::Method;
use sha2::{Digest, Sha256};

use super::{CONTROL_TOKEN, VerbError, control_call, control_or_run_token};
use crate::lines::token::TOKEN_VARIABLE;

fn refused(why: impl std::fmt::Display) -> VerbError {
  VerbError::Ended {
    code: 1,
    said: format!("done: refused — {why}"),
  }
}

// The file standing at `given`, links followed, named by what it holds.
fn result_file(given: &Path) -> Result<ResultFile, VerbError> {
  let unread =
    |why: std::io::Error| refused(format!("the result {} could not be read: {why}", given.display()));
  let path = std::fs::canonicalize(given).map_err(unread)?;

  if !std::fs::metadata(&path).map_err(unread)?.is_file() {
    return Err(refused(format!("the result {} is not a file", given.display())));
  }

  let mut hasher = Sha256::new();

  std::io::copy(&mut std::fs::File::open(&path).map_err(unread)?, &mut hasher).map_err(unread)?;

  let (Some(whole), Some(name)) = (path.to_str(), path.file_name().and_then(|name| name.to_str())) else {
    return Err(refused(format!("the result {} has a path that is not text", given.display())));
  };

  Ok(ResultFile {
    path: whole.to_owned(),
    name: name.to_owned(),
    sha256: format!("{:x}", hasher.finalize()),
  })
}

// A `--changes` word read at its first colon, which no repository's name holds.
fn planned_change(given: &str) -> Result<PlannedChange, VerbError> {
  given
    .split_once(':')
    .filter(|(repository, path)| !repository.is_empty() && !path.is_empty())
    .map(|(repository, path)| PlannedChange {
      repository: repository.to_owned(),
      path: path.to_owned(),
    })
    .ok_or_else(|| refused(format!("--changes takes <repository>:<path>, not {given}")))
}

/// The lines saying the word was kept: for which job, where each checkout stood, the checks owed once the change is
/// live, the result files it named, and the parts and changed files the investigation named.
pub async fn run(
  live_checks: Vec<String>,
  parts: Vec<String>,
  part_repositories: Vec<String>,
  blocked: Option<String>,
  did_part: Option<i64>,
  changes: Vec<String>,
  results: Vec<PathBuf>,
) -> Result<Vec<String>, VerbError> {
  // A standing program keeps no run's own variables: the run standing in its place names the job's.
  let Some(run_name) = super::run_variable("BMO_RUN_NAME") else {
    return Err(refused("only a job says its work is done, and this is not run inside one"));
  };
  let Some(token) = control_or_run_token() else {
    return Err(refused(format!("neither {CONTROL_TOKEN} nor {TOKEN_VARIABLE} is set in this process")));
  };
  let results = results.iter().map(|given| result_file(given)).collect::<Result<Vec<_>, _>>()?;
  let changes = changes.iter().map(|given| planned_change(given)).collect::<Result<Vec<_>, _>>()?;
  let ask = WorkDoneAsk {
    run_name,
    live_checks,
    parts,
    part_repositories,
    blocked,
    did_part,
    changes,
    results,
  };
  let body = serde_json::to_value(&ask).map_err(refused)?;
  let (status, answered) = control_call(&token, Method::POST, "/work-done", Some(&body))
    .await
    .map_err(|why| refused(format!("agency's server did not answer: {why}")))?;

  if status != 201 {
    let error = answered.as_ref().and_then(|said| said["error"].as_str()).map(str::to_owned);

    return Err(refused(error.unwrap_or_else(|| format!("agency's server answered {status}"))));
  }

  let said: WorkDone = answered
    .and_then(|said| serde_json::from_value(said).ok())
    .ok_or_else(|| refused(format!("agency's server answered {status} with no word kept")))?;
  let mut lines = vec![match &said.blocked {
    Some(why) => format!(
      "done: job {} said its work is blocked on what only the supervisor can settle; the question goes to the \
       supervisor as this send ends, and the job waits for the answer: {why}",
      said.job_id
    ),
    None => format!(
      "done: job {} said its work is done; the review takes it as this send ends, unless a checkout moves before \
       then.",
      said.job_id
    ),
  }];

  for (repository, head) in &said.heads {
    lines.push(format!("  {repository} at {head}"));
  }

  for check in &said.live_checks {
    lines.push(format!("  owed once live: {check}"));
  }

  for result in &said.results {
    lines.push(format!("  result kept: {} (sha256 {})", result.name, result.sha256));
  }

  match said.changes.as_deref() {
    None => {}
    Some([]) => lines.push(
      "  no changed file named: the implementation starts without waiting for another job's".to_owned(),
    ),
    Some(changes) => {
      for change in changes {
        lines.push(format!("  changes named: {}:{}", change.repository, change.path));
      }
    }
  }

  match said.parts.as_slice() {
    [] => {}
    [part] => lines.push(policy::fill_marks(&JOB_REVIEW.part_alone, &[("part", part)])),
    parts => {
      lines.push(format!(
        "the work runs in {} parts, each with its own implementation, and one verification of the whole after the \
         last:",
        parts.len()
      ));

      for part in parts {
        lines.push(format!("  - {part}"));
      }
    }
  }

  Ok(lines)
}
