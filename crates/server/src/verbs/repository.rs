//! `bmo-agency repository add <name> --path <checkout>` and `repository remove <name> [--confirm <token>]`: a
//! repository's registration written or taken away through the server's own routes (docs/repositories.md, 「What a
//! repository row holds」 and 「Removing a repository」). Both ask with the control token where this process holds
//! one, and with the run's session token otherwise. The add route refuses a name already taken; the remove route
//! is the owner's alone, answers what a removal would take and a token before it removes anything, and refuses a
//! removal while a job holds one of the repository's checkouts. This verb prints what either answered, or the
//! route's refusal; nothing on disk — the base checkout, a worktree, a deploy tree — is touched.

use percent_encoding::{NON_ALPHANUMERIC, utf8_percent_encode};
use reqwest::Method;
use serde_json::{Map, Value};

use super::{Answer, CONTROL_TOKEN, VerbError, control_call, control_or_run_token};
use crate::lines::token::TOKEN_VARIABLE;

/// What the route answered an addition: the row it wrote, printed as `bmo agents` prints a repository, or
/// the route's refusal.
pub fn added(status: u16, answer: Option<Value>, name: &str, path: &str) -> Result<Answer, VerbError> {
  if (200..300).contains(&status) {
    let written = answer
      .as_ref()
      .and_then(|answer| answer.get("name"))
      .and_then(Value::as_str)
      .unwrap_or(name);
    let at = answer
      .as_ref()
      .and_then(|answer| answer.get("path"))
      .and_then(Value::as_str)
      .unwrap_or(path);

    return Ok(Answer::from(vec![format!("repository {written}: {at}")]));
  }

  let why = answer
    .as_ref()
    .and_then(|answer| answer.get("error"))
    .and_then(Value::as_str)
    .map_or_else(|| format!("agency's server answered {status}"), str::to_owned);

  Err(VerbError::Refused(format!("repository add: {why}")))
}

/// The repository `name` added at `path`, with the label it is shown by where one is named and marked an umbrella
/// where `umbrella` says so, through the server's `POST /repositories` route. Every other field is left at the
/// server's default.
pub async fn add(name: &str, path: &str, label: Option<&str>, umbrella: bool) -> Result<Answer, VerbError> {
  let name = name.trim();
  let path = path.trim();

  let Some(token) = control_or_run_token() else {
    return Err(VerbError::Refused(format!(
      "repository add: neither {CONTROL_TOKEN} nor {TOKEN_VARIABLE} is set in this process."
    )));
  };

  let mut body = Map::new();
  body.insert("name".to_owned(), name.into());

  // A repository names its path: an empty one is left out, so the route refuses it in its own words.
  if !path.is_empty() {
    body.insert("path".to_owned(), path.into());
  }

  if let Some(label) = label {
    body.insert("label".to_owned(), label.into());
  }

  if umbrella {
    body.insert("umbrella".to_owned(), true.into());
  }

  let body = Value::Object(body);
  let (status, answer) = control_call(&token, Method::POST, "/repositories", Some(&body))
    .await
    .map_err(|why| VerbError::Refused(format!("repository add: agency's server did not answer: {why}")))?;

  added(status, answer, name, path)
}

/// What the route answered a removal: the line naming what went; what the removal would take and the step that
/// removes it, where the call named no confirmation; or the route's refusal with its next step.
pub fn removed(name: &str, status: u16, answer: Option<Value>) -> Result<Answer, VerbError> {
  if (200..300).contains(&status) {
    return Ok(Answer::from(vec![format!("repository remove: removed {name}.")]));
  }

  let said = |field: &str| {
    answer
      .as_ref()
      .and_then(|answer| answer.get(field))
      .and_then(Value::as_str)
      .map(str::to_owned)
  };

  if status == 428
    && let Some(token) = said("confirmation")
  {
    let mut lines = vec![format!("repository remove: nothing is removed yet; removing {name} takes:")];
    let checkouts = answer.as_ref().and_then(|answer| answer.get("checkouts")).and_then(Value::as_array);

    for checkout in checkouts.into_iter().flatten() {
      let text =
        |field: &str, none: &str| checkout.get(field).and_then(Value::as_str).unwrap_or(none).to_owned();

      lines.push(format!(
        "  {} checkout {}: {} on {}",
        text("kind", "-"),
        text("name", "-"),
        text("path", "-"),
        text("nodeName", "this machine")
      ));
    }

    lines.push(format!("To remove it, run: bmo repository remove {name} --confirm {token}"));

    return Ok(Answer::from(lines));
  }

  let why = said("error").unwrap_or_else(|| format!("agency's server answered {status}"));
  let next = said("next").map(|next| format!(" {next}")).unwrap_or_default();

  Err(VerbError::Refused(format!("repository remove: {why}{next}")))
}

/// The repository `name` removed by the server's `DELETE /repositories/{repositoryName}` route: without
/// `confirmation` the route answers what the removal would take and the token, and with it removes the repository.
/// It asks with the control token where this process holds one, and with the run's session token otherwise.
pub async fn run(name: &str, confirmation: Option<&str>) -> Result<Answer, VerbError> {
  let name = name.trim();

  if name.is_empty() {
    return Err(VerbError::Refused("repository remove: name the repository to remove.".to_owned()));
  }

  let Some(token) = control_or_run_token() else {
    return Err(VerbError::Refused(format!(
      "repository remove: neither {CONTROL_TOKEN} nor {TOKEN_VARIABLE} is set in this process."
    )));
  };
  let mut path = format!("/repositories/{}", utf8_percent_encode(name, NON_ALPHANUMERIC));

  if let Some(confirmation) = confirmation.map(str::trim).filter(|given| !given.is_empty()) {
    path.push_str(&format!("?confirmation={}", utf8_percent_encode(confirmation, NON_ALPHANUMERIC)));
  }

  let (status, answer) = control_call(&token, Method::DELETE, &path, None).await.map_err(|why| {
    VerbError::Refused(format!("repository remove: agency's server did not answer: {why}"))
  })?;

  removed(name, status, answer)
}
