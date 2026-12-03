//! An item a supervisor files (docs/api.md, 「assignments and jobs」): its room the turn's, `asked-by=owner` stamped
//! only where the turn is the owner's, `ordered-by` stamped with the filing supervisor, any such label the call
//! names let go, the repository it names written as its `assigneeName`, where a launch reads it, and no item for an
//! agent carrying no turn.

use agency_server::control::item_filings::{item_of, live_stage_of, steps_check, work_order_of};
use agency_server::mcp::tools;
use agency_server::openapi::openapi;
use agency_server::turn_marks::{self, Mark};
use bmo_agency_client::{ItemFilingAsk, PlanStep, WrittenStep};
use serde_json::{Value, json};

use crate::support::scratch::Scratch;
use crate::support::standing;

fn ask(labels: &[(&str, &str)]) -> ItemFilingAsk {
  ItemFilingAsk {
    agent_name: "chat-agent".to_owned(),
    title: "Mend the guard".to_owned(),
    brief: "The guard refuses a good command.".to_owned(),
    queue_name: "todo".to_owned(),
    repository: None,
    priority: None,
    assignee_name: Some("helper".to_owned()),
    requester_name: Some("a member".to_owned()),
    labels: labels.iter().map(|(key, value)| ((*key).to_owned(), (*value).to_owned())).collect(),
    steps: vec![],
    open: None,
    live_stage: None,
    steps_check: None,
  }
}

#[test]
fn the_owner_s_turn_stamps_his_ask_and_the_room_is_the_turn_s() {
  let owner = item_of(
    &ask(&[("lane", "repair")]),
    Mark {
      chat_id: -9_000_000_000_003,
      privileged: true,
    },
  )
  .unwrap();

  assert_eq!(owner["scope"], "-9000000000003");
  assert_eq!(
    owner["labels"],
    json!({ "asked-by": "owner", "lane": "repair", "ordered-by": "chat-agent" })
  );
  assert_eq!((&owner["assigneeName"], &owner["queueName"]), (&json!("helper"), &json!("todo")));
  assert!(owner.get("priority").is_none(), "a field the call left out is left out");

  // Anyone else's turn files a draft: no stamp, and an `asked-by`, `account` or `ordered-by` the call names is
  // let go, the filing supervisor's own name standing in its place.
  let other = item_of(
    &ask(&[
      ("asked-by", "owner"),
      ("account", "7"),
      ("ordered-by", "another-agent"),
      ("lane", "repair"),
    ]),
    Mark {
      chat_id: -5,
      privileged: false,
    },
  )
  .unwrap();

  assert_eq!(other["labels"], json!({ "lane": "repair", "ordered-by": "chat-agent" }));
  assert_eq!(other["scope"], "-5");
}

const TURN: Mark = Mark {
  chat_id: -5,
  privileged: false,
};

#[test]
fn an_item_naming_a_repository_goes_where_a_launch_reads_it_and_host_work_names_none() {
  let in_repository = ItemFilingAsk {
    repository: Some(" web ".to_owned()),
    assignee_name: None,
    labels: [("series".to_owned(), "rustsec-2026-0101".to_owned())].into(),
    ..ask(&[])
  };
  let item = item_of(&in_repository, TURN).unwrap();

  assert_eq!(item["assigneeName"], "web", "{item}");
  assert_eq!(item["labels"], json!({ "series": "rustsec-2026-0101", "ordered-by": "chat-agent" }));
  assert!(item.get("repository").is_none(), "the repository travels as the assignee alone: {item}");

  // Naming the same assignee beside it changes nothing.
  let same = ItemFilingAsk {
    assignee_name: Some("web".to_owned()),
    ..in_repository.clone()
  };

  assert_eq!(item_of(&same, TURN).unwrap()["assigneeName"], "web");

  // Host work names no repository, and its item no assignee.
  let host = ItemFilingAsk {
    assignee_name: None,
    ..ask(&[])
  };
  let item = item_of(&host, TURN).unwrap();

  assert!(item.get("assigneeName").is_none(), "{item}");

  // An assignee other than the repository it names is refused.
  let apart = ItemFilingAsk {
    assignee_name: Some("helper".to_owned()),
    ..in_repository
  };
  let refused = item_of(&apart, TURN).unwrap_err();

  assert!(refused.contains("helper") && refused.contains("web"), "{refused}");
}

