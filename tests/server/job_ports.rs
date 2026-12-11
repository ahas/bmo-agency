//! The job pipeline names no module of agency its list of ports does not hold, and the list holds none it no longer
//! names (crates/server/src/job_ports.rs).

use std::collections::BTreeSet;
use std::path::Path;

use agency_server::job_ports::{PIPELINE, REACHES};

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
