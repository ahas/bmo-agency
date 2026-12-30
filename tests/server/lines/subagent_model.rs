//! The model a road names for its subagents in a Claude Code run's environment (docs/provider-order.md, 「The
//! subagent model」): both variables where the road names one and neither where it names none.

use std::collections::{BTreeMap, HashMap};

use crate::support::grounds::deployment;
use agency_server::Service;
use agency_server::config::Config;
use agency_server::door::apart::pane_environment;
use agency_server::job_run::claude::send::{role_command, runner_command};
use agency_server::lines::Trees;
use agency_server::lines::claude::{Command, Runs, command_env, line_environment, name_subagent_model};
use agency_server::lines::role::{Sent, compose};
use agency_server::lines::worker::{configured_for, worker_run};
use agency_server::notice_settings::MAX_SUBAGENTS;
use agency_server::places::Ground;
use agency_server::worker_session::{Composed, compose_at};
use agent_session::{Apart, Mapping, Resume, WorkParts};
use harness_providers::Machine;

use crate::support::rows::seats;
use crate::support::scratch::Scratch;

const MODEL: &str = "claude-opus-5-5";

// The two variables' values in an environment, as a pane would hold them.
fn named(env: &BTreeMap<String, String>) -> (Option<&str>, Option<&str>) {
  (
    env.get("CLAUDE_CODE_SUBAGENT_MODEL").map(String::as_str),
    env.get("CLAUDE_CODE_SUBAGENT_MODEL_FORCE").map(String::as_str),
  )
}

const HAIKU: (Option<&str>, Option<&str>) = (Some("haiku"), Some("1"));
const NONE: (Option<&str>, Option<&str>) = (None, None);

// Both environments a command's pane may be handed.
fn panes(process: &BTreeMap<String, String>, command: &Command) -> [BTreeMap<String, String>; 2] {
  [
    line_environment(command, "bmo-job-41", None),
    pane_environment(process, command, "bmo-job-41"),
  ]
}

async fn ground(scratch: &Scratch, home: &std::path::Path) -> Ground {
  let at = |path: &std::path::Path| path.to_string_lossy().into_owned();
  let machine = Machine::with_env(
    [
      ("HOME".to_owned(), at(home)),
      ("PATH".to_owned(), "/usr/bin:/bin".to_owned()),
      ("BMO_DEPLOY_DIR".to_owned(), env!("CARGO_MANIFEST_DIR").to_owned()),
    ],
    home.join("data"),
  );
  let variables: HashMap<String, String> = HashMap::new();
  let service =
    Service::new(scratch.db().clone(), Config::read(|name| variables.get(name).cloned()).unwrap());

  store::seed::settle(scratch.db(), &deployment(&machine)).await.unwrap();

  Ground::new(&service, &machine, Some(herdr::Herdr::there(home.join("herdr.sock"))))
}

fn work(subagent_model: Option<&str>) -> WorkParts {
  WorkParts {
    accounts: Default::default(),
    provider: "claude-code".into(),
    model: MODEL.into(),
    mapping: Mapping {
      model: MODEL.into(),
      effort: Some("medium".into()),
      tier: None,
      answer_tokens: None,
      thinking: None,
      thinking_budget: None,
      subagent_model: subagent_model.map(str::to_owned),
    },
    resume: Resume::Fresh,
    cwd: String::new(),
    name: "run-1".into(),
    title: "a run".into(),
    chat: 0,
    unit: None,
    user: None,
    work_key: "worker".into(),
    hears_words: false,
    variables: Default::default(),
  }
}

#[test]
fn a_pane_is_handed_both_variables_of_a_command_naming_a_subagent_model_and_neither_otherwise() {
  let process = BTreeMap::from([("PATH".to_owned(), "/bin".to_owned())]);

  for (model, expected) in [(Some("haiku"), HAIKU), (None, NONE)] {
    let mut env = command_env(&process, None, &Runs::OwnLogin, true, None).unwrap();

    name_subagent_model(&mut env, model);

    let command = Command {
      args: vec![],
      cwd: "/w".into(),
      env,
    };

    for pane in panes(&process, &command) {
      assert_eq!(named(&pane), expected, "{model:?}");
    }
  }
}

