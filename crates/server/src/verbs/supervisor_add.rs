//! `bmo-agency supervisor add` and `supervisor greet` (docs/cli.md, 「A supervisor added from the shell」): the
//! first supervisor made without the console. Both read what a plain shell lacks in the deployment's
//! `env/agency.env`, the process's own environment standing over it.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use clap::{Args, Parser};
use policy::deployment::DEPLOYMENT_NAMES;
use reqwest::Method;
use serde_json::{Value, json};
use tool_call::account_service::{AccountService, Mode};
use tool_call::relations::Relations;

use super::{
  Answer, CONTROL_TOKEN, DATA_ROOT, DEPLOYMENT_SETTINGS, VerbError, control_call_at, control_port_in,
  control_token, deployment_setting,
};
use crate::lines::token::TOKEN_VARIABLE;
use crate::peers::named::{address, service_credential};

const ADD: &str = "supervisor add";
const GREET: &str = "supervisor greet";

/// What a supervisor is made of, which its greeting is heard in too.
#[derive(Args, Debug, Default)]
pub struct Chosen {
  /// What the supervisor is called.
  #[arg(long, allow_hyphen_values = true)]
  pub label: String,
  /// The provider its road goes out on.
  #[arg(long)]
  pub provider: String,
  /// The model its road goes out on.
  #[arg(long)]
  pub model: String,
  /// The road's effort, the provider's own where none is named.
  #[arg(long)]
  pub effort: Option<String>,
  /// A file holding its persona; none where not named.
  #[arg(long = "persona-file", value_name = "PATH")]
  pub persona_file: Option<PathBuf>,
  /// An installed persona of the owner's, as `supervisor persona add` prints it.
  #[arg(long = "persona-item", value_name = "ITEM", conflicts_with = "persona_file")]
  pub persona_item: Option<String>,
}

#[derive(Parser, Debug, Default)]
pub struct AddArgs {
  /// The name it is registered under: the deployment's own where none is given.
  pub name: Option<String>,
  #[command(flatten)]
  pub chosen: Chosen,
  /// The account it belongs to: the one platform administrator where none is named.
  #[arg(long, value_name = "ACCOUNT")]
  pub owner: Option<i64>,
}

#[derive(Parser, Debug, Default)]
pub struct GreetArgs {
  #[command(flatten)]
  pub chosen: Chosen,
  /// The language it greets in.
  #[arg(long, default_value = "en")]
  pub language: String,
  /// The account it greets as, whose logins it goes out on: the one platform administrator where none is named.
  #[arg(long, value_name = "ACCOUNT")]
  pub owner: Option<i64>,
}

/// The deployment's settings under `data_root`, this process's environment over them.
pub fn settings(data_root: &Path) -> BTreeMap<String, String> {
  let mut settings: BTreeMap<String, String> = dotenvy::from_path_iter(data_root.join(DEPLOYMENT_SETTINGS))
    .into_iter()
    .flatten()
    .filter_map(Result::ok)
    .collect();

  settings.extend(std::env::vars().filter(|(_, value)| !value.trim().is_empty()));
  settings.insert(DATA_ROOT.to_owned(), data_root.display().to_string());
  settings
}

/// The control token these verbs ask under: the process's own, else the deployment's, which a run's session is
/// never handed (`run`, whether this process holds a run's session token).
pub fn operator_token(data_root: &Path, own: Option<String>, run: bool) -> Option<String> {
  own.or_else(|| if run { None } else { deployment_setting(data_root, CONTROL_TOKEN) })
}

pub(super) fn operator(noun: &str, data_root: &Path) -> Result<String, VerbError> {
  let run = std::env::var_os(TOKEN_VARIABLE).is_some_and(|token| !token.is_empty());

  operator_token(data_root, control_token(), run).ok_or_else(|| {
    VerbError::Refused(format!(
      "{noun}: this is the platform operator's step, and this process holds no control token."
    ))
  })
}

// The body's fields both verbs send: what was chosen, a field nobody named left out.
fn chosen(noun: &str, chosen: &Chosen) -> Result<Value, VerbError> {
  let mut body = json!({ "label": chosen.label, "provider": chosen.provider, "model": chosen.model });

  if let Some(effort) = &chosen.effort {
    body["effort"] = json!(effort);
  }

  if let Some(path) = &chosen.persona_file {
    let persona = std::fs::read_to_string(path).map_err(|why| {
      VerbError::Refused(format!("{noun}: the persona file {} could not be read: {why}", path.display()))
    })?;

    body["persona"] = json!(persona.trim());
  }

  if let Some(item) = &chosen.persona_item {
    body["personaItem"] = json!(item);
  }

  Ok(body)
}

// The route's own words for a call it did not take.
pub(super) fn said(status: u16, answer: Option<&Value>) -> String {
  answer
    .and_then(|answer| answer.get("error"))
    .and_then(Value::as_str)
    .map_or_else(|| format!("it answered {status}"), str::to_owned)
}

pub(super) fn account_service(data_root: &Path, vars: &BTreeMap<String, String>) -> AccountService {
  AccountService::read(data_root, Mode::read(data_root), |name| vars.get(name).cloned())
}

