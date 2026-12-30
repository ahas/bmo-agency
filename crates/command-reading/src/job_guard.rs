//! The job guard: what agency's shell hook refuses of a shell command on a line whose programs are jobs'
//! (docs/live-claude-guard.md). It refuses, in this order, what no opening lets through — Claude Code in
//! print mode, a removal the CLI would stop on, a shell habit that stalls a job, a command that prints a
//! saved value, a search over the whole machine, a command that would spend on a paid key without a permit, a
//! change to the statement document the job's item does not open, a write into another
//! worker's checkout, a write of a file an umbrella's folder tracks — then a heavy command
//! started outside the testbed, then a command that starts Claude Code, writes into its session records, forks
//! a session or puts words into a pane, unless the job has opened the live-Claude guard for itself, in which
//! case the command is recorded against the opening and let through. Of a file tool's write it refuses the
//! statement document, another worker's checkout and an umbrella's tracked files, and before an `Edit` or a
//! `MultiEdit` runs it refuses arguments that cannot work.
//!
//! Where the job's send holds a browser mark it also refuses, before the testbed's reading, a look at a screen
//! the send may not take, and counts the looks it lets through.
//!
//! What it needs beyond the command's text it asks of its ground: the testbed's reading of the line, the
//! configuration directories of the accounts, the job's opening, the other workers' checkouts and whether the
//! job's item reviews a pull request. A ground that cannot answer lets a command through, but for the last:
//! without that answer the code under review is refused like any old code.

use serde_json::{Map, Value};

