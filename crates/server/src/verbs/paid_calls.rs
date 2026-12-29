//! `bmo-agency paid-calls` (docs/paid-calls.md): a job asks for calls on a paid key, the supervisor grants them
//! outside the job, and either closes or lists the permits.

use harness_machine::members;
use harness_providers::member::costs_nothing;
use policy::fill_marks;
use policy::paid_calls::PAID_CALLS;

use super::{Answer, VerbError};
use crate::paid_calls::{self, Granted, PaidModel, Permit, Request, State};
use crate::places::Ground;

// The longest word a job's question takes (bmo-job's ask words).
const WORD_MOST: usize = 80;
const MICROS: f64 = 1_000_000.0;

/// What the verb was asked.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PaidCallsAsked {
  pub ask: bool,
  pub grant: Option<i64>,
  pub close: Option<i64>,
  pub list: bool,
  pub model: Option<String>,
  pub calls: Option<i64>,
  pub usd: Option<f64>,
  pub purpose: Option<String>,
}

/// Who runs the verb: a job, by its run's name where it has one, or a person outside any job.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Caller {
  Job(String),
  Outside,
}

fn refused(sentence: &str, marks: &[(&str, &str)]) -> VerbError {
  VerbError::Refused(fill_marks(sentence, marks))
}

// The limits as given: a count above zero and an amount above zero, in millionths of a dollar.
fn limits(asked: &PaidCallsAsked) -> Result<(Option<i64>, Option<i64>), VerbError> {
  let usd = match asked.usd {
    Some(usd) if !(usd.is_finite() && usd * MICROS >= 1.0) => {
      return Err(refused(&PAID_CALLS.words.limit, &[]));
    }
    usd => usd.map(|usd| (usd * MICROS).round() as i64),
  };

  if asked.calls.is_some_and(|calls| calls <= 0) {
    return Err(refused(&PAID_CALLS.words.limit, &[]));
  }

  Ok((asked.calls, usd))
}

fn dollars(micros: i64) -> String {
  format!("{:.4}", micros as f64 / MICROS)
}

fn limit_words(calls: i64, usd_micros: Option<i64>) -> String {
  let words = &PAID_CALLS.words;

  match usd_micros {
    Some(usd) => fill_marks(&words.limit_usd, &[("calls", &calls.to_string()), ("usd", &dollars(usd))]),
    None => fill_marks(&words.limit_calls, &[("calls", &calls.to_string())]),
  }
}

fn clock(at_ms: i64) -> String {
  chrono::DateTime::from_timestamp_millis(at_ms)
    .map(|at| at.with_timezone(&chrono::Local).format("%Y-%m-%d %H:%M").to_string())
    .unwrap_or_else(|| at_ms.to_string())
}

fn gateway(ground: &Ground) -> String {
  harness_machine::gateway::url(ground.vars().get("BMO_LLM_GATEWAY_URL").map(String::as_str))
}

fn quoted(words: &str) -> Result<String, VerbError> {
  shlex::try_quote(words)
    .map(|word| word.into_owned())
    .map_err(|why| VerbError::Refused(why.to_string()))
}

// Why the model is none the account may be permitted.
async fn unpermitted(
  ground: &Ground,
  members: &[members::Member],
  paid: &[PaidModel],
  item: i64,
  model: &str,
) -> Result<VerbError, VerbError> {
  let words = &PAID_CALLS.words;
  let member = members.iter().find(|member| member.name == model);

  if member.is_some_and(costs_nothing) {
    return Ok(refused(&words.free, &[("model", model)]));
  }

  let registered = model.split_once('@').map_or(model, |(name, _)| name);
  let own = store::one(
    &ground.db,
    r#"SELECT 1 AS "one" FROM "registered_models" WHERE "name" = $1"#,
    vec![registered.into()],
  )
  .await?;

  if own.is_some() {
    return Ok(refused(&words.free, &[("model", model)]));
  }

  if members.iter().any(|member| member.name == registered) {
    let models = paid.iter().map(|one| one.name.as_str()).collect::<Vec<_>>().join(", ");

    return Ok(refused(&words.not_yours, &[("model", model), ("models", &models)]));
  }

  Ok(refused(
    &words.not_served,
    &[
      ("model", model),
      ("item", &item.to_string()),
      ("question", &quoted(&fill_marks(&words.not_served_question, &[("model", model)]))?),
      ("why", &quoted(&words.not_served_why)?),
      ("add", &quoted(&fill_marks(&words.not_served_add, &[("model", model)]))?),
      ("own", &quoted(&words.option_own)?),
    ],
  ))
}

