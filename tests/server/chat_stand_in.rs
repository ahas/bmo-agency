//! A send on a road other than Claude Code's own session (docs/cache-fallback.md, 「A supervisor's send on a road
//! other than Claude Code」): the send composed for Codex on the kept thread and for OpenRouter's loop through a
//! tap, the send's variables handed to the run and kept out of the program's own, none of Claude Code's launch
//! variables; a role's run in a place of its own on Claude Code, on its login and its catalogue's model; and the
//! chat's send across rooms on the supervisor's one road — failed with why where the road cannot answer,
//! nothing standing in, left to Claude Code's own session where the road is Claude Code's, and not sent out
//! once stopped from outside.

use std::collections::{BTreeMap, HashMap};
use std::os::unix::fs::PermissionsExt;

use crate::support::grounds::{OrderEntry, set_provider_order};
use crate::support::rows::{room_settings, supervisor};
use agency_server::Service;
use agency_server::chat_stand_in::road_send;
use agency_server::config::Config;
use agency_server::control::claude_accounts::{Account, Credential};
use agency_server::door::guard::prompt_refusal;
use agency_server::door::place_run::{begin_run, read_run, run_environment, run_variables};
use agency_server::lines::chat::{ChatRun, Door, RoomContext, claude_folder, compose_stand_in};
use agency_server::lines::place::resident_of;
use agency_server::lines::standing::GatewayModel;
use agency_server::lines::worker::Reasoning;
use agency_server::places::Ground;
use agency_server::run_log::{RunLog, Target};
use agency_server::stand_in::{Step, held_thinking};
use agency_server::supervisor_run::own_rooms::place_key;
use agency_server::supervisor_run::run::NoAnswer;
use harness_providers::Machine;
use harness_providers::claude_code::ClaudeCode;
use policy::providers::claude_code::CLAUDE_CODE;
use sea_orm::DatabaseConnection;
use sha2::{Digest, Sha256};

use crate::support::scratch::Scratch;
use crate::support::standing::HeldPort;

// The mark the job runner sets on a job's send.
const JOB_MARK: &str = "BMO_TASK_LOCKED";

fn ground_on(db: DatabaseConnection, home: &std::path::Path, set: &[(&str, &str)]) -> Ground {
  let variables: HashMap<String, String> = HashMap::new();
  let service = Service::new(db, Config::read(|name| variables.get(name).cloned()).unwrap());
  let mut env = vec![
    ("HOME".to_owned(), home.to_string_lossy().into_owned()),
    ("PATH".to_owned(), "/usr/bin:/bin".to_owned()),
  ];

  env.extend(set.iter().map(|(name, value)| ((*name).to_owned(), (*value).to_owned())));

  Ground::new(&service, &Machine::with_env(env, home.join("data")), None)
}

// The chat's run as the chat line composed it for a send, with one of Claude Code's launch variables and
// its thinking switch among its variables.
fn chat_run(home: &std::path::Path) -> ChatRun {
  let launch = CLAUDE_CODE.launch.variables.keys().next().cloned().unwrap_or_default();

  // The chat line's one MCP configuration, which Codex's command reads its servers out of, and the
  // system prompt dsh's overlay carries as its persona.
  std::fs::write(
    home.join("chat.mcp.json"),
    r#"{"mcpServers":{"bmo":{"type":"http","url":"http://127.0.0.1:3290/mcp/bmo","headers":{"Authorization":"Bearer ${BMO_MCP_TOKEN}"}}}}"#,
  )
  .unwrap();
  let system = "You are the supervisor.\n";
  std::fs::write(home.join("system.md"), system).unwrap();
  let system_hash = format!("{:x}", Sha256::digest(system.as_bytes()));

  ChatRun {
    line: "chat",
    agent: "chat-agent".into(),
    place: "chat-agent".into(),
    model: "claude-model".into(),
    effort: "high".into(),
    advisor: None,
    tier: None,
    reasoning: Reasoning::default(),
    thinking: true,
    thinking_budget: None,
    subagent_model: None,
    system_path: home.join("system.md"),
    system_hash,
    system_parts: None,
    room: RoomContext {
      chat_id: -5,
      text: "the room's block".into(),
      mark: "[a]".into(),
    },
    tools_shown: "Bash,Read".into(),
    tools_allowed: "Bash,Read".into(),
    tools_denied: Some(agency_server::lines::chat::denied()),
    tools_kept: None,
    mcp_config: home.join("chat.mcp.json"),
    plugin_dir: None,
    mcp_tools: None,
    prompt: "what is new".into(),
    persona_unused: None,
    fold: false,
    ping: false,
    resume: Some("claude-session".into()),
    resume_else: None,
    opens: None,
    cwd: home.to_string_lossy().into_owned(),
    env: BTreeMap::from([
      ("PATH".to_owned(), "/usr/bin:/bin".to_owned()),
      ("BMO_RUN_CHAT".to_owned(), "-5".to_owned()),
      (launch, "1".to_owned()),
      ("MAX_THINKING_TOKENS".to_owned(), "0".to_owned()),
    ]),
    cards: Default::default(),
    worker: None,
  }
}

fn step(provider: &str, model: &str) -> Step {
  Step {
    provider: provider.into(),
    model: model.into(),
    effort: "medium".into(),
    thinking: true,
    thinking_budget: None,
    answer_tokens: None,
  }
}

