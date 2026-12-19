//! The word that the step a job's send works is done (docs/job-review.md, 「The worker's word that the work is
//! done」): `bmo job done`, run from the job's own shell, says it to agency's server's `POST /work-done` for the job
//! working in this process's run, with the checks owed once the change is live. It asks with the control token where
//! this process holds one, and with the job's session token otherwise, which is all a job's program is handed.

use bmo_agency_client::{WorkDone, WorkDoneAsk};
use policy::job_review::JOB_REVIEW;
use reqwest::Method;

use super::{CONTROL_TOKEN, VerbError, control_call, control_or_run_token};
use crate::lines::token::TOKEN_VARIABLE;

fn refused(why: impl std::fmt::Display) -> VerbError {
  VerbError::Ended {
    code: 1,
    said: format!("done: refused — {why}"),
  }
}

/// The lines saying the word was kept: for which job, where each checkout stood, the checks owed once the change is
/// live, and the parts the investigation named.
pub async fn run(
  live_checks: Vec<String>,
  parts: Vec<String>,
  part_repositories: Vec<String>,
  blocked: Option<String>,
  did_part: Option<i64>,
) -> Result<Vec<String>, VerbError> {
  // A standing program keeps no run's own variables: the run standing in its place names the job's.
  let Some(run_name) = super::run_variable("BMO_RUN_NAME") else {
    return Err(refused("only a job says its work is done, and this is not run inside one"));
  };
  let Some(token) = control_or_run_token() else {
    return Err(refused(format!("neither {CONTROL_TOKEN} nor {TOKEN_VARIABLE} is set in this process")));
  };
  let ask = WorkDoneAsk {
    run_name,
    live_checks,
    parts,
    part_repositories,
    blocked,
    did_part,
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
