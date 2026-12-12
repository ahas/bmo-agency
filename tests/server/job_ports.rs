//! The job pipeline names no module of agency its list of ports does not hold, and the list holds none it no longer
//! names (crates/server/src/job_ports.rs).

use std::collections::BTreeSet;
use std::path::Path;

use agency_server::job_ports::{NAMED_BY, PIPELINE, REACHES};

// Every Rust file of the pipeline, read whole.
fn pipeline_sources() -> Vec<(String, String)> {
  let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("crates/server/src");
  let mut files = Vec::new();

  for place in PIPELINE {
    let path = root.join(place);

    if path.is_dir() {
      let mut stack = vec![path];

      while let Some(dir) = stack.pop() {
        for entry in std::fs::read_dir(&dir).unwrap().flatten() {
          let found = entry.path();

          if found.is_dir() {
            stack.push(found);
          } else if found.extension().is_some_and(|ext| ext == "rs") {
            files.push((found.display().to_string(), std::fs::read_to_string(&found).unwrap()));
          }
        }
      }
    } else {
      files.push((path.display().to_string(), std::fs::read_to_string(&path).unwrap()));
    }
  }

  files
}

// The pipeline's own modules: a file's stem or a folder's name, and the control routes by theirs.
fn own_modules() -> BTreeSet<String> {
  PIPELINE
    .iter()
    .map(|place| place.trim_start_matches("control/").trim_end_matches(".rs").to_owned())
    .collect()
}

// The agency modules a source names through `crate::`, or through `super::` from a control route, outside its own.
fn named_modules(source: &str, control: bool, own: &BTreeSet<String>) -> BTreeSet<String> {
  let mut named = BTreeSet::new();
  let word = |rest: &str| -> String {
    rest.chars().take_while(|c| c.is_ascii_alphanumeric() || *c == '_').collect()
  };

  for (at, _) in source.match_indices("crate::") {
    let top = word(&source[at + "crate::".len()..]);

    if top == "control" {
      let after = &source[at + "crate::control::".len().min(source.len() - at)..];

      if own.contains(&word(after)) {
        continue;
      }
    }

    if !top.is_empty() && !own.contains(&top) {
      named.insert(top);
    }
  }

  if control {
    for (at, _) in source.match_indices("super::") {
      let next = word(&source[at + "super::".len()..]);

      if !next.is_empty() && !own.contains(&next) {
        named.insert("control".to_owned());
      }
    }
  }

  named
}

#[test]
fn the_pipeline_reaches_the_rest_of_agency_only_through_its_listed_ports() {
  let own = own_modules();
  let listed: BTreeSet<String> = REACHES.iter().map(|(module, _)| (*module).to_owned()).collect();
  let mut named = BTreeSet::new();

  for (path, source) in pipeline_sources() {
    let control = path.contains("/control/");

    for module in named_modules(&source, control, &own) {
      assert!(
        listed.contains(&module),
        "{path} names crate::{module}, which job_ports.rs does not list"
      );
      named.insert(module);
    }
  }

  let stale: Vec<&String> = listed.difference(&named).collect();

  assert!(stale.is_empty(), "job_ports.rs lists modules the pipeline no longer names: {stale:?}");
}

// Every Rust file of agency's server outside the pipeline, by its place under the sources, read whole. The program
// itself is left out: it composes both, so it alone names each.
fn agency_sources() -> Vec<(String, String)> {
  let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("crates/server/src");
  let mut files = Vec::new();
  let mut stack = vec![root.clone()];

  while let Some(dir) = stack.pop() {
    for entry in std::fs::read_dir(&dir).unwrap().flatten() {
      let found = entry.path();
      let place = found.strip_prefix(&root).unwrap().to_string_lossy().into_owned();

      if found.is_dir() {
        stack.push(found);
      } else if place.ends_with(".rs") && !place.starts_with("bin/") && !PIPELINE.contains(&place.as_str())
      {
        files.push((place, std::fs::read_to_string(&found).unwrap()));
      }
    }
  }

  files
}

#[test]
fn no_file_of_agency_names_a_pipeline_module_but_those_still_listed() {
  let own = own_modules();
  let listed: BTreeSet<(String, String)> = NAMED_BY
    .iter()
    .map(|(file, module)| ((*file).to_owned(), (*module).to_owned()))
    .collect();
  let mut named = BTreeSet::new();

  for (place, source) in agency_sources() {
    for module in &own {
      let paths = [format!("crate::{module}"), format!("crate::control::{module}")];
      let sibling = format!("super::{module}");
      let after = |path: &str| {
        source.match_indices(path).any(|(at, _)| {
          !source[at + path.len()..].starts_with(|c: char| c.is_ascii_alphanumeric() || c == '_')
        })
      };

      if paths.iter().any(|path| after(path)) || (place.starts_with("control/") && after(&sibling)) {
        named.insert((place.clone(), module.clone()));
      }
    }
  }

  let new: Vec<_> = named.difference(&listed).collect();
  let stale: Vec<_> = listed.difference(&named).collect();

  assert!(new.is_empty(), "agency names the pipeline anew, which stands above it: {new:?}");
  assert!(stale.is_empty(), "job_ports.rs lists files that no longer name the pipeline: {stale:?}");
}
