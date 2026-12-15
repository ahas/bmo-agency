//! The shape of a pipeline's node (docs/job-review.md, 「Stages」): the agent it names by reference or declares in
//! itself, both left out of every node the policy ships.

use policy::job_review::{JOB_REVIEW, NodeAgent, Pipeline};

fn pipeline(extra: &str) -> Result<Pipeline, toml::de::Error> {
  toml::from_str(&format!(
    r#"
name = "shape"
version = 1
edge = []

[[node]]
key = "one"
name = "One"
kind = "work"
agent = "coder"
instruction = "Work."
{extra}
"#
  ))
}

#[test]
fn a_node_names_no_agent_of_its_own_unless_it_says_so() {
  let held = pipeline("").expect("a node without either field reads");
  let node = &held.node[0];

  assert!(node.seat.is_none() && node.declare.is_none());
  assert!(
    JOB_REVIEW
      .pipeline
      .node
      .iter()
      .all(|node| node.seat.is_none() && node.declare.is_none())
  );
}

#[test]
fn a_node_names_an_agent_by_reference() {
  let held = pipeline(r#"seat = "reviewer""#).expect("a node with a seat reads");

  assert_eq!(held.node[0].seat.as_deref(), Some("reviewer"));
}

#[test]
fn a_node_declares_an_agent_in_itself() {
  let held = pipeline(
    r#"
[node.declare]
prompt = "Review small."
provider = "openai"
model = "m"
effort = "high"
"#,
  )
  .expect("a node with a declaration reads");

  assert_eq!(
    held.node[0].declare,
    Some(NodeAgent {
      prompt: "Review small.".to_owned(),
      provider: "openai".to_owned(),
      model: "m".to_owned(),
      effort: Some("high".to_owned()),
    })
  );
}

#[test]
fn a_declaration_without_its_road_or_with_an_unknown_field_is_refused() {
  assert!(pipeline("[node.declare]\nprompt = \"p\"\nprovider = \"x\"\n").is_err());
  assert!(
    pipeline("[node.declare]\nprompt = \"p\"\nprovider = \"x\"\nmodel = \"m\"\nplace = \"q\"\n").is_err()
  );
}
