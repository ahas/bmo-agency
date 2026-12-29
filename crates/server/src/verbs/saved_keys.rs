//! `bmo-agency saved-keys <name>` (docs/live-claude-guard.md): the key names of a saved file under the data root's
//! `env/`, and never a value, which is how a job reads what a saved secret holds.

use std::collections::BTreeSet;
use std::path::{Component, Path};

use super::{Answer, VerbError};
use crate::door::record_secrets::field_name;

// The most of a saved file that is read.
const MOST_BYTES: u64 = 256 * 1024;
const NO_NAMES: &str =
  "saved-keys: the file holds no key names: it is one value, or of a form that names none.";

fn refused(said: &str) -> VerbError {
  VerbError::Refused(format!("saved-keys: {said}"))
}

/// The key names of the saved file `name`, one a line.
pub fn saved_keys(data_root: &Path, name: &str) -> Result<Answer, VerbError> {
  let plain =
    !name.is_empty() && Path::new(name).components().all(|part| matches!(part, Component::Normal(_)));

  if !plain {
    return Err(refused("name a file by its path under env/."));
  }

  let env = data_root.join("env");
  let missing = || refused(&format!("no saved file {name} could be read under env/."));
  let folder = env.canonicalize().map_err(|_| missing())?;
  let file = env.join(name).canonicalize().map_err(|_| missing())?;
  let held = std::fs::metadata(&file).map_err(|_| missing())?;

  if !file.starts_with(&folder) || !held.is_file() || held.len() > MOST_BYTES {
    return Err(missing());
  }

  let text = std::fs::read_to_string(&file).map_err(|_| missing())?;
  let names = if name.ends_with(".toml") {
    // The parser's own words quote the line it stopped at, so they are not passed on.
    let table = text.parse::<toml::Table>().map_err(|_| refused("the file does not read as TOML."))?;
    let mut names = BTreeSet::new();

    keys_of(&table, "", &mut names);
    Some(names.into_iter().collect::<Vec<_>>())
  } else {
    fields(&text)
  };

  match names {
    Some(names) if !names.is_empty() => Ok(names.into()),
    _ => Ok(vec![NO_NAMES.to_owned()].into()),
  }
}

fn keys_of(table: &toml::Table, under: &str, names: &mut BTreeSet<String>) {
  for (key, value) in table {
    let name = format!("{under}{key}");

    match value {
      toml::Value::Table(inner) => keys_of(inner, &format!("{name}."), names),
      toml::Value::Array(items) if items.iter().any(toml::Value::is_table) => {
        for inner in items.iter().filter_map(toml::Value::as_table) {
          keys_of(inner, &format!("{name}."), names);
        }
      }
      _ => {
        names.insert(name);
      }
    }
  }
}

// The names of a `NAME=VALUE` file; none where any line is something else, since part of a value that runs over
// several lines could read as a name.
fn fields(text: &str) -> Option<Vec<String>> {
  text
    .lines()
    .map(str::trim)
    .filter(|line| !line.is_empty() && !line.starts_with('#'))
    .map(|line| field_name(line).map(str::to_owned))
    .collect()
}