#[tokio::test]
async fn a_run_apart_takes_the_subagent_model_of_its_mapping_on_a_role_s_line_and_a_runner_line() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let ground = ground(&scratch, home.path()).await;
  let role = Apart {
    provider: "claude-code".into(),
    model: MODEL.into(),
    cwd: "/work".into(),
    role: Some("worker".into()),
    ..Apart::default()
  };
  let runner = Apart {
    line: Some("plain".into()),
    system_prompt: Some("THE INSTRUCTIONS".into()),
    ..role.clone()
  };

  for (model, expected) in [(Some("haiku"), HAIKU), (None, NONE)] {
    let parts = work(model);
    let on_role = role_command(&ground, "tester", &role, "worker", &parts, None, "s-1", false)
      .await
      .unwrap();
    let on_runner = runner_command(&ground, &runner, &parts, None, "s-2").await.unwrap();

    for command in [on_role.1, on_runner.1] {
      for pane in panes(ground.env(), &command) {
        assert_eq!(named(&pane), expected, "{model:?}");
      }
    }

    // A run in a place of its own, on an account's node among them, is composed off the same mapping.
    for apart in [&role, &runner] {
      let line = compose(&ground, &Trees::of(&ground), apart, "worker", &parts.mapping).await.unwrap();
      let run = line.run(Sent {
        place: "p".into(),
        model: MODEL.into(),
        prompt: "p".into(),
        resume: None,
        resume_else: None,
        env: BTreeMap::new(),
        cards: Default::default(),
      });

      assert_eq!(run.subagent_model.as_deref(), model);
    }
  }
}

#[tokio::test]
async fn a_resident_worker_s_send_takes_the_subagent_model_of_the_road_laid_on_it() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let ground = ground(&scratch, home.path()).await;

  seats(scratch.db(), "worker", &[("claude-code", MODEL), ("deepseek", "deepseek-flash")]).await;

  for (set, expected) in [(false, NONE), (true, HAIKU)] {
    if set {
      scratch
        .run(r#"UPDATE "role_agents" SET "subagent_model" = 'haiku' WHERE "role" = 'worker'"#, vec![])
        .await;
    }

    let trees = Trees::of(&ground);
    let machine = ground.machine();
    let run = worker_run(&ground, &trees, Some("tester"), None, MODEL, "/work").await.unwrap();
    let laid = configured_for(&ground, &machine, run.clone(), "worker", "claude-code").await.unwrap();
    let composed = compose_at(
      &ground,
      "tester",
      ground.home_of("tester", "tester").unwrap(),
      &laid,
      None,
      None,
      Composed {
        name: "run-1".into(),
        title: "a run".into(),
        prompt: "p".into(),
        clock: None,
      },
    )
    .await
    .unwrap();

    assert_eq!(named(&composed.env), expected);

    let elsewhere = configured_for(&ground, &machine, run, "worker", "deepseek").await.unwrap();

    assert_eq!(elsewhere.subagent_model, None, "a provider that takes none is laid none");
  }
}

// A search on Claude Code's own road holds its subagents to the depth, the cap in force and no fork mode, on
// every pane it may be handed; a line keeping no subagent type is handed none of the three.
#[tokio::test]
async fn a_run_showing_the_subagent_tool_is_handed_its_limits_and_no_other_is() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let ground = ground(&scratch, home.path()).await;
  let limits = |env: &BTreeMap<String, String>| {
    [
      "CLAUDE_CODE_MAX_SUBAGENT_SPAWN_DEPTH",
      "CLAUDE_CODE_MAX_CONCURRENT_SUBAGENTS",
      "CLAUDE_CODE_FORK_SUBAGENT",
    ]
    .map(|name| env.get(name).cloned())
  };
  let held = |values: [&str; 3]| values.map(|value| Some(value.to_owned()));

  for (line, set, expected) in [
    ("search", None, held(["1", "3", "0"])),
    ("search", Some(2), held(["1", "2", "0"])),
    ("plain", Some(2), [None, None, None]),
  ] {
    MAX_SUBAGENTS.write(&ground.db, set).await.unwrap();

    let apart = Apart {
      provider: "claude-code".into(),
      model: MODEL.into(),
      line: Some(line.into()),
      system_prompt: Some("THE INSTRUCTIONS".into()),
      role: Some("voyager".into()),
      ..Apart::default()
    };
    let (_, command) = runner_command(&ground, &apart, &work(None), None, "s-1").await.unwrap();

    for pane in panes(ground.env(), &command) {
      assert_eq!(limits(&pane), expected, "{line} {set:?}");
    }
  }
}
