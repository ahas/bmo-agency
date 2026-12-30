//! The supervisors a supervisor shares its memories with (docs/supervisors.md, 「Sharing memories」; docs/api.md,
//! 「supervisors」): the pairs its owner chose, and which partners it can read now.

use std::collections::BTreeSet;

use axum::http::{Method, StatusCode};
use axum::response::Response;
use policy::control_words::CONTROL_WORDS;
use sea_orm::{ConnectionTrait, TransactionTrait};
use serde_json::{Value, json};
use store::{all, run};

use super::sessions::{ask_agent_resets, asked_by, carry_out_waiting};
use super::supervisor_routes::refuse_bound;
use super::supervisor_settings::Settings;
use super::{Call, Refused, Route, answer, forbidden};
use crate::access::Acting;
use crate::places::Ground;
use crate::relations::{Kind, Relation, Subject, Tuple};
use crate::supervisors::{Supervisor, named};

/// The supervisor the path names, refused 404 where none is held.
async fn held<C: ConnectionTrait>(db: &C, agent: &str) -> Result<Supervisor, Refused> {
  named(db, agent)
    .await?
    .ok_or_else(|| Refused::new(StatusCode::NOT_FOUND, format!("No supervisor named {agent} is held.")))
}

/// The partners `agent` is paired with, by name.
async fn partners<C: ConnectionTrait>(db: &C, agent: &str) -> Result<BTreeSet<String>, Refused> {
  let rows = all(
    db,
    r#"SELECT "second" AS "name" FROM "supervisor_memory_shares" WHERE "first" = $1
       UNION
       SELECT "first" FROM "supervisor_memory_shares" WHERE "second" = $1"#,
    vec![agent.into()],
  )
  .await?;

  Ok(rows.iter().map(|row| row.try_get::<String>("", "name")).collect::<Result<_, _>>()?)
}

// A pair's two names as its row holds them, in byte order.
fn pair<'a>(one: &'a str, other: &'a str) -> (&'a str, &'a str) {
  if one < other { (one, other) } else { (other, one) }
}

/// The partners `reader` can read now: none where its brain is off or it has no owner; else each partner whose
/// memory the reader holds `viewer` on and whose supervisor the reader's owner may see. None where the account
/// service does not answer.
async fn reads(
  ground: &Ground,
  reader: &Supervisor,
  with: &BTreeSet<String>,
) -> Result<Vec<Value>, Refused> {
  let Some(owner) = reader.owner_account else { return Ok(Vec::new()) };

  if with.is_empty() || !Settings::of(&ground.db, &reader.name).await?.brain_on {
    return Ok(Vec::new());
  }

  let mut paired = Vec::new();

  for name in with {
    if let Some(partner) = named(&ground.db, name).await?
      && let Some(account) = partner.owner_account
    {
      paired.push((partner, account));
    }
  }

  // Two checks a partner, asked in one call.
  let asked: Vec<Tuple> = paired
    .iter()
    .flat_map(|(partner, _)| {
      [
        Tuple::new(
          Subject::Supervisor(reader.name.clone()),
          Relation::Viewer,
          Kind::Memory.object(&partner.name),
        ),
        Tuple::new(Subject::User(owner), Relation::Viewer, Kind::Supervisor.object(&partner.name)),
      ]
    })
    .collect();
  let allowed = match crate::relations::of(ground).checks(&asked).await {
    Ok(allowed) => allowed,
    Err(why) => {
      eprintln!("agency: {} reads no shared memory: {why}", reader.name);

      return Ok(Vec::new());
    }
  };

  Ok(
    paired
      .iter()
      .zip(allowed.chunks(2))
      .filter(|(_, allowed)| allowed.iter().all(|one| *one))
      .map(|((partner, account), _)| {
        json!({ "name": partner.name, "label": partner.label, "ownerAccount": account })
      })
      .collect(),
  )
}

async fn shown(ground: &Ground, supervisor: &Supervisor) -> Result<Value, Refused> {
  let with = partners(&ground.db, &supervisor.name).await?;
  let reads = reads(ground, supervisor, &with).await?;

  Ok(json!({ "with": with, "reads": reads }))
}

/// `GET /supervisors/{supervisorName}/memory-shares`: the partners chosen, and those read now.
pub struct SupervisorMemorySharesRead;

impl Route for SupervisorMemorySharesRead {
  const METHOD: Method = Method::GET;
  const PATH: &'static str = "/supervisors/{supervisorName}/memory-shares";

  async fn answer(&self, call: Call) -> Result<Response, Refused> {
    let agent = call.param("supervisorName").unwrap_or_default().to_owned();
    let supervisor = held(call.store(), &agent).await?;

    Ok(answer(StatusCode::OK, shown(call.ground(), &supervisor).await?))
  }
}

crate::moved!(SupervisorMemorySharesRead {
  id: "getSupervisorMemoryShares",
  summary: "The supervisors a supervisor shares its memories with.",
  params: [SUPERVISOR_NAME_IN_PATH],
  answers: [200: SupervisorMemoryShares],
  codes: ["not-found"],
});

