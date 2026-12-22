//! The command Codex's interactive program stands on in a pane (docs/cache-fallback.md, 「The Codex
//! substitute is the Codex CLI」): the run's model, sandbox and configuration, resumed by its thread where it
//! has one, and no prompt, which goes in once it is up.

use std::collections::BTreeMap;
use std::path::PathBuf;

use agent_host::place::ResidentCommand;
use indexmap::IndexMap;
use serde::Deserialize;
use serde_json::{Value, json};

use super::fault;
use super::place::{PLACE_VARIABLE, is_run_variable};
use crate::Refusal;

/// The provider the run goes out on.
pub const PROVIDER: &str = "codex";

// The program it is, looked up on the search path.
const PROGRAM: &str = "codex";

// One row of Codex's configuration, its value written as JSON.
fn config(key: &str, value: Value) -> [String; 2] {
  ["--config".to_owned(), format!("{key}={value}")]
}

#[derive(Deserialize)]
struct McpFile {
  #[serde(default, rename = "mcpServers")]
  servers: IndexMap<String, McpServer>,
}

#[derive(Deserialize)]
struct McpServer {
  #[serde(default, rename = "type")]
  kind: Option<String>,
  #[serde(default)]
  url: Option<String>,
  #[serde(default)]
  headers: Option<IndexMap<String, Value>>,
  #[serde(default)]
  command: Option<Value>,
  #[serde(default)]
  args: Option<Value>,
  #[serde(default)]
  env: Option<IndexMap<String, Value>>,
}

/// The variable a bearer header reads its token from, in the `${NAME}` form the deployment's files write it.
pub fn bearer_variable(headers: &IndexMap<String, Value>) -> Option<String> {
  let said = headers.get("Authorization")?.as_str()?;
  let name = said.strip_prefix("Bearer ${")?.strip_suffix('}')?;
  let mut letters = name.chars();

  (letters.next().is_some_and(|first| first.is_ascii_alphabetic() || first == '_')
    && letters.all(|rest| rest.is_ascii_alphanumeric() || rest == '_'))
  .then(|| name.to_owned())
}

/// The run's own `BMO_` variables, by name, which Codex hands a server it starts; and the place a
/// resident program reads a run's variables from with them.
pub fn forwarded_names(env: &BTreeMap<String, String>) -> Vec<String> {
  let mut names: Vec<String> = std::iter::once(PLACE_VARIABLE.to_owned())
    .chain(env.keys().filter(|name| name.starts_with("BMO_")).cloned())
    .collect();

  names.sort();
  names.dedup();
  names
}

/// What a run is allowed and how hard it thinks, in the terms Codex's programs are told it: a worker's run,
/// or a run of any other line by what it shows and allows.
pub struct Shape {
  pub worker: bool,
  pub has_tools: bool,
  pub may_write: bool,
  /// Whether every gate of Codex's own is put aside: a worker's, and a chat's allowed all it shows.
  pub bypass: bool,
  pub reasoning: String,
  pub model: String,
  pub cwd: String,
  /// The whole system file in Codex's place, where the run names one.
  pub system: Option<PathBuf>,
  /// The worker's rules, where it names no system file of its own.
  pub rules: Option<PathBuf>,
  pub mcp: Option<PathBuf>,
}

impl Shape {
  /// A run of a line other than the worker's: tools where it shows any, writing where it allows what it
  /// shows, and every gate aside only for a chat allowed all it shows.
  #[allow(clippy::too_many_arguments)]
  pub fn of_line(
    line: &str,
    model: &str,
    effort: &str,
    thinking: bool,
    cwd: &str,
    system: Option<PathBuf>,
    mcp: Option<PathBuf>,
    shown: &str,
    allowed: &str,
  ) -> Self {
    let has_tools = !shown.is_empty();
    let listed = |tools: &str, keep: &dyn Fn(&str) -> bool| {
      tools
        .split(',')
        .map(str::trim)
        .filter(|tool| !tool.is_empty() && keep(tool))
        .collect::<Vec<_>>()
        .join(",")
    };
    let may_write =
      has_tools && listed(allowed, &|tool| !tool.starts_with("mcp__")) == listed(shown, &|_| true);

    Self {
      worker: false,
      has_tools,
      may_write,
      bypass: line == "chat" && may_write,
      reasoning: if thinking { effort.to_owned() } else { "low".to_owned() },
      model: model.to_owned(),
      cwd: cwd.to_owned(),
      system,
      rules: None,
      mcp,
    }
  }

  /// The sandbox Codex runs the line in: none where the chat may write and bypasses, the workspace where the
  /// line may write, and reading only otherwise.
  pub fn sandbox(&self) -> &'static str {
    if self.bypass {
      "danger-full-access"
    } else if self.may_write {
      "workspace-write"
    } else {
      "read-only"
    }
  }
}

