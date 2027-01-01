//! Agency's verbs from a shell (docs/api.md, and each verb's own document): the agents and their settings,
//! an agent's status line and hooks, a job's live Claude runs and native co-worker calls, a batch on a
//! pinned login, the work nodes, the workers' sessions and dev servers, the model catalogue, the documents
//! reloaded, the supervisor's verdict on a run past its clock, and the agents'
//! documents composed. Each prints what it came to
//! and ends with its own code; a refusal is said on the error stream.

use std::collections::BTreeMap;
use std::ffi::OsString;
use std::path::PathBuf;
use std::process::ExitCode;

use agency_server::command_scope;
use agency_server::door::record_secrets;
use agency_server::lines::place::SHELL_KIND;
use agency_server::run_groups;
use agency_server::verbs::agents;
use agency_server::verbs::agents::AgentsArgs;
use agency_server::verbs::app_guidance_ready;
use agency_server::verbs::claude_batch;
use agency_server::verbs::claude_batch::ClaudeBatch;
use agency_server::verbs::dev_servers;
use agency_server::verbs::dev_servers::DevAction;
use agency_server::verbs::models;
use agency_server::verbs::models::ModelsArgs;
use agency_server::verbs::overtime;
use agency_server::verbs::overtime::OvertimeAsked;
use agency_server::verbs::paid_calls::{Caller, PaidCallsAsked};
use agency_server::verbs::person_node;
use agency_server::verbs::person_node::PersonNodeVerb;
use agency_server::verbs::process_memory;
use agency_server::verbs::process_memory::MemoryArgs;
use agency_server::verbs::reload;
use agency_server::verbs::run_list;
use agency_server::verbs::run_list::ListArgs;
use agency_server::verbs::run_say;
use agency_server::verbs::run_say::SayArgs;
use agency_server::verbs::run_slept;
use agency_server::verbs::run_slept::SleptArgs;
use agency_server::verbs::run_stop;
use agency_server::verbs::run_stop::StopArgs;
use agency_server::verbs::supervisor_add::{self, AddArgs, GreetArgs};
use agency_server::verbs::supervisor_persona::{self, PersonaVerb};
use agency_server::verbs::supervisor_reset;
use agency_server::verbs::supervisor_reset::ResetArgs;
use agency_server::verbs::work_node;
use agency_server::verbs::work_node::WorkNodeVerb;
use agency_server::verbs::{
  Answer, VerbError, agent_status, borrow, claude_token, code_tree, crud, deploy_link, job_done, job_guard,
  live_claude, node_pane, paid_calls, repository, saved_keys,
};
use agent_host::supervise::OWN_PROGRAM;
use bmo_agency_client::AgencyClient;
use clap::{Parser, Subcommand};
use harness_providers::Machine;
use rmcp::ServiceExt;
use rmcp::transport::stdio;

/// The nouns `bmo` dispatches to this command, one a line as `nouns` prints them, each marked `home` after
/// a tab where its commands act on the operations machine (bmo-cli's `docs/api.md`, 「The nouns a unit
/// declares」; `docs/api.md`, 「The command」).
pub const NOUNS: [&str; 37] = [
  "agent\thome",
  "agents\thome",
  "agent status\thome",
  "agent-status\thome",
  "model",
  "models",
  "reload",
  "node work\thome",
  "work-node\thome",
  "node claude-token\thome",
  "node person\thome",
  "node pane",
  "node-pane",
  "dev-server",
  "dev-pane",
  "supervisor reset\thome",
  "claude batch",
  "live-claude",
  "paid-calls\thome",
  "saved-keys\thome",
  "job borrow\thome",
  "job done\thome",
  "repository\thome",
  "role\thome",
  "role-agent\thome",
  "supervisor list\thome",
  "supervisor show\thome",
  "supervisor set\thome",
  "supervisor add\thome",
  "supervisor greet\thome",
  "supervisor persona list\thome",
  "supervisor persona show\thome",
  "supervisor persona add\thome",
  "run list\thome",
  "run say\thome",
  "run stop\thome",
  "machine memory",
];

#[derive(Parser)]
#[command(
  name = "bmo-agency",
  about = "Agency's verbs: agents, sessions, workers, nodes and the pool."
)]
struct Cli {
  #[command(subcommand)]
  verb: Verb,
}