#[tokio::test]
async fn a_codex_step_goes_out_on_the_kept_thread_with_the_sends_variables_beside_the_command() {
  let home = tempfile::tempdir().unwrap();
  let ground = ground_on(DatabaseConnection::Disconnected, home.path(), &[]);
  let run = ChatRun {
    advisor: Some("claude-opus-5-5".into()),
    ..chat_run(home.path())
  };
  let thread = Door::Codex {
    thread: Some("thread-1".into()),
  };
  let composed =
    compose_stand_in(&ground, &ground.machine(), &run, &step("codex", "gpt-x"), &thread, &[7, 8], 1_000)
      .await
      .unwrap();
  let args = &composed.command.args;
  let handed = composed.run_env.clone().unwrap();
  let launch = CLAUDE_CODE.launch.variables.keys().next().unwrap();

  assert_eq!(args[0], "codex");
  assert!(!args.iter().any(|arg| arg == "--advisor"), "{args:?}");
  assert!(args.windows(2).any(|pair| pair == ["resume", "thread-1"]), "{args:?}");
  assert!(args.windows(2).any(|pair| pair == ["--model", "gpt-x"]), "{args:?}");
  assert_eq!(composed.session, "thread-1");
  assert_eq!((composed.model.as_str(), composed.effort.as_deref()), ("gpt-x", Some("medium")));
  assert_eq!(handed.get("BMO_RUN_CHAT").map(String::as_str), Some("-5"));
  assert_eq!(handed.get("BMO_RUN_MESSAGES").map(String::as_str), Some("7,8"));
  assert_eq!(handed.get("BMO_RUN_BEGAN").map(String::as_str), Some("1000"));
  assert!(!handed.contains_key(launch) && !handed.contains_key("MAX_THINKING_TOKENS"));
  assert!(
    !composed.command.env.contains_key("BMO_RUN_CHAT"),
    "the program's identity holds no send"
  );

  let given = composed.given.unwrap();

  assert_eq!(
    (given["prompt"].as_str(), given["resumeSessionId"].as_str()),
    (Some("what is new"), Some("thread-1"))
  );
  assert_eq!(
    (given["model"].as_str(), given["promptDelivery"].as_str()),
    (Some("gpt-x"), Some("input"))
  );
}

#[tokio::test]
async fn a_codex_step_with_no_kept_thread_opens_one() {
  let home = tempfile::tempdir().unwrap();
  let ground = ground_on(DatabaseConnection::Disconnected, home.path(), &[]);
  let composed = compose_stand_in(
    &ground,
    &ground.machine(),
    &chat_run(home.path()),
    &step("codex", "gpt-x"),
    &Door::Codex { thread: None },
    &[],
    1,
  )
  .await
  .unwrap();

  assert!(!composed.command.args.iter().any(|arg| arg == "resume"));
  assert_eq!(composed.given.unwrap()["resumeSessionId"], serde_json::Value::Null);
}

#[tokio::test]
async fn an_openrouter_member_step_stands_claude_code_on_the_gateway() {
  let home = tempfile::tempdir().unwrap();
  crate::support::grounds::standalone(&home.path().join("data"));
  // A launch on the gateway asks the store whose run it is, for the key its requests carry.
  let scratch = Scratch::new().await;
  let ground = ground_on(scratch.db().clone(), home.path(), &[]);
  let home_dir = ground.roots.data.join("claude-roads/openrouter/vendor-model");
  let key = ground.roots.data.join("env/llm-gateway.key");

  std::fs::create_dir_all(key.parent().unwrap()).unwrap();
  std::fs::write(&key, "sk-gateway\n").unwrap();
  std::fs::set_permissions(&key, std::fs::Permissions::from_mode(0o600)).unwrap();

  let held = GatewayModel {
    name: "vendor/model".into(),
    label: "Vendor Model".into(),
    home: home_dir.clone(),
    context_tokens: 131_072,
    answer_tokens: 16_384,
    thinking: true,
    registration: None,
    road: Some("openrouter"),
  };
  let run = ChatRun {
    advisor: Some("claude-opus-5-5".into()),
    ..chat_run(home.path())
  };
  let composed = compose_stand_in(
    &ground,
    &ground.machine(),
    &run,
    &step("openrouter", "vendor/model"),
    &Door::Gateway {
      held: Box::new(held),
      placement: None,
    },
    &[3],
    1,
  )
  .await
  .unwrap();
  let args = &composed.command.args;
  let env = &composed.command.env;

  assert!(
    !args.iter().any(|arg| arg == "--advisor"),
    "a road that takes none carries none: {args:?}"
  );

  assert_eq!(args.first().map(String::as_str), Some("claude"));
  assert_eq!(env.get("ANTHROPIC_MODEL").map(String::as_str), Some("vendor/model"));
  assert_eq!(env.get("ANTHROPIC_BASE_URL").map(String::as_str), Some("http://127.0.0.1:18030"));
  assert_eq!(
    env.get("CLAUDE_CONFIG_DIR").map(String::as_str),
    Some(home_dir.to_string_lossy().as_ref())
  );
  assert_eq!(composed.window.map(|window| window.context_tokens), Some(131_072));
  assert_eq!(
    env.get("CLAUDE_CODE_ATTRIBUTION_HEADER").map(String::as_str),
    Some("0"),
    "a road whose provider does not bill by the attribution block drops it, so the prefix holds still"
  );
  assert_eq!(env.get("CLAUDE_CODE_ENTRYPOINT"), None, "and names no entry point of its own");
}