async fn ask(ground: &Ground, run: &str, asked: &PaidCallsAsked, now_ms: i64) -> Result<Answer, VerbError> {
  let words = &PAID_CALLS.words;
  let Some(model) = asked.model.as_deref() else {
    return Err(refused(&words.usage, &[]));
  };
  let (calls, usd_micros) = limits(asked)?;
  let calls = match (calls, usd_micros) {
    (Some(calls), _) => calls,
    (None, Some(_)) => PAID_CALLS.calls_most_for_usd,
    (None, None) => return Err(refused(&words.limit, &[])),
  };
  let purpose = asked.purpose.as_deref().unwrap_or_default().trim();

  if purpose.is_empty()
    || purpose.chars().count() > PAID_CALLS.purpose_most
    || purpose.contains(['\n', '\r'])
    || purpose.split_whitespace().any(|word| word.chars().count() > WORD_MOST)
  {
    return Err(refused(
      &words.purpose,
      &[("most", &PAID_CALLS.purpose_most.to_string()), ("word", &WORD_MOST.to_string())],
    ));
  }

  let job = crate::job_facts::latest_in_run(&ground.db, run)
    .await?
    .ok_or_else(|| refused(&words.no_job, &[("run", run)]))?
    .id;
  let item = crate::job_facts::item_of(&ground.db, job)
    .await?
    .ok_or_else(|| refused(&words.no_job, &[("run", run)]))?;
  let account = match crate::job_facts::agent_of(&ground.db, job).await? {
    Some(agent) => crate::supply::account_of(ground, &agent).await?,
    None => None,
  }
  .ok_or_else(|| refused(&words.no_account, &[]))?;
  let members = members::read(&members::path(ground.machine().data_root())).map_err(VerbError::Refused)?;
  let paid = paid_calls::models_of(&ground.db, &members, account).await?;
  let Some(found) = paid.iter().find(|one| one.name == model) else {
    return Err(unpermitted(ground, &members, &paid, item, model).await?);
  };

  if let Some(long) = [format!("env/{}", found.key_file), found.name.clone()]
    .iter()
    .find(|word| word.chars().count() > WORD_MOST)
  {
    return Err(refused(&words.long_name, &[("name", long)]));
  }

  let request = Request {
    run: run.to_owned(),
    job,
    item,
    account,
    model: found.clone(),
    purpose: purpose.to_owned(),
    calls,
    usd_micros,
  };
  let permit = paid_calls::request(&ground.db, &request, now_ms).await?.to_string();
  let question = fill_marks(
    &words.question,
    &[
      ("permit", &permit),
      ("key_file", &request.model.key_file),
      ("model", &request.model.name),
      ("limit", &limit_words(calls, usd_micros)),
      ("purpose", purpose),
    ],
  );
  let command = format!(
    "bmo job ask --item {item} --question {} --why {} --option {} --option {} --recommend 2",
    quoted(&question)?,
    quoted(&words.why)?,
    quoted(&fill_marks(&words.option_grant, &[("permit", &permit)]))?,
    quoted(&words.option_own)?,
  );

  Ok(vec![fill_marks(&words.asked, &[("permit", &permit)]), command].into())
}

async fn grant(
  ground: &Ground,
  caller: &Caller,
  id: i64,
  asked: &PaidCallsAsked,
  now_ms: i64,
) -> Result<Answer, VerbError> {
  let words = &PAID_CALLS.words;
  let named = id.to_string();

  if *caller != Caller::Outside {
    return Err(refused(&words.grant_in_job, &[("permit", &named)]));
  }

  let (calls, usd_micros) = limits(asked)?;
  let data_root = ground.machine().data_root().to_path_buf();
  let until_ms = match paid_calls::grant(&ground.db, &data_root, id, calls, usd_micros, now_ms).await? {
    Granted::Open { until_ms } => until_ms,
    Granted::Unknown => return Err(refused(&words.unknown, &[("permit", &named)])),
    Granted::Already => return Err(refused(&words.already_granted, &[("permit", &named)])),
    Granted::Closed => return Err(refused(&words.closed_already, &[("permit", &named)])),
  };
  let permit = paid_calls::permit(&ground.db, id)
    .await?
    .ok_or_else(|| refused(&words.unknown, &[("permit", &named)]))?;

  Ok(
    vec![fill_marks(
      &words.granted,
      &[
        ("permit", &named),
        ("until", &clock(until_ms)),
        ("model", &permit.model),
        ("limit", &limit_words(permit.calls, permit.usd_micros)),
        ("file", &paid_calls::key_path(&data_root, id).display().to_string()),
        ("gateway", &gateway(ground)),
      ],
    )]
    .into(),
  )
}