// Read once off the command line, so a verb's arguments are held by value however large.
#[allow(clippy::large_enum_variant)]
#[derive(Subcommand)]
enum Verb {
  /// Every noun this command carries, one a line, each marked `home` after a tab where its commands act on
  /// the operations machine. It reads nothing of the machine, so `bmo` finds it from any directory.
  Nouns,
  /// The deployment's quiet: 0 where agency's server holds no work its restart would cut, 1 with a line for
  /// each piece it holds, 2 where it could not tell (docs/sessions.md, 「A restart hands the session over」).
  #[command(hide = true)]
  Quiet,
  /// The agents and their settings: listed with no flag, or the provider and account orders, the accounts,
  /// the registered models, a key's road and login, a job worker's rows and an agent's own thinking, effort
  /// and gates read and changed.
  #[command(alias = "agents")]
  Agent(AgentsArgs),
  /// The shell guard of a conversational agent's dsh program, asked by its shell's start-up with the command
  /// about to run on standard input: silent and 0 where it may run, its refusal on the error stream and 126
  /// where it may not (docs/agent-control.md, the shell guard in dsh's shell start-up).
  #[command(hide = true)]
  GuardShell,
  /// An agent's resident program's status line and hooks, with what it has to say on standard input; and
  /// its shell hook, which closes a shell command's standard input, refuses one that starts Claude Code, and
  /// refuses what the job guard refuses of a job's.
  AgentStatus {
    /// status, stop, failure, submit, start, shell, tool or recall.
    kind: Option<String>,
    #[arg(long, allow_hyphen_values = true)]
    place: Option<String>,
    #[arg(long)]
    hold_tasks: bool,
    #[arg(long)]
    hold_text_tool_call: bool,
    #[arg(long)]
    hold_wording: bool,
    /// The stop hook holds a turn that moved work and recorded nothing of it.
    #[arg(long)]
    hold_unrecorded: bool,
    #[arg(long)]
    live_talk: bool,
    #[arg(long)]
    compose_typed: bool,
    /// The start hook words a compaction as the chat page's line.
    #[arg(long)]
    chat_line: bool,
    /// The stop and submit hooks write the program's background work into the place's background record.
    #[arg(long)]
    carry_background: bool,
    /// The shell hook refuses a command that starts Claude Code.
    #[arg(long)]
    refuse_claude: bool,
    /// The shell hook refuses what the job guard refuses of a job's shell command.
    #[arg(long)]
    guard_job: bool,
  },
  /// The live Claude runs a job opens, each with what it measures and why; with --list, what it opened.
  LiveClaude {
    #[arg(long, allow_hyphen_values = true)]
    purpose: Option<String>,
    #[arg(long)]
    list: bool,
  },
  /// The key names of a saved file under the data root's `env/`, never a value.
  SavedKeys { name: String },
  /// A job's calls on a paid key: asked for by the job, granted by the supervisor, closed or listed.
  PaidCalls {
    #[arg(long)]
    ask: bool,
    #[arg(long)]
    grant: Option<i64>,
    #[arg(long)]
    close: Option<i64>,
    #[arg(long)]
    list: bool,
    #[arg(long, allow_hyphen_values = true)]
    model: Option<String>,
    #[arg(long, allow_hyphen_values = true)]
    calls: Option<i64>,
    #[arg(long, allow_hyphen_values = true)]
    usd: Option<f64>,
    #[arg(long, allow_hyphen_values = true)]
    purpose: Option<String>,
  },
  /// A job's own hold on another repository's checkout.
  Job {
    #[command(subcommand)]
    what: JobVerb,
  },
  /// The repositories' registrations: listed, shown, added, changed or taken away through the server's own routes.
  Repository {
    #[command(subcommand)]
    what: RepositoryVerb,
  },
  /// The roles: listed in their order, shown, added, changed, removed or moved in the order.
  Role {
    #[command(subcommand)]
    what: RoleVerb,
  },
  /// The role agents, the seats a role's work runs on: listed, shown, added, changed or removed.
  RoleAgent {
    #[command(subcommand)]
    what: RowVerb,
  },
  /// A batch put to Claude Code on a pinned login.
  Claude {
    #[command(subcommand)]
    what: ClaudeVerb,
  },
  /// The work nodes: a Claude account's token for them, a node's pane and its workplace.
  Node {
    #[command(subcommand)]
    what: NodeVerb,
  },
  /// What a node's workspace in herdr runs.
  #[command(hide = true)]
  NodePane { name: String },
  /// The workplaces on the work nodes, as a node's own unit runs them.
  #[command(hide = true)]
  WorkNode {
    #[command(subcommand)]
    step: Option<WorkNodeVerb>,
  },
  /// A worker's dev server: started, started again or stopped, listed, or its pane run.
  DevServer {
    #[command(subcommand)]
    what: DevVerb,
  },
  /// The launcher a run's pane starts on: the run's group and record made, its reaper started, and the
  /// program run in its place (docs/run-groups.md).
  #[command(hide = true)]
  RunGroup {
    run: String,
    #[arg(long)]
    record: PathBuf,
    #[arg(last = true, required = true)]
    program: Vec<String>,
  },
  /// The line the shell hook puts ahead of a command runs this: the command's shell moved into a scope of its
  /// own (docs/agent-control.md, 「A command stands in a scope of its own」).
  #[command(name = command_scope::VERB, hide = true)]
  CommandScope { tool_use_id: String },
  /// The reaper a run's launcher leaves: waits on the run's program and takes the run down once it ends.
  #[command(hide = true)]
  RunGroupReap { record: PathBuf },
  /// A worker's dev-server pane, as its herdr tab runs it.
  #[command(hide = true)]
  DevPane {
    worker: String,
    #[arg(long)]
    version: Option<String>,
  },
  /// The model catalogue: listed, an entry added, changed, removed or chosen for its engine.
  #[command(alias = "models")]
  Model(ModelsArgs),
  /// Every place's program rewritten to hand agency's tokens as the files they stand in.
  HandTokens,
  /// A deployment's question before it stands prompts with places: whether the brain holds a piece for each
  /// (docs/prompt-layers.md, 「What an app says」).
  #[command(hide = true)]
  AppGuidanceReady {
    /// The deploy tree of the release now serving.
    #[arg(long)]
    live: PathBuf,
  },
  /// Every place's records read for secrets as a record is written now, and rewritten where a line changed.
  RedactRecords,
  /// The digests an earlier pass took out of the sessions' own records under every login home, counted, and set
  /// back where `--write` is asked.
  RepairRecordDigests {
    /// Rewrite the records with the digests set back, rather than count them alone.
    #[arg(long)]
    write: bool,
  },
  /// The documents a session relies on, told that they moved.
  Reload {
    #[arg(long = "path", allow_hyphen_values = true)]
    paths: Vec<String>,
    /// Due at once, rather than after the hour a chat is told once in.
    #[arg(long)]
    now: bool,
  },
  /// The supervisor's verdict on a run past its clock: the asks still open, or keep or cut on one.
  Overtime {
    #[arg(long)]
    list: bool,
    #[arg(long)]
    keep: Option<i64>,
    #[arg(long)]
    cut: Option<i64>,
    /// How long a keep holds: `20m`, `1h` or a number of minutes.
    #[arg(long = "for", allow_hyphen_values = true)]
    length: Option<String>,
    #[arg(long, allow_hyphen_values = true)]
    why: Option<String>,
  },
  /// A supervisor from the shell.
  Supervisor {
    #[command(subcommand)]
    what: SupervisorVerb,
  },
  /// The runs on this machine: what is running and what is waiting, and a run stopped by its target.
  Run {
    #[command(subcommand)]
    what: RunVerb,
  },
  /// How much memory each program on this machine holds.
  Machine {
    #[command(subcommand)]
    what: MachineVerb,
  },
  /// The harness plugin's MCP server on standard input and output, calling the agency at one address.
  Mcp {
    /// The base address the agency's routes stand at; the control port where none is named.
    #[arg(long, env = "AGENCY_URL")]
    url: Option<String>,
    /// The agency's bearer token.
    #[arg(long, env = "AGENCY_CONTROL_TOKEN", hide_env_values = true)]
    token: Option<String>,
    /// The agent whose items the server files, which its line names.
    #[arg(long)]
    agent: Option<String>,
  },
  /// Prints the OpenAPI document.
  Openapi,
}