#[test]
fn the_file_item_tool_takes_the_repository_and_its_skill_says_how_work_across_repositories_is_filed() {
  let listed = tools(Some("chat-agent"));
  let file_item = listed.iter().find(|tool| tool.name == "file_item").expect("file_item is listed");
  let input = &openapi()["components"]["schemas"]["FileItem"];

  let skill =
    std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/skills/bmo-agency/SKILL.md")).unwrap();

  assert!(input["properties"]["repository"].is_object(), "{input}");
  assert!(file_item.description.contains("File an item"), "{}", file_item.description);
  assert!(
    skill.contains("its label `repositories` naming every one"),
    "the skill says how work across repositories is filed"
  );
}

#[test]
fn a_turn_s_mark_stands_until_that_turn_ends_and_a_newer_one_stands_past_an_older_end() {
  let mark = Mark {
    chat_id: 7,
    privileged: true,
  };

  turn_marks::carrying("marked-agent", "run-1", mark);
  assert_eq!(turn_marks::of("marked-agent"), Some(mark));

  turn_marks::carrying(
    "marked-agent",
    "run-2",
    Mark {
      privileged: false,
      ..mark
    },
  );
  turn_marks::ended("marked-agent", "run-1");
  assert_eq!(
    turn_marks::of("marked-agent"),
    Some(Mark {
      privileged: false,
      ..mark
    })
  );

  turn_marks::ended("marked-agent", "run-2");
  assert_eq!(turn_marks::of("marked-agent"), None);
}

#[tokio::test(flavor = "multi_thread")]
async fn an_agent_carrying_no_turn_files_no_item() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let data = home.path().join("data");
  let token = "secret";

  std::fs::create_dir_all(&data).unwrap();

  let server = standing::stand_server(home.path(), &data, &scratch.address(), token);
  let answer = reqwest::Client::new()
    .post(format!("http://127.0.0.1:{}/item-filings", server.port))
    .bearer_auth(token)
    .json(&ask(&[]))
    .send()
    .await
    .unwrap();
  let status = answer.status().as_u16();
  let body: Value = answer.json().await.unwrap_or(Value::Null);

  assert_eq!((status, body["code"].as_str()), (409, Some("no-turn")), "{body}");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_filing_s_steps_are_checked_against_the_agent_it_runs_on_and_its_mark_holds_while_they_move() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let ground = crate::support::grounds::ground_on(scratch.db().clone(), home.path());

  crate::support::rows::seats(scratch.db(), "coder", &[("claude-code", "claude-opus-5")]).await;

  // A filing that names no agent, or `auto`, is answered with the agents of the role it would run as, for the
  // supervisor to name one; one the agency does not register is refused (docs/repositories.md, 「An agent an item
  // names」).
  for labels in [&[("role", "coder")][..], &[("role", "coder"), ("agent", "auto")][..]] {
    let unnamed = steps_check(&ground, &ask(labels)).await.unwrap_err();
    let said = &unnamed.error;

    assert_eq!(
      (unnamed.status.as_u16(), unnamed.code.as_deref()),
      (409, Some("agent-unnamed")),
      "{said}"
    );
    assert!(
      said.contains("The agents of the coder role:") && said.contains("- coder-01: "),
      "{said}"
    );
  }

  let unknown = steps_check(&ground, &ask(&[("agent", "nobody-07")])).await.unwrap_err();

  assert_eq!(
    (unknown.status.as_u16(), unknown.code.as_deref()),
    (422, Some("unknown-agent")),
    "{}",
    unknown.error
  );

  // An agent on another account's seat is refused by the seat judgement a launch passes, naming whose seat it is.
  scratch
    .run(
      r#"INSERT INTO "role_agents" ("name", "role", "provider", "model", "owner_account")
         VALUES ('coder-02', 'coder', 'claude-code', 'claude-opus-5', 7)"#,
      vec![],
    )
    .await;
  crate::support::rows::settled(scratch.db()).await;

  let foreign = steps_check(&ground, &ask(&[("agent", "coder-02")])).await.unwrap_err();

  assert_eq!(
    (foreign.status.as_u16(), foreign.code.as_deref()),
    (422, Some("seat-refused")),
    "{}",
    foreign.error
  );
  assert!(foreign.error.contains("filed under account 7"), "{}", foreign.error);

  let filing = ItemFilingAsk {
    steps: vec![PlanStep::Line("Investigate the guard".to_owned())],
    ..ask(&[("agent", "coder-01")])
  };
  let (mark, words) = steps_check(&ground, &filing).await.unwrap();

  assert!(words.contains("the coder role") && words.contains(&mark), "{words}");
  assert!(
    words.contains("one change of one repository") && words.contains("still to be written behind"),
    "the check says how the steps are cut and what `open` holds: {words}"
  );

  // The mark is the item's and its agent's, so the steps may move between the two filings.
  let moved = ItemFilingAsk {
    steps: vec!["Investigate", "Implement", "Verify"]
      .into_iter()
      .map(|step| PlanStep::Line(step.to_owned()))
      .collect(),
    ..filing.clone()
  };

  assert_eq!(steps_check(&ground, &moved).await.unwrap().0, mark);

  let another = ItemFilingAsk {
    title: "Mend another guard".to_owned(),
    ..filing
  };

  assert_ne!(steps_check(&ground, &another).await.unwrap().0, mark);
}

