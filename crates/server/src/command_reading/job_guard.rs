//! The job guard: what agency's shell hook refuses of a shell command on a line whose programs are jobs'
//! (docs/live-claude-guard.md). It refuses, in this order, what no opening lets through — Claude Code in
//! print mode, a removal the CLI would stop on, a shell habit that stalls a job, a command that prints a
//! saved value, a change to the statement document the job's item does not open, a write into another
//! worker's checkout, a write of a file an umbrella's folder tracks — then a heavy command
//! started outside the testbed, then a command that starts Claude Code, writes into its session records, forks
//! a session or puts words into a pane, unless the job has opened the live-Claude guard for itself, in which
//! case the command is recorded against the opening and let through. Of a file tool's write it refuses the
//! statement document, another worker's checkout and an umbrella's tracked files, and before an `Edit` or a
//! `MultiEdit` runs it refuses arguments that cannot work.
//!
//! What it needs beyond the command's text it asks of its ground: the testbed's reading of the line, the
//! configuration directories of the accounts, the job's opening and the other workers' checkouts. A ground that
//! cannot answer lets a command through.

use serde_json::{Map, Value};

use super::ShellCall;
use super::habits::habit_refusal;
use super::reading::shortly;
use super::records::{CliRecords, command_refusal, print_mode_refusal};
use super::removal::removal_refusal;
use super::saved_values::print_refusal;
use super::testbed::{Classified, testbed_refusal};
use super::writes::{
  Checkouts, DeployTree, ForeignCheckout, Standing, deploy_command_write, deploy_file_write,
  foreign_command_write, foreign_file_write, foreign_refusal, may_write, sealed_command_write,
  sealed_file_write, sealed_refusal,
};

/// The file tools that write, whose calls the guard reads for the file they name, and for the passages an edit
/// hands.
pub const FILE_WRITERS: [&str; 4] = ["Edit", "Write", "MultiEdit", "NotebookEdit"];

/// The word every account's record directory ends in: a command that writes into one names it in its text.
const RECORDS_WORD: &str = "projects";

/// What the job guard asks beside the command's text.
pub trait JobGround {
  /// The testbed's reading of the line, or nothing where it cannot be asked.
  fn classify(&self, line: &str) -> impl Future<Output = Option<Classified>>;
  /// Every configuration directory a login keeps its session records under: the accounts' and the
  /// machine's own.
  fn config_dirs(&self) -> impl Future<Output = Vec<String>>;
  /// The latest live-Claude opening the job running this program made, or nothing.
  fn opening(&self) -> impl Future<Output = Option<i64>>;
  /// A command let through because of the opening, recorded against it.
  fn record(&self, opening: i64, what: &str) -> impl Future<Output = ()>;
  /// The job's own checkout and those it borrowed, every other worker's on the job's machine, and the files its
  /// own folder tracks where that is an umbrella's; none where the job or the store cannot be read.
  fn checkouts(&self) -> impl Future<Output = Checkouts>;
  /// Every code checkout agency holds on this machine, each as a checkout no supervisor writes in; none where the
  /// store cannot be read.
  fn code_checkouts(&self) -> impl Future<Output = Checkouts> {
    async { Checkouts::default() }
  }
  /// The deploy tree of every repository agency holds a checkout of on this machine, as its testbed declaration
  /// names it; none where the store cannot be read.
  fn deploy_trees(&self) -> impl Future<Output = Vec<DeployTree>> {
    async { Vec::new() }
  }
  /// Whether the turn this program carries now is the owner's own: privileged and answering messages. Not where
  /// it cannot be read.
  fn owner_turn(&self) -> impl Future<Output = bool> {
    async { false }
  }
}

// Whether a command's text could name a path of another checkout by itself: every spelling of one holds a slash
// or a tilde. A command holding neither still may by a relative word, read from where the shell stands, where it
// writes at all.
fn names_a_path(command: &str) -> bool {
  command.contains('/') || command.contains('~')
}

// Why the job may not write where the command or the file tool would, or nothing: another worker's checkout or an
// umbrella's own folder. The ground is asked only where the text names either.
async fn place_refusal(
  foreign: impl FnOnce(&Checkouts) -> Option<String>,
  may_name_checkout: bool,
  ground: &impl JobGround,
) -> Option<String> {
  if !may_name_checkout {
    return None;
  }

  let checkouts = ground.checkouts().await;

  foreign(&checkouts)
}

/// Why a job may not make this file tool's call on `path`, or nothing.
pub async fn file_refusal(path: &str, ground: &impl JobGround) -> Option<String> {
  place_refusal(
    |checkouts| {
      foreign_file_write(path, checkouts)
        .map(|checkout| foreign_refusal(checkout, "it edits a file there"))
        .or_else(|| sealed_file_write(path, checkouts).map(|(tree, why)| sealed_refusal(tree, &why)))
    },
    true,
    ground,
  )
  .await
}

