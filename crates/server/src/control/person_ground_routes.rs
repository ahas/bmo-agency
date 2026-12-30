//! The folders of an account's own ground that agency keeps (docs/account-isolation.md, 「A hosted
//! entry's path」): the home its isolation node runs as, and the work folder kept for every agent whose
//! owner account it is. What the receiver keeps of the same ground, the files the account's rooms hold,
//! it adds beside these when it answers the whole to a unit opening a path a caller names
//! (bmo-app-transport's `Ground`).

use axum::http::{Method, StatusCode};
use axum::response::Response;
use bmo_agency_client::PersonGround;

use super::personal_skill_routes::{OWN_ACCOUNT, account_of};
use super::{Call, Refused, Route, answer};
use crate::account_isolation::Isolation;
use crate::places::Ground;

/// The account's own ground as agency keeps it: its isolation home, and each of its agents' work folder.
pub struct GetPersonGround;

impl Route for GetPersonGround {
  const METHOD: Method = Method::GET;
  const PATH: &'static str = "/person-ground/{ownerAccount}";

  async fn answer(&self, call: Call) -> Result<Response, Refused> {
    let account = account_of(&call, OWN_ACCOUNT).await?;
    let person = account
      .parse::<i64>()
      .map_err(|_| Refused::new(StatusCode::BAD_REQUEST, "an account is a number"))?;
    let folders = account_ground(call.ground(), person).await?;

    Ok(answer(
      StatusCode::OK,
      serde_json::to_value(PersonGround {
        account: person,
        folders,
      })
      .expect("the answer is a plain record"),
    ))
  }
}

/// An account's own ground as agency keeps it: the home its isolation node runs as, then the work folder of every
/// agent whose owner account it is, by folder.
pub async fn account_ground(ground: &Ground, person: i64) -> Result<Vec<String>, Refused> {
  let mut folders: Vec<String> = Vec::new();

  // The home an account's isolation node runs as, whether or not that node has been stood up yet: the ground is
  // where its work may stand, not a promise that a folder already does.
  if let Some(isolation) = Isolation::of_account(&person.to_string()) {
    folders.push(isolation.home.to_string_lossy().into_owned());
  }

  let data_root = &ground.roots.data;
  let mut workspaces: Vec<String> = crate::supervisors::every(&ground.db)
    .await?
    .into_iter()
    .filter(|supervisor| supervisor.owner_account == Some(person))
    .map(|supervisor| workspace(data_root, &supervisor.name))
    .collect();

  // Every seat of theirs, a project's copy among them, each with a work folder of its own.
  workspaces.extend(
    crate::role_agents::every(&ground.db)
      .await?
      .into_iter()
      .filter(|agent| agent.owner_account == Some(person))
      .map(|agent| workspace(data_root, &agent.name)),
  );

  workspaces.sort();
  workspaces.dedup();
  folders.extend(workspaces);

  Ok(folders)
}

/// The work folder kept for one agent alone, named as the tool that makes it names it.
pub fn workspace(data_root: &std::path::Path, agent: &str) -> String {
  tool_call::agent_workspace(data_root, agent).to_string_lossy().into_owned()
}

crate::moved!(GetPersonGround {
  id: "getPersonGround",
  summary: "The account's own ground as agency keeps it: its isolation home, and each of its agents' work folder.",
  params: [OWNER_ACCOUNT_IN_PATH],
  answers: [200: PersonGround],
  codes: ["bad-request", "forbidden"],
});