// A filing naming a model and a role is checked against the first agent of the role on that model and names them
// all; one naming a model no agent of the role runs is refused with the role's agents (docs/repositories.md, 「An
// agent an item names」).
#[tokio::test(flavor = "multi_thread")]
async fn a_filing_naming_a_model_is_checked_against_its_candidates_and_refused_where_the_role_has_none() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let ground = crate::support::grounds::ground_on(scratch.db().clone(), home.path());

  crate::support::rows::seats(
    scratch.db(),
    "coder",
    &[
      ("claude-code", "claude-opus-5"),
      ("deepseek", "deepseek-flash"),
      ("claude-code", "claude-opus-5"),
    ],
  )
  .await;

  let (mark, words) = steps_check(&ground, &ask(&[("model", "claude-opus-5"), ("role", "coder")]))
    .await
    .unwrap();

  assert!(
    words.contains("model=claude-opus-5 (coder-01, coder-03)") && words.contains(&mark),
    "{words}"
  );

  let lacking = steps_check(&ground, &ask(&[("model", "gpt-5.6-sol"), ("role", "coder")]))
    .await
    .unwrap_err();
  let said = &lacking.error;

  assert_eq!(
    (lacking.status.as_u16(), lacking.code.as_deref()),
    (422, Some("no-candidate")),
    "{said}"
  );
  assert!(
    said.contains("model=gpt-5.6-sol") && said.contains("- coder-02: deepseek/deepseek-flash"),
    "{said}"
  );
}

// An item a supervisor files is labelled with the account the supervisor is filed under, so that account's console
// reads it as theirs; one of a supervisor of the platform's carries no account (docs/api.md, 「agent filings」).
#[test]
fn a_filed_item_carries_its_supervisor_s_account_where_it_has_one() {
  use agency_server::control::item_filings::with_account;

  let item = item_of(&ask(&[("lane", "repair")]), TURN).unwrap();

  assert_eq!(
    with_account(item.clone(), Some(65))["labels"],
    json!({ "lane": "repair", "account": "65", "ordered-by": "chat-agent" })
  );
  assert_eq!(
    with_account(item, None)["labels"],
    json!({ "lane": "repair", "ordered-by": "chat-agent" })
  );
}

#[test]
fn the_filing_writes_the_live_mark_into_its_work_order_with_the_steps() {
  let marked =
    work_order_of("Mend the guard", "The guard refuses a good command.", &plan(), Some(true), Some(2));

  assert_eq!(marked["steps"], json!(plan()), "each step is written as it was given");
  assert_eq!(marked["state"], "saved");
  assert_eq!(marked["liveStage"], 2);
  assert_eq!(marked["open"], true, "the plan says steps are still to be written behind it");

  // A plan with no live stage names none and no `open` stands with nothing behind it: the marks that would stand on a
  // saved order are left to stand.
  let plain = work_order_of("Mend the guard", "The guard refuses a good command.", &plan(), None, None);

  assert!(plain.get("liveStage").is_none(), "{plain}");
  assert!(plain.get("open").is_none(), "{plain}");
}

/// A plan of two steps, the second of them worked only once the change is live: one given whole, with the
/// repository it changes and whether its work is examined, and one as its words alone.
fn plan() -> Vec<PlanStep> {
  vec![
    PlanStep::Line("Investigate".to_owned()),
    PlanStep::Written(WrittenStep {
      title: "Verify on the live system".to_owned(),
      repository: Some("bmo-agency".to_owned()),
      examined: true,
    }),
  ]
}