/// Why this edit tool's call cannot work, read from the arguments it handed and from the file as it stands:
/// an edit names the passage it takes out of a file and the passage it leaves in its place, and a call that
/// names no file, or passages that are missing, alike, or nowhere in the file, or a
/// passage the file holds several times with nothing saying which, cannot do either. A `MultiEdit` is read
/// edit by edit, each passage looked for in the text the edits before it leave. Where the file cannot be read
/// at all the call is passed: the precheck refuses only what it can tell is wrong, and the tool's own read
/// answers the rest.
pub fn edit_refusal(tool: &str, input: &Map<String, Value>) -> Option<String> {
  let edits = match tool {
    "Edit" => vec![input],
    "MultiEdit" => input
      .get("edits")
      .and_then(Value::as_array)
      .map(|edits| edits.iter().filter_map(Value::as_object).collect())
      .unwrap_or_default(),
    _ => return None,
  };
  let file = match input.get("file_path").and_then(Value::as_str) {
    Some(file) if !file.trim().is_empty() => file,
    _ => return Some(EDIT_NO_FILE.to_owned()),
  };
  // The file's text: where it cannot be read — none there, or none readable — the precheck says nothing
  // and the call goes on to the tool's own answer. Only what the text itself refutes is refused.
  let mut text = std::fs::read_to_string(file).ok()?;

  for edit in edits {
    let Some(old) = passage(edit, "old_string") else {
      return Some(EDIT_NO_OLD.to_owned());
    };

    if old.is_empty() {
      return Some(EDIT_NO_OLD.to_owned());
    }

    let Some(new) = passage(edit, "new_string") else {
      return Some(EDIT_NO_NEW.to_owned());
    };

    if old == new {
      return Some(EDIT_ALIKE.to_owned());
    }

    {
      let named = shortly(old);
      let found = text.matches(old).count();

      if found == 0 {
        return Some(edit_unfound(file, &named));
      }

      if found > 1 && !edit.get("replace_all").and_then(Value::as_bool).unwrap_or(false) {
        return Some(edit_many(file, &named, found));
      }

      // Taken as it would land, so the next edit of a `MultiEdit` is looked for in the text this one leaves.
      text = if edit.get("replace_all").and_then(Value::as_bool).unwrap_or(false) {
        text.replace(old, new)
      } else {
        text.replacen(old, new, 1)
      };
    }
  }

  None
}

// One passage of an edit, as the call wrote it.
fn passage<'e>(edit: &'e Map<String, Value>, name: &str) -> Option<&'e str> {
  edit.get(name).and_then(Value::as_str)
}

/// Where the precheck's rule is stated, named by every refusal it makes.
const EDIT_DOC: &str = "(docs/live-claude-guard.md, 「What it refuses of a file tool」).";

const EDIT_NO_FILE: &str = concat!(
  "refused: the edit names no file to change: give the call the file_path of the file you mean to edit ",
  "(docs/live-claude-guard.md, 「What it refuses of a file tool」)."
);
const EDIT_NO_OLD: &str = concat!(
  "refused: the edit names no passage to take out of the file: read it again and hand the call the old_string ",
  "it holds now ",
  "(docs/live-claude-guard.md, 「What it refuses of a file tool」)."
);
const EDIT_NO_NEW: &str = concat!(
  "refused: the edit names no passage to leave in the file: hand the call the new_string that replaces the ",
  "passage, or an empty one to take the passage out ",
  "(docs/live-claude-guard.md, 「What it refuses of a file tool」)."
);
const EDIT_ALIKE: &str = concat!(
  "refused: the edit's two passages are the same text, so the call would change nothing ",
  "(docs/live-claude-guard.md, 「What it refuses of a file tool」)."
);

// Built by hand, as every guard refusal is: the file and the passage the precheck read are named in it.
fn edit_unfound(file: &str, old: &str) -> String {
  format!(
    "refused: {file} holds no {old} as it stands: read it again and edit the text it holds now {doc}",
    doc = EDIT_DOC,
  )
}

fn edit_many(file: &str, old: &str, found: usize) -> String {
  format!(
    "refused: {old} stands {found} times in {file} and the call names no replace_all, so it cannot tell which \
     to take: carry more of the file with the passage, or set replace_all {doc}",
    doc = EDIT_DOC,
  )
}

/// What a refusal of a supervisor's write into a code checkout says.
pub fn code_refusal(checkout: &ForeignCheckout, why: &str) -> String {
  format!(
    "refused: {why} — {cwd} is a checkout of {repository}, and a supervisor writes in a registered repository only where the owner's own message asked for it in this turn: a change of code is otherwise a job's. File it as an item with file_item and launch it, and its close lands it after the check (docs/live-claude-guard.md, 「A supervisor writes in a registered repository only in the owner's turn」).",
    cwd = checkout.cwd,
    repository = checkout.repository,
  )
}

/// What a refusal of a supervisor's write into a deploy tree says.
pub fn deploy_refusal(tree: &DeployTree, why: &str) -> String {
  format!(
    "refused: {why} — {root} is where {repository} stands live, and a supervisor writes there only where the owner's own message asked for it in this turn: a change otherwise lands through a job's close and goes live with its repository's batch deployment, through the testbed's hosted deploy tool (docs/live-claude-guard.md, 「A supervisor writes into a deploy tree only in the owner's turn」).",
    root = tree.root,
    repository = tree.repository,
  )
}