// A run that resumes no session opens it under the id chosen before its card was asked, the work key its later
// runs ask under (docs/own-llm.md, 「An engine the card master stands」).
#[tokio::test]
async fn a_gateway_step_opens_its_session_under_the_id_its_run_chose() {
  let home = tempfile::tempdir().unwrap();
  crate::support::grounds::standalone(&home.path().join("data"));
  let scratch = Scratch::new().await;
  let ground = ground_on(scratch.db().clone(), home.path(), &[]);
  let key = ground.roots.data.join("env/llm-gateway.key");

  std::fs::create_dir_all(key.parent().unwrap()).unwrap();
  std::fs::write(&key, "sk-gateway\n").unwrap();
  std::fs::set_permissions(&key, std::fs::Permissions::from_mode(0o600)).unwrap();

  let held = GatewayModel {
    name: "vendor/model".into(),
    label: "Vendor Model".into(),
    home: ground.roots.data.join("claude-roads/openrouter/vendor-model"),
    context_tokens: 131_072,
    answer_tokens: 16_384,
    thinking: true,
    registration: None,
    road: Some("openrouter"),
  };
  let run = ChatRun {
    opens: Some("session-chosen".into()),
    ..chat_run(home.path())
  };
  let composed = compose_stand_in(
    &ground,
    &ground.machine(),
    &run,
    &step("openrouter", "vendor/model"),
    &Door::Gateway {
      held: Box::new(held),
      placement: None,
    },
    &[],
    1,
  )
  .await
  .unwrap();
  let args = &composed.command.args;
  let named = args.iter().position(|arg| arg == "--session-id").map(|at| args[at + 1].as_str());

  assert_eq!(composed.session, "session-chosen");
  assert_eq!(named, Some("session-chosen"), "{args:?}");
}

// A member of the Anthropic API's road keeps Claude Code's attribution block, by which the API bills the request
// and without which it refuses it as though the credit were spent, and names in it the SDK's entry point, the one
// the API answers (docs/own-llm.md, 「How requests go」).
#[tokio::test]
async fn an_anthropic_member_step_keeps_claude_code_s_attribution_block() {
  let home = tempfile::tempdir().unwrap();
  crate::support::grounds::standalone(&home.path().join("data"));
  let scratch = Scratch::new().await;
  let ground = ground_on(scratch.db().clone(), home.path(), &[]);
  let key = ground.roots.data.join("env/llm-gateway.key");

  std::fs::create_dir_all(key.parent().unwrap()).unwrap();
  std::fs::write(&key, "sk-gateway\n").unwrap();
  std::fs::set_permissions(&key, std::fs::Permissions::from_mode(0o600)).unwrap();

  let held = GatewayModel {
    name: "claude-sonnet-5-5".into(),
    label: "Claude Model".into(),
    home: ground.roots.data.join("claude-roads/anthropic/claude-sonnet-5-5"),
    context_tokens: 200_000,
    answer_tokens: 32_000,
    thinking: true,
    registration: None,
    road: Some("anthropic"),
  };
  let run = ChatRun {
    model: "claude-sonnet-5-5".into(),
    advisor: Some("claude-opus-5-5".into()),
    ..chat_run(home.path())
  };
  let composed = compose_stand_in(
    &ground,
    &ground.machine(),
    &run,
    &step("anthropic", "claude-sonnet-5-5"),
    &Door::Gateway {
      held: Box::new(held),
      placement: None,
    },
    &[3],
    1,
  )
  .await
  .unwrap();
  let env = &composed.command.env;
  let args = &composed.command.args;
  let advised = args.iter().position(|arg| arg == "--advisor").map(|at| args[at + 1].as_str());

  assert_eq!(advised, Some("claude-opus-5-5"), "{args:?}");
  assert_eq!(env.get("CLAUDE_CODE_ENABLE_DEPRECATED_ADVISOR").map(String::as_str), Some("1"));

  assert_eq!(env.get("ANTHROPIC_BASE_URL").map(String::as_str), Some("http://127.0.0.1:18030"));
  assert_eq!(
    env.get("CLAUDE_CODE_ATTRIBUTION_HEADER"),
    None,
    "the attribution block stays on: {env:?}"
  );
  assert_eq!(
    env.get("CLAUDE_CODE_ENTRYPOINT").map(String::as_str),
    Some("sdk-cli"),
    "the block names the entry point the API bills"
  );
}

// A job's send on the gateway road: the road composes the program's environment of its own and hands it the
// run's own variables, the job's mark among them, which stay out of the program's identity, stand in the run
// record the place keeps, and so close a pane's session to the words of the job's own process
// (docs/live-claude-guard.md, 「Second layer: the guard in agency's code」).
#[tokio::test]
async fn a_job_s_send_on_the_gateway_carries_its_mark_into_the_place_s_run_and_not_into_the_program() {
  let home = tempfile::tempdir().unwrap();
  crate::support::grounds::standalone(&home.path().join("data"));
  let scratch = Scratch::new().await;
  let ground = ground_on(scratch.db().clone(), home.path(), &[]);
  let key = ground.roots.data.join("env/llm-gateway.key");

  std::fs::create_dir_all(key.parent().unwrap()).unwrap();
  std::fs::write(&key, "sk-gateway\n").unwrap();
  std::fs::set_permissions(&key, std::fs::Permissions::from_mode(0o600)).unwrap();

  let place = home.path().join("place");
  let compose = |job: bool| {
    let mut run = chat_run(home.path());

    if job {
      run.env.insert(JOB_MARK.to_owned(), "1".to_owned());
    }

    let ground = &ground;

    async move {
      let held = GatewayModel {
        name: "vendor/model".into(),
        label: "Vendor Model".into(),
        home: ground.roots.data.join("claude-roads/openrouter/vendor-model"),
        context_tokens: 131_072,
        answer_tokens: 16_384,
        thinking: true,
        registration: None,
        road: Some("openrouter"),
      };
      let door = Door::Gateway {
        held: Box::new(held),
        placement: None,
      };

      compose_stand_in(ground, &ground.machine(), &run, &step("openrouter", "vendor/model"), &door, &[3], 1)
        .await
        .unwrap()
    }
  };
  let job = compose(true).await;
  let plain = compose(false).await;

  assert_eq!(job.command.env.get(JOB_MARK).map(String::as_str), Some("1"));

  let program = |composed: &agency_server::lines::pieces::ComposedSend| {
    let command = &composed.command;

    resident_of(
      &ground.machine(),
      &place,
      &command.cwd.to_string_lossy(),
      &command.args,
      &command.env,
      "the-session",
    )
    .identity
  };

  assert_eq!(program(&job), program(&plain), "the job's mark leaves the program's identity as it was");

  // The run record the place keeps while the send goes on, as the door begins it from the run's variables.
  let pane = |composed: &agency_server::lines::pieces::ComposedSend| {
    begin_run(&place, "bmo-job-1", "the job", 1, run_variables(&composed.command.env)).unwrap();

    let process = run_environment(&BTreeMap::from([
      ("CLAUDECODE".to_owned(), "1".to_owned()),
      ("BMO_AGENT_PLACE".to_owned(), place.to_string_lossy().into_owned()),
    ]));

    prompt_refusal(&Machine::with_env(process, home.path().join("data")))
  };

  assert!(pane(&job).is_some(), "a job's process is refused the pane's session");
  assert_eq!(
    read_run(&place).and_then(|run| run.env).and_then(|env| env.get(JOB_MARK).cloned()),
    Some("1".to_owned())
  );
  assert_eq!(pane(&plain), None, "a send of no job leaves the pane's session open");
}