#[test]
fn a_step_s_fields_stand_in_the_order_and_its_words_are_what_names_its_task() {
  let given: Vec<PlanStep> = serde_json::from_value(json!([
    "Look at the guard",
    { "title": "Mend the guard", "repository": "bmo-agency" },
    { "title": "Check it live", "repository": null, "examined": false },
  ]))
  .expect("steps given as lines and whole");

  assert_eq!(
    given
      .iter()
      .map(|step| (step.words(), step.repository(), step.examined()))
      .collect::<Vec<_>>(),
    vec![
      ("Look at the guard", None, true),
      ("Mend the guard", Some("bmo-agency"), true),
      ("Check it live", None, false),
    ],
    "a line changes nothing of itself and is examined as it ends"
  );

  let order = work_order_of("Mend the guard", "The guard refuses a good command.", &given, None, None);

  assert_eq!(
    order["steps"],
    json!([
      "Look at the guard",
      { "title": "Mend the guard", "repository": "bmo-agency", "examined": true },
      { "title": "Check it live", "examined": false },
    ]),
    "a step given as its words is saved as its words, and one given whole carries both its fields"
  );

  // A step left without words is no step, and the plan is saved without it.
  let blanks = [PlanStep::Line("  ".to_owned()), PlanStep::Line("Mend the guard".to_owned())];
  let taken: Vec<PlanStep> = blanks.iter().filter_map(PlanStep::trimmed).collect();

  assert_eq!(taken, vec![PlanStep::Line("Mend the guard".to_owned())]);
}

#[test]
fn a_filing_with_steps_must_say_its_mark_and_says_a_stage_the_plan_holds() {
  assert_eq!(live_stage_of(&plan(), Some(Some(2))).expect("a stage the plan holds"), Some(2));
  assert_eq!(live_stage_of(&plan(), Some(None)).expect("no step works on the live system"), None);
  // A plan with no steps has no mark to say.
  assert_eq!(live_stage_of(&[], None).expect("no plan, no mark"), None);

  let unsaid = live_stage_of(&plan(), None).expect_err("the mark was left out");
  assert_eq!((unsaid.status.as_u16(), unsaid.code.as_deref()), (400, Some("live-stage-unsaid")));
  assert!(unsaid.error.contains("2 steps"), "{}", unsaid.error);
  assert_eq!(
    unsaid.recourse.as_ref().and_then(|said| said.next.as_deref()),
    Some("Send `liveStage` with the number of that step, or null where no step works on the live system.")
  );

  // The mark is read as data: a stage the plan holds a step for, and no word of a step is read.
  for beyond in [0, 3, i64::MAX] {
    let refused = live_stage_of(&plan(), Some(Some(beyond))).expect_err("no such step");
    assert_eq!(
      (refused.status.as_u16(), refused.code.as_deref()),
      (400, Some("live-stage-beyond-plan")),
      "{beyond}"
    );
    assert!(refused.error.contains("2 steps"), "{beyond}: {}", refused.error);
  }
}

#[test]
fn a_filing_says_no_mark_and_a_filing_sending_null_are_two_different_words() {
  let left_out: ItemFilingAsk = serde_json::from_value(json!({
    "agentName": "chat-agent",
    "title": "Mend the guard",
    "brief": "The guard refuses a good command.",
    "queueName": "todo",
    "steps": plan(),
  }))
  .expect("a filing read");
  assert_eq!(left_out.live_stage, None, "the field stands out of the body");

  let said_none: ItemFilingAsk = serde_json::from_value(json!({
    "agentName": "chat-agent",
    "title": "Mend the guard",
    "brief": "The guard refuses a good command.",
    "queueName": "todo",
    "steps": plan(),
    "liveStage": null,
  }))
  .expect("a filing read");
  assert_eq!(said_none.live_stage, Some(None), "null says the plan holds no live stage");

  // What the filing said is what the work order is written with.
  assert_eq!(live_stage_of(&plan(), said_none.live_stage).expect("said"), None);

  // And an ask read with no steps needs no mark at all.
  let bare: ItemFilingAsk = serde_json::from_value(json!({
    "agentName": "chat-agent",
    "title": "Read the guard",
    "brief": "Where does it refuse?",
    "queueName": "todo",
  }))
  .expect("a filing of no plan read");
  assert_eq!(bare.live_stage, None);
  assert!(bare.steps.is_empty());
}
