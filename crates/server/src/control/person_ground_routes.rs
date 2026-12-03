//! The folders of an account's own ground that agency keeps (docs/account-isolation.md, 「A hosted
//! entry's path」): the home its isolation node runs as, and the work folder kept for every agent whose
//! owner account it is. What the receiver keeps of the same ground, the files the account's rooms hold,
//! it adds beside these when it answers the whole to a unit opening a path a caller names
//! (bmo-app-transport's `Ground`).

use axum::http::{Method, StatusCode};
use axum::response::Response;
use bmo_agency_client::PersonGround;

use super::personal_skill_routes::account_of;
use super::{Call, Refused, Route, answer};
use crate::account_isolation::Isolation;
use crate::organisation::own_agents;

/// The account's own ground as agency keeps it: its isolation home, and each of its agents' work folder.
pub struct GetPersonGround;

impl Route for GetPersonGround {
  const METHOD: Method = Method::GET;
  const PATH: &'static str = "/person-ground/{ownerAccount}";

  async fn answer(&self, call: Call) -> Result<Response, Refused> {
    let account = account_of(&call).await?;
    let person = account
      .parse::<i64>()
      .map_err(|_| Refused::new(StatusCode::BAD_REQUEST, "an account is a number"))?;

    let mut folders: Vec<String> = Vec::new();

    // The home an account's isolation node runs as, whether or not that node has been stood up yet: the
    // ground is where its work may stand, not a promise that a folder already does.
    if let Some(isolation) = Isolation::of_account(&account) {
      folders.push(isolation.home.to_string_lossy().into_owned());
    }

    let data_root = call.data_root();
    let mut workspaces: Vec<String> = crate::supervisors::every(&call.ground().db)
      .await?
      .into_iter()
      .filter(|supervisor| supervisor.owner_account == Some(person))
      .map(|supervisor| workspace(&data_root, &supervisor.name))
      .collect();

    workspaces.extend(
      own_agents::held(call.ground(), person)
        .await?
        .into_iter()
        .map(|agent| workspace(&data_root, &agent.name)),
    );

    workspaces.sort();
    workspaces.dedup();
    folders.extend(workspaces);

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

/// The work folder kept for one agent alone, named as the tool that makes it names it.
fn workspace(data_root: &std::path::Path, agent: &str) -> String {
  tool_call::agent_workspace(data_root, agent).to_string_lossy().into_owned()
}

crate::moved!(GetPersonGround);