// A role's run in a place of its own on Claude Code (docs/person-nodes.md, 「Which node is a person's」): Claude
// Code itself on the step's model and effort, signed in by the login the door names, with nothing of the gateway.
#[tokio::test]
async fn a_claude_code_step_stands_claude_code_on_its_login_and_not_on_the_gateway() {
  let home = tempfile::tempdir().unwrap();
  let ground = ground_on(DatabaseConnection::Disconnected, home.path(), &[]);
  let login_home = home.path().join("login");
  let login = Account {
    workspace: None,
    id: "main".into(),
    name: "main".into(),
    place: 0,
    enabled: true,
    credential: Credential::Directory {
      home: login_home.clone(),
    },
    needs_login_at: None,
    owner_account: None,
    owner_unit: None,
    node: None,
    base_prompt: None,
    node_token_gone: None,
  };
  let composed = compose_stand_in(
    &ground,
    &ground.machine(),
    &ChatRun {
      subagent_model: Some("haiku".to_owned()),
      ..chat_run(home.path())
    },
    &step("claude-code", "claude-sonnet-5"),
    &Door::Claude {
      login: Some(Box::new(login)),
    },
    &[4],
    1,
  )
  .await
  .unwrap();
  let args = &composed.command.args;
  let env = &composed.command.env;
  let launch = CLAUDE_CODE.launch.variables.keys().next().unwrap();

  assert_eq!(args.first().map(String::as_str), Some("claude"));
  assert!(args.windows(2).any(|pair| pair == ["--model", "claude-sonnet-5"]), "{args:?}");
  assert!(args.windows(2).any(|pair| pair == ["--effort", "medium"]), "{args:?}");
  assert!(
    !env.contains_key("ANTHROPIC_BASE_URL") && !env.contains_key("ANTHROPIC_MODEL"),
    "{env:?}"
  );
  assert!(env.contains_key(launch), "{env:?}");
  assert_eq!(env.get("CLAUDE_CODE_SUBAGENT_MODEL").map(String::as_str), Some("haiku"));
  assert_eq!(env.get("CLAUDE_CODE_SUBAGENT_MODEL_FORCE").map(String::as_str), Some("1"));
  assert_eq!(
    env.get("CLAUDE_CONFIG_DIR").map(String::as_str),
    Some(login_home.to_string_lossy().as_ref())
  );
  assert_eq!(env.get("BMO_RUN_MESSAGES").map(String::as_str), Some("4"));
  assert_eq!(composed.account.as_deref(), Some("main"));
  // The session the run names stands nowhere under the login's records, so a new one is opened.
  assert_ne!(composed.session, "claude-session");
}

// A Claude Code model is held to the catalogue the Claude CLI keeps, never to the gateway's members, and a
// catalogue that cannot be read holds nothing against it (docs/provider-order.md, 「Models a provider holds」).
#[tokio::test]
async fn a_claude_code_model_is_held_to_the_claude_catalogue() {
  let home = tempfile::tempdir().unwrap();
  let scratch = Scratch::new().await;
  let ground = ground_on(scratch.db().clone(), home.path(), &[]);
  let machine = ground.machine();

  assert_eq!(held_thinking(&ground, &machine, "claude-code", "claude-sonnet-5").await, Ok(None));

  let catalogue = home.path().join(".claude/cache/model-catalog");

  std::fs::create_dir_all(&catalogue).unwrap();
  std::fs::write(
    catalogue.join("main-cc.json"),
    serde_json::json!({
      "version": 2,
      "fetchedAt": 1_000,
      "staleAt": 3_601_000,
      "catalog": { "surface": "cc", "config": { "id": "cc", "models": [
        { "id": "claude-sonnet-5", "name": "Sonnet 5", "section": "overflow" },
      ] } },
    })
    .to_string(),
  )
  .unwrap();

  assert_eq!(held_thinking(&ground, &machine, "claude-code", "claude-sonnet-5").await, Ok(None));

  let refused = held_thinking(&ground, &machine, "claude-code", "claude-unknown").await;

  assert!(matches!(&refused, Err(said) if said.contains("claude-unknown")), "{refused:?}");
}