#[derive(Subcommand)]
enum JobVerb {
  /// A checkout of another repository lent for the rest of this job, on the job's branch, and where it stands.
  Borrow {
    repository: String,
    /// Wait for a checkout to come free rather than be refused for none.
    #[arg(long)]
    wait: bool,
  },
  /// Says that the step this job's send works is done: nothing of it is left but what comes after it. Refused while
  /// a checkout holds files no commit took; the review takes it as the send ends, unless a checkout moves first.
  Done {
    /// A check owed once the change is live, in a sentence; given once for each.
    #[arg(long = "live-check", value_name = "what", allow_hyphen_values = true)]
    live_checks: Vec<String>,
    /// A part an investigation divides its work into, in a sentence; given once for each, and two or more run
    /// each part's own implementation, the whole verified once after the last.
    #[arg(long = "part", value_name = "what", allow_hyphen_values = true)]
    parts: Vec<String>,
    /// The repository a part is meant for, the one its change touches most; given once for each part, in the order
    /// of `--part`, so a part in the repository of the one before it goes on in that one's session.
    #[arg(long = "part-in", value_name = "repository", allow_hyphen_values = true)]
    part_repositories: Vec<String>,
    /// The word, at any stage, that work is left which only the supervisor can unblock, in a sentence naming what
    /// blocks it and the answer needed: the question goes to the supervisor and the job waits for the answer.
    #[arg(long = "blocked", value_name = "what", allow_hyphen_values = true)]
    blocked: Option<String>,
    /// The number, counted from 1, of the part this send carried out, where its work was handed one part of several.
    #[arg(long = "did-part", value_name = "number")]
    did_part: Option<i64>,
    /// A code file an investigation's steps change, its path from the repository's root; given once for each.
    #[arg(long = "changes", value_name = "repository:path", allow_hyphen_values = true)]
    changes: Vec<String>,
    /// A file made for whoever asked for the work, kept by what it holds so it can be sent to the room that asked;
    /// given once for each.
    #[arg(long = "result", value_name = "path", allow_hyphen_values = true)]
    results: Vec<std::path::PathBuf>,
  },
}

#[derive(Subcommand)]
enum RepositoryVerb {
  /// Add a repository's registration, refused where its name is taken. A supervisor's session adds one for its
  /// account, at a path on that account's own ground.
  Add {
    name: String,
    /// The base checkout the repository works in.
    #[arg(long)]
    path: String,
    /// What the console and the agent list show it by, where it is shown by another name.
    #[arg(long)]
    label: Option<String>,
    /// An umbrella: a folder holding other repositories' checkouts, whose own tree its jobs never write.
    #[arg(long)]
    umbrella: bool,
  },
  /// Remove a repository's registration, the platform's operator's alone: without `--confirm` it prints what the removal would
  /// take and the token, and with it removes the repository; refused while a job holds one of its checkouts.
  Remove {
    name: String,
    /// The token the first call printed.
    #[arg(long)]
    confirm: Option<String>,
  },
  /// Every repository's registration, one a line.
  List,
  /// One repository's registration whole.
  Show { name: String },
  /// Change the fields named, `--set field=value` each, every other field left as it stands.
  Set {
    name: String,
    #[arg(long = "set", value_name = "FIELD=VALUE", required = true)]
    fields: Vec<String>,
  },
}

