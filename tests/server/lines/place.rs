use std::collections::BTreeMap;
use std::os::unix::process::CommandExt as _;
use std::path::{Path, PathBuf};
use std::process::Stdio;

use agency_server::lines::place::*;
use agency_server::watches::links::mark_place_on;
use agent_host::identity::ProcessIdentity;
use agent_host::place::{ResidentCommand, SCOPE_VARIABLE};
use agent_host::scope::PaneScope;
use harness_providers::Machine;
use serde_json::{Map, Value, json};

#[test]
fn a_program_whose_settings_came_to_call_other_hooks_is_another_program() {
  let dir = tempfile::tempdir().unwrap();
  let settings = dir.path().join("settings.json");
  let command = ResidentCommand {
    args: vec!["claude".into(), "--settings".into(), settings.to_string_lossy().into_owned()],
    cwd: dir.path().to_path_buf(),
    env: BTreeMap::new(),
    login_file: None,
  };

  std::fs::write(&settings, r#"{"statusLine":{"command":"old"}}"#).unwrap();

  let before = command_digest(&command);

  assert_eq!(command_digest(&command), before);
  std::fs::write(&settings, r#"{"statusLine":{"command":"new"}}"#).unwrap();
  assert_ne!(command_digest(&command), before);
}

#[test]
fn a_guard_the_place_s_verb_stands_is_the_program_s_and_another_hook_is_not() {
  let dir = tempfile::tempdir().unwrap();
  let settings = dir.path().join("settings.json");
  let command = ResidentCommand {
    args: vec!["claude".into(), "--settings".into(), settings.to_string_lossy().into_owned()],
    cwd: dir.path().to_path_buf(),
    env: BTreeMap::new(),
    login_file: None,
  };
  let hook = |command: &str| {
    json!({ "statusLine": { "command": "s" }, "hooks": { "PreToolUse": [{ "matcher": "Bash", "hooks": [{ "command": command }] }] } })
      .to_string()
  };

  std::fs::write(&settings, r#"{"statusLine":{"command":"s"}}"#).unwrap();

  let bare = command_digest(&command);

  std::fs::write(&settings, hook("bmo job guard")).unwrap();
  assert_eq!(command_digest(&command), bare);
  std::fs::write(&settings, hook(&format!("bin/bmo-agency {STATUS_VERB} shell --place p"))).unwrap();
  assert_ne!(command_digest(&command), bare);
}

#[test]
fn a_program_whose_settings_came_to_set_another_env_is_another_program() {
  let dir = tempfile::tempdir().unwrap();
  let settings = dir.path().join("settings.json");
  let command = ResidentCommand {
    args: vec!["claude".into(), "--settings".into(), settings.to_string_lossy().into_owned()],
    cwd: dir.path().to_path_buf(),
    env: BTreeMap::new(),
    login_file: None,
  };
  let digest = |limit: &str| {
    let text = json!({ "statusLine": { "command": "s" }, "env": { "LIMIT": limit } }).to_string();

    std::fs::write(&settings, text).unwrap();
    command_digest(&command)
  };

  assert_ne!(digest("4"), digest("5"));
}

// A standing supervisor's program is started again as its line comes to hold an unrecorded turn, which only the
// env its settings set tells the digest.
#[test]
fn a_line_that_comes_to_hold_an_unrecorded_turn_is_another_program() {
  let dir = tempfile::tempdir().unwrap();
  let command = ResidentCommand {
    args: vec![
      "claude".into(),
      "--settings".into(),
      dir.path().join("settings.json").to_string_lossy().into_owned(),
    ],
    cwd: dir.path().to_path_buf(),
    env: BTreeMap::new(),
    login_file: None,
  };
  let digest = |unrecorded_work: bool| {
    let holds = Holds {
      unrecorded_work,
      ..agency_server::lines::pieces::holds()
    };

    write_place_settings(dir.path(), Map::new(), Path::new("/deploy"), holds).unwrap();
    command_digest(&command)
  };

  assert!(agency_server::lines::pieces::holds().unrecorded_work);
  assert_ne!(digest(false), digest(true));
}

#[test]
fn a_program_whose_settings_came_to_deny_what_it_asked_about_is_another_program() {
  let dir = tempfile::tempdir().unwrap();
  let settings = dir.path().join("settings.json");
  let command = ResidentCommand {
    args: vec!["claude".into(), "--settings".into(), settings.to_string_lossy().into_owned()],
    cwd: dir.path().to_path_buf(),
    env: BTreeMap::new(),
    login_file: None,
  };
  let digest = |permissions: Value| {
    let text = json!({ "statusLine": { "command": "s" }, "permissions": permissions }).to_string();

    std::fs::write(&settings, text).unwrap();
    command_digest(&command)
  };

  assert_ne!(digest(json!({})), digest(json!({ "denyInsteadOfPrompting": true })));
}

#[test]
fn a_command_opening_its_session_is_compared_by_the_form_that_resumes_it() {
  let machine = Machine::with_env([("HOME".to_owned(), "/fixture/home".to_owned())], "/data");
  let place = Path::new("/data/agent-places/worker");
  let env = BTreeMap::from([
    ("BMO_RUN_NAME".to_owned(), "bmo-job-41".to_owned()),
    ("BMO_RUN_ROOM".to_owned(), "5".to_owned()),
    ("PATH".to_owned(), "/bin".to_owned()),
  ]);
  let opening = ["claude".to_owned(), "--session-id".to_owned(), "s1".to_owned()];
  let program = resident_of(&machine, place, "/w", &opening, &env, "s1");
  let resumed = resident_of(
    &machine,
    place,
    "/w",
    &["claude".to_owned(), "--resume".to_owned(), "s1".to_owned()],
    &env,
    "s1",
  );

  assert_eq!(program.identity, resumed.identity);
  assert_eq!(program.restart.as_ref().unwrap().args, ["claude", "--resume", "s1"]);
  assert_eq!(
    program.command.env.get(PLACE_VARIABLE).map(String::as_str),
    Some("/data/agent-places/worker")
  );
  assert!(!program.command.env.contains_key("BMO_RUN_NAME"));
  assert!(!program.command.env.contains_key("BMO_RUN_ROOM"));
  assert_eq!(program.opened, Some(Some(PathBuf::from("/fixture/home/.claude/projects/-w/s1.jsonl"))));
  assert_eq!(resumed.opened, Some(None));
}

// A live talk's program on this machine starts in a scope of its own, started again in it too.
#[test]
fn a_live_talk_s_program_on_this_machine_alone_is_handed_a_scope_of_its_own() {
  let machine = Machine::with_env([("HOME".to_owned(), "/fixture/home".to_owned())], "/data");
  let dir = tempfile::tempdir().unwrap();
  let opening = ["claude".to_owned(), "--session-id".to_owned(), "s1".to_owned()];
  let handed = |name: &str, node: Option<&str>| {
    let place = dir.path().join(name);

    mark_place_on(&place, node, "/w").unwrap();

    let program = resident_of(&machine, &place, "/w", &opening, &BTreeMap::new(), "s1");
    let scope = |command: &ResidentCommand| command.env.get(SCOPE_VARIABLE).cloned();

    assert_eq!(scope(&program.command), scope(program.restart.as_ref().unwrap()), "{name}");
    scope(&program.command).and_then(|written| PaneScope::read(&written))
  };

  assert_eq!(handed("live--100_agent", None).unwrap().prefix, "bmo-talk-");
  assert_eq!(handed("live--101_agent", Some("a-node")), None);
  assert_eq!(handed("own--100_agent", None), None);
  assert_eq!(handed("agent", None), None);
  assert_eq!(handed("worker", None), None);
}

/// a standing program whose road took an advisor is another program, started again on the session it stood on
/// (docs/provider-order.md, 「The advisor」)
#[test]
fn a_standing_program_that_took_an_advisor_is_another_program_on_the_same_session() {
  let machine = Machine::with_env([("HOME".to_owned(), "/fixture/home".to_owned())], "/data");
  let place = Path::new("/data/agent-places/chat-agent");
  let env = BTreeMap::from([("PATH".to_owned(), "/bin".to_owned())]);
  let words = |advisor: Option<&str>| {
    let mut args: Vec<String> = ["claude", "--model", "claude-sonnet-5", "--effort", "medium"]
      .map(str::to_owned)
      .to_vec();

    if let Some(advisor) = advisor {
      args.extend(["--advisor".to_owned(), advisor.to_owned()]);
    }

    args.extend(["--resume".to_owned(), "s1".to_owned()]);
    args
  };
  let plain = resident_of(&machine, place, "/w", &words(None), &env, "s1");
  let advised = resident_of(&machine, place, "/w", &words(Some("opus")), &env, "s1");

  assert_ne!(plain.identity, advised.identity);
  assert!(advised.resumes("s1"));
  assert_eq!(
    advised.restart.as_ref().unwrap().args,
    [
      "claude",
      "--model",
      "claude-sonnet-5",
      "--effort",
      "medium",
      "--advisor",
      "opus",
      "--resume",
      "s1"
    ]
  );
}

#[test]
fn a_places_settings_keep_the_lines_own_hooks_and_add_the_status_line_and_the_four_hooks() {
  let dir = tempfile::tempdir().unwrap();
  let base = dir.path().join("settings.json");

  std::fs::write(
    &base,
    r#"{"env":{"A":"1"},"hooks":{"Stop":[{"hooks":[{"type":"command","command":"own"}]}]}}"#,
  )
  .unwrap();

  let place = dir.path().join("place");
  let path = write_place_settings(
    &place,
    read_settings(&base),
    Path::new("/deploy"),
    Holds {
      tasks: true,
      text_tool_call: true,
      wording: false,
      unrecorded_work: false,
      compose_typed: false,
      chat_line: false,
      shell_guard: false,
      job_guard: false,
      carry_background: false,
      max_subagents: 0,
    },
  )
  .unwrap();
  let settings: Value = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
  let stop = settings["hooks"]["Stop"].as_array().unwrap();

  assert_eq!(settings["env"]["A"], "1");
  assert_eq!(stop[0]["hooks"][0]["command"], "own");
  assert_eq!(
    stop[1]["hooks"][0]["command"],
    format!(
      "'/deploy/bin/bmo-agency' 'agent-status' 'stop' '--place' '{}' '--hold-tasks' \
       '--hold-text-tool-call'",
      place.display()
    )
  );
  assert!(settings["statusLine"]["command"].as_str().unwrap().contains("'status'"));
  assert_eq!(settings["hooks"]["SessionStart"].as_array().unwrap().len(), 1);
  assert_eq!(
    settings["hooks"]["StopFailure"][0]["hooks"][0]["command"],
    format!("'/deploy/bin/bmo-agency' 'agent-status' 'failure' '--place' '{}'", place.display())
  );
  assert_eq!(
    settings["hooks"]["PreToolUse"][0]["hooks"][0]["command"],
    format!("'/deploy/bin/bmo-agency' 'agent-status' 'shell' '--place' '{}'", place.display()),
    "every place reads a shell call first to close its standard input, refusing nothing"
  );

  assert_eq!(
    settings["hooks"]["SessionEnd"][0]["hooks"][0]["command"],
    format!("'/deploy/bin/bmo-agency' 'agent-status' 'end' '--place' '{}'", place.display())
  );

  for event in ["PostToolUse", "PostToolUseFailure"] {
    assert_eq!(settings["hooks"][event][0]["matcher"], "*", "{event}");
    assert_eq!(
      settings["hooks"][event][0]["hooks"][0]["command"],
      format!("'/deploy/bin/bmo-agency' 'agent-status' 'recall' '--place' '{}'", place.display()),
      "{event}"
    );
  }
}

// The plugins Claude Code builds in reach no program a place stands, a supervisor's or a run's, and a plugin the
// line's own settings name stands as they name it (docs/launch-lines.md, 「The CLI's own skills and plugins are
// switched off on every line」).
#[test]
fn a_places_settings_name_every_built_in_plugin_off() {
  let dir = tempfile::tempdir().unwrap();
  let place = dir.path().join("place");
  let mut given = Map::new();

  given.insert("enabledPlugins".into(), json!({ "cc-plugin-tips@builtin": true, "own@market": true }));

  let path = write_place_settings(&place, given, Path::new("/deploy"), Holds::of_line("chat")).unwrap();
  let settings: Value = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
  let plugins = settings["enabledPlugins"].as_object().unwrap();
  let named = &policy::providers::claude_code::CLAUDE_CODE.launch.builtin_plugins;

  assert!(!named.is_empty());
  for plugin in named.iter().filter(|plugin| *plugin != "cc-plugin-tips") {
    assert_eq!(plugins[&format!("{plugin}@builtin")], json!(false), "{plugin}");
  }
  assert_eq!(plugins["cc-plugin-tips@builtin"], json!(true), "the line's own word stands");
  assert_eq!(plugins["own@market"], json!(true));
  assert_eq!(builtin_plugins_off().len(), named.len());
}

// A job's program is held to its subagent depth and count by its settings' env, beside the env they were given;
// no other program is.
#[test]
fn a_job_s_place_alone_limits_its_subagents() {
  let dir = tempfile::tempdir().unwrap();
  let env = |line: &str| {
    let mut given = Map::new();

    given.insert("env".into(), json!({ "A": "1", "CLAUDE_CODE_MAX_CONCURRENT_SUBAGENTS": "40" }));

    let path =
      write_place_settings(&dir.path().join(line), given, Path::new("/deploy"), Holds::of_line(line))
        .unwrap();
    let settings: Value = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();

    settings["env"].clone()
  };

  assert_eq!(
    env("worker"),
    json!({
      "A": "1",
      "CLAUDE_CODE_MAX_SUBAGENT_SPAWN_DEPTH": "1",
      "CLAUDE_CODE_MAX_CONCURRENT_SUBAGENTS": "3",
    })
  );
  assert_eq!(
    env("chat"),
    json!({ "A": "1", "CLAUDE_CODE_MAX_CONCURRENT_SUBAGENTS": "40", "CLAUDE_CODE_STOP_HOOK_BLOCK_CAP": "0" })
  );

  let holds = Holds {
    max_subagents: 2,
    ..Holds::of_line("worker")
  };
  let path =
    write_place_settings(&dir.path().join("set"), Map::new(), Path::new("/deploy"), holds).unwrap();
  let settings: Value = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();

  assert_eq!(settings["env"]["CLAUDE_CODE_MAX_CONCURRENT_SUBAGENTS"], "2", "the cap given");
}

// The worker line's programs are jobs', so their place's shell hook is started as the job guard, and takes
// the file tools that write beside the shell.
#[test]
fn a_worker_s_place_guards_its_shell_as_a_job_s() {
  let dir = tempfile::tempdir().unwrap();
  let place = dir.path().join("place");
  let path =
    write_place_settings(&place, Map::new(), Path::new("/deploy"), Holds::of_line("worker")).unwrap();
  let settings: Value = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();

  assert_eq!(
    settings["hooks"]["PreToolUse"][0]["hooks"][0]["command"],
    format!(
      "'/deploy/bin/bmo-agency' 'agent-status' 'shell' '--place' '{}' '--guard-job'",
      place.display()
    )
  );
  assert_eq!(settings["hooks"]["PreToolUse"][0]["matcher"], "Bash|Edit|Write|MultiEdit|NotebookEdit");
  assert_eq!(
    settings["permissions"]["denyInsteadOfPrompting"],
    Value::Null,
    "a job's questions are answered"
  );
  assert!(!Holds::of_line("chat").job_guard, "a supervisor's line is no job's");
}

#[test]
fn a_supervisor_s_place_guards_its_shell_and_carries_its_background_on_its_stop_and_submit() {
  let dir = tempfile::tempdir().unwrap();
  let place = dir.path().join("place");
  let given = json!({ "permissions": { "deny": ["WebFetch"] } });
  let path = write_place_settings(
    &place,
    given.as_object().unwrap().clone(),
    Path::new("/deploy"),
    Holds {
      shell_guard: true,
      ..Holds::of_line("chat")
    },
  )
  .unwrap();
  let settings: Value = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
  let guard = &settings["hooks"]["PreToolUse"][0];
  let hook = |kind: &str, flags: &str| {
    format!(
      "'/deploy/bin/bmo-agency' 'agent-status' '{kind}' '--place' '{}'{flags}",
      place.display()
    )
  };

  assert_eq!(settings["permissions"], json!({ "deny": ["WebFetch"], "denyInsteadOfPrompting": true }));
  // The file tools' writes go to the same hook, which keeps a supervisor out of code checkouts.
  assert_eq!(guard["matcher"], "Bash|Edit|Write|MultiEdit|NotebookEdit");
  assert_eq!(guard["hooks"][0]["command"], hook("shell", " '--refuse-claude'"));
  assert_eq!(
    settings["hooks"]["Stop"][0]["hooks"][0]["command"],
    hook("stop", " '--hold-unrecorded' '--carry-background'")
  );
  assert_eq!(
    settings["hooks"]["UserPromptSubmit"][0]["hooks"][0]["command"],
    hook("submit", " '--carry-background' '--compose-typed'")
  );
  assert_eq!(
    settings["hooks"]["SessionStart"][0]["hooks"][0]["command"],
    hook("start", " '--chat-line'")
  );
  assert!(carries_background(&place));
  assert!(!carries_background(dir.path()), "a place with no settings carries nothing");
}

// A live talk's hooks are told not to wait for their reads; no other place's are.
#[test]
fn a_live_talk_s_place_alone_marks_the_hooks_that_read() {
  let dir = tempfile::tempdir().unwrap();
  let marked = |name: &str| {
    let path = write_place_settings(
      &dir.path().join(name),
      Map::new(),
      Path::new("/deploy"),
      Holds::of_line("chat"),
    )
    .unwrap();
    let settings: Value = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();

    ["UserPromptSubmit", "PreToolUse", "PostToolUse", "PostToolUseFailure", "Stop"].map(|event| {
      settings["hooks"][event]
        .as_array()
        .unwrap()
        .iter()
        .any(|entry| entry["hooks"][0]["command"].as_str().unwrap().contains("'--live-talk'"))
    })
  };

  // A live talk's hook around a call reads every call, to time it; another place's reads the MCP tools alone.
  let tool_calls = |name: &str| {
    let settings: Value =
      serde_json::from_str(&std::fs::read_to_string(dir.path().join(name).join("settings.json")).unwrap())
        .unwrap();

    settings["hooks"]["PreToolUse"]
      .as_array()
      .unwrap()
      .iter()
      .find(|entry| entry["hooks"][0]["command"].as_str().unwrap().contains("'tool'"))
      .map(|entry| entry["matcher"].clone())
      .unwrap()
  };

  assert_eq!(marked("live--100_agent"), [true, true, true, true, false]);
  assert_eq!(tool_calls("live--100_agent"), "*");
  assert_eq!(marked("own--100_agent"), [false; 5]);
  assert_eq!(marked("agent"), [false; 5]);
  assert_eq!(tool_calls("agent"), "mcp__.*");
}

// A pieces-shaped supervisor's send goes out on the chat line too, so its background work's end is carried to its
// room as a window-shaped one's is, while a typed line stays as typed.
#[test]
fn a_pieces_supervisor_s_place_carries_its_background_and_composes_no_typed_line() {
  let dir = tempfile::tempdir().unwrap();
  let place = dir.path().join("place");
  let path =
    write_place_settings(&place, Map::new(), Path::new("/deploy"), agency_server::lines::pieces::holds())
      .unwrap();
  let settings: Value = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
  let hook = |kind: &str, flags: &str| {
    format!(
      "'/deploy/bin/bmo-agency' 'agent-status' '{kind}' '--place' '{}'{flags}",
      place.display()
    )
  };

  assert_eq!(
    settings["hooks"]["Stop"][0]["hooks"][0]["command"],
    hook("stop", " '--hold-unrecorded' '--carry-background'")
  );
  assert_eq!(
    settings["hooks"]["UserPromptSubmit"][0]["hooks"][0]["command"],
    hook("submit", " '--carry-background'")
  );
  assert_eq!(
    settings["hooks"]["PreToolUse"][0]["hooks"][0]["command"],
    hook("shell", " '--refuse-claude'")
  );
  assert_eq!(settings["permissions"]["denyInsteadOfPrompting"], true);
  assert!(carries_background(&place));
}

#[test]
fn a_command_that_opts_in_carries_each_bmo_variable_under_a_name_no_scrub_drops() {
  let mut env = BTreeMap::from([
    (CARRY_VARIABLE.to_owned(), "1".to_owned()),
    ("BMO_MCP_TOKEN".to_owned(), "the token".to_owned()),
    ("PATH".to_owned(), "/bin".to_owned()),
    (format!("{CARRIER_PREFIX}00"), "left from before".to_owned()),
  ]);

  carry(&mut env);

  assert_eq!(carrier_of("BMO_MCP_TOKEN"), "BMO_CARRIED_424D4F5F4D43505F544F4B454E");
  assert_eq!(env.get(&carrier_of("BMO_MCP_TOKEN")).map(String::as_str), Some("the token"));
  assert!(!env.contains_key(&format!("{CARRIER_PREFIX}00")), "an old copy is dropped");
  assert!(!env.contains_key(&carrier_of("PATH")) && !env.contains_key(&carrier_of(CARRY_VARIABLE)));

  for word in ["KEY", "PASSWORD", "SECRET", "TOKEN"] {
    assert!(
      env
        .keys()
        .filter(|name| name.starts_with(CARRIER_PREFIX))
        .all(|name| !name.contains(word)),
      "{env:?}"
    );
  }

  let mut plain = BTreeMap::from([("BMO_MCP_TOKEN".to_owned(), "the token".to_owned())]);

  carry(&mut plain);
  assert_eq!(plain.len(), 1, "a command that does not opt in carries nothing");
}

#[test]
fn the_shell_start_up_file_puts_a_carried_variable_back_where_the_shell_lacks_it() {
  let data = tempfile::tempdir().unwrap();
  let script = carry_script(data.path()).unwrap();
  let shell = std::process::Command::new("bash")
    .args(["-c", r#"printf '%s|%s' "$BMO_MCP_TOKEN" "$BMO_DATA_DIR""#])
    .env_clear()
    .env("PATH", "/usr/bin:/bin")
    .env("BASH_ENV", &script)
    .env(carrier_of("BMO_MCP_TOKEN"), "a token with spaces")
    .env(carrier_of("BMO_DATA_DIR"), "the copy")
    .env("BMO_DATA_DIR", "the shell's own")
    .stdin(std::process::Stdio::null())
    .output()
    .unwrap();

  assert_eq!(String::from_utf8_lossy(&shell.stdout), "a token with spaces|the shell's own");
  assert_eq!(carry_script(data.path()).unwrap(), script, "the same file is written once");
}

#[tokio::test]
async fn a_program_written_into_its_place_carries_the_token_it_was_handed() {
  let data = tempfile::tempdir().unwrap();
  let place = Place::of(data.path(), "agent-a");
  let env = BTreeMap::from([
    (CARRY_VARIABLE.to_owned(), "1".to_owned()),
    ("BMO_MCP_TOKEN".to_owned(), "issued".to_owned()),
  ]);
  let command = ResidentCommand {
    args: vec!["term-client".into()],
    cwd: data.path().to_path_buf(),
    env,
    login_file: None,
  };
  let program = Program {
    identity: command_digest(&command),
    command,
    restart: None,
    opened: None,
  };

  place.replace(&program).await.unwrap();

  let written = place.program().unwrap();

  assert_eq!(written.identity, program.identity, "the copies are no part of the program's identity");
  assert_eq!(
    written.command.env.get(&carrier_of("BMO_MCP_TOKEN")).map(String::as_str),
    Some("issued")
  );
}

// "a program file names the files its commands need, which the agent host waits for before it starts it"
#[tokio::test]
async fn a_program_written_into_its_place_names_the_files_its_commands_need() {
  let data = tempfile::tempdir().unwrap();
  let place = Place::of(data.path(), "agent-b");
  let config = data.path().join("chat.agent-b.mcp.json");
  let prompt = data.path().join("prompt.md");
  let gone = data.path().join("gone.json");

  std::fs::write(&config, "{}").unwrap();
  std::fs::write(&prompt, "you are").unwrap();

  let command = |more: &[&Path]| ResidentCommand {
    args: ["claude", "--mcp-config", &config.to_string_lossy(), "--add-dir"]
      .into_iter()
      .map(str::to_owned)
      .chain([data.path().to_string_lossy().into_owned(), "relative.json".to_owned()])
      .chain(more.iter().map(|path| path.to_string_lossy().into_owned()))
      .collect(),
    cwd: data.path().to_path_buf(),
    env: BTreeMap::new(),
    login_file: None,
  };
  let program = Program {
    identity: "one".to_owned(),
    command: command(&[&gone]),
    restart: Some(command(&[&prompt])),
    opened: None,
  };

  // A folder, a relative word and a path to nothing are needed by nobody; each file of either command once.
  assert_eq!(needed_files(&program), vec![config.clone(), prompt.clone()]);

  place.replace(&program).await.unwrap();

  let written: Value =
    serde_json::from_str(&std::fs::read_to_string(place.path.join("program.json")).unwrap()).unwrap();

  assert_eq!(written["needs"], json!([config, prompt]));
  assert_eq!(
    place.program().unwrap(),
    program,
    "the files it needs are read back as the same program"
  );
}

// "a place standing on a node has its status line and hooks answered at home, through the node's link"
#[test]
fn a_place_standing_on_a_node_has_its_status_line_and_hooks_answered_at_home() {
  let dir = tempfile::tempdir().unwrap();
  let place = dir.path().join("place");

  agency_server::watches::links::mark_place_on(&place, Some("pc"), "/home/tester/folder").unwrap();

  let path =
    write_place_settings(&place, serde_json::Map::new(), Path::new("/deploy"), Holds::default()).unwrap();
  let settings: Value = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();

  assert_eq!(
    settings["statusLine"]["command"],
    format!("'node-link' 'home' 'bin/bmo' 'agent-status' 'status' '--place' '{}'", place.display())
  );
  assert_eq!(
    settings["hooks"]["SessionStart"][0]["hooks"][0]["command"],
    format!("'node-link' 'home' 'bin/bmo' 'agent-status' 'start' '--place' '{}'", place.display())
  );
}

/// only the program a send stood in its own folder is taken as what an unanswered send left, never a room's
/// nor one standing before the send
#[test]
fn a_send_stood_only_the_new_program_in_its_own_folder() {
  let machine = Machine::with_env([("HOME".to_owned(), "/fixture/home".to_owned())], "/data");
  let program = |folder: &str, session: &str| {
    let opening = ["claude".to_owned(), "--session-id".to_owned(), session.to_owned()];
    let place = Path::new("/data/agent-places/agent-a");

    resident_of(&machine, place, folder, &opening, &BTreeMap::new(), session)
  };
  let room = program("/room", "room-session");
  let sleep = program("/sleep", "sleep-session");
  let stood = |before: &Program, now: &Program| stood_by(Some(before), Some(now), "/sleep");

  assert_eq!(stood(&room, &sleep), Some("sleep-session".to_owned()));
  assert_eq!(stood(&sleep, &room), None);
  assert_eq!(stood(&sleep, &sleep), None);
}

/// a standing program on an account's isolation node starts with its folder trusted in the login that node's program
/// reads: the login's file is named in its command, for the node's own host to ready as the node's user
/// (docs/agent-control.md, 「A first interactive run stops at the trust-this-folder check」)
#[test]
fn a_standing_program_names_the_login_its_environment_points_at_for_its_host_to_ready() {
  let machine = Machine::with_env([("HOME".to_owned(), "/fixture/home".to_owned())], "/data");
  let place = Path::new("/data/agent-places/chat-agent");
  let opening = ["claude".to_owned(), "--session-id".to_owned(), "s1".to_owned()];
  let node = BTreeMap::from([("CLAUDE_CONFIG_DIR".to_owned(), "/fixture/isolated-home".to_owned())]);
  let own = BTreeMap::from([("PATH".to_owned(), "/bin".to_owned())]);
  let on_node = resident_of(&machine, place, "/w", &opening, &node, "s1");
  let login = Some(PathBuf::from("/fixture/isolated-home/.claude.json"));

  assert_eq!(on_node.command.login_file, login);
  assert_eq!(on_node.restart.unwrap().login_file, login);
  assert_eq!(resident_of(&machine, place, "/w", &opening, &own, "s1").command.login_file, None);
}

/// a program standing since before its record named the login its host readies is written with that login, its
/// token kept and the program left standing, so a start of it after that readies the login where the program runs
#[tokio::test]
async fn the_same_program_naming_a_login_to_ready_is_written_with_it_and_keeps_its_token() {
  let data = tempfile::tempdir().unwrap();
  let place = Place::of(data.path(), "agent-a");
  let command = |token: Option<&str>, login: Option<&str>| ResidentCommand {
    args: vec!["term-client".into()],
    cwd: data.path().to_path_buf(),
    env: token.map(|token| ("BMO_MCP_TOKEN".to_owned(), token.to_owned())).into_iter().collect(),
    login_file: login.map(PathBuf::from),
  };
  let program = |token: Option<&str>, login: Option<&str>| Program {
    identity: command_digest(&command(None, None)),
    command: command(token, login),
    restart: Some(command(token, login)),
    opened: None,
  };

  place.replace(&program(Some("issued"), None)).await.unwrap();

  let (_, restarted) = place.replace(&program(None, Some("/fixture/home/.claude.json"))).await.unwrap();
  let written = place.program().unwrap();
  let login = Some(PathBuf::from("/fixture/home/.claude.json"));

  assert!(!restarted);
  assert_eq!(written.command.login_file, login);
  assert_eq!(written.restart.unwrap().login_file, login);
  assert_eq!(written.command.env.get("BMO_MCP_TOKEN").map(String::as_str), Some("issued"));
}

/// the variable naming a program's account is no part of the program's identity, and the same program named
/// another account is written with it and left standing
#[tokio::test]
async fn a_program_s_account_is_written_with_it_and_is_no_part_of_its_identity() {
  let data = tempfile::tempdir().unwrap();
  let place = Place::of(data.path(), "agent-a");
  let command = |account: Option<&str>| ResidentCommand {
    args: vec!["term-client".into()],
    cwd: data.path().to_path_buf(),
    env: account.map(|id| ("BMO_CLAUDE_ACCOUNT".to_owned(), id.to_owned())).into_iter().collect(),
    login_file: None,
  };
  let program = |account: Option<&str>| Program {
    identity: command_digest(&command(account)),
    command: command(account),
    restart: Some(command(account)),
    opened: None,
  };

  assert_eq!(command_digest(&command(None)), command_digest(&command(Some("first"))));

  place.replace(&program(Some("first"))).await.unwrap();

  for account in [Some("second"), None] {
    let (_, restarted) = place.replace(&program(account)).await.unwrap();
    let written = place.program().unwrap();

    assert!(!restarted);
    assert_eq!(written.command.env, command(account).env);
    assert_eq!(written.restart.unwrap().env, command(account).env);
  }
}

// A process stood as a place's program that ignores the ask to end, collected once it has ended.
fn deaf_program(place: &Place, identity: &str) -> ProcessIdentity {
  let mut process = std::process::Command::new("sleep");

  process.arg("600").stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());

  // SAFETY: signal is async-signal-safe and sets only the child's own disposition.
  unsafe {
    process.pre_exec(|| {
      libc::signal(libc::SIGTERM, libc::SIG_IGN);
      Ok(())
    });
  }

  let mut process = process.spawn().unwrap();
  let stood = ProcessIdentity::of(process.id() as i32).unwrap();

  std::thread::spawn(move || process.wait());
  std::fs::write(
    place.path.join("running.json"),
    json!({ "identity": identity, "pid": stood.pid, "birth": stood.birth, "loop": stood, "starts": 1,
            "startedAt": 1, "paneId": "p1", "recent": [] })
    .to_string(),
  )
  .unwrap();

  stood
}

#[tokio::test]
async fn a_program_that_outlived_its_replacement_is_ended_and_the_written_one_stays() {
  let data = tempfile::tempdir().unwrap();
  let place = Place::of(data.path(), "agent-a");
  let command = ResidentCommand {
    args: vec!["term-client".into()],
    cwd: data.path().to_path_buf(),
    env: BTreeMap::new(),
    login_file: None,
  };
  let program = Program {
    identity: command_digest(&command),
    command,
    restart: None,
    opened: None,
  };

  place.replace(&program).await.unwrap();

  let outlived = deaf_program(&place, "an-earlier-program");
  let (_, restarted) = place.replace(&program).await.unwrap();

  assert!(restarted);
  assert!(!outlived.alive());

  let standing = deaf_program(&place, &program.identity);
  let (_, restarted) = place.replace(&program).await.unwrap();
  let stayed = standing.alive();

  // SAFETY: a signal to the process this test started.
  unsafe { libc::kill(standing.pid, libc::SIGKILL) };

  assert!(!restarted);
  assert!(stayed);
}