fn log() -> RunLog {
  RunLog::new(Target {
    agent: "chat-agent".into(),
    kind: agency_server::run_log::AgentKind::Unnamed,
    run: "chat:-5:1".into(),
    chat_id: Some(-5),
    job_id: None,
  })
}

// A store whose supervisor stands on the road of `provider`, each provider named switched as the test says.
// A job's send that could not answer on a road through agency's gateway while the gateway cannot serve it — its
// connection refused, as while it restarts — ends on the gateway's answer that it cannot serve now, which the job's
// walk reads as its road stopping and holds the job on (docs/own-llm.md, 「When a registered model does not
// answer」); on a road off the gateway, or while the gateway serves, the send's failure stands as its own.
#[tokio::test]
async fn a_job_s_send_its_gateway_cannot_serve_ends_on_an_answer_that_holds_its_road() {
  use agency_server::chat_stand_in::job_send_failed;
  use agency_server::herdr_backend::failure_of;
  use agency_server::queue::routes::JOB_WORK_KEY;
  use agency_server::road::{BlockKind, Road, stopped_answering};
  use agent_session::SendEnd;

  let home = tempfile::tempdir().unwrap();
  let scratch = Scratch::new().await;
  let registered = Road {
    provider: "registered".into(),
    model: "a-registration".into(),
    account: None,
  };
  let off_gateway = Road {
    provider: "claude-code".into(),
    model: "claude-opus-5".into(),
    account: None,
  };
  let why = "Q4 network";
  let ended = |no: NoAnswer| {
    let (reason, engine) = failure_of(no);

    SendEnd::failed("job-7", reason, engine)
  };
  // A gateway nothing listens on, as while it restarts.
  let closed = HeldPort::take().url();
  let down = ground_on(scratch.db().clone(), home.path(), &[("BMO_LLM_GATEWAY_URL", &closed)]);

  let no = job_send_failed(&down, &registered, why.to_owned()).await;

  assert!(
    matches!(&no, NoAnswer::Errored { kind: Some(kind), .. } if kind == "server_error"),
    "{no:?}"
  );
  assert_eq!(
    stopped_answering(&ended(no), JOB_WORK_KEY).as_deref(),
    Some(why),
    "the job's walk reads its road as stopped"
  );
  assert_eq!(BlockKind::of_words(why), Some(BlockKind::Outage), "and blocks it for an outage");

  let no = job_send_failed(&down, &off_gateway, why.to_owned()).await;

  assert!(matches!(&no, NoAnswer::Failed(said) if said == why), "a road off the gateway: {no:?}");

  // A gateway whose model list answers: the send's failure is its own.
  let serving = {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = format!("http://{}", listener.local_addr().unwrap());
    let app = axum::Router::new().route("/v1/models", axum::routing::get(|| async { "{\"data\":[]}" }));

    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    address
  };
  let up = ground_on(scratch.db().clone(), home.path(), &[("BMO_LLM_GATEWAY_URL", &serving)]);
  let no = job_send_failed(&up, &registered, why.to_owned()).await;

  assert!(matches!(&no, NoAnswer::Failed(said) if said == why), "{no:?}");
  assert_eq!(stopped_answering(&ended(no), JOB_WORK_KEY), None, "and ends the job as before");
}

async fn store_on(provider: &str, switches: &[(&str, bool)]) -> Scratch {
  let scratch = Scratch::new().await;
  let entries: Vec<OrderEntry> = switches
    .iter()
    .map(|(name, enabled)| OrderEntry {
      name: (*name).to_owned(),
      enabled: *enabled,
    })
    .collect();
  let models = [
    ("claude-code", "claude-opus-5"),
    ("codex", "gpt-5.6-sol"),
    ("openrouter", "vendor/model"),
  ];
  let model = models.iter().find(|(name, _)| *name == provider).map_or("a-model", |(_, model)| *model);

  supervisor(scratch.db(), "chat-agent", &[("provider", provider.into()), ("model", model.into())]).await;
  set_provider_order(scratch.db(), &entries).await.unwrap();
  scratch
}

// The supervisor's road is Codex, switched off, while Claude Code and every other provider is on: the send fails
// saying why, and no other provider stands in for the road.
#[tokio::test]
async fn a_road_that_cannot_answer_fails_the_send_and_nothing_stands_in() {
  let home = tempfile::tempdir().unwrap();
  let scratch = store_on("codex", &[("claude-code", true), ("codex", false), ("openrouter", true)]).await;
  let ground = ground_on(scratch.db().clone(), home.path(), &[]);
  let sent =
    road_send(&ground, &mut log(), &chat_run(home.path()), "chat-agent", &[], 1, None, None, None).await;

  assert!(
    matches!(&sent, Err(NoAnswer::Failed(said)) if said.contains("codex") || said.contains("Codex")),
    "{sent:?}"
  );
}

#[tokio::test]
async fn a_road_on_claude_code_leaves_the_send_to_claude_s_own_session() {
  let home = tempfile::tempdir().unwrap();
  let scratch = store_on("claude-code", &[("claude-code", true), ("codex", true)]).await;
  // The supervisor's owner's login is the machine's own.
  crate::support::grounds::owned_machine_login(scratch.db(), home.path()).await;
  let ground = ground_on(scratch.db().clone(), home.path(), &[]);
  let sent =
    road_send(&ground, &mut log(), &chat_run(home.path()), "chat-agent", &[], 1, None, None, None).await;

  assert!(matches!(sent, Ok(None)), "{sent:?}");
}

