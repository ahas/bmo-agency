//! What an item's `model`, `role`, `agent` and `ordered-by` labels may name, published to the job service, which refuses an
//! item filed or a label changed naming anything else (docs/agent-control.md, 「A label agency does not hold is
//! refused as it is set」). Each key's values are published where they differ from what agency last published,
//! kept in its settings table under `label_values:<key>`, so a job service that did not answer is brought up to
//! date at the next try.

use std::collections::{BTreeMap, BTreeSet};

use sea_orm::DatabaseConnection;
use serde_json::json;

use crate::queue::orderer::{JobService, ORDERED_BY};
use crate::queue::settings;
use crate::repositories::{
  AGENT_LABEL, AUTO, MODEL_LABEL, ROLE_LABEL, stage_agent_label, stage_model_label,
};
use crate::role_agents::RoleAgent;

/// The settings rows, one a label key, of the values last published for it, as a JSON list.
pub const PUBLISHED_PREFIX: &str = "label_values:";

/// The values each label may name: every role the store holds for `role`; every agent, switched on or off, for
/// `agent` and each stage's `agent-<stage>`; every model an agent's road names, by its own name and as
/// `<provider>/<model>`, for `model` and each stage's `model-<stage>`; and `auto`, which names none, under each of
/// those. `ordered-by` names a supervisor, so it holds their names alone.
pub fn values(
  roles: &[String],
  agents: &[RoleAgent],
  supervisors: &[String],
) -> BTreeMap<String, Vec<String>> {
  let with_auto = |names: BTreeSet<String>| -> Vec<String> {
    let mut names = names;

    names.insert(AUTO.to_owned());
    names.into_iter().collect()
  };
  let models: BTreeSet<String> = agents
    .iter()
    .filter_map(|agent| Some((agent.provider.as_deref()?, agent.model.as_deref()?)))
    .flat_map(|(provider, model)| [model.to_owned(), format!("{provider}/{model}")])
    .collect();
  // An agent is named by its key or by its label (docs/role-agents.md, 「What an agent row holds」).
  let agent_values = with_auto(
    agents
      .iter()
      .flat_map(|agent| [Some(agent.name.clone()), agent.label.clone()])
      .flatten()
      .collect(),
  );
  let model_values = with_auto(models);
  let mut held = BTreeMap::from([
    (ROLE_LABEL.to_owned(), with_auto(roles.iter().cloned().collect())),
    (AGENT_LABEL.to_owned(), agent_values.clone()),
    (MODEL_LABEL.to_owned(), model_values.clone()),
    (ORDERED_BY.to_owned(), supervisors.to_vec()),
  ]);

  // Every node that holds a seat names its own agent and model: the same values, under the label its key names
  // (docs/repositories.md, 「An agent an item names」).
  for node in policy::job_review::JOB_REVIEW.pipeline.node.iter().filter(|node| node.holds_seat()) {
    held.insert(stage_agent_label(&node.key), agent_values.clone());
    held.insert(stage_model_label(&node.key), model_values.clone());
  }

  held
}

/// Each label's values published to the job service where they differ from what was last published; what could
/// not be read or published, said.
pub async fn publish(db: &DatabaseConnection, service: &JobService) -> Result<(), String> {
  let fault = |why: crate::Refusal| why.detail;
  let roles = crate::agent_roles::names(db).await.map_err(|why| why.detail)?;
  let agents = crate::role_agents::every(db).await.map_err(|why| why.detail)?;

  let supervisors: Vec<String> = crate::supervisors::every(db)
    .await
    .map_err(|why| why.detail)?
    .into_iter()
    .map(|supervisor| supervisor.name)
    .collect();

  for (key, values) in values(&roles, &agents, &supervisors) {
    let kept = format!("{PUBLISHED_PREFIX}{key}");
    let listed = json!(values).to_string();

    if settings::get(db, &kept).await.map_err(fault)?.as_deref() == Some(listed.as_str()) {
      continue;
    }

    put(service, &key, &values).await?;
    settings::set(db, &kept, &listed).await.map_err(fault)?;
    println!("label values: {key} published, {} values", values.len());
  }

  Ok(())
}

// One key's values put to the job service's `PUT /label-values/{key}`.
async fn put(service: &JobService, key: &str, values: &[String]) -> Result<(), String> {
  let answer = service
    .send(
      service
        .request(reqwest::Method::PUT, &format!("/label-values/{key}"))
        .json(&json!({ "values": values })),
    )
    .await
    .map_err(|why| why.to_string())?;

  if answer.status().is_success() {
    Ok(())
  } else {
    Err(format!(
      "the job service answered {} to the label values of {key}",
      answer.status().as_u16()
    ))
  }
}