/// The one grammar of a collection of rows (docs/cli.md, 「One grammar for every noun」).
#[derive(Subcommand)]
enum RowVerb {
  /// Every row, one a line.
  List,
  /// One row whole.
  Show { name: String },
  /// Add a row under the name, with the fields named, `--set field=value` each.
  Add {
    name: String,
    #[arg(long = "set", value_name = "FIELD=VALUE")]
    fields: Vec<String>,
  },
  /// Change the fields named, `--set field=value` each, every other field left as it stands.
  Set {
    name: String,
    #[arg(long = "set", value_name = "FIELD=VALUE", required = true)]
    fields: Vec<String>,
  },
  /// Remove the row.
  Remove { name: String },
  /// An agent's roads, changed one at a time (docs/cli.md, 「An agent's roads are changed one at a time」).
  Road {
    #[command(subcommand)]
    what: RoadVerb,
  },
}

/// One change of a supervisor's or an agent's roads.
#[derive(Subcommand)]
enum RoadVerb {
  /// Add a road, `--set provider=… --set account=… --set model=…` and its effort, thinking, answerTokens or
  /// advisor, at `--position`, counted from 0, or last.
  Add {
    row: String,
    #[arg(long = "set", value_name = "FIELD=VALUE", required = true)]
    fields: Vec<String>,
    #[arg(long)]
    position: Option<usize>,
  },
  /// Change the road at a position, counted from 0, `--set field=value` each.
  Set {
    row: String,
    position: usize,
    #[arg(long = "set", value_name = "FIELD=VALUE", required = true)]
    fields: Vec<String>,
  },
  /// Remove the road at a position, counted from 0.
  Remove { row: String, position: usize },
  /// Move the road at a position to another.
  Move {
    row: String,
    position: usize,
    to: usize,
  },
}

impl RoadVerb {
  fn change(self) -> crud::Road {
    match self {
      Self::Add {
        row,
        fields,
        position,
      } => crud::Road::Add {
        row,
        fields,
        position,
      },
      Self::Set {
        row,
        position,
        fields,
      } => crud::Road::Set {
        row,
        position,
        fields,
      },
      Self::Remove { row, position } => crud::Road::Remove { row, position },
      Self::Move { row, position, to } => crud::Road::Move { row, position, to },
    }
  }
}

/// One step on the roles: the grammar's five, and a move in their order.
#[derive(Subcommand)]
enum RoleVerb {
  /// Every role, one a line, in their order.
  List,
  /// One role whole.
  Show { name: String },
  /// Add a role under the name, with the fields named, `--set field=value` each.
  Add {
    name: String,
    #[arg(long = "set", value_name = "FIELD=VALUE")]
    fields: Vec<String>,
  },
  /// Change the fields named, `--set field=value` each, every other field left as it stands.
  Set {
    name: String,
    #[arg(long = "set", value_name = "FIELD=VALUE", required = true)]
    fields: Vec<String>,
  },
  /// Remove the role.
  Remove { name: String },
  /// Move the role to a position in the roles' order, counted from 0.
  Move { name: String, to: usize },
}

impl RowVerb {
  fn step(self) -> agency_server::verbs::crud::Step {
    use agency_server::verbs::crud::Step;

    match self {
      Self::List => Step::List,
      Self::Show { name } => Step::Show(name),
      Self::Add { name, fields } => Step::Add(name, fields),
      Self::Set { name, fields } => Step::Set(name, fields),
      Self::Remove { name } => Step::Remove(name),
      Self::Road { .. } => unreachable!("a road change is no row step"),
    }
  }
}

#[derive(Subcommand)]
enum ClaudeVerb {
  /// One batch on a pinned login, its fixed part as the system prompt and the batch on standard input.
  Batch(ClaudeBatch),
}

#[derive(Subcommand)]
enum NodeVerb {
  /// One Claude account's token for the work nodes made and kept on this machine.
  ClaudeToken {
    /// The account's name or id.
    account: String,
    #[arg(long)]
    paste: bool,
  },
  /// What a node's workspace in herdr runs, until the node leaves the list.
  Pane { name: String },
  /// The records of the nodes each account stands on: listed, shown, added, changed or taken away.
  Person {
    #[command(subcommand)]
    step: PersonNodeVerb,
  },
  /// The workplaces on the work nodes: listed with no step, or one node's set up, checked, synced, its
  /// heavy runs switched, or let go.
  Work {
    #[command(subcommand)]
    step: Option<WorkNodeVerb>,
  },
}

