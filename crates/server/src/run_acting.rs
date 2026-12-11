//! A run's program calling agency's control port with the session token the tool host issued it
//! (docs/account-isolation.md, 「Relations」): the call is judged by the relations, not by the token alone. The run
//! stands for its owner by the tuple `(agency/run:<id>, act_for, agency/user:<owner>)` agency writes while the run is
//! open, and the call passes only where that tuple stands and its owner holds what the route needs on its object. A
//! run that has ended holds no tuple and is refused. The run of an agent no account owns stands for the platform,
//! which must own the object (`system:root` as its owner). An account service that does not answer refuses the call,
//! and a deployment that names none judges no relation and keeps the token's acceptance as it was.

use axum::http::StatusCode;
use store::all;

use crate::control::Refused;
use crate::places::Ground;
use crate::relations::{Kind, Relation, Subject, Tuple};
use crate::run_ledger;

/// What a run's call needs: the relation its owner must hold on `person`'s object, and the object the platform must
/// own where the run's agent belongs to no account.
pub struct Needs<'a> {
  pub relation: Relation,
  pub object: &'a str,
  pub platform: &'a str,
}

impl<'a> Needs<'a> {
  /// The same object for a person and for the platform.
  pub fn on(relation: Relation, object: &'a str) -> Self {
    Self {
      relation,
      object,
      platform: object,
    }
  }
}

fn refused(code: &str, error: String) -> Refused {
  Refused::new(StatusCode::FORBIDDEN, error).with_code(code)
}

/// The runs of an agent that are open now, the newest first.
pub async fn open_of_agent(ground: &Ground, agent: &str) -> Result<Vec<i64>, Refused> {
  all(
    &ground.db,
    r#"SELECT "id" FROM "runs" WHERE "agent" = $1 AND "finished_at" IS NULL ORDER BY "id" DESC LIMIT 32"#,
    vec![agent.into()],
  )
  .await?
  .iter()
  .map(|row| row.try_get::<i64>("", "id").map_err(|why| Refused::failed(why.to_string())))
  .collect()
}

/// The run a job works in: the one its row names, else the latest of its checkout under the name it runs by.
pub async fn of_job(
  ground: &Ground,
  run_id: Option<i64>,
  worker: &str,
  run_name: &str,
) -> Result<Vec<i64>, Refused> {
  if let Some(id) = run_id.filter(|id| *id > 0) {
    return Ok(vec![id]);
  }

  Ok(
    run_ledger::of_unit(&ground.db, worker, run_name)
      .await?
      .map(|run| run.id)
      .into_iter()
      .collect(),
  )
}

/// Judges a call by the run's token: refused 403 where none of `runs` is open and standing for an owner who holds
/// `needs`, 503 where the account service does not answer; nothing is judged where the deployment names no account
/// service.
pub async fn judge(ground: &Ground, runs: &[i64], needs: &Needs<'_>) -> Result<(), Refused> {
  let relations = crate::relations::of(ground);

  if !relations.judges() || !relations.named() {
    return Ok(());
  }

  let mut open = Vec::new();

  for id in runs {
    if let Some(run) = run_ledger::read(&ground.db, *id).await?
      && run.finished_at.is_none()
    {
      open.push(run);
    }
  }

  if open.is_empty() {
    return Err(refused(
      "run-ended",
      "The run the token was issued for is not open: only an open run acts for its owner".to_owned(),
    ));
  }

  for run in &open {
    let allowed = match run.owner_account {
      Some(owner) => {
        let acts = Tuple::new(Subject::Run(run.id), Relation::ActFor, Kind::User.object(owner));

        relations.check(&acts).await?
          && relations.check(&Tuple::new(Subject::User(owner), needs.relation, needs.object)).await?
      }
      None => relations.check(&Tuple::new(Subject::System, Relation::Owner, needs.platform)).await?,
    };

    if allowed {
      return Ok(());
    }
  }

  Err(refused(
    "run-not-acting",
    format!(
      "The run does not act for an owner who holds {} on {}",
      needs.relation.name(),
      needs.object
    ),
  ))
}