// the deployment's MCP servers in Codex's own spelling, one server at a time: a server on the tool host as
// its URL and the variable its token is read from, any other as its command, arguments and variables.
fn mcp_rows(shape: &Shape, env: &BTreeMap<String, String>) -> Result<Vec<String>, Refusal> {
  let Some(path) = &shape.mcp else { return Ok(vec![]) };
  let text = std::fs::read_to_string(path).map_err(|why| fault(format!("{}: {why}", path.display())))?;
  let file: McpFile =
    serde_json::from_str(&text).map_err(|why| fault(format!("{}: {why}", path.display())))?;
  let mut rows = vec![];

  for (name, server) in file.servers {
    if server.kind.as_deref() == Some("http")
      && let Some(url) = &server.url
    {
      rows.extend(config(&format!("mcp_servers.{name}.url"), json!(url)));

      if let Some(token) = server.headers.as_ref().and_then(bearer_variable) {
        rows.extend(config(&format!("mcp_servers.{name}.bearer_token_env_var"), json!(token)));
      }

      continue;
    }

    let Some(Value::String(command)) = &server.command else { continue };

    rows.extend(config(&format!("mcp_servers.{name}.command"), json!(command)));

    if let Some(Value::Array(args)) = &server.args
      && args.iter().all(Value::is_string)
    {
      rows.extend(config(&format!("mcp_servers.{name}.args"), Value::Array(args.clone())));
    }

    for (key, value) in server.env.iter().flatten() {
      if let Value::String(value) = value {
        rows.extend(config(&format!("mcp_servers.{name}.env.{key}"), json!(value)));
      }
    }

    rows.extend(config(&format!("mcp_servers.{name}.env_vars"), json!(forwarded_names(env))));
  }

  Ok(rows)
}

// The configuration the program is handed row by row: its approvals and sandbox; a worker's own prompt
// beside Codex's or its base prompt in Codex's place with the checkout's documents read either way, and any
// other line's whole system file in Codex's place with no document of where it stands; how hard it thinks,
// what is switched off, and the run's MCP servers.
fn config_rows(shape: &Shape, env: &BTreeMap<String, String>) -> Result<Vec<String>, Refusal> {
  let mut rows = vec![];

  rows.extend(config("approval_policy", json!("never")));
  rows.extend(config("sandbox_mode", json!(shape.sandbox())));

  match (&shape.system, &shape.rules) {
    (None, rules) => {
      rows.extend(config("project_doc_fallback_filenames", json!(["CLAUDE.md"])));

      if let (true, Some(rules)) = (shape.worker, rules) {
        let rules =
          std::fs::read_to_string(rules).map_err(|why| fault(format!("{}: {why}", rules.display())))?;

        rows.extend(config("developer_instructions", json!(rules)));
      }
    }
    (Some(system), _) if shape.worker => {
      rows.extend(config("model_instructions_file", json!(system)));
      rows.extend(config("project_doc_fallback_filenames", json!(["CLAUDE.md"])));
    }
    (Some(system), _) => {
      rows.extend(config("model_instructions_file", json!(system)));
      rows.extend(config("project_doc_max_bytes", json!(0)));
    }
  }

  rows.extend(config("model_reasoning_effort", json!(shape.reasoning)));
  rows.extend(config("web_search", json!("disabled")));
  rows.extend(config("features.apps", json!(false)));
  rows.extend(config("features.multi_agent", json!(shape.worker)));
  rows.extend(config("features.memories", json!(false)));
  rows.extend(config("features.goals", json!(false)));
  rows.extend(config("features.shell_tool", json!(shape.has_tools)));

  if !shape.worker {
    for switch in [
      "include_permissions_instructions",
      "include_apps_instructions",
      "include_collaboration_mode_instructions",
      "include_environment_context",
    ] {
      rows.extend(config(switch, json!(false)));
    }
  }

  rows.extend(mcp_rows(shape, env)?);

  Ok(rows)
}

/// The command a run's Codex program stands on, by the run's shape: on the thread it resumes where it has
/// one, its sandbox put aside or named, with the run's configuration and with the update offer and the
/// hooks review switched off, under the program's own variables, none of one send's.
pub fn resident_command_of(
  shape: &Shape,
  thread: Option<&str>,
  env: &BTreeMap<String, String>,
) -> Result<ResidentCommand, Refusal> {
  let env: BTreeMap<String, String> = env
    .iter()
    .filter(|(name, _)| !is_run_variable(name))
    .map(|(name, value)| (name.clone(), value.clone()))
    .collect();
  let mut args = vec![PROGRAM.to_owned()];

  if let Some(thread) = thread {
    args.extend(["resume".to_owned(), thread.to_owned()]);
  }

  args.extend(["--model".to_owned(), shape.model.clone()]);

  if shape.bypass {
    args.push("--dangerously-bypass-approvals-and-sandbox".to_owned());
  } else {
    args.extend([
      "--sandbox".to_owned(),
      if shape.may_write { "workspace-write" } else { "read-only" }.to_owned(),
    ]);
  }

  args.extend(["--cd".to_owned(), shape.cwd.clone()]);
  args.extend(config_rows(shape, &env)?);
  args.extend(config("check_for_update_on_startup", json!(false)));
  args.extend(config("features.hooks", json!(false)));

  Ok(ResidentCommand {
    args,
    cwd: PathBuf::from(&shape.cwd),
    env,
    login_file: None,
  })
}

/// The thread a standing Codex program's words resume, where they resume one.
pub fn session_of(args: &[String]) -> Option<&str> {
  (args.get(1).map(String::as_str) == Some("resume"))
    .then(|| args.get(2).map(String::as_str))
    .flatten()
}