use super::ShellCall;
use super::browser::{self, BrowserMark, Look};
use super::habits::habit_refusal;
use super::paid_keys::{self, PaidKey, paid_key_refusal};
use super::reading::shortly;
use super::records::{CliRecords, command_refusal, print_mode_refusal};
use super::removal::removal_refusal;
use super::reviewed::{Review, is_reviewed};
use super::saved_values::print_refusal;
use super::testbed::{Classified, testbed_refusal};
use super::unread::unread_refusal;
use super::wide_search::search_refusal;
use super::writes::{
  Checkouts, DeployTree, Standing, deploy_command_write, deploy_file_write, foreign_command_write,
  foreign_file_write, foreign_refusal, may_write, sealed_command_write, sealed_file_write, sealed_refusal,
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
  /// What git answers in `folder`, or why it failed.
  fn git(&self, folder: &str, args: &[&str]) -> Result<String, String>;
  /// The browser mark of the job's send, or none where no send of it wrote one.
  fn browser_mark(&self) -> impl Future<Output = Option<BrowserMark>>;
  /// One run more of each screen and browser file a command let through looks at, under its call; or, counting
  /// nothing, the one of them another command took as often as the send may since the mark was read.
  fn take_browser(&self, call: Option<&str>, ran: &[String]) -> impl Future<Output = Option<String>>;
  /// The deploy tree of every repository agency holds a checkout of on this machine, as its testbed declaration
  /// names it; none where the store cannot be read.
  fn deploy_trees(&self) -> impl Future<Output = Vec<DeployTree>> {
    async { Vec::new() }
  }
  /// Every paid key's file with the models it pays for, as the gateway's members and the store name them.
  fn paid_keys(&self) -> impl Future<Output = Vec<PaidKey>> {
    async { Vec::new() }
  }
  /// What the job's item says of the code it reviews; none for an item that reviews no pull request, and where
  /// the job or its item cannot be read.
  fn review(&self) -> impl Future<Output = Option<Review>> {
    async { None }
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

/// What a refusal of a supervisor's write into a deploy tree says.
pub fn deploy_refusal(tree: &DeployTree, why: &str) -> String {
  format!(
    "refused: {why} — {root} is where {repository} stands live, and a supervisor never writes into a deploy tree by hand: a change goes live once it has landed on main, with its repository's batch deployment, through the testbed's hosted deploy tool (docs/live-claude-guard.md, 「A supervisor never writes into a deploy tree」).",
    root = tree.root,
    repository = tree.repository,
  )
}

/// Why a supervisor's shell command or file tool's call may not run as asked, or nothing: a command the CLI
/// would stop on a confirmation before, a search over the whole machine, a write into a deploy tree of a repository agency holds, or a change
/// through git there. Nothing opens it.
pub async fn supervisor_refusal(
  command: Option<&str>,
  path: Option<&str>,
  home: &str,
  cwd: Option<&str>,
  ground: &impl JobGround,
) -> Option<String> {
  if let Some(refused) = command.and_then(|command| {
    removal_refusal(command)
      .or_else(|| unread_refusal(command))
      .or_else(|| search_refusal(command, home, cwd))
  }) {
    return Some(refused);
  }

  let standing = Standing {
    at: cwd.map(str::to_owned),
    home: home.to_owned(),
  };
  let trees = ground.deploy_trees().await;

  if let Some(path) = path
    && let Some(tree) = deploy_file_write(path, &trees)
  {
    return Some(deploy_refusal(tree, "it edits a file there"));
  }

  let (tree, why) = deploy_command_write(command?, &trees, &standing)?;

  Some(deploy_refusal(tree, &why))
}

/// What a refusal of a command the job has not opened the live-Claude guard for says.
pub fn live_claude_refusal(refused: &str) -> String {
  format!(
    "refused before this job has said what for: {refused}, which writes a whole prefix to the cache again. To open it for this job: bmo live-claude --purpose '<what you measure and why>'. Nobody is asked; every run it lets through is recorded and the count goes into the item's report (docs/live-claude-guard.md, 「A job opens it by saying what for」)."
  )
}

/// Whether a job's shell may run this command as written: the refusal saying why not, or what the job is told
/// beside a command let through, if anything; `home` is the home the command's paths are spelled under, and
/// `cwd` the directory the shell stands in, where the hook was handed one.
pub async fn job_verdict(
  command: &str,
  call: ShellCall,
  call_id: Option<&str>,
  home: &str,
  cwd: Option<&str>,
  ground: &impl JobGround,
) -> Result<Option<String>, String> {
  if let Some(refused) = print_mode_refusal(command)
    .or_else(|| removal_refusal(command))
    .or_else(|| habit_refusal(command, call))
    .or_else(|| print_refusal(command, home, cwd))
    .or_else(|| search_refusal(command, home, cwd))
  {
    return Err(refused);
  }

  let standing = Standing {
    at: cwd.map(str::to_owned),
    home: home.to_owned(),
  };
  // Before anything an opening lets through; the keys are asked for only where the run could spend on one.
  let judged = paid_keys::judged(command, &standing);

  if judged.may_spend()
    && let Some(refused) = paid_key_refusal(&judged, &ground.paid_keys().await)
  {
    return Err(refused);
  }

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
    return Err(refused);
  }

  // Judged before the testbed's reading, so a command the send may not run is not first told how to run it.
  let ran = match look_verdict(browser::looks(command, &standing), ground).await {
    Ok(ran) => ran,
    Err(refused) => return Err(refused),
  };

  let classified = ground.classify(command).await;

  if let Some(refused) = classified.as_ref().and_then(testbed_refusal) {
    return Err(refused);
  }

  // Which accounts there are is the store's, asked only where the text could name their records at all.
  let dirs = match command.contains(RECORDS_WORD) {
    true => ground.config_dirs().await,
    false => vec![],
  };
  let opening = match command_refusal(command, &CliRecords::of(&dirs, home)) {
    Some(refused) => match ground.opening().await {
      Some(opening) => Some(opening),
      None => return Err(live_claude_refusal(&refused)),
    },
    None => None,
  };

  // Counted last, so a command refused for anything is no look; and before the opening is recorded, so one
  // refused here runs on no opening.
  if !ran.is_empty()
    && let Some(past) = ground.take_browser(call_id, &ran).await
  {
    return Err(browser::again_refusal(&past));
  }

  if let Some(opening) = opening {
    ground
      .record(opening, &format!("shell: {}", command.chars().take(200).collect::<String>()))
      .await;
  }

  Ok(classified.and_then(|classified| classified.stays))
}

// What the command's looks count as, or why the send may not take one. The store is asked only where the command
// looks at all, the checkouts only where a look stands somewhere, and the job's item only where a review could
// let a look through.
async fn look_verdict(looks: Vec<Look>, ground: &impl JobGround) -> Result<Vec<String>, String> {
  if looks.is_empty() {
    return Ok(Vec::new());
  }

  let Some(mark) = ground.browser_mark().await else {
    return Ok(Vec::new());
  };
  let stands = looks.iter().any(|look| look.standing_at().is_some());
  let own = match stands {
    true => ground.checkouts().await.own,
    false => Vec::new(),
  };
  let review = match stands || looks.iter().any(|look| matches!(look, Look::OldCode { .. })) {
    true => ground.review().await,
    false => None,
  };

  let git = |folder: &str, args: &[&str]| ground.git(folder, args);

  browser::verdict(&looks, &mark, &own, |folder, commit| {
    review.as_ref().is_some_and(|review| is_reviewed(folder, commit, review, &git))
  })
}