// A send of the receiver's handoff goes out on the road the session last answered on, not the road the row now
// names (docs/sessions.md, 「A restart hands the session over」): the row names Claude Code, whose own session would
// carry the send, but the send named onto Codex goes there.
#[tokio::test]
async fn a_handoff_send_goes_out_on_the_road_it_is_named_onto() {
  let home = tempfile::tempdir().unwrap();
  let scratch = store_on("claude-code", &[("claude-code", true), ("codex", false)]).await;
  let ground = ground_on(scratch.db().clone(), home.path(), &[]);
  let last = agency_server::road::Road {
    provider: "codex".to_owned(),
    model: "gpt-5".to_owned(),
    account: None,
  };
  let sent = road_send(
    &ground,
    &mut log(),
    &chat_run(home.path()),
    "chat-agent",
    &[],
    1,
    None,
    Some(&last),
    None,
  )
  .await;

  assert!(!matches!(sent, Ok(None)), "the send did not stay on Claude Code: {sent:?}");
}

// A send interrupted before it goes out does not go out (docs/cache-fallback.md, 「Automatic walks only on
// providers, in order」).
#[tokio::test]
async fn a_send_stopped_from_outside_does_not_go_out() {
  let home = tempfile::tempdir().unwrap();
  let scratch = store_on("claude-code", &[("claude-code", true)]).await;
  crate::support::grounds::owned_machine_login(scratch.db(), home.path()).await;
  let ground = ground_on(scratch.db().clone(), home.path(), &[]);

  agency_server::queue::settings::set(
    scratch.db(),
    &format!("{}chat:-5:1", agency_server::queue::running::EXECUTION_CANCEL_PREFIX),
    "1",
  )
  .await
  .unwrap();

  let sent =
    road_send(&ground, &mut log(), &chat_run(home.path()), "chat-agent", &[], 1, None, None, None).await;

  assert!(
    matches!(&sent, Err(NoAnswer::Failed(said)) if said.contains("stopped from outside")),
    "{sent:?}"
  );
}

#[test]
fn the_chat_s_own_launch_stands_on_claude_code_in_its_agent_s_home_and_a_named_folder_in_that_folder() {
  let home = tempfile::tempdir().unwrap();
  let ground = ground_on(DatabaseConnection::Disconnected, home.path(), &[]);
  let named = chat_run(home.path());

  // A caller's folder is the caller's.
  assert_eq!(claude_folder(&ground, &named).unwrap(), named.cwd);

  // The chat's own launch names the deploy tree's link, which on Claude Code is the agent's own home instead, a
  // real folder made as it is first needed.
  let own = ChatRun {
    cwd: ground.roots.deploy.to_string_lossy().into_owned(),
    ..named
  };
  let folder = claude_folder(&ground, &own).unwrap();

  assert_eq!(
    std::path::PathBuf::from(&folder),
    ground.roots.data.join("supervisor-homes").join("chat-agent")
  );
  assert!(std::path::Path::new(&folder).is_dir());
}

// A room that keeps a program of its own (docs/supervisors.md, 「A room with a program of its own」): every road
// composes the run standing in the room's own place, never in its supervisor's main one. The place's settings,
// the status line and the hooks each name that place, so what the program writes lands where the door reads it;
// the main place is left untouched, and no other room's send shows in this room's record.
#[tokio::test]
async fn a_rooms_own_program_is_composed_in_its_own_place_on_every_road() {
  let home = tempfile::tempdir().unwrap();
  crate::support::grounds::standalone(&home.path().join("data"));
  let scratch = Scratch::new().await;
  let ground = ground_on(scratch.db().clone(), home.path(), &[]);
  let key = ground.roots.data.join("env/llm-gateway.key");

  std::fs::create_dir_all(key.parent().unwrap()).unwrap();
  std::fs::write(&key, "sk-gateway\n").unwrap();
  std::fs::set_permissions(&key, std::fs::Permissions::from_mode(0o600)).unwrap();

  let run = ChatRun {
    place: "own--5_chat-agent".into(),
    ..chat_run(home.path())
  };
  let own = agency_server::lines::place::Place::of(&ground.roots.data, "own--5_chat-agent");
  let main = agency_server::lines::place::Place::of(&ground.roots.data, "chat-agent");
  let login_home = home.path().join("login");
  let login = Account {
    workspace: None,
    id: "main".into(),
    name: "main".into(),
    place: 0,
    enabled: true,
    credential: Credential::Directory { home: login_home },
    needs_login_at: None,
    owner_account: None,
    owner_unit: None,
    node: None,
    base_prompt: None,
    node_token_gone: None,
  };
  let held = GatewayModel {
    name: "vendor/model".into(),
    label: "Vendor Model".into(),
    home: ground.roots.data.join("claude-roads/openrouter/vendor-model"),
    context_tokens: 131_072,
    answer_tokens: 16_384,
    thinking: true,
    registration: None,
    road: Some("openrouter"),
  };
  let roads = [
    (
      "gateway",
      Door::Gateway {
        held: Box::new(held),
        placement: None,
      },
    ),
    (
      "claude",
      Door::Claude {
        login: Some(Box::new(login)),
      },
    ),
  ];

  for (road, door) in roads {
    let composed = compose_stand_in(
      &ground,
      &ground.machine(),
      &run,
      &step("openrouter", "vendor/model"),
      &door,
      &[],
      1,
    )
    .await
    .unwrap_or_else(|why| panic!("{road} road: {}", why.detail));
    let args = &composed.command.args;
    let at = args
      .iter()
      .position(|arg| arg == "--settings")
      .unwrap_or_else(|| panic!("{road}: {args:?}"));
    let settings = std::fs::read_to_string(&args[at + 1]).unwrap_or_else(|why| panic!("{road}: {why}"));
    let read: serde_json::Value = serde_json::from_str(&settings).unwrap();
    let own_key = own.path.to_string_lossy().into_owned();
    let main_key = main.path.to_string_lossy().into_owned();
    let calls = std::iter::once(read["statusLine"]["command"].as_str().unwrap_or_default().to_owned())
      .chain(
        read["hooks"]
          .as_object()
          .into_iter()
          .flat_map(|events| events.values())
          .flat_map(|events| events.as_array().into_iter().flatten())
          .flat_map(|event| event["hooks"].as_array().into_iter().flatten())
          .map(|hook| hook["command"].as_str().unwrap_or_default().to_owned()),
      )
      .filter(|command| !command.is_empty())
      .collect::<Vec<_>>();

    assert!(!calls.is_empty(), "{road}: the settings name no status line or hook: {settings}");

    for command in &calls {
      // Each word of the call stands quoted, `--place` and its path among them.
      assert!(command.contains(&format!("'--place' '{own_key}'")), "{road}: {command}");
      assert!(!command.contains(&format!("'--place' '{main_key}'")), "{road}: {command}");
    }

    assert!(
      !main.path.join("settings.json").exists(),
      "{road}: the run wrote its supervisor's main place, not the room's own"
    );
  }
}

