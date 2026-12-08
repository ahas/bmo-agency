//! `bmo-agency node person` (docs/person-nodes.md, 「Working an account's records」): its steps over a scratch store
//! and a node service of the test's own, each refusal naming the step past it, a change keeping the marks it does
//! not name, and the steps as the command line reads them.

use agency_server::peers::Asking;
use agency_server::peers::node::{NodeKind, NodeRead, NodeRow, NodeService};
use agency_server::person_nodes;
use agency_server::verbs::VerbError;
use agency_server::verbs::person_node::{PersonNodeVerb, person_node_on};
use clap::{Parser, Subcommand};

use crate::integration::common::Scratch;

/// A node service keeping two persons' hub nodes, `pc-7` and `pc-8`, and a hub node reserved for a service.
struct HubNodes;

impl NodeService for HubNodes {
  fn link_up<'a>(&'a self, _node: &'a str) -> Asking<'a, bool> {
    Box::pin(async { Ok(false) })
  }

  fn node_rows(&self) -> Asking<'_, Vec<NodeRow>> {
    Box::pin(async { Ok(Vec::new()) })
  }

  fn ssh_login<'a>(&'a self, _node: &'a str) -> Asking<'a, Option<Vec<String>>> {
    Box::pin(async { Ok(None) })
  }

  fn node_reads(&self) -> Asking<'_, Vec<NodeRead>> {
    let read = |name: &str, role: Option<&str>| NodeRead {
      name: name.into(),
      label: format!("{name} shown"),
      kind: NodeKind::Jake,
      role: role.map(str::to_owned),
      state: "connected".into(),
      checked_at: None,
    };

    Box::pin(async move { Ok(vec![read("pc-7", None), read("pc-8", None), read("engine", Some("voice"))]) })
  }
}

#[derive(Parser)]
struct Line {
  #[command(subcommand)]
  step: Step,
}

#[derive(Subcommand)]
enum Step {
  Person {
    #[command(subcommand)]
    step: PersonNodeVerb,
  },
}

// The step as the command line reads `node person <words>`.
fn parsed(words: &[&str]) -> Result<PersonNodeVerb, clap::Error> {
  let line = Line::try_parse_from(["node", "person"].iter().chain(words))?;
  let Step::Person { step } = line.step;

  Ok(step)
}

async fn asked(scratch: &Scratch, words: &[&str]) -> Result<Vec<String>, String> {
  let verb = parsed(words).unwrap();

  let relations = crate::support::relations::Stub::new().await.relations();

  match person_node_on(scratch.db(), &HubNodes, &relations, verb).await {
    Ok(answer) => Ok(answer.lines),
    Err(VerbError::Refused(said)) => Err(said),
    Err(other) => panic!("{other}"),
  }
}

#[test]
fn the_command_line_reads_each_step_and_refuses_a_removal_naming_neither_a_node_nor_all() {
  assert!(matches!(parsed(&["list"]).unwrap(), PersonNodeVerb::List { account: None }));
  assert!(matches!(
    parsed(&["set", "7", "pc-7", "--default", "true"]).unwrap(),
    PersonNodeVerb::Set {
      own: None,
      co_owned: None,
      default: Some(true),
      ..
    }
  ));
  assert!(matches!(
    parsed(&["remove", "7", "--all"]).unwrap(),
    PersonNodeVerb::Remove {
      node: None,
      all: true,
      ..
    }
  ));
  assert!(parsed(&["remove", "7"]).is_err());
  assert!(parsed(&["remove", "7", "pc-7", "--all"]).is_err());
  assert!(parsed(&["set", "7", "pc-7", "--own", "maybe"]).is_err());
}

// "an add on a record that stands points to set, a set on one that does not points to add, a set naming no mark is
// refused, and a show or removal of a record that does not stand names it and points to the listing"
#[tokio::test]
async fn each_step_refuses_a_record_in_the_wrong_state_naming_the_step_past_it() {
  let scratch = Scratch::new().await;

  asked(&scratch, &["add", "7", "pc-7", "--co-owned"]).await.unwrap();

  let standing = asked(&scratch, &["add", "7", "pc-7"]).await.unwrap_err();

  assert!(standing.contains("node person set 7 pc-7"), "{standing}");

  let unset = asked(&scratch, &["set", "7", "pc-8", "--own", "true"]).await.unwrap_err();

  assert!(unset.contains("pc-8") && unset.contains("node person add 7 pc-8"), "{unset}");

  let unnamed = asked(&scratch, &["set", "7", "pc-7"]).await.unwrap_err();

  assert!(unnamed.contains("--default"), "{unnamed}");

  for words in [&["show", "7", "pc-8"][..], &["remove", "7", "pc-8"]] {
    let missing = asked(&scratch, words).await.unwrap_err();

    assert!(
      missing.contains("account 7") && missing.contains("pc-8") && missing.contains("node person list 7"),
      "{missing}"
    );
  }

  let nobody = asked(&scratch, &["remove", "9", "--all"]).await.unwrap_err();

  assert!(nobody.contains("account 9") && nobody.contains("node person list"), "{nobody}");

  let label = asked(&scratch, &["add", "8", "pc-8 shown"]).await.unwrap_err();

  assert!(label.contains("no node the node service keeps"), "a node is named by its key: {label}");

  let reserved = asked(&scratch, &["add", "8", "engine"]).await.unwrap_err();

  assert!(reserved.contains("reserved for voice"), "{reserved}");
}

// "the default node is chosen alone by setting it: the record's other marks are kept, and the account's other
// default is cleared"
#[tokio::test]
async fn a_set_changes_the_marks_it_names_and_keeps_the_others() {
  let scratch = Scratch::new().await;

  asked(&scratch, &["add", "7", "pc-7", "--co-owned", "--default"]).await.unwrap();
  asked(&scratch, &["add", "7", "pc-8", "--own"]).await.unwrap();

  let set = asked(&scratch, &["set", "7", "pc-8", "--default", "true"]).await.unwrap();

  assert_eq!(set, ["set 7            pc-8 (own) (default)"]);

  let listed = asked(&scratch, &["list", "7"]).await.unwrap();

  assert_eq!(listed, ["7            pc-7 (co-owned)", "7            pc-8 (own) (default)"]);

  let shown = asked(&scratch, &["show", "7", "pc-7"]).await.unwrap();

  assert!(shown.contains(&"co-owned  true".to_owned()) && shown.contains(&"default   false".to_owned()));

  asked(&scratch, &["remove", "7", "pc-7"]).await.unwrap();

  let left = person_nodes::every(scratch.db()).await.unwrap();

  assert_eq!(left.iter().map(|record| record.node.as_str()).collect::<Vec<_>>(), ["pc-8"]);

  asked(&scratch, &["remove", "7", "--all"]).await.unwrap();

  let none = asked(&scratch, &["list", "7"]).await.unwrap();

  assert!(none[0].contains("node person add 7"), "{none:?}");
}
