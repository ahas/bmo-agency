//! The one grammar every collection of agency's rows is worked through from the shell (docs/cli.md, 「One grammar
//! for every noun」): `list`, `show <name>`, `add <name>`, `set <name>` and `remove <name>`, each through the
//! server's own routes, so what the console may do to a row an agent may do too, refused where the route refuses
//! it. A change names only the fields it changes, `--set field=value`, and leaves every other field as it stands;
//! a value is read as JSON where it reads as JSON, so `--set enabled=false` is the boolean and `--set
//! model=q38fn-dq8` the text.

use reqwest::Method;
use serde_json::{Map, Value};

use super::{Answer, CONTROL_TOKEN, VerbError, control_call, control_or_run_token, control_token};
use crate::lines::token::TOKEN_VARIABLE;

/// One collection the grammar works: the word it is called by, the server's path for it, and the field a new row
/// is named by in the add's body.
#[derive(Clone, Copy, Debug)]
pub struct Collection {
  pub noun: &'static str,
  pub path: &'static str,
  pub name_field: &'static str,
  /// The field of the list route's answer the rows stand under.
  pub rows: &'static str,
  /// The steps whose routes take a run's session token beside the control token.
  pub run_steps: &'static [&'static str],
}

/// The role agents, the seats a role's work runs on.
pub const ROLE_AGENTS: Collection = Collection {
  noun: "role-agent",
  path: "/role-agents",
  name_field: "name",
  rows: "items",
  run_steps: &["list", "show", "add", "set", "remove"],
};

/// The roles, in the order they are listed in.
pub const ROLES: Collection = Collection {
  noun: "role",
  path: "/roles",
  name_field: "name",
  rows: "roles",
  run_steps: &["list", "show"],
};

/// The repositories' registrations.
pub const REPOSITORIES: Collection = Collection {
  noun: "repository",
  path: "/repositories",
  name_field: "name",
  rows: "items",
  run_steps: &["list", "show", "set"],
};

/// The supervisors' agency halves: read and changed here; one is added (`supervisor_add`) and removed through the
/// receiver, which keeps its room.
pub const SUPERVISORS: Collection = Collection {
  noun: "supervisor",
  path: "/supervisors",
  name_field: "name",
  rows: "items",
  run_steps: &["list", "show"],
};

/// One step of the grammar.
#[derive(Clone, Debug)]
pub enum Step {
  List,
  Show(String),
  Add(String, Vec<String>),
  Set(String, Vec<String>),
  Remove(String),
}

/// The fields `--set field=value` names, each value read as JSON where it reads as JSON and as text otherwise; a
/// pair with no `=` is refused, naming it.
pub fn fields(pairs: &[String]) -> Result<Map<String, Value>, String> {
  let mut fields = Map::new();

  for pair in pairs {
    let Some((field, value)) = pair.split_once('=') else {
      return Err(format!("`{pair}` names no value: write it as field=value, for example model=q38fn-dq8"));
    };
    let field = field.trim();

    if field.is_empty() {
      return Err(format!("`{pair}` names no field: write it as field=value"));
    }

    let value = serde_json::from_str::<Value>(value).unwrap_or_else(|_| Value::String(value.to_owned()));

    fields.insert(field.to_owned(), value);
  }

  Ok(fields)
}

// The token the step `verb` is asked with; a step whose route takes no run's session token is refused to a
// process holding no control token.
fn token_for(collection: Collection, verb: &str) -> Result<String, VerbError> {
  let noun = collection.noun;
  let runs = collection.run_steps.contains(&verb);
  let token = if runs { control_or_run_token() } else { control_token() };

  token.ok_or_else(|| {
    VerbError::Refused(if runs {
      format!("{noun} {verb}: neither {CONTROL_TOKEN} nor {TOKEN_VARIABLE} is set in this process.")
    } else {
      format!(
        "{noun} {verb}: a session token does not take this step; it is the console's or the platform operator's."
      )
    })
  })
}