// A supervisor's step hands its road's own thinking switch to its provider's effort word: a DeepSeek road that turns
// thinking off goes out at DeepSeek's `none` and does not think, and one that names no switch goes out at its effort
// and thinks (docs/provider-order.md, 「Effort and thinking」).
#[tokio::test]
async fn a_step_hands_its_road_s_thinking_switch_to_its_provider_s_effort_word() {
  let home = tempfile::tempdir().unwrap();
  let scratch = Scratch::new().await;

  crate::support::grounds::deepseek_road(home.path());
  supervisor(
    scratch.db(),
    "chat-agent",
    &[
      ("provider", "deepseek".into()),
      ("model", "deepseek-flash".into()),
      ("effort", "high".into()),
      ("thinking", "off".into()),
    ],
  )
  .await;

  let ground = ground_on(scratch.db().clone(), home.path(), &[]);
  let machine = ground.machine();
  let reasoning = Reasoning::default();
  let off =
    agency_server::stand_in::step_of(&ground, &machine, "chat-agent", "deepseek", None, &reasoning, None)
      .await
      .unwrap();

  assert_eq!((off.effort.as_str(), off.thinking), ("none", false));

  scratch
    .run(r#"UPDATE "supervisors" SET "thinking" = NULL WHERE "name" = 'chat-agent'"#, vec![])
    .await;

  let named =
    agency_server::stand_in::step_of(&ground, &machine, "chat-agent", "deepseek", None, &reasoning, None)
      .await
      .unwrap();

  assert_eq!((named.effort.as_str(), named.thinking), ("high", true));
}

// A seat on a registered model hands its road's thinking budget to the step the gateway's run is composed
// from (docs/provider-order.md, 「Effort and thinking」).
#[tokio::test]
async fn a_registered_seat_s_step_carries_its_road_s_thinking_budget() {
  let home = tempfile::tempdir().unwrap();
  let scratch = Scratch::new().await;

  let ground = crate::support::grounds::seeded(scratch.db(), home.path()).await;
  scratch
    .run(
      r#"INSERT INTO "registered_models" ("name", "label", "model", "context_tokens", "answer_tokens",
           "thinking", "walked", "added_at", "keeps_research")
         VALUES ('example-q4', 'Q4', 'example-q4', 32768, 4096, 1, 0, 1, 0)"#,
      vec![],
    )
    .await;
  crate::support::rows::seats(scratch.db(), "voyager", &[("registered", "example-q4")]).await;
  scratch
    .run(r#"UPDATE "role_agents" SET "thinking_budget" = 32000 WHERE "role" = 'voyager'"#, vec![])
    .await;

  let machine = ground.machine();
  let step = agency_server::stand_in::step_of(
    &ground,
    &machine,
    "voyager",
    "registered",
    None,
    &Reasoning::default(),
    None,
  )
  .await
  .unwrap();

  assert_eq!(step.thinking_budget, Some(32_000));
}

// A role's run a supervisor asks on the road that supervisor's research setting chose goes out mapped by the
// setting, its effort with it, though no agent of the role stands on that road's provider, where the same road asked
// by no supervisor finds no entry in the role's order; once a seat stands on that road, a run on it keeps the seat's
// own entry, asked or not (docs/supervisors.md, 「The road its researches take」).
#[tokio::test]
async fn a_run_on_its_askers_research_road_is_mapped_by_that_setting() {
  let home = tempfile::tempdir().unwrap();
  let scratch = Scratch::new().await;

  crate::support::grounds::deepseek_road(home.path());
  let ground = crate::support::grounds::seeded(scratch.db(), home.path()).await;
  crate::support::rows::seats(scratch.db(), "voyager", &[("claude-code", "claude-opus-5")]).await;
  supervisor(
    scratch.db(),
    "a-supervisor",
    &[(
      "research_road",
      r#"{"kind":"chosen","provider":"deepseek","model":"deepseek-flash","effort":"max"}"#.into(),
    )],
  )
  .await;

  let machine = ground.machine();
  let reasoning = Reasoning::default();
  let step = |supervisor: Option<&'static str>| {
    agency_server::stand_in::step_of(
      &ground,
      &machine,
      "voyager",
      "deepseek",
      Some("deepseek-flash"),
      &reasoning,
      supervisor,
    )
  };

  let asked = step(Some("a-supervisor")).await.unwrap();
  assert_eq!((asked.model.as_str(), asked.effort.as_str()), ("deepseek-flash", "max"));

  let unasked = step(None).await.err().unwrap();
  assert!(unasked.contains("holds no entry for deepseek"), "{unasked}");

  crate::support::rows::seats(scratch.db(), "voyager", &[("deepseek", "deepseek-flash")]).await;
  let seated = step(Some("a-supervisor")).await.unwrap();
  let own = step(None).await.unwrap();

  assert_eq!(
    (seated.model.as_str(), seated.effort.as_str()),
    (own.model.as_str(), own.effort.as_str())
  );
  assert_ne!(seated.effort, "max", "a seat on its own road keeps its own entry");
}