#[derive(Subcommand)]
enum DevVerb {
  /// The worker's dev server started, waited on until it is up.
  Start { worker: String },
  /// The worker's dev server started again, waited on until the new one is up.
  Restart { worker: String },
  /// The worker's dev server stopped, waited on until it is down.
  Stop { worker: String },
  /// Every worker's dev server and every server a job left listening; with --sweep the ones due to end
  /// are ended.
  List {
    #[arg(long)]
    sweep: bool,
  },
  /// A worker's dev-server pane, run in its herdr workspace until it closes.
  Pane {
    worker: String,
    #[arg(long)]
    version: Option<String>,
  },
}

#[derive(Subcommand)]
enum SupervisorVerb {
  /// A supervisor started afresh: what it said, what it remembers, or both.
  Reset(ResetArgs),
  /// Every supervisor, one a line.
  List,
  /// One supervisor whole.
  Show { name: String },
  /// Change the fields named, `--set field=value` each, every other field left as it stands.
  Set {
    name: String,
    #[arg(long = "set", value_name = "FIELD=VALUE", required = true)]
    fields: Vec<String>,
  },
  /// A supervisor added through the receiver, which makes its room. One is removed through the receiver too.
  Add(AddArgs),
  /// The one line a supervisor made of these choices would greet with; nothing is written.
  Greet(GreetArgs),
  /// A persona of the public lists, found, shown and installed for a supervisor's owner.
  Persona {
    #[command(subcommand)]
    what: PersonaVerb,
  },
  /// A supervisor's roads, changed one at a time (docs/cli.md, 「An agent's roads are changed one at a time」).
  Road {
    #[command(subcommand)]
    what: RoadVerb,
  },
}

#[derive(Subcommand)]
enum RunVerb {
  /// What is running and what is waiting on this machine now, with what each row is stopped by.
  List(ListArgs),
  /// Words said to a run or to a repository's worker: offered to the send going now, or carried in a send
  /// of the worker's own.
  Say(SayArgs),
  /// A run stopped by its target, or what is running listed with every target first.
  Stop(StopArgs),
  /// How long the jobs of a span of time waited inside their shell calls.
  Slept(SleptArgs),
}

#[derive(Subcommand)]
enum MachineVerb {
  /// How much memory each program on this machine holds.
  Memory(MemoryArgs),
}

// The words this command is run with, the two-word noun `agent status` read as the `agent-status` it names:
// `bmo` hands a declared noun's words through unchanged, and both spellings are nouns of this command.
fn words() -> Vec<OsString> {
  let mut words: Vec<OsString> = std::env::args_os().collect();

  if words.get(1).is_some_and(|word| word == "agent") && words.get(2).is_some_and(|word| word == "status") {
    words.remove(1);
    words[1] = "agent-status".into();
  }

  words
}

fn main() -> ExitCode {
  let cli = Cli::parse_from(words());

  // The nouns are answered before the machine is read at all: `bmo` asks `nouns` from any directory, with
  // no settings and no standard input.
  if let Verb::Nouns = &cli.verb {
    NOUNS.iter().for_each(|noun| println!("{noun}"));

    return ExitCode::SUCCESS;
  }

  // The launcher replaces itself with the run's program, so it runs before any thread is started.
  if let Verb::RunGroup {
    run,
    record,
    program,
  } = &cli.verb
  {
    eprintln!("bmo-agency: {}", run_groups::launch(run, record, program));

    return ExitCode::from(127);
  }

  // Every shell command waits on this one, which reads nothing of the machine's settings.
  if let Verb::CommandScope { tool_use_id } = &cli.verb {
    command_scope::run(tool_use_id);

    return ExitCode::SUCCESS;
  }

  if let Verb::RunGroupReap { record } = &cli.verb {
    return match run_groups::reap(record) {
      Ok(()) => ExitCode::SUCCESS,
      Err(why) => {
        eprintln!("bmo-agency: {why}");
        ExitCode::FAILURE
      }
    };
  }

  let runtime = match tokio::runtime::Builder::new_multi_thread().enable_all().build() {
    Ok(runtime) => runtime,
    Err(why) => {
      eprintln!("bmo-agency: {why}");
      return ExitCode::FAILURE;
    }
  };

  runtime.block_on(async {
    let ended = run(cli.verb).await;

    agency_server::verbs::relay_events().await;
    ended
  })
}

// What a verb came to, printed: its lines on standard output and its code, or its refusal on the error
// stream.
fn ended(answered: Result<Answer, VerbError>) -> ExitCode {
  match answered {
    Ok(answer) => {
      if !answer.lines.is_empty() {
        println!("{}", answer.lines.join("\n"));
      }

      ExitCode::from(answer.code)
    }
    Err(VerbError::Ended { code, said }) => {
      eprintln!("{said}");
      ExitCode::from(code)
    }
    Err(VerbError::Partly { lines, refusal }) => {
      if !lines.is_empty() {
        println!("{}", lines.join("\n"));
      }

      eprintln!("{refusal}");
      ExitCode::FAILURE
    }
    Err(why) => {
      eprintln!("{why}");
      ExitCode::FAILURE
    }
  }
}

fn standing_input() -> String {
  std::io::read_to_string(std::io::stdin()).unwrap_or_default()
}