/// One step on a collection, answered as the lines the shell prints, or the route's refusal with the step that
/// gets past it where the route names one.
pub async fn run(collection: Collection, step: Step) -> Result<Answer, VerbError> {
  let noun = collection.noun;
  let token = match &step {
    Step::List => token_for(collection, "list")?,
    Step::Show(_) => token_for(collection, "show")?,
    Step::Add(..) => token_for(collection, "add")?,
    Step::Set(..) => token_for(collection, "set")?,
    Step::Remove(_) => token_for(collection, "remove")?,
  };
  let named = match &step {
    Step::List => None,
    Step::Show(name) | Step::Add(name, _) | Step::Set(name, _) | Step::Remove(name) => Some(name.trim()),
  };

  // A name is letters, digits, dots, dashes and underscores, as every row's name is, so it stands in a path as it is.
  if let Some(name) = named
    && (name.is_empty()
      || !name.chars().all(|one| one.is_ascii_alphanumeric() || matches!(one, '.' | '-' | '_')))
  {
    return Err(VerbError::Refused(format!(
      "{noun}: `{name}` is no row's name; `{noun} list` lists the names it holds"
    )));
  }

  let at = |name: &str| format!("{}/{}", collection.path, name.trim());

  let (method, path, body, verb) = match &step {
    Step::List => (Method::GET, collection.path.to_owned(), None, "list"),
    Step::Show(name) => (Method::GET, at(name), None, "show"),
    Step::Add(name, pairs) => {
      let mut body = fields(pairs).map_err(|why| VerbError::Refused(format!("{noun} add: {why}")))?;

      body.insert(collection.name_field.to_owned(), name.trim().into());
      (Method::POST, collection.path.to_owned(), Some(Value::Object(body)), "add")
    }
    Step::Set(name, pairs) => {
      let body = fields(pairs).map_err(|why| VerbError::Refused(format!("{noun} set: {why}")))?;

      if body.is_empty() {
        return Err(VerbError::Refused(format!(
          "{noun} set: name at least one change, as --set field=value; `{noun} show {name}` lists the fields"
        )));
      }

      (Method::PATCH, at(name), Some(Value::Object(body)), "set")
    }
    Step::Remove(name) => (Method::DELETE, at(name), None, "remove"),
  };

  let (status, answer) = control_call(&token, method, &path, body.as_ref())
    .await
    .map_err(|why| VerbError::Refused(format!("{noun} {verb}: agency's server did not answer: {why}")))?;

  answered(collection, &step, status, answer)
}

/// What the route answered, as the lines the shell prints.
pub fn answered(
  collection: Collection,
  step: &Step,
  status: u16,
  answer: Option<Value>,
) -> Result<Answer, VerbError> {
  let noun = collection.noun;

  if !(200..300).contains(&status) {
    let error = answer
      .as_ref()
      .and_then(|answer| answer.get("error"))
      .and_then(Value::as_str)
      .map_or_else(|| format!("agency's server answered {status}"), str::to_owned);
    let next = match (status, step) {
      (404, Step::Show(_) | Step::Set(..) | Step::Remove(_)) => {
        format!(" `{noun} list` lists the names it holds.")
      }
      (409, Step::Add(..)) => {
        format!(" Choose another name, or change the one standing with `{noun} set`.")
      }
      (400 | 422, Step::Add(..) | Step::Set(..)) => {
        format!(" `{noun} show <name>` shows a row's fields as they stand.")
      }
      _ => String::new(),
    };
    // A route that says the step past its refusal itself is said as it is.
    let next = if error.contains('`') { String::new() } else { next };

    return Err(VerbError::Refused(format!("{noun}: {error}{next}")));
  }

  let lines = match step {
    Step::List => listed(collection, answer.as_ref()),
    Step::Show(_) | Step::Add(..) | Step::Set(..) => {
      vec![serde_json::to_string_pretty(&answer.unwrap_or(Value::Null)).unwrap_or_default()]
    }
    Step::Remove(name) => vec![format!("{noun} remove: removed {}.", name.trim())],
  };

  Ok(Answer::from(lines))
}

// A list's rows, one line each: the row's name, and beside it what tells one row from another at a glance.
fn listed(collection: Collection, answer: Option<&Value>) -> Vec<String> {
  let rows: Vec<&Value> = match answer {
    Some(Value::Array(rows)) => rows.iter().collect(),
    Some(Value::Object(page)) => page
      .get(collection.rows)
      .and_then(Value::as_array)
      .map(|rows| rows.iter().collect())
      .unwrap_or_default(),
    _ => Vec::new(),
  };

  if rows.is_empty() {
    return vec!["(none)".to_owned()];
  }

  rows
    .iter()
    .map(|row| {
      let text = |field: &str| row.get(field).and_then(Value::as_str).filter(|text| !text.is_empty());
      let mut parts = vec![text("name").unwrap_or("?").to_owned()];

      parts.extend(
        ["role", "provider", "model", "effort", "path"]
          .iter()
          .filter_map(|field| text(field))
          .map(str::to_owned),
      );

      if row.get("enabled") == Some(&Value::Bool(false)) {
        parts.push("off".to_owned());
      }

      parts.join(" · ")
    })
    .collect()
}