/// Why a supervisor's shell command or file tool's call may not run as asked, or nothing: a command that installs or
/// stops a process, then a write into a deploy tree or a code checkout agency holds, or a change through git there.
/// Each of them is let through in a turn of the owner's own, which the ground is asked only once one is decided.
pub async fn supervisor_refusal(
  command: Option<&str>,
  path: Option<&str>,
  home: &str,
  cwd: Option<&str>,
  ground: &impl JobGround,
) -> Option<String> {
  let refused = supervisor_rule(command, path, home, cwd, ground).await?;

  (!ground.owner_turn().await).then_some(refused)
}

// What the supervisor's rules say of the call, whoever's turn it is.
async fn supervisor_rule(
  command: Option<&str>,
  path: Option<&str>,
  home: &str,
  cwd: Option<&str>,
  ground: &impl JobGround,
) -> Option<String> {
  let standing = Standing {
    at: cwd.map(str::to_owned),
    home: home.to_owned(),
  };
  if let Some(command) = command
    && let Some(refused) = super::machine_change::refused(command)
  {
    return Some(refused);
  }

  let trees = ground.deploy_trees().await;

  if let Some(path) = path
    && let Some(tree) = deploy_file_write(path, &trees)
  {
    return Some(deploy_refusal(tree, "it edits a file there"));
  }

  if let Some(command) = command
    && let Some((tree, why)) = deploy_command_write(command, &trees, &standing)
  {
    return Some(deploy_refusal(tree, &why));
  }

  let checkouts = ground.code_checkouts().await;

  if checkouts.foreign.is_empty() {
    return None;
  }

  if let Some(path) = path {
    return foreign_file_write(path, &checkouts)
      .map(|checkout| code_refusal(checkout, "it edits a file there"));
  }

  let command = command?;

  if let Some((checkout, why)) = foreign_command_write(command, &checkouts, &standing) {
    return Some(code_refusal(checkout, &why));
  }

  // A push lands a checkout's commits without a close: refused where it names a code checkout or stands in one.
  let pushes = super::reading::read_command(command).commands.iter().any(|segment| {
    super::reading::program_of(&segment.words)
      .is_some_and(|run| run.program == "git" && run.args.iter().any(|arg| arg == "push"))
  });
  let inside = |checkout: &&ForeignCheckout| {
    command.contains(&checkout.cwd)
      || cwd.is_some_and(|at| at == checkout.cwd || at.starts_with(&format!("{}/", checkout.cwd)))
  };

  if pushes && let Some(checkout) = checkouts.foreign.iter().find(inside) {
    return Some(code_refusal(checkout, "it pushes that checkout's commits"));
  }

  None
}

/// What a refusal of a command the job has not opened the live-Claude guard for says.
pub fn live_claude_refusal(refused: &str) -> String {
  format!(
    "refused before this job has said what for: {refused}, which writes a whole prefix to the cache again. To open it for this job: bmo live-claude --purpose '<what you measure and why>'. Nobody is asked; every run it lets through is recorded and the count goes into the item's report (docs/live-claude-guard.md, 「A job opens it by saying what for」)."
  )
}

/// Why a job's shell may not run this command as written, or nothing; `home` is the home the command's
/// paths are spelled under, and `cwd` the directory the shell stands in, where the hook was handed one.
pub async fn job_refusal(
  command: &str,
  call: ShellCall,
  home: &str,
  cwd: Option<&str>,
  ground: &impl JobGround,
) -> Option<String> {
  if let Some(refused) = print_mode_refusal(command)
    .or_else(|| removal_refusal(command))
    .or_else(|| habit_refusal(command, call))
    .or_else(|| print_refusal(command, home, cwd))
  {
    return Some(refused);
  }

  let standing = Standing {
    at: cwd.map(str::to_owned),
    home: home.to_owned(),
  };

  if let Some(refused) = place_refusal(
    |checkouts| {
      foreign_command_write(command, checkouts, &standing)
        .map(|(checkout, why)| foreign_refusal(checkout, &why))
        .or_else(|| {
          sealed_command_write(command, checkouts, &standing).map(|(tree, why)| sealed_refusal(tree, &why))
        })
    },
    names_a_path(command) || (cwd.is_some() && may_write(command)),
    ground,
  )
  .await
  {
    return Some(refused);
  }

  if let Some(refused) = ground.classify(command).await.as_ref().and_then(testbed_refusal) {
    return Some(refused);
  }

  // Which accounts there are is the store's, asked only where the text could name their records at all.
  let dirs = match command.contains(RECORDS_WORD) {
    true => ground.config_dirs().await,
    false => vec![],
  };
  let refused = command_refusal(command, &CliRecords::of(&dirs, home))?;
  let Some(opening) = ground.opening().await else {
    return Some(live_claude_refusal(&refused));
  };

  ground
    .record(opening, &format!("shell: {}", command.chars().take(200).collect::<String>()))
    .await;

  None
}
