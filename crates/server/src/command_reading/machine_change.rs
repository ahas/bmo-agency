//! A supervisor's command that installs or kills on the operations machine (docs/live-claude-guard.md, 「A
//! supervisor installs and kills only on the owner's approval」): read as the guard reads every command, it runs
//! only once the owner chose to run it, asked as a question of the job service, the same confirmation `node_exec`
//! asks of a command on a node.

use super::job_guard::JobGround;
use super::reading::{Run, program_of, read_command, shell_text, shortly};
use super::shell;

/// The choice that runs the command, and the one that does not, as `node_exec` words them.
pub const RUN: &str = "Run it";
pub const SKIP: &str = "Do not run it";

/// The variable a supervisor sets in front of a command to name the question that approved it.
pub const APPROVAL: &str = "BMO_APPROVAL";

// The programs that stop a process whatever their arguments.
const KILLERS: [&str; 5] = ["kill", "pkill", "killall", "xkill", "skill"];

// The package managers of the system, each with the verbs that install, remove or upgrade a package.
const SYSTEM_PACKAGES: [(&str, &[&str]); 9] = [
  (
    "apt",
    &[
      "install",
      "reinstall",
      "remove",
      "purge",
      "upgrade",
      "full-upgrade",
      "dist-upgrade",
      "autoremove",
    ],
  ),
  (
    "apt-get",
    &["install", "reinstall", "remove", "purge", "upgrade", "dist-upgrade", "autoremove"],
  ),
  ("dnf", &["install", "reinstall", "remove", "erase", "upgrade", "update", "downgrade"]),
  ("yum", &["install", "reinstall", "remove", "erase", "upgrade", "update", "downgrade"]),
  ("zypper", &["install", "in", "remove", "rm", "update", "up", "dist-upgrade", "dup"]),
  ("snap", &["install", "remove", "refresh", "revert"]),
  ("flatpak", &["install", "uninstall", "update"]),
  ("brew", &["install", "reinstall", "uninstall", "remove", "upgrade"]),
  ("pacman", &["-S", "-R", "-U", "-Syu", "-Su", "-Rs", "-Rns"]),
];

// The language package managers, whose install puts a program on the machine, each with the verbs that do.
const TOOL_PACKAGES: [(&str, &[&str]); 7] = [
  ("pip", &["install", "uninstall"]),
  ("pip3", &["install", "uninstall"]),
  ("pipx", &["install", "uninstall", "upgrade", "reinstall"]),
  ("cargo", &["install", "uninstall"]),
  ("gem", &["install", "uninstall", "update"]),
  ("go", &["install"]),
  ("make", &["install", "uninstall"]),
];

// The JavaScript package managers install onto the machine only globally.
const GLOBAL_PACKAGES: [&str; 4] = ["npm", "pnpm", "yarn", "bun"];

// What one simple command does to the machine that needs the owner's approval, none where it does neither.
fn changes(run: &Run) -> Option<String> {
  let verb = |verbs: &[&str]| run.args.iter().find(|arg| verbs.contains(&arg.as_str())).cloned();
  let program = run.program.as_str();

  if KILLERS.contains(&program)
    || (program == "fuser" && run.args.iter().any(|arg| arg.starts_with('-') && arg.contains('k')))
    || (program == "systemctl" && verb(&["kill", "stop"]).is_some())
  {
    return Some(format!("it stops a process ({program})"));
  }

  if program == "dpkg" || program == "rpm" {
    let installs = ["-i", "--install", "-r", "--remove", "-P", "--purge", "-U", "-e", "--erase"];

    return verb(&installs).map(|verb| format!("it installs or removes a package ({program} {verb})"));
  }

  if let Some((_, verbs)) = SYSTEM_PACKAGES.iter().chain(&TOOL_PACKAGES).find(|(name, _)| *name == program)
  {
    return verb(verbs).map(|verb| format!("it installs or removes a package ({program} {verb})"));
  }

  if program == "uv" && run.args.first().is_some_and(|arg| arg == "tool") {
    return verb(&["install", "uninstall", "upgrade"])
      .map(|verb| format!("it installs a tool (uv tool {verb})"));
  }

  let global = run.args.iter().any(|arg| arg == "-g" || arg == "--global");

  if GLOBAL_PACKAGES.contains(&program) && global {
    return verb(&["install", "i", "add", "remove", "uninstall", "rm", "update", "upgrade"])
      .map(|verb| format!("it installs a package for the whole machine ({program} {verb} -g)"));
  }

  None
}