async fn repository_verb(what: RepositoryVerb) -> ExitCode {
  match what {
    RepositoryVerb::Add {
      name,
      path,
      label,
      umbrella,
    } => ended(repository::add(&name, &path, label.as_deref(), umbrella).await),
    RepositoryVerb::Remove { name, confirm } => ended(repository::run(&name, confirm.as_deref()).await),
    RepositoryVerb::List => ended(crud::run(crud::REPOSITORIES, crud::Step::List).await),
    RepositoryVerb::Show { name } => ended(crud::run(crud::REPOSITORIES, crud::Step::Show(name)).await),
    RepositoryVerb::Set { name, fields } => {
      ended(crud::run(crud::REPOSITORIES, crud::Step::Set(name, fields)).await)
    }
  }
}

async fn role_verb(what: RoleVerb) -> Result<Answer, VerbError> {
  match what {
    RoleVerb::List => crud::run(crud::ROLES, crud::Step::List).await,
    RoleVerb::Show { name } => crud::run(crud::ROLES, crud::Step::Show(name)).await,
    RoleVerb::Add { name, fields } => crud::run(crud::ROLES, crud::Step::Add(name, fields)).await,
    RoleVerb::Set { name, fields } => crud::run(crud::ROLES, crud::Step::Set(name, fields)).await,
    RoleVerb::Remove { name } => crud::run(crud::ROLES, crud::Step::Remove(name)).await,
    RoleVerb::Move { name, to } => crud::moved(crud::ROLES, &name, to).await,
  }
}

async fn node_verb(data_root: &std::path::Path, what: NodeVerb) -> ExitCode {
  match what {
    NodeVerb::ClaudeToken { account, paste } => ended(token(data_root, &account, paste).await),
    NodeVerb::Pane { name } => ended(node_pane::node_pane(data_root, &name).await),
    NodeVerb::Person { step } => ended(person_node::person_node(data_root, step).await),
    NodeVerb::Work { step } => ended(work_node::work_node(data_root, step).await),
  }
}

async fn dev_server_verb(data_root: &std::path::Path, what: DevVerb) -> Result<Answer, VerbError> {
  match what {
    DevVerb::Start { worker } => dev_servers::dev_server(data_root, DevAction::Start, &worker).await,
    DevVerb::Restart { worker } => dev_servers::dev_server(data_root, DevAction::Restart, &worker).await,
    DevVerb::Stop { worker } => dev_servers::dev_server(data_root, DevAction::Stop, &worker).await,
    DevVerb::List { sweep } => dev_servers::dev_servers(data_root, sweep).await,
    DevVerb::Pane { worker, .. } => dev_servers::dev_pane(data_root, &worker).await,
  }
}

async fn supervisor_verb(data_root: &std::path::Path, what: SupervisorVerb) -> Result<Answer, VerbError> {
  match what {
    SupervisorVerb::Reset(args) => supervisor_reset::reset(args).await,
    SupervisorVerb::Add(asked) => supervisor_add::run_add(data_root, &asked).await,
    SupervisorVerb::Greet(asked) => supervisor_add::run_greet(data_root, &asked).await,
    SupervisorVerb::Persona { what } => supervisor_persona::run(data_root, &what).await,
    SupervisorVerb::Road { what } => crud::road(crud::SUPERVISORS, what.change()).await,
    SupervisorVerb::List => crud::run(crud::SUPERVISORS, crud::Step::List).await,
    SupervisorVerb::Show { name } => crud::run(crud::SUPERVISORS, crud::Step::Show(name)).await,
    SupervisorVerb::Set { name, fields } => {
      crud::run(crud::SUPERVISORS, crud::Step::Set(name, fields)).await
    }
  }
}

async fn run_verb(data_root: &std::path::Path, what: RunVerb) -> Result<Answer, VerbError> {
  match what {
    RunVerb::List(asked) => run_list::run_list(data_root, &asked).await,
    RunVerb::Say(asked) => run_say::run_say(&asked).await,
    RunVerb::Stop(asked) => run_stop::run_stop(data_root, &asked).await,
    RunVerb::Slept(asked) => run_slept::run_slept(data_root, &asked).await,
  }
}

// What a hook asks of the agent's status, answered off its standing input.
async fn status_verb(data_root: &std::path::Path, asked: agent_status::Asked) -> ExitCode {
  // A standing input that cannot be read is an empty one: the hook never stands in the program's way.
  let input = standing_input();
  let env: BTreeMap<String, String> = std::env::vars().collect();
  let machine = Machine::of_process(data_root);

  if asked.kind == SHELL_KIND {
    // A resident program may run without HOME, and the guards must still know the home.
    let machine = machine.with_user_home();
    let home = machine.var("HOME").unwrap_or_default().to_owned();
    let job = job_guard::StoreGround::new(data_root, machine);
    let answer = agent_status::shell_hook(&input, asked.refuses, &home, &job).await;

    return ended(Ok(answer.into_iter().collect::<Vec<_>>().into()));
  }
  record_secrets::install(data_root);

  // The machine's configuration home is read only for a status reading whose program names no home of its
  // own; that reading is refused where the machine names none either.
  let machine_config_dir = match agency_server::control::claude_accounts::named_machine_config_dir(&machine)
  {
    Ok(dir) => dir,
    Err(why) if asked.kind == "status" && !agent_status::names_config_dir(&env) => {
      eprintln!("bmo-agency agent-status: {why}");
      return ExitCode::FAILURE;
    }
    Err(_) => PathBuf::new(),
  };
  let ground = agent_status::Ground {
    env: &env,
    code_tree: &code_tree(),
    machine_config_dir: &machine_config_dir,
    now_ms: agency_server::now_ms(),
  };

  ended(Ok(agent_status::agent_status(&asked, &input, &ground).await.into()))
}