/// The account a verb stands for: the owner named, else the platform's one administrator.
pub(super) async fn owner_of(
  noun: &str,
  named: Option<i64>,
  data_root: &Path,
  vars: &BTreeMap<String, String>,
) -> Result<i64, VerbError> {
  match named {
    Some(owner) => Ok(owner),
    None => sole_administrator(noun, data_root, vars).await,
  }
}

async fn sole_administrator(
  noun: &str,
  data_root: &Path,
  vars: &BTreeMap<String, String>,
) -> Result<i64, VerbError> {
  let refused = |why: String| VerbError::Refused(format!("{noun}: {why}"));
  let relations = Relations::new(account_service(data_root, vars));

  if !relations.judges() {
    return Err(refused(
      "this installation judges no accounts, so none is taken for the owner; name it with --owner <account>."
        .to_owned(),
    ));
  }

  match relations.administrators().await.map_err(|why| refused(why.to_string()))?.as_slice() {
    [one] => Ok(*one),
    [] => Err(refused(
      "no platform administrator stands to own it; make the first account, or name one with --owner <account>."
        .to_owned(),
    )),
    several => {
      let named = several.iter().map(i64::to_string).collect::<Vec<_>>().join(", ");

      Err(refused(format!(
        "accounts {named} are all platform administrators; name the owner with --owner <account>."
      )))
    }
  }
}

/// The supervisor added through the receiver, which makes its room, under `vars`, the deployment's settings.
pub async fn add(
  asked: &AddArgs,
  data_root: &Path,
  vars: &BTreeMap<String, String>,
) -> Result<Answer, VerbError> {
  let refused = |why: String| VerbError::Refused(format!("{ADD}: {why}"));
  let mut body = chosen(ADD, &asked.chosen)?;
  let (Some(url), Some(credential)) = (
    address(vars, "BMO_RECEIVER_URL"),
    service_credential(vars, "the receiver", "BMO_RECEIVER_TOKEN", "BMO_RECEIVER_TOKEN_FILE"),
  ) else {
    return Err(refused(format!("{DEPLOYMENT_SETTINGS} names no receiver and token to add it through.")));
  };
  let owner = owner_of(ADD, asked.owner, data_root, vars).await?;
  let name = match &asked.name {
    Some(name) => name.clone(),
    None => DEPLOYMENT_NAMES.read(|variable| vars.get(variable).cloned()).agent_key,
  };

  body["name"] = json!(name);
  body["room"] = json!(asked.chosen.label);
  body["ownerAccount"] = json!(owner);

  let answer = credential
    .send(crate::transport_road::client(&url).post(format!("{url}/supervisors")).json(&body))
    .await
    .map_err(|why| refused(format!("the receiver did not answer: {why}")))?;
  let status = answer.status().as_u16();

  if !answer.status().is_success() {
    let answer: Option<Value> = answer.json().await.ok();
    let next = if answer.as_ref().and_then(|answer| answer["code"].as_str()) == Some("name-taken") {
      format!(" `supervisor show {name}` shows the one standing.")
    } else {
      String::new()
    };

    return Err(refused(format!("{}{next}", said(status, answer.as_ref()))));
  }

  Ok(Answer::from(vec![format!("{ADD}: {name} is registered for account {owner}.")]))
}

/// The one line a supervisor made of what was chosen would greet with, asked of agency's server at `port` for the
/// account that would own it; nothing is written.
pub async fn greet(
  asked: &GreetArgs,
  token: &str,
  port: u16,
  data_root: &Path,
  vars: &BTreeMap<String, String>,
) -> Result<Answer, VerbError> {
  let refused = |why: String| VerbError::Refused(format!("{GREET}: {why}"));
  let mut body = chosen(GREET, &asked.chosen)?;

  body["language"] = json!(asked.language);

  let owner = owner_of(GREET, asked.owner, data_root, vars).await?;
  let (status, answer) =
    control_call_at(data_root, port, token, Method::POST, "/greeting-runs", Some(&body), Some(owner))
      .await
      .map_err(|why| refused(format!("agency's server did not answer: {why}")))?;
  let text = answer.as_ref().and_then(|answer| answer["text"].as_str());

  match text {
    Some(text) if (200..300).contains(&status) => Ok(Answer::from(vec![text.to_owned()])),
    _ => Err(refused(said(status, answer.as_ref()))),
  }
}

/// `supervisor add` as the shell runs it.
pub async fn run_add(data_root: &Path, asked: &AddArgs) -> Result<Answer, VerbError> {
  operator(ADD, data_root)?;
  add(asked, data_root, &settings(data_root)).await
}

/// `supervisor greet` as the shell runs it.
pub async fn run_greet(data_root: &Path, asked: &GreetArgs) -> Result<Answer, VerbError> {
  let token = operator(GREET, data_root)?;
  let port = control_port_in(data_root).map_err(|why| VerbError::Refused(format!("{GREET}: {why}")))?;

  greet(asked, &token, port, data_root, &settings(data_root)).await
}
