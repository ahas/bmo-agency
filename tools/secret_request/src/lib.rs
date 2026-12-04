//! `secret_request`: a supervisor asks for a secret a unit or a setting reads by its file name (docs/tools.md, 「The
//! secret request」). Where a file of that name already stands in the space the session's secrets are saved into,
//! the answer is its name and path, never its value; where none stands, the answer is the console's link the person
//! saves it through, for the room the turn answers, or for a session of an organisation unit the unit's own secret
//! store, which a head of the unit saves it in.

use std::path::{Path, PathBuf};

use percent_encoding::{AsciiSet, NON_ALPHANUMERIC, utf8_percent_encode};
use serde::Deserialize;
use serde_json::{Value, json};
use tool_call::secret_space::{SecretSpace, Unreadable};
use tool_call::{Answer, Asked, Handed, Session, Turn};

/// The entry the manifest declares.
pub const NAMESPACE: &str = "bmo";
pub const NAME: &str = "secret_request";
pub const TITLE: &str = "Ask for a secret";
pub const DESCRIPTION: &str = "Say whether a secret is saved under its file name, with its path but never its value, or else give the console's link to save it.";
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

/// The folder the session's secrets are saved into: the space its record names (docs/tools.md, 「Whose secret
/// space」), none where the caller's standing could not be read.
pub fn space(session: &Session) -> Result<PathBuf, Unreadable> {
  session.secret_space().map(|space| space.folder(&session.data_root()))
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

  let Ok(space) = session.secret_space() else {
    return Answer::text(format!(
      "Whether a secret {name} is saved cannot be read now: the account service did not answer this session's \
       standing as it was issued, so the space its secrets stand in is not known. Say so, ask for no value and send \
       no link: it is not known missing. The standing is read again when this session is next issued."
    ));
  };
  let saved = space.folder(&session.data_root()).join(name);

  if saved.is_file() {
    return Answer::text(format!(
      "The secret {name} is saved at {}. Use it by that name and path: hand the path to what reads it, and never \
       open or print the file.",
      saved.display()
    ));
  }

  let shape = match (input.kind.as_deref().map(str::trim), input.fields.as_deref()) {
    (Some(kind), None) if !kind.is_empty() => Shape::Kind(kind),
    (None, Some(fields)) if !fields.is_empty() && fields.iter().all(|field| !field.trim().is_empty()) => {
      Shape::Fields(fields.iter().map(|field| field.trim()).collect())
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

  if let SecretSpace::Unit(unit) = space {
    return unit_request(session, unit, name, &shape, purpose, &saved, console);
  }

  let what = match &shape {
    Shape::Kind(kind) => format!("kind={}", encoded(kind)),
    Shape::Fields(fields) => format!("fields={}", encoded(&fields.join(","))),
  };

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

// What the reader expects the file to hold: a registered kind's shape, or these field keys.
enum Shape<'a> {
  Kind(&'a str),
  Fields(Vec<&'a str>),
}

impl Shape<'_> {
  fn words(&self) -> String {
    match self {
      Self::Kind(kind) => format!("as the kind {kind}"),
      Self::Fields(fields) => format!("with the fields {}", fields.join(", ")),
    }
  }
}

// An unsaved secret of a unit's session: the console's request form saves into its reader's own space alone, so the
// answer is the secret store tab of the console's organisation screen at the unit, which a head of the unit opens,
// and what to save there said in words (docs/tools.md, 「The secret request」).
fn unit_request(
  session: &Session,
  unit: i64,
  name: &str,
  shape: &Shape<'_>,
  purpose: &str,
  saved: &Path,
  console: Option<&str>,
) -> Answer {
  let Some(console) = console else {
    return Answer::text(format!(
      "No secret {name} is saved in organisation unit {unit}'s space, and the console's address is not set in \
       agency's settings ({CONSOLE_ADDRESS}), so no link is written: say so, and ask for no value in its place."
    ));
  };
  let Some(company) = session.labels.company else {
    return Answer::text(format!(
      "No secret {name} is saved in organisation unit {unit}'s space, and the unit's company could not be read, so \
       no link to its secret store is written: say so, and ask for no value in its place."
    ));
  };
  let link = format!(
    "{}/organization?company={company}&unit={unit}&tab=secrets",
    console.trim_end_matches('/')
  );

  Answer::text(format!(
    "No secret {name} is saved in organisation unit {unit}'s space. Send this link where a head of the unit reads \
     it: {link}\nSay with it that a head of the unit saves it there under the name {name}, {}, for {purpose}; it is \
     then saved at {}. A save there puts no line in any room, so the work that needs it waits until this call, made \
     again, answers the secret saved.",
    shape.words(),
    saved.display()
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