async fn agent_verb(data_root: &std::path::Path, args: AgentsArgs) -> ExitCode {
  match agents::run(data_root, args).await {
    Ok(said) => {
      if !said.out.is_empty() {
        println!("{}", said.out.join("\n"));
      }

      match said.ended {
        Some((code, why)) => {
          eprintln!("{why}");
          ExitCode::from(code)
        }
        None => ExitCode::SUCCESS,
      }
    }
    Err(why) => ended(Err(why)),
  }
}

async fn job_verb(what: JobVerb) -> ExitCode {
  match what {
    JobVerb::Borrow { repository, wait } => ended(borrow::run(&repository, wait).await.map(Answer::from)),
    JobVerb::Done {
      live_checks,
      parts,
      part_repositories,
      blocked,
      did_part,
      changes,
      results,
    } => ended(
      job_done::run(live_checks, parts, part_repositories, blocked, did_part, changes, results)
        .await
        .map(Answer::from),
    ),
  }
}

async fn run(verb: Verb) -> ExitCode {
  let data_root = match agency_server::verbs::data_root() {
    Ok(data_root) => data_root,
    Err(why) => {
      eprintln!("bmo-agency: {why}");
      return ExitCode::FAILURE;
    }
  };

  match verb {
    Verb::Nouns => unreachable!("the nouns are printed before the machine is read"),
    Verb::Quiet => {
      let (code, lines) = agency_server::verbs::quiet::run(&data_root).await;

      if !lines.is_empty() {
        println!("{}", lines.join("\n"));
      }

      ExitCode::from(code)
    }
    Verb::Agent(args) => agent_verb(&data_root, args).await,
    Verb::GuardShell => match agent_status::shell_refusal(&standing_input()) {
      Some(refused) => {
        eprintln!("{refused}");
        ExitCode::from(126)
      }
      None => ExitCode::SUCCESS,
    },
    Verb::AgentStatus {
      kind,
      place,
      hold_tasks,
      hold_text_tool_call,
      hold_wording,
      hold_unrecorded,
      live_talk,
      compose_typed,
      chat_line,
      carry_background,
      refuse_claude,
      guard_job,
    } => {
      let asked = agent_status::Asked {
        kind: kind.unwrap_or_default(),
        place: place.unwrap_or_default(),
        hold_tasks,
        hold_text_tool_call,
        hold_wording,
        hold_unrecorded,
        // This process's own binary, which stands even where a deployment has since replaced its file.
        behind: live_talk.then(|| PathBuf::from(OWN_PROGRAM)),
        compose_typed,
        chat_line,
        carry_background,
        refuses: agent_status::Refuses {
          claude: refuse_claude,
          job: guard_job,
        },
      };

      status_verb(&data_root, asked).await
    }
    Verb::LiveClaude { purpose, list } => ended(live_claude_run(&data_root, purpose, list).await),
    Verb::SavedKeys { name } => ended(saved_keys::saved_keys(&data_root, &name)),
    Verb::PaidCalls {
      ask,
      grant,
      close,
      list,
      model,
      calls,
      usd,
      purpose,
    } => {
      let asked = PaidCallsAsked {
        ask,
        grant,
        close,
        list,
        model,
        calls,
        usd,
        purpose,
      };

      ended(paid_calls_run(&data_root, &asked).await)
    }
    Verb::Job { what } => job_verb(what).await,
    Verb::Repository { what } => repository_verb(what).await,
    Verb::RoleAgent {
      what: RowVerb::Road { what },
    } => ended(crud::road(crud::ROLE_AGENTS, what.change()).await),
    Verb::RoleAgent { what } => ended(crud::run(crud::ROLE_AGENTS, what.step()).await),
    Verb::Role { what } => ended(role_verb(what).await),
    Verb::Claude {
      what: ClaudeVerb::Batch(asked),
    } => ended(claude_batch::run(asked, &data_root).await.map(Answer::from)),
    Verb::Node { what } => node_verb(&data_root, what).await,
    Verb::NodePane { name } => ended(node_pane::node_pane(&data_root, &name).await),
    Verb::WorkNode { step } => ended(work_node::work_node(&data_root, step).await),
    Verb::DevServer { what } => ended(dev_server_verb(&data_root, what).await),
    Verb::RunGroup { .. } | Verb::RunGroupReap { .. } | Verb::CommandScope { .. } => {
      unreachable!("the launcher, the reaper and a command's scope are answered before the machine is read")
    }
    Verb::DevPane { worker, .. } => ended(dev_servers::dev_pane(&data_root, &worker).await),
    Verb::Model(args) => ended(models::models(&data_root, args).await),
    Verb::AppGuidanceReady { live } => {
      ended(app_guidance_ready::run(&data_root, &live, |name| std::env::var(name).ok()).await)
    }
    Verb::HandTokens => ended(agency_server::verbs::hand_tokens::hand_tokens(&data_root)),
    Verb::RedactRecords => ended(agency_server::verbs::redact_records::redact_records(
      &data_root,
      &record_secrets::Readings::read(&data_root),
    )),
    Verb::RepairRecordDigests { write } => {
      ended(agency_server::verbs::repair_record_digests::repair_record_digests(
        &Machine::of_process(&data_root),
        write,
      ))
    }
    Verb::Reload { paths, now } => ended(reloaded(&data_root, &paths, now).await),
    Verb::Overtime {
      list,
      keep,
      cut,
      length,
      why,
    } => {
      let asked = OvertimeAsked {
        list,
        keep,
        cut,
        length,
        why,
      };

      ended(verdict(&data_root, &asked).await)
    }
    Verb::Supervisor { what } => ended(supervisor_verb(&data_root, what).await),
    Verb::Run { what } => ended(run_verb(&data_root, what).await),
    Verb::Machine { what } => ended(match what {
      MachineVerb::Memory(asked) => Ok(process_memory::machine_memory(&asked)),
    }),
    Verb::Mcp { url, token, agent } => mcp(url, token, agent).await,
    Verb::Openapi => {
      print!("{}", agency_server::openapi::openapi_json());
      ExitCode::SUCCESS
    }
  }
}

