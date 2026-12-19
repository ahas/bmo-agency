//! The shape of a pipeline's node (docs/job-review.md, 「Stages」): the agent it names by reference or declares in
//! itself, both left out of every node the policy ships.

use policy::job_review::{Condition, Examiner, JOB_REVIEW, NodeAgent, NodeKind, Pipeline};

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

#[test]
fn a_tool_node_names_its_tool_and_the_input_it_is_called_with() {
  let held: Pipeline = toml::from_str(
    r#"
name = "shape"
version = 1
edge = []

[[node]]
key = "call"
name = "Call"
kind = "tool"

[node.tool]
namespace = "bmo"
name = "brain_list"

[node.tool.input]
situation = "a job"
limit = 3
"#,
  )
  .expect("a tool node without an agent or an instruction reads");
  let node = &held.node[0];
  let tool = node.tool.as_ref().expect("the tool is kept");

  assert_eq!((tool.namespace.as_str(), tool.name.as_str()), ("bmo", "brain_list"));
  assert_eq!(tool.input["situation"].as_str(), Some("a job"));
  assert_eq!(tool.input["limit"].as_integer(), Some(3));
  assert!(node.agent.is_empty() && node.instruction.is_empty());
  assert_eq!(node.examiner(), Examiner::None);
}

#[test]
fn a_tool_without_input_reads_and_an_unknown_tool_field_is_refused() {
  let body = |tool: &str| {
    toml::from_str::<Pipeline>(&format!(
      "name = \"s\"\nversion = 1\nedge = []\n[[node]]\nkey = \"c\"\nname = \"C\"\nkind = \"tool\"\n[node.tool]\n{tool}"
    ))
  };

  assert!(
    body("namespace = \"bmo\"\nname = \"x\"\n").expect("no input reads").node[0]
      .tool
      .as_ref()
      .is_some_and(|tool| tool.input.is_empty())
  );
  assert!(body("namespace = \"bmo\"\nname = \"x\"\nargs = 1\n").is_err());
  assert!(body("namespace = \"bmo\"\n").is_err());
}

#[test]
fn a_node_has_no_tool_unless_it_is_given_one() {
  assert!(pipeline("").expect("reads").node[0].tool.is_none());
  assert!(JOB_REVIEW.pipeline.node.iter().all(|node| node.tool.is_none()));
}

#[test]
fn a_review_and_an_instruction_node_read_and_the_orderer_examines_only_the_review() {
  let held: Pipeline = toml::from_str(
    r#"
name = "shape"
version = 1
edge = []

[[node]]
key = "ask"
name = "Ask"
kind = "instruction"
instruction = "Summarise the report."

[[node]]
key = "look"
name = "Look"
kind = "review"
instruction = "Review it."
"#,
  )
  .expect("instruction and review nodes read with no agent");

  assert_eq!(held.node[0].kind, NodeKind::Instruction);
  assert_eq!(held.node[0].examiner(), Examiner::None);
  assert_eq!(held.node[1].kind, NodeKind::Review);
  assert_eq!(held.node[1].examiner(), Examiner::Orderer);
  assert!(held.node.iter().all(|node| node.agent.is_empty()));
}

#[test]
fn the_failed_tool_words_name_the_tool_and_the_reason() {
  assert!(JOB_REVIEW.tool_failed.contains("{tool}") && JOB_REVIEW.tool_failed.contains("{why}"));
}

#[test]
fn ahas_dev_has_an_aside_review_after_each_stage_and_only_the_seat_holding_nodes_hold_seats() {
  let held = &JOB_REVIEW.pipeline;
  let asides: Vec<&str> =
    held.node.iter().filter(|node| node.aside).map(|node| node.key.as_str()).collect();

  assert_eq!(asides, ["investigation-review", "implementation-review", "verification-review"]);
  for key in &asides {
    let node = held.find(key).unwrap();

    assert_eq!(node.kind, NodeKind::Review);
    assert!(node.agent.is_empty() && !node.instruction.is_empty());
    assert!(!node.holds_seat());
  }
  assert_eq!(
    held.find("implementation-review").unwrap().repeat,
    Some(policy::job_review::Repeat::Parts)
  );

  let edge =
    |from: &str, to: &str| held.edge.iter().find(|edge| edge.from == from && edge.to == to).unwrap();

  assert_eq!(edge("investigation", "investigation-review").when, Condition::Always);
  assert_eq!(edge("investigation-review", "implementation").when, Condition::Pass);
  assert_eq!(edge("investigation-review", "investigation").max, Some(10));
  assert_eq!(edge("implementation", "implementation-review").when, Condition::Always);
  assert_eq!(edge("implementation-review", "verification").when, Condition::Pass);
  assert_eq!(edge("implementation-review", "implementation").max, Some(10));
  assert_eq!(edge("verification", "verification-review").when, Condition::Pass);
  assert_eq!(edge("verification-review", "verification").max, Some(10));
  assert_eq!(edge("verification", "implementation").max, Some(9));
  assert!(
    held
      .edge
      .iter()
      .all(|edge| edge.from != "verification-review" || edge.when == Condition::Fail)
  );

  let seats: Vec<&str> = held
    .node
    .iter()
    .filter(|node| node.holds_seat())
    .map(|node| node.key.as_str())
    .collect();

  assert_eq!(seats, ["investigation", "implementation", "verification"]);
}

#[test]
fn a_re_verification_is_told_the_last_verdict_and_what_changed_after_it_and_the_verification_node_keeps_to_it()
 {
  for (words, names) in [
    (&JOB_REVIEW.last_verdict, &["{verdict}", "{commits}", "{files}"][..]),
    (&JOB_REVIEW.last_verdict_commit, &["{repository}", "{judged}", "{now}"]),
    (&JOB_REVIEW.stage_since, &["{repository}", "{conflicted}", "{diff}"]),
    (&JOB_REVIEW.stage_since_conflicted, &["{files}"]),
    (&JOB_REVIEW.stage_since_files, &["{files}", "{conflicted}"]),
    (
      &JOB_REVIEW.stage_since_file,
      &["{repository}", "{path}", "{lines}", "{bytes}", "{checkout}"],
    ),
    (&JOB_REVIEW.orderer_said_since_one, &["{index}", "{words}"]),
    (&JOB_REVIEW.stage_checks, &["{checks}"]),
    (&JOB_REVIEW.stage_checks_one, &["{label}", "{repository}", "{outcome}"]),
    (&JOB_REVIEW.stage_checks_failed, &["{words}"]),
  ] {
    for name in names {
      assert!(words.contains(name), "{words} names no {name}");
    }
  }

  assert!(!JOB_REVIEW.stage_since_none.is_empty());
  assert!(!JOB_REVIEW.stage_checks_passed.is_empty());

  let verification = JOB_REVIEW.pipeline.node.iter().find(|node| node.key == "verification").unwrap();

  assert!(verification.instruction.contains("last verdict"), "{}", verification.instruction);
  assert!(!verification.instruction.contains("a check with no passing record"));
  assert!(!verification.instruction.contains("passed in its record"));
  assert!(JOB_REVIEW.run_on_ask.contains("configured check fails"));
}
