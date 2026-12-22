//! `skill_put`: a supervisor saves a skill of the person its session acts for, kept at home and reaching only the
//! agents it is attached to, or removes one, through agency's server (docs/tools.md, 「The skill put」).

use std::collections::BTreeMap;

use serde::Deserialize;
use serde_json::{Value, json};
use tool_call::{Answer, Control, Handed, Session};

/// The entry the manifest declares.
pub const NAMESPACE: &str = "bmo";
pub const NAME: &str = "skill_put";
pub const TITLE: &str = "Save a personal skill";
pub const DESCRIPTION: &str =
  "Save a skill of your person's, its SKILL.md and reference files whole, or remove one.";
pub const CAPABILITIES: &[&str] = &["room.tools"];

/// What a call may ask.
pub const ACTIONS: &[&str] = &["put", "remove"];

pub fn entry() -> String {
  format!("{NAMESPACE}/{NAME}")
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PutInput {
  pub name: String,
  #[serde(default)]
  pub action: Option<String>,
  #[serde(default)]
  pub files: BTreeMap<String, String>,
}

/// One call against the server `control` names.
pub async fn put_with(control: &Control, session: &Session, input: PutInput) -> Answer {
  let Some(account) = session.owner_account.as_deref().map(str::trim).filter(|account| !account.is_empty())
  else {
    return Answer::failure("this session acts for no person, and holds no personal skill");
  };
  let name = input.name.trim();
  let action = input.action.as_deref().unwrap_or("put");
  let address = format!("{}/personal-skills/{account}/{name}", control.base());
  let request = match action {
    "put" if input.files.is_empty() => {
      return Answer::failure("a put names the skill's files, SKILL.md among them");
    }
    "put" => reqwest::Client::new().put(address).json(&json!({ "files": input.files })),
    "remove" => reqwest::Client::new().delete(address),
    other => return Answer::failure(format!("{other} is no action: one of {}", ACTIONS.join(", "))),
  };
  let done = if action == "remove" { "removed" } else { "saved" };
  let body = match control.asked(request, &format!("the skill {name}"), action, done).await {
    Ok(body) => body,
    Err(refused) => return refused,
  };

  Answer::text(match (action, body.get("version").and_then(Value::as_str)) {
    ("remove", _) | (_, None) => format!("The skill {name} is removed, with every attachment of it."),
    (_, Some(version)) => format!(
      "The skill {name} is saved as version {version}. It reaches only the agents the person attaches it to."
    ),
  })
}

pub async fn call(session: &Session, arguments: Value) -> Result<Answer, String> {
  let input: PutInput =
    serde_json::from_value(arguments).map_err(|why| format!("invalid arguments: {NAME}: {why}"))?;

  let control = match Control::of(session) {
    Ok(control) => control,
    Err(why) => return Ok(Answer::failure(why)),
  };

  Ok(put_with(&control, session, input).await)
}

pub async fn answer(handed: Handed) -> Result<Value, String> {
  tool_call::answer_entry(handed, &entry(), call).await
}