/// One change of a supervisor's or an agent's roads (docs/role-agents.md, 「An agent's roads」; docs/cli.md, 「An
/// agent's roads are changed one at a time」).
#[derive(Clone, Debug)]
pub enum Road {
  /// A road added, its fields `--set field=value` each, at a position or last.
  Add {
    row: String,
    fields: Vec<String>,
    position: Option<usize>,
  },
  /// The road at a position changed, its fields `--set field=value` each.
  Set {
    row: String,
    position: usize,
    fields: Vec<String>,
  },
  /// The road at a position removed.
  Remove { row: String, position: usize },
  /// The road at a position moved to another.
  Move {
    row: String,
    position: usize,
    to: usize,
  },
}

/// One change of a row's roads in `collection`, answered as the row then stands, or the route's refusal with the
/// step past it.
pub async fn road(collection: Collection, change: Road) -> Result<Answer, VerbError> {
  let noun = format!("{} road", collection.noun);
  let token = token_for(collection, "road")?;
  let row = match &change {
    Road::Add { row, .. } | Road::Set { row, .. } | Road::Remove { row, .. } | Road::Move { row, .. } => {
      row.trim()
    }
  };

  if row.is_empty() || !row.chars().all(|one| one.is_ascii_alphanumeric() || matches!(one, '.' | '-' | '_'))
  {
    return Err(VerbError::Refused(format!(
      "{noun}: `{row}` is no row's name; `{} list` lists the names it holds",
      collection.noun
    )));
  }

  let at = format!("{}/{row}/roads", collection.path);
  let (method, path, body) = match &change {
    Road::Add {
      fields: pairs,
      position,
      ..
    } => {
      let mut body = fields(pairs).map_err(|why| VerbError::Refused(format!("{noun} add: {why}")))?;

      if let Some(position) = position {
        body.insert("position".to_owned(), (*position).into());
      }

      (Method::POST, at, Some(Value::Object(body)))
    }
    Road::Set {
      position,
      fields: pairs,
      ..
    } => {
      let body = fields(pairs).map_err(|why| VerbError::Refused(format!("{noun} set: {why}")))?;

      (Method::PATCH, format!("{at}/{position}"), Some(Value::Object(body)))
    }
    Road::Remove { position, .. } => (Method::DELETE, format!("{at}/{position}"), None),
    Road::Move { position, to, .. } => {
      (Method::POST, format!("{at}/{position}/move"), Some(serde_json::json!({ "to": to })))
    }
  };
  let (status, answer) = control_call(&token, method, &path, body.as_ref())
    .await
    .map_err(|why| VerbError::Refused(format!("{noun}: agency's server did not answer: {why}")))?;

  if !(200..300).contains(&status) {
    let error = answer
      .as_ref()
      .and_then(|answer| answer.get("error"))
      .and_then(Value::as_str)
      .map_or_else(|| format!("agency's server answered {status}"), str::to_owned);
    let next = if error.contains('`') {
      String::new()
    } else {
      format!(" `{} show {row}` shows its roads as they stand.", collection.noun)
    };

    return Err(VerbError::Refused(format!("{noun}: {error}{next}")));
  }

  Ok(Answer::from(vec![
    serde_json::to_string_pretty(&answer.unwrap_or(Value::Null)).unwrap_or_default(),
  ]))
}

/// One row of a collection kept in an order moved to `to`, counted from 0, through the row's own move route; the
/// row is answered as it then stands.
pub async fn moved(collection: Collection, name: &str, to: usize) -> Result<Answer, VerbError> {
  let noun = format!("{} move", collection.noun);
  let token = token_for(collection, "move")?;
  let name = name.trim();

  if name.is_empty()
    || !name.chars().all(|one| one.is_ascii_alphanumeric() || matches!(one, '.' | '-' | '_'))
  {
    return Err(VerbError::Refused(format!(
      "{noun}: `{name}` is no {}'s name; `{} list` lists the names it holds",
      collection.noun, collection.noun
    )));
  }

  let path = format!("{}/{name}/move", collection.path);
  let (status, answer) = control_call(&token, Method::POST, &path, Some(&serde_json::json!({ "to": to })))
    .await
    .map_err(|why| VerbError::Refused(format!("{noun}: agency's server did not answer: {why}")))?;

  if !(200..300).contains(&status) {
    let error = answer
      .as_ref()
      .and_then(|answer| answer.get("error"))
      .and_then(Value::as_str)
      .map_or_else(|| format!("agency's server answered {status}"), str::to_owned);

    return Err(VerbError::Refused(format!(
      "{noun}: {error} `{} list` lists them in their order.",
      collection.noun
    )));
  }

  Ok(Answer::from(vec![
    serde_json::to_string_pretty(&answer.unwrap_or(Value::Null)).unwrap_or_default(),
  ]))
}