// The names `with` lists.
fn listed(body: &Value) -> Result<BTreeSet<String>, Refused> {
  body
    .get("with")
    .and_then(Value::as_array)
    .and_then(|names| names.iter().map(|name| name.as_str().map(str::to_owned)).collect())
    .ok_or_else(|| Refused::new(StatusCode::BAD_REQUEST, "with (a list of supervisor names) is required."))
}

/// Whether `supervisor` may be paired with the supervisor `name`: it is another, held and owned, the caller may
/// change it, and each owner may see the other's supervisor, so that no memory reaches another person.
async fn may_pair(
  ground: &Ground,
  acting: Acting,
  supervisor: &Supervisor,
  name: &str,
) -> Result<(), Refused> {
  let refused = |why: String| Refused::new(StatusCode::BAD_REQUEST, why);

  if name == supervisor.name {
    return Err(refused("A supervisor is not paired with itself.".to_owned()));
  }

  let Some(partner) = named(&ground.db, name).await? else {
    return Err(refused(format!("No supervisor named {name} is held.")));
  };
  let (Some(owner), Some(partner_owner)) = (supervisor.owner_account, partner.owner_account) else {
    return Err(refused("A supervisor no account owns shares no memory.".to_owned()));
  };
  let object = Kind::Supervisor.object(name);

  acting
    .may_change(ground, partner.owner_account, &object, &format!("the supervisor {name}"))
    .await?;

  if !crate::relations::views(ground, owner, &object).await?
    || !crate::relations::views(ground, partner_owner, &Kind::Supervisor.object(&supervisor.name)).await?
  {
    return Err(forbidden(format!(
      "The owners of {} and {name} do not reach each other's supervisor",
      supervisor.name
    )));
  }

  refuse_bound(supervisor)?;
  refuse_bound(&partner)
}

/// `PUT /supervisors/{supervisorName}/memory-shares`: the whole list of partners. A pair added is checked before
/// anything is written; a pair taken off starts both supervisors' sessions afresh, since they hold what they read.
pub struct SupervisorMemorySharesChange;

impl Route for SupervisorMemorySharesChange {
  const METHOD: Method = Method::PUT;
  const PATH: &'static str = "/supervisors/{supervisorName}/memory-shares";

  async fn answer(&self, mut call: Call) -> Result<Response, Refused> {
    let agent = call.param("supervisorName").unwrap_or_default().to_owned();
    let body = call.body().await?;
    let acting = Acting::of(&call).await?;
    let ground = call.shared_ground();
    let supervisor = held(&ground.db, &agent).await?;
    let wanted = listed(&body)?;

    // A run's session token passes the front with the path's row unjudged, so it is judged here.
    acting
      .may_change(
        &ground,
        supervisor.owner_account,
        &Kind::Supervisor.object(&agent),
        &format!("the supervisor {agent}"),
      )
      .await?;

    let standing = partners(&ground.db, &agent).await?;

    for name in wanted.difference(&standing) {
      may_pair(&ground, acting, &supervisor, name).await?;
    }

    let by = asked_by(&body);
    let now = chrono::Utc::now().timestamp_millis();
    let written = ground.db.begin().await?;

    for name in wanted.difference(&standing) {
      let (first, second) = pair(&agent, name);

      run(
        &written,
        r#"INSERT INTO "supervisor_memory_shares" ("first", "second", "set_by", "set_at")
           VALUES ($1, $2, $3, $4) ON CONFLICT DO NOTHING"#,
        vec![first.into(), second.into(), by.clone().into(), now.into()],
      )
      .await?;
    }

    let mut tell = false;

    for name in standing.difference(&wanted) {
      let (first, second) = pair(&agent, name);

      run(
        &written,
        r#"DELETE FROM "supervisor_memory_shares" WHERE "first" = $1 AND "second" = $2"#,
        vec![first.into(), second.into()],
      )
      .await?;

      for side in [first, second] {
        tell |=
          ask_agent_resets(&written, side, &by, &CONTROL_WORDS.supervisors.shares_reset_reason).await?;
      }
    }

    written.commit().await?;

    if tell {
      carry_out_waiting(&call).await;
    }

    // The answer's `reads` stands on the relations of the pairs just written.
    if let Err(why) = crate::relations::reconcile(&ground).await {
      eprintln!("agency: the relations of {agent}'s shared memory were not set right: {why}");
    }

    Ok(answer(StatusCode::OK, shown(&ground, &supervisor).await?))
  }
}

crate::moved!(SupervisorMemorySharesChange {
  id: "setSupervisorMemoryShares",
  summary: "Set whom a supervisor shares its memories with.",
  params: [SUPERVISOR_NAME_IN_PATH],
  body: SupervisorMemorySharesChange,
  answers: [200: SupervisorMemoryShares],
  codes: ["bad-request", "forbidden", "not-found", "access-unchecked", "room-bound"],
});
