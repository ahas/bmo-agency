//! The job pipeline stands above agency (crates/server/src/job_ports.rs): its files name no module of agency its list
//! of ports does not hold, and no file of agency names one of the pipeline's but those still listed. Neither list
//! holds an entry nothing needs any more.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use agency_server::job_ports::{NAMED_BY, PIPELINE, REACHES};
use syn::visit::{self, Visit};

// The modules of the server by the path each goes by, with its place under the sources and its text.
fn modules() -> BTreeMap<Vec<String>, (String, String)> {
  let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("crates/server/src");
  let mut found = BTreeMap::new();
  let mut stack = vec![root.clone()];

  while let Some(dir) = stack.pop() {
    for entry in std::fs::read_dir(&dir).unwrap().flatten() {
      let path = entry.path();
      let place = path.strip_prefix(&root).unwrap().to_string_lossy().into_owned();

      if path.is_dir() {
        stack.push(path);
      } else if place.ends_with(".rs") && !place.starts_with("bin/") && place != "lib.rs" {
        let named = place.trim_end_matches(".rs").trim_end_matches("/mod");

        found.insert(
          named.split('/').map(str::to_owned).collect(),
          (place, std::fs::read_to_string(&path).unwrap()),
        );
      }
    }
  }

  found
}

// Every path a file names, from the crate's root: what its `use` trees open, and each path written in place.
struct Named {
  within: Vec<String>,
  paths: Vec<Vec<String>>,
}

impl Named {
  fn add(&mut self, path: &[String]) {
    let mut base = self.within.clone();
    let mut rest = path;

    match path.first().map(String::as_str) {
      Some("crate") => {
        base.clear();
        rest = &path[1..];
      }
      Some("super") => {
        while rest.first().is_some_and(|word| word == "super") {
          base.pop();
          rest = &rest[1..];
        }
      }
      Some("self") => rest = &path[1..],
      _ => return,
    }

    base.extend(rest.iter().cloned());
    self.paths.push(base);
  }

  fn tree(&mut self, before: &[String], tree: &syn::UseTree) {
    let with = |word: &syn::Ident| [before, &[word.to_string()]].concat();

    match tree {
      syn::UseTree::Path(path) => self.tree(&with(&path.ident), &path.tree),
      syn::UseTree::Name(name) => self.add(&with(&name.ident)),
      syn::UseTree::Rename(name) => self.add(&with(&name.ident)),
      syn::UseTree::Glob(_) => self.add(before),
      syn::UseTree::Group(group) => group.items.iter().for_each(|tree| self.tree(before, tree)),
    }
  }
}

impl<'ast> Visit<'ast> for Named {
  fn visit_item_use(&mut self, used: &'ast syn::ItemUse) {
    self.tree(&[], &used.tree);
  }

  fn visit_path(&mut self, path: &'ast syn::Path) {
    self.add(&path.segments.iter().map(|segment| segment.ident.to_string()).collect::<Vec<_>>());
    visit::visit_path(self, path);
  }

  fn visit_macro(&mut self, called: &'ast syn::Macro) {
    let mut words: Vec<String> = Vec::new();
    let text = called.tokens.to_string();

    // A macro's tokens are no tree of ours to read: a path in them is words joined by `::`.
    for part in text
      .replace(" :: ", "::")
      .split(|c: char| !(c.is_alphanumeric() || c == '_' || c == ':'))
    {
      words.extend(part.contains("::").then(|| part.to_owned()));
    }

    for path in words {
      self.add(&path.split("::").map(str::to_owned).collect::<Vec<_>>());
    }
  }
}

// The modules each file names, each by its place.
fn names() -> Vec<(String, BTreeSet<String>)> {
  let modules = modules();

  modules
    .iter()
    .map(|(path, (place, source))| {
      let mut named = Named {
        within: path.clone(),
        paths: Vec::new(),
      };

      named.visit_file(&syn::parse_file(source).unwrap());

      let reached = named
        .paths
        .iter()
        .filter_map(|path| (1..=path.len()).rev().find_map(|end| modules.get(&path[..end])))
        .map(|(reached, _)| reached.clone())
        .filter(|reached| reached != place)
        .collect();

      (place.clone(), reached)
    })
    .collect()
}

#[test]
fn the_pipeline_reaches_the_rest_of_agency_only_through_its_listed_ports() {
  let listed: BTreeSet<&str> = REACHES.iter().map(|(module, _)| *module).collect();
  let mut named = BTreeSet::new();

  for (place, reached) in names().iter().filter(|(place, _)| PIPELINE.contains(&place.as_str())) {
    for module in reached.iter().filter(|reached| !PIPELINE.contains(&reached.as_str())) {
      let top = module.split(['/', '.']).next().unwrap();

      assert!(listed.contains(top), "{place} names {module}, which job_ports.rs does not list");
      named.insert(top.to_owned());
    }
  }

  let stale: Vec<_> = listed.iter().filter(|module| !named.contains(**module)).collect();

  assert!(stale.is_empty(), "job_ports.rs lists modules the pipeline no longer names: {stale:?}");
}

#[test]
fn no_file_of_agency_names_a_pipeline_module_but_those_still_listed() {
  let mut named = BTreeSet::new();

  for (place, reached) in names().iter().filter(|(place, _)| !PIPELINE.contains(&place.as_str())) {
    for module in reached.iter().filter(|reached| PIPELINE.contains(&reached.as_str())) {
      named.insert((place.clone(), module.clone()));
    }
  }

  let listed: BTreeSet<(String, String)> = NAMED_BY
    .iter()
    .map(|(file, module)| ((*file).to_owned(), (*module).to_owned()))
    .collect();
  let new: Vec<_> = named.difference(&listed).collect();
  let stale: Vec<_> = listed.difference(&named).collect();

  assert!(new.is_empty(), "agency names the pipeline anew, which stands above it: {new:?}");
  assert!(stale.is_empty(), "job_ports.rs lists files that no longer name the pipeline: {stale:?}");
}
