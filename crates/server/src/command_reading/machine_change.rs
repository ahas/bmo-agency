//! A supervisor's command that installs or kills on the operations machine (docs/live-claude-guard.md, 「A
//! supervisor installs and kills only in the owner's turn」): read as the guard reads every command, it is refused
//! outside a turn of the owner's own, and nobody is asked.

use super::reading::{Run, program_of, read_command, shell_text, shortly};
use super::shell;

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

  // A pip named by its path in an environment's own `bin` installs into that environment alone.
  if program.starts_with("pip") && own_environment(&run.word) {
    return None;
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

// Whether a program's word names it by its path in an environment's own `bin`, such as a virtualenv's: a `bin`
// folder that is none of the machine's own, those under the root, `/usr`, `/usr/local` and a home's `.local`.
fn own_environment(word: &str) -> bool {
  let path = std::path::Path::new(word);
  let Some(bin) = path
    .parent()
    .filter(|dir| word.contains('/') && dir.file_name().is_some_and(|name| name == "bin"))
  else {
    return false;
  };
  let root = bin.parent().map(|root| root.to_string_lossy().into_owned()).unwrap_or_default();

  !root.is_empty() && !["/", "/usr", "/usr/local"].contains(&root.as_str()) && !root.ends_with("/.local")
}

/// Why a supervisor's command is refused, or nothing: one that installs for the machine or stops a process.
pub fn refused(command: &str) -> Option<String> {
  let what = machine_change(command)?;
  let named = shortly(command);

  Some(format!(
    "refused: {named} — {what}, and on the operations machine that step opens only where the owner's own message \
     asked for it in this turn; install into an environment of your own instead, a virtualenv under your scratchpad \
     run by its own bin/pip, or leave the step to the owner (docs/live-claude-guard.md, 「A supervisor installs and \
     kills only in the owner's turn」)."
  ))
}
