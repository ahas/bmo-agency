//! A running job's word that the step its turn works is done (docs/api.md, 「assignments and jobs」;
//! docs/job-review.md, 「The worker's word that the work is done」). The job's own program says it with `bmo job
//! done` and its session token, since it holds no control token, and says it only for the job running in its own
//! checkout. The word is kept for the turn's end to take, which is where the review reads it; nothing is judged here
//! but the files no commit took.

use axum::http::{Method, StatusCode};
use axum::response::Response;
use bmo_agency_client::{WorkDone, WorkDoneAsk};
use policy::job_review::JOB_REVIEW;
use store::one;

use super::{Bearer, Call, Refused, Route, answer};
use crate::relations::{Kind, Relation};
use crate::run_acting::{self, Needs};

fn refused(status: StatusCode, code: &str, error: String) -> Refused {
  Refused::new(status, error).with_code(code)
}

/// The word that the step the job working in the run the ask names is done.
pub struct SayDone;

impl Route for SayDone {
  const METHOD: Method = Method::POST;
  const PATH: &'static str = "/work-done";
  const TAKES_RUN_TOKEN: bool = true;

  async fn answer(&self, mut call: Call) -> Result<Response, Refused> {
    let bad = |why: String| refused(StatusCode::BAD_REQUEST, "bad-request", why);
    let ask: WorkDoneAsk = serde_json::from_value(call.body().await?)
      .map_err(|why| bad(format!("a word that work is done: {why}")))?;
    let run_name = ask.run_name.trim();

    if run_name.is_empty() {
      return Err(bad("a word that work is done names its runName".to_owned()));
    }

    let live_checks: Vec<String> = ask.live_checks.iter().map(|check| check.trim().to_owned()).collect();

    if live_checks.iter().any(String::is_empty) {
      return Err(bad("a check owed once the change is live says what is to be checked".to_owned()));
    }

    if live_checks.len() > JOB_REVIEW.live_checks_most {
      return Err(bad(format!(
        "a word that work is done names at most {} checks owed once the change is live",
        JOB_REVIEW.live_checks_most
      )));
    }

    if live_checks.iter().any(|check| check.chars().count() > JOB_REVIEW.live_check_chars) {
      return Err(bad(format!(
        "a check owed once the change is live holds at most {} characters",
        JOB_REVIEW.live_check_chars
      )));
    }

    let parts: Vec<String> = ask.parts.iter().map(|part| part.trim().to_owned()).collect();

    if parts.iter().any(String::is_empty) {
      return Err(bad("a part of the work says what it covers".to_owned()));
    }

    if parts.len() > JOB_REVIEW.parts_most {
      return Err(bad(format!(
        "an investigation names at most {} parts of the work",
        JOB_REVIEW.parts_most
      )));
    }

    if parts.iter().any(|part| part.chars().count() > JOB_REVIEW.part_chars) {
      return Err(bad(format!("a part of the work holds at most {} characters", JOB_REVIEW.part_chars)));
    }

    for (at, part) in parts.iter().enumerate() {
      if parts[..at].contains(part) {
        return Err(bad(format!("the part {part} is named more than once")));
      }
    }

    let ground = call.ground();
    let job = one(
      &ground.db,
      r#"SELECT "id", "worker_name", "holder_name", "run_id" FROM "jobs"
         WHERE "run_name" = $1 AND "state" IN ('starting', 'running')
         ORDER BY "id" DESC LIMIT 1"#,
      vec![run_name.into()],
    )
    .await?
    .ok_or_else(|| refused(StatusCode::NOT_FOUND, "no-job", format!("no job runs under {run_name}")))?;
    let job_id: i64 = job.try_get("", "id")?;
    let own: String = job.try_get("", "worker_name")?;

    if let Bearer::Run { holder, .. } = call.bearer()
      && *holder != own
    {
      return Err(refused(
        StatusCode::FORBIDDEN,
        "not-this-job",
        format!("the session token is {holder}'s, and the job working in {run_name} runs in {own}"),
      ));
    }

    // A run's program says it only for a run that is open and stands for an owner who edits the job's holder.
    if matches!(call.bearer(), Bearer::Run { .. }) {
      let holder: String = job.try_get("", "holder_name")?;
      let kind = match crate::supervisors::named(&ground.db, &holder).await? {
        Some(_) => Kind::Supervisor,
        None => Kind::Agent,
      };
      let runs =
        run_acting::of_job(ground, job.try_get("", "run_id").ok().flatten(), &own, run_name).await?;

      run_acting::judge(ground, &runs, &Needs::on(Relation::Editor, &kind.object(&holder))).await?;
    }

    let heads = crate::job_review::say_done(ground, job_id, live_checks.clone(), parts.clone()).await?;
    let said = WorkDone {
      job_id,
      heads,
      live_checks,
      parts,
    };

    println!("job {job_id}: its turn said the work is done");

    Ok(answer(StatusCode::CREATED, serde_json::to_value(said).map_err(Refused::failed)?))
  }
}

crate::moved!(SayDone);