// A room's own model on another provider than its supervisor's is stepped from the room's entry, never looked up
// on the supervisor's row, which holds no road on that provider: the send gets as far as that model itself.
#[tokio::test]
async fn a_rooms_model_on_another_provider_is_stepped_from_the_rooms_own_entry() {
  let home = tempfile::tempdir().unwrap();
  let scratch = store_on("claude-code", &[("claude-code", true), ("codex", true)]).await;
  let ground = ground_on(scratch.db().clone(), home.path(), &[]);
  let run = ChatRun {
    place: place_key("chat-agent", "7"),
    ..chat_run(home.path())
  };
  let road = agency_server::road::Road {
    provider: "codex".into(),
    model: "gpt-5.6-sol".into(),
    account: None,
  };

  room_settings(
    scratch.db(),
    "chat-agent",
    7,
    &[("provider", "codex".into()), ("model", "gpt-5.6-sol".into())],
  )
  .await;

  let sent = road_send(&ground, &mut log(), &run, "chat-agent", &[], 1, None, Some(&road), None).await;
  let Err(NoAnswer::Failed(why)) = sent else {
    panic!("the test holds no model on that road")
  };

  assert!(why.contains("gpt-5.6-sol"), "{why}");
}

// A live talk's send is stepped from the talk's own entry, never from the one the supervisor's roads hold.
#[tokio::test]
async fn a_talk_s_send_is_stepped_from_the_talk_s_own_entry() {
  let home = tempfile::tempdir().unwrap();
  let scratch = store_on("codex", &[("codex", true)]).await;
  let ground = ground_on(scratch.db().clone(), home.path(), &[]);
  let road = agency_server::road::Road {
    provider: "codex".into(),
    model: "gpt-5.6-sol".into(),
    account: None,
  };
  let talk = agency_server::order::Entry {
    provider: "codex".into(),
    account: None,
    model: "talk-model".into(),
    effort: Some("low".into()),
    thinking: Some("off".into()),
    thinking_budget: None,
    answer_tokens: None,
    advisor: None,
    subagent_model: None,
  };

  let sent = road_send(
    &ground,
    &mut log(),
    &chat_run(home.path()),
    "chat-agent",
    &[],
    1,
    None,
    Some(&road),
    Some(&talk),
  )
  .await;
  let Err(NoAnswer::Failed(why)) = sent else {
    panic!("the test holds no model on that road")
  };

  assert!(why.contains("talk-model"), "{why}");
}

// A session the road's records still hold is resumed on the words of the send; one they lost opens afresh, on the
// words that carry it where the run names them.
#[tokio::test]
async fn a_composed_step_resumes_a_kept_session_and_carries_a_lost_one_on_both_claude_doors() {
  let home = tempfile::tempdir().unwrap();
  crate::support::grounds::standalone(&home.path().join("data"));
  let scratch = Scratch::new().await;
  let ground = ground_on(scratch.db().clone(), home.path(), &[]);
  let key = ground.roots.data.join("env/llm-gateway.key");
  let gateway_home = ground.roots.data.join("claude-roads/openrouter/vendor-model");

  std::fs::create_dir_all(key.parent().unwrap()).unwrap();
  std::fs::write(&key, "sk-gateway\n").unwrap();
  std::fs::set_permissions(&key, std::fs::Permissions::from_mode(0o600)).unwrap();

  let run = ChatRun {
    resume_else: Some("what was carried".to_owned()),
    ..chat_run(home.path())
  };
  let cwd = claude_folder(&ground, &run).unwrap();
  let gateway = || Door::Gateway {
    held: Box::new(GatewayModel {
      name: "vendor/model".into(),
      label: "Vendor Model".into(),
      home: gateway_home.clone(),
      context_tokens: 131_072,
      answer_tokens: 16_384,
      thinking: true,
      registration: None,
      road: Some("openrouter"),
    }),
    placement: Some("node-a".to_owned()),
  };

  for (door, records) in [
    (gateway(), gateway_home.clone()),
    (
      Door::Claude { login: None },
      ClaudeCode::machine_config_dir(&ground.machine()),
    ),
  ] {
    let composed = async || {
      compose_stand_in(&ground, &ground.machine(), &run, &step("openrouter", "vendor/model"), &door, &[], 1)
        .await
        .unwrap()
    };

    let lost = composed().await;

    assert_ne!(lost.session, "claude-session");
    assert_eq!(lost.prompt, "what was carried");
    assert!(!lost.command.args.iter().any(|arg| arg == "--resume"), "{:?}", lost.command.args);

    let record = ClaudeCode::records_under(&records, std::path::Path::new(&cwd), "claude-session").remove(0);

    std::fs::create_dir_all(record.parent().unwrap()).unwrap();
    std::fs::write(&record, "{}\n").unwrap();

    let kept = composed().await;

    assert_eq!((kept.session.as_str(), kept.prompt.as_str()), ("claude-session", "what is new"));
    assert!(
      kept.command.args.windows(2).any(|pair| pair == ["--resume", "claude-session"]),
      "{:?}",
      kept.command.args
    );
  }
}