async fn close(ground: &Ground, caller: &Caller, id: i64, now_ms: i64) -> Result<Answer, VerbError> {
  let words = &PAID_CALLS.words;
  let named = id.to_string();
  let permit = paid_calls::permit(&ground.db, id)
    .await?
    .ok_or_else(|| refused(&words.unknown, &[("permit", &named)]))?;

  if matches!(caller, Caller::Job(run) if *run != permit.run) {
    return Err(refused(&words.not_this_job, &[("permit", &named)]));
  }

  if !paid_calls::close(&ground.db, ground.machine().data_root(), id, now_ms).await? {
    return Err(refused(&words.closed_already, &[("permit", &named)]));
  }

  Ok(vec![fill_marks(&words.closed, &[("permit", &named)])].into())
}

fn listed(ground: &Ground, permit: &Permit, now_ms: i64) -> Vec<String> {
  let words = &PAID_CALLS.words;
  let named = permit.id.to_string();
  let state = permit.state(now_ms);
  let state_word = match state {
    State::Waiting => &words.state_waiting,
    State::Open => &words.state_open,
    State::Spent => &words.state_spent,
    State::Expired => &words.state_expired,
    State::Closed => &words.state_closed,
  };
  let unpriced = if permit.unpriced > 0 {
    fill_marks(&words.listed_unpriced, &[("count", &permit.unpriced.to_string())])
  } else {
    String::new()
  };
  let mut lines = vec![fill_marks(
    &words.listed,
    &[
      ("permit", &named),
      ("state", state_word),
      ("model", &permit.model),
      ("key_file", &permit.key_file),
      ("used", &permit.used.to_string()),
      ("limit", &limit_words(permit.calls, permit.usd_micros)),
      ("spent", &dollars(permit.spent_micros)),
      ("unpriced", &unpriced),
      ("purpose", &permit.purpose),
    ],
  )];

  match state {
    State::Waiting => lines.push(fill_marks(&words.listed_waiting, &[("permit", &named)])),
    State::Open => lines.push(fill_marks(
      &words.listed_open,
      &[
        (
          "file",
          &paid_calls::key_path(ground.machine().data_root(), permit.id).display().to_string(),
        ),
        ("gateway", &gateway(ground)),
        ("until", &permit.expires_at.map(clock).unwrap_or_default()),
      ],
    )),
    State::Spent | State::Expired | State::Closed => {}
  }

  lines
}

/// The verb, one of its four forms.
pub async fn paid_calls(
  ground: &Ground,
  caller: &Caller,
  asked: &PaidCallsAsked,
  now_ms: i64,
) -> Result<Answer, VerbError> {
  let words = &PAID_CALLS.words;

  match (asked.ask, asked.grant, asked.close, asked.list) {
    (true, None, None, false) => match caller {
      Caller::Job(run) => ask(ground, run, asked, now_ms).await,
      Caller::Outside => Err(refused(&words.not_a_job, &[])),
    },
    (false, Some(id), None, false) => grant(ground, caller, id, asked, now_ms).await,
    (false, None, Some(id), false) => close(ground, caller, id, now_ms).await,
    (false, None, None, true) => {
      let run = match caller {
        Caller::Job(run) => Some(run.as_str()),
        Caller::Outside => None,
      };
      let permits = paid_calls::permits(&ground.db, run).await?;

      if permits.is_empty() {
        return Ok(vec![words.none.clone()].into());
      }

      Ok(
        permits
          .iter()
          .flat_map(|permit| listed(ground, permit, now_ms))
          .collect::<Vec<_>>()
          .into(),
      )
    }
    _ => Err(refused(&words.usage, &[])),
  }
}
