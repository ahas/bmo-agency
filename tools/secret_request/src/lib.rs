//! `secret_request`: a supervisor asks for a secret a unit or a setting reads by its file name (docs/tools.md, 「The
//! secret request」). Where a file of that name already stands in the space the session's secrets are saved into,
//! the answer is its name and path, never its value; where none stands, the answer is the console's link the person
//! saves it through, for the room the turn answers.

use std::path::{Path, PathBuf};

use percent_encoding::{AsciiSet, NON_ALPHANUMERIC, utf8_percent_encode};
use serde::Deserialize;
use serde_json::{Value, json};
use tool_call::{Answer, Asked, Handed, Session, Turn};

/// The entry the manifest declares.
pub const NAMESPACE: &str = "bmo";
pub const NAME: &str = "secret_request";
pub const TITLE: &str = "Ask for a secret";
pub const DESCRIPTION: &str = "Answer whether a secret a unit or a setting reads by its file name is already saved, with its name and path but never its value, and where none is, the console's link for the room this turn answers, through which the person types it.";
pub const CAPABILITIES: &[&str] = &["room.tools"];

/// The variable the console's public address stands in, in the tool's own environment or agency's settings.
pub const CONSOLE_ADDRESS: &str = "BMO_CONSOLE_ADDRESS";

// The ending a file the console keeps as a secret's earlier value carries, which no request names.
const EARLIER: &str = ".previous";

// Every byte but the unreserved ones is written as its escape, so the chat's formatting takes nothing in the link
// as a mark: `*` among them.
const QUERY_VALUE: &AsciiSet = &NON_ALPHANUMERIC.remove(b'-').remove(b'.').remove(b'_').remove(b'~');

pub fn entry() -> String {
  format!("{NAMESPACE}/{NAME}")
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RequestInput {
  pub name: String,
  #[serde(default)]
  pub kind: Option<String>,
  #[serde(default)]
  pub fields: Option<Vec<String>>,
  #[serde(rename = "for")]
  pub purpose: String,
}

/// Whether a name is one a secret's file may carry: English letters, digits, `.`, `_` and `-`, opening on no dot
/// and not ending as a kept earlier value does.
pub fn secret_name(name: &str) -> bool {
  !name.is_empty()
    && !name.starts_with('.')
    && !name.ends_with(EARLIER)
    && name.chars().all(|one| one.is_ascii_alphanumeric() || matches!(one, '.' | '_' | '-'))
}

/// The folder the session's secrets are saved into: the data root's `env/`, or the person's own under it where
/// the session acts for a person.
pub fn space(session: &Session) -> PathBuf {
  let env = session.data_root().join("env");

  match owner(session) {
    Some(account) => env.join("users").join(account),
    None => env,
  }
}

fn owner(session: &Session) -> Option<&str> {
  session.owner_account.as_deref().map(str::trim).filter(|account| !account.is_empty())
}

/// The console's public address: the variable `variable` answers, else the one agency's settings under the data
/// root hold; none where both are empty.
pub fn console_address(data_root: &Path, variable: impl Fn(&str) -> Option<String>) -> Option<String> {
  variable(CONSOLE_ADDRESS)
    .or_else(|| {
      dotenvy::from_path_iter(data_root.join("env").join("agency.env"))
        .ok()?
        .filter_map(Result::ok)
        .find(|(key, _)| key == CONSOLE_ADDRESS)
        .map(|(_, value)| value)
    })
    .map(|address| address.trim().to_owned())
    .filter(|address| !address.is_empty())
}

fn encoded(value: &str) -> String {
  utf8_percent_encode(value, QUERY_VALUE).to_string()
}

/// The answer to one request, the console's address given.
pub fn request_with(session: &Session, input: &RequestInput, console: Option<&str>) -> Answer {
  let name = input.name.trim();

  if !secret_name(name) {
    return Answer::failure(format!(
      "{name:?} is no secret's name: English letters, digits, `.`, `_` and `-`, opening on no dot and not ending in \
       {EARLIER}; name the file exactly as the unit or setting that reads it names it"
    ));
  }

  let saved = space(session).join(name);

  if saved.is_file() {
    return Answer::text(format!(
      "The secret {name} is saved at {}. Use it by that name and path: hand the path to what reads it, and never \
       open or print the file.",
      saved.display()
    ));
  }

  let what = match (input.kind.as_deref().map(str::trim), input.fields.as_deref()) {
    (Some(kind), None) if !kind.is_empty() => format!("kind={}", encoded(kind)),
    (None, Some(fields)) if !fields.is_empty() && fields.iter().all(|field| !field.trim().is_empty()) => {
      let fields: Vec<&str> = fields.iter().map(|field| field.trim()).collect();

      format!("fields={}", encoded(&fields.join(",")))
    }
    _ => {
      return Answer::failure(
        "name either a registered kind or the field keys the reader expects, not both",
      );
    }
  };
  let purpose = input.purpose.trim();

  if purpose.is_empty() {
    return Answer::failure("say in a few words what the secret is for");
  }

  let Some(chat) = Turn::of(session).chat else {
    return Answer::failure("this call answers no room's turn, and a link names the room it is saved from");
  };
  let Some(console) = console else {
    return Answer::text(format!(
      "No secret {name} is saved, and the console's address is not set in agency's settings ({CONSOLE_ADDRESS}), \
       so no link is written: say so, and ask for no value in its place."
    ));
  };
  let mut link = format!(
    "{}/rooms/{chat}?secret={}&{what}&for={}",
    console.trim_end_matches('/'),
    encoded(name),
    encoded(purpose)
  );

  if let Some(account) = owner(session) {
    link.push_str(&format!("&user={}", encoded(account)));
  }

  Answer::text(format!(
    "No secret {name} is saved. Send this link where the person it is for reads it: {link}\nThe work that needs it \
     waits until the room carries the console's saved line for {name}."
  ))
}

/// The answer to one request, the console's address read from this process and agency's settings.
pub fn request(session: &Session, input: &RequestInput) -> Answer {
  let console = console_address(&session.data_root(), |name| std::env::var(name).ok());

  request_with(session, input, console.as_deref())
}

pub fn call(session: &Session, arguments: Value) -> Result<Answer, String> {
  let input: RequestInput =
    serde_json::from_value(arguments).map_err(|why| format!("invalid arguments: {NAME}: {why}"))?;

  Ok(request(session, &input))
}

pub async fn answer(handed: Handed) -> Result<Value, String> {
  let answered = match handed.asked {
    Asked::Call {
      entry: asked,
      arguments,
    } if asked == entry() => call(&handed.session, arguments).unwrap_or_else(Answer::failure),
    Asked::Call { entry: asked, .. } => Answer::failure(format!("this executable holds no entry {asked}")),
    Asked::ResourcesList => return Ok(json!({ "resources": [] })),
    Asked::ResourcesRead { .. } => return Ok(json!({ "error": "this executable serves no resources" })),
    Asked::Other => return Err("this executable answers calls alone".to_owned()),
  };

  serde_json::to_value(answered).map_err(|why| format!("the answer could not be written: {why}"))
}