async fn mcp(url: Option<String>, token: Option<String>, agent: Option<String>) -> ExitCode {
  let url = match url {
    Some(url) => url,
    None => match agency_server::verbs::control_port() {
      Ok(port) => format!("http://127.0.0.1:{port}"),
      Err(why) => {
        eprintln!("bmo-agency mcp: {why}");
        return ExitCode::FAILURE;
      }
    },
  };
  let token = token
    .filter(|token| !token.is_empty())
    .or_else(agency_server::verbs::control_token)
    .unwrap_or_default();
  let data_root = match agency_server::verbs::data_root() {
    Ok(root) => root,
    Err(why) => {
      eprintln!("bmo-agency mcp: {why}");
      return ExitCode::FAILURE;
    }
  };
  let credential = agency_server::verbs::server_credential(&token, &data_root);
  let client = match AgencyClient::new(&url, credential.token()) {
    Ok(client) => client.with_old_token(credential.old().map(str::to_owned)),
    Err(why) => {
      eprintln!("bmo-agency mcp: {why}");
      return ExitCode::FAILURE;
    }
  };
  let server = agency_server::mcp::server(client, agent.as_deref());
  match server.serve(stdio()).await {
    Ok(service) => {
      let _ = service.waiting().await;
      ExitCode::SUCCESS
    }
    Err(why) => {
      eprintln!("bmo-agency mcp: {why}");
      ExitCode::FAILURE
    }
  }
}

async fn live_claude_run(
  data_root: &std::path::Path,
  purpose: Option<String>,
  list: bool,
) -> Result<Answer, VerbError> {
  let run = live_claude::job_run().ok_or_else(live_claude::not_a_job)?;
  let db = agency_server::verbs::store(data_root).await?;

  if list {
    return live_claude::list(&db, &run).await.map(Answer::from);
  }

  live_claude::open(&db, &run, purpose.as_deref().unwrap_or_default(), agency_server::now_ms())
    .await
    .map(Answer::from)
}

async fn paid_calls_run(data_root: &std::path::Path, asked: &PaidCallsAsked) -> Result<Answer, VerbError> {
  let ground = agency_server::verbs::ground(data_root).await?;
  let caller = live_claude::runner_run().map_or(Caller::Outside, Caller::Job);

  paid_calls::paid_calls(&ground, &caller, asked, agency_server::now_ms()).await
}

async fn token(data_root: &std::path::Path, account: &str, paste: bool) -> Result<Answer, VerbError> {
  let db = agency_server::verbs::store(data_root).await?;

  claude_token::claude_token(&db, data_root, account, paste).await
}

async fn reloaded(data_root: &std::path::Path, paths: &[String], now: bool) -> Result<Answer, VerbError> {
  if paths.is_empty() {
    return Err(VerbError::Refused(reload::RELOAD_USAGE.to_owned()));
  }

  let ground = agency_server::verbs::ground(data_root).await?;
  let tree = code_tree();
  let here = std::env::current_dir().unwrap_or_default();
  let places = reload::Places {
    brain: data_root.join("brain"),
    deploy: deploy_link(),
    checkouts: vec![ground.source.clone()],
    here,
    tree,
  };
  reload::reload(&ground.db, &places, paths, now).await.map(Answer::from)
}

async fn verdict(data_root: &std::path::Path, asked: &OvertimeAsked) -> Result<Answer, VerbError> {
  let ground = agency_server::verbs::ground(data_root).await?;

  overtime::overtime(&ground, asked).await
}