/// What the command does that runs only on the owner's approval, none where it neither installs nor stops a
/// process: every simple command it runs is read, a shell's `-c` text among them.
pub fn machine_change(command: &str) -> Option<String> {
  read_command(command).commands.iter().find_map(|segment| {
    let run = program_of(&segment.words)?;

    changes(&run).or_else(|| {
      shell::SHELLS
        .contains(&run.program.as_str())
        .then(|| shell_text(&run).and_then(|text| machine_change(text)))
        .flatten()
    })
  })
}

/// The command a supervisor asked to run and the question it names as its approval: a leading `BMO_APPROVAL=<n>`
/// taken off.
pub fn approval_of(command: &str) -> (&str, Option<i64>) {
  let trimmed = command.trim_start();

  let Some(rest) = trimmed.strip_prefix(APPROVAL).and_then(|rest| rest.strip_prefix('=')) else {
    return (command, None);
  };
  let (number, asked) = rest.split_once(char::is_whitespace).unwrap_or((rest, ""));

  match number.parse() {
    Ok(id) => (asked.trim_start(), Some(id)),
    Err(_) => (command, None),
  }
}

/// Why the question recommends not running the command, said with the recommendation when its due time settles it.
pub const SKIP_WHY: &str =
  "A command that installs or stops a process waits until the owner chooses to run it.";

/// The question put to the owner for a supervisor's command (the job service's `POST /questions`): asked in the
/// supervisor's name with the command's words, its two choices, addressed to the person, and recommending the
/// choice that does not run it as the service's pair of an answer and why.
pub fn owner_question(asker: &str, text: &str) -> serde_json::Value {
  serde_json::json!({
    "askerName": asker,
    "text": text,
    "choices": [RUN, SKIP],
    "addressee": "person",
    "recommendation": { "answer": SKIP, "why": SKIP_WHY },
  })
}

/// The question's words for a supervisor's command, which an approval must still read as it did.
pub fn asked_text(command: &str) -> String {
  format!("Run this command in a supervisor's shell on the operations machine?\n\n{command}")
}

/// Why a supervisor's command may not run yet, or nothing: one that installs or stops a process runs only on the
/// owner's choice to run it, asked as a question the first time, and once the command names that question answered
/// so.
pub async fn unconfirmed(command: &str, ground: &impl JobGround) -> Option<String> {
  let (asked, approval) = approval_of(command);
  let what = machine_change(asked)?;
  let text = asked_text(asked);
  let named = shortly(asked);
  let rule = "docs/live-claude-guard.md, 「A supervisor installs and kills only on the owner's approval」";

  match approval {
    None => Some(match ground.ask_owner(&ground.asker(), &text).await {
      Ok(id) => format!(
        "refused until the owner approves: {named} — {what}, and on the operations machine that runs only on his approval. Question #{id} asks him now; once he chose \"{RUN}\", run the same command again behind {APPROVAL}={id} ({rule})."
      ),
      Err(why) => format!(
        "refused: {named} — {what}, and on the operations machine that runs only on the owner's approval, which could not be asked: {why} ({rule})."
      ),
    }),
    Some(id) => match ground.owner_approves(id, &text).await {
      Ok(true) => None,
      Ok(false) => Some(format!(
        "refused: question #{id} has not approved {named}: it runs once the owner himself answered that very question \"{RUN}\" ({rule})."
      )),
      Err(why) => Some(format!("refused: question #{id} could not be read: {why} ({rule}).")),
    },
  }
}
