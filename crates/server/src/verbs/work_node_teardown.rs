//! An account's isolation node taken down (docs/account-isolation.md, 「Taking it down」): the setup's inverse. The
//! units this machine's user keeps for the node stopped; where the account's user stands, the system units its
//! programs run in stopped and its processes still left killed; its firewall table taken away; the user taken away
//! with its home and its group; and the node's folder under the data root and its workplace row. A part already
//! gone is nothing to do, and any node that is not an isolation node is refused.

use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;

use harness_machine::model_use::with_user_bus;
use harness_providers::Machine;
use policy::account_isolation::ACCOUNT_ISOLATION;
use sea_orm::ConnectionTrait;
use store::{one, run};

use super::VerbError;
use super::work_node::{captured, said_tail};
use super::work_node_setup::ShellRun;
use crate::account_isolation::{Isolation, machine_wants};
use crate::watches::links::{check_unit, link_unit, setup_unit, sync_unit};

/// How long the teardown waits for the account's user's processes to end once they are killed.
const PROCESSES_END_WITHIN: Duration = Duration::from_secs(10);

/// What nft says of a table that does not stand.
const NO_TABLE: &str = "No such file or directory";

/// What a line of useradd's, userdel's or groupdel's holds, both parts, where another holds a lock of the user
/// list's files; each takes every lock it needs before it writes, so one refused so has changed nothing.
const LOCKED: [&str; 2] = ["cannot lock ", "try again later"];

/// How long a program refused for the user list's lock rests before it is run again.
const LOCK_PAUSE: Duration = Duration::from_millis(200);

/// What a teardown may reach of this machine: all of it, or, on a test's server, which stands no user, what agency
/// keeps of the node alone — its folder and its row (docs/account-isolation.md, 「Taking it down」).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reach {
  Machine,
  StoreAlone,
}

impl Reach {
  /// The reach of a process on the machine given: a test's ground, which names a test's home, reaches none of the
  /// machine's users, units or firewall.
  pub fn of(machine: &Machine) -> Self {
    if crate::door::guard::names_test_home(machine) {
      Self::StoreAlone
    } else {
      Self::Machine
    }
  }
}

/// What one teardown took.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TornDown {
  /// Whether the account's user stood and was taken away with its home.
  pub user: bool,
  /// Whether the user's firewall table stood and was taken away.
  pub firewall: bool,
  /// Whether the node's workplace row stood and was taken away.
  pub workplace: bool,
  /// What it did, a line each.
  pub lines: Vec<String>,
}

/// The isolation node a name stands for, or the refusal of any other node.
pub fn isolation_of(node: &str) -> Result<Isolation, VerbError> {
  match Isolation::of_node(node) {
    Some(isolation) if account_user(&isolation.user) => Ok(isolation),
    _ => Err(VerbError::Refused(format!(
      "{node} is no account's isolation node, {}<id>; only an isolation node is taken down",
      ACCOUNT_ISOLATION.node_prefix
    ))),
  }
}

/// Whether a system user's name is an isolation node's own: the policy's prefix and an account's digits, so nothing
/// the teardown takes is ever the owner's user or another user of the system.
pub fn account_user(user: &str) -> bool {
  user
    .strip_prefix(&ACCOUNT_ISOLATION.user_prefix)
    .is_some_and(|digits| !digits.is_empty() && digits.bytes().all(|byte| byte.is_ascii_digit()))
}

/// Whether the account's user stands on this machine, as the reach given sees it.
pub async fn user_stands(reach: Reach, user: &str) -> bool {
  reach == Reach::Machine && uid_of(user).await.is_some()
}

/// Whether the node's workplace row stands.
pub async fn workplace_stands<C: ConnectionTrait>(db: &C, node: &str) -> Result<bool, crate::Refusal> {
  Ok(
    one(db, r#"SELECT 1 AS "one" FROM "node_workplaces" WHERE "node" = $1"#, vec![node.into()])
      .await?
      .is_some(),
  )
}

/// Where this machine keeps what it knows of a node, under the data root.
pub fn node_folder(data_root: &Path, node: &str) -> PathBuf {
  data_root.join("nodes").join(node)
}

/// The units this machine's user keeps for a node — its link, its setup, its check and its sync — stopped; a unit
/// that does not run is nothing to do.
pub async fn stop_node_units(node: &str) {
  for unit in [link_unit(node), setup_unit(node), check_unit(node), sync_unit(node)] {
    let mut command = std::process::Command::new("systemctl");

    command
      .args(["--user", "stop", &format!("{unit}.service")])
      .stdin(Stdio::null())
      .stdout(Stdio::null())
      .stderr(Stdio::null());
    with_user_bus(&mut command);

    let _ = tokio::process::Command::from(command).status().await;
  }
}

/// What this machine keeps of a node taken away: its folder under the data root and its workplace row; whether the
/// row stood.
pub async fn forget_node<C: ConnectionTrait>(
  db: &C,
  data_root: &Path,
  node: &str,
) -> Result<bool, VerbError> {
  let folder = node_folder(data_root, node);

  match std::fs::remove_dir_all(&folder) {
    Ok(()) => {}
    Err(why) if why.kind() == std::io::ErrorKind::NotFound => {}
    Err(why) => return Err(VerbError::Refused(format!("{}: {why}", folder.display()))),
  }

  Ok(run(db, r#"DELETE FROM "node_workplaces" WHERE "node" = $1"#, vec![node.into()]).await? > 0)
}

/// The node taken out of the links watch's hands: its workplace row marked as being taken down, so the watch, which
/// stands the link of a ready workplace and stands up again an account's workplace that is not ready once its while
/// has passed, does neither while the teardown goes (docs/account-isolation.md, 「Taking it down」); whether a row
/// stood.
pub async fn withdraw<C: ConnectionTrait>(db: &C, node: &str) -> Result<bool, VerbError> {
  let at = chrono::Utc::now().timestamp();

  Ok(
    run(
      db,
      r#"UPDATE "node_workplaces" SET "state" = $1, "detail" = NULL, "checked_at" = $2, "updated_at" = $2 WHERE "node" = $3"#,
      vec![TAKEN_DOWN.into(), at.into(), node.into()],
    )
    .await?
      > 0,
  )
}

/// The state a workplace row holds while its node is taken down: no state the watch takes as ready.
pub const TAKEN_DOWN: &str = "removing";

/// An isolation node taken down whole, each part that does not stand passed over.
pub async fn tear_down<C: ConnectionTrait>(
  db: &C,
  data_root: &Path,
  node: &str,
  reach: Reach,
) -> Result<TornDown, VerbError> {
  let isolation = isolation_of(node)?;
  let mut done = TornDown::default();

  withdraw(db, node).await?;

  if reach == Reach::Machine {
    stop_node_units(node).await;

    let wants = machine_wants();

    let uid = uid_of(&isolation.user).await;

    if let Some(uid) = uid {
      if !wants.is_empty() {
        return Err(VerbError::Refused(format!(
          "{node}: the user {} could not be taken away: {}",
          isolation.user,
          wants.join("; ")
        )));
      }

      end_processes(&isolation, uid).await.map_err(VerbError::Refused)?;
    }

    // A table stands only where the sandbox stood it, which needs what the machine would want for it. It goes
    // before the user, so no table outlives the user whose id it is keyed on, which a later user may be given.
    if wants.is_empty() {
      done.firewall = drop_firewall(&isolation.user).await.map_err(VerbError::Refused)?;

      if done.firewall {
        done.lines.push(format!("{node}: its firewall table was taken away"));
      }
    }

    take_user(&isolation, uid.is_some(), &mut done).await.map_err(VerbError::Refused)?;
  }

  done.workplace = forget_node(db, data_root, node).await?;

  if done.workplace {
    done.lines.push(format!("{node}: its workplace is no longer one"));
  }

  if done.lines.is_empty() {
    done.lines.push(format!("{node}: nothing of it stood"));
  }

  Ok(done)
}

// The account's user taken away where it stands, else what a removal broken half-way left of it: its home and its
// group, each said on a line.
async fn take_user(isolation: &Isolation, stands: bool, done: &mut TornDown) -> Result<(), String> {
  let node = &isolation.node;
  let group_left = if stands {
    let group_left = remove_user(isolation).await?;

    done.user = true;
    done
      .lines
      .push(format!("{node}: the user {} was taken away with its home", isolation.user));
    group_left
  } else {
    if remove_home(isolation).await? {
      done.lines.push(format!("{node}: the home its user left standing was taken away"));
    }

    remove_group(isolation).await?
  };

  if group_left {
    done.lines.push(format!("{node}: the group its user left standing was taken away"));
  }

  Ok(())
}

/// The user's numeric id, where it stands.
pub(crate) async fn uid_of(user: &str) -> Option<u32> {
  let done = tokio::process::Command::new("id")
    .args(["-u", user])
    .stdin(Stdio::null())
    .stderr(Stdio::null())
    .output()
    .await
    .ok()?;

  done
    .status
    .success()
    .then(|| String::from_utf8_lossy(&done.stdout).trim().parse().ok())?
}

// The ids of the processes running as a user, read off the proc files.
fn processes_of(uid: u32) -> Vec<u32> {
  let Ok(entries) = std::fs::read_dir("/proc") else {
    return vec![];
  };

  entries
    .filter_map(Result::ok)
    .filter_map(|entry| entry.file_name().to_str()?.parse::<u32>().ok())
    .filter(|pid| {
      std::fs::read_to_string(format!("/proc/{pid}/status")).is_ok_and(|status| {
        status
          .lines()
          .find_map(|line| line.strip_prefix("Uid:"))
          .and_then(|ids| ids.split_whitespace().next())
          .and_then(|real| real.parse::<u32>().ok())
          == Some(uid)
      })
    })
    .collect()
}

// The system units the processes given run in, each once: a sandbox is a transient unit of the system's.
fn units_of(pids: &[u32]) -> Vec<String> {
  let mut units: Vec<String> = pids
    .iter()
    .filter_map(|pid| std::fs::read_to_string(format!("/proc/{pid}/cgroup")).ok())
    .flat_map(|groups| {
      groups
        .lines()
        .filter_map(|line| {
          let path = line.rsplit(':').next()?;
          let unit = path.strip_prefix("/system.slice/")?.split('/').next()?;

          (unit.ends_with(".service") || unit.ends_with(".scope")).then(|| unit.to_owned())
        })
        .collect::<Vec<_>>()
    })
    .collect();

  units.sort();
  units.dedup();
  units
}

// One program run as root, by its path.
pub(super) fn root_command(program: &str, args: &[&str]) -> tokio::process::Command {
  let mut command = tokio::process::Command::new("sudo");

  command.arg("-n").arg(program).args(args);
  command
}

async fn as_root(program: &str, args: &[&str]) -> ShellRun {
  captured(root_command(program, args)).await
}

/// How long a program that changes the user list is run again while the list is locked.
pub fn user_lock_within() -> Duration {
  Duration::from_secs(ACCOUNT_ISOLATION.user_lock_seconds)
}

/// A program that changes the system's user list, run again while another holds the list's lock and until the time
/// given has passed, each run a command made anew; how its last run ended. Any other failure is not run again.
pub async fn past_user_lock(within: Duration, command: impl Fn() -> tokio::process::Command) -> ShellRun {
  let bound = tokio::time::Instant::now() + within;

  loop {
    let mut next = command();

    // The words that tell a lock are the program's own, which a locale would translate.
    next.env("LC_ALL", "C");

    let ran = captured(next).await;
    let locked =
      ran.code != 0 && ran.stderr.lines().any(|line| LOCKED.iter().all(|part| line.contains(part)));

    if !locked {
      return ran;
    }

    tokio::time::sleep(LOCK_PAUSE).await;

    if tokio::time::Instant::now() >= bound {
      return ran;
    }
  }
}

// The user's programs ended: the system units they run in stopped, and its processes still left killed and waited
// on. Done only once no process of the user is left.
async fn end_processes(isolation: &Isolation, uid: u32) -> Result<(), String> {
  let programs = &ACCOUNT_ISOLATION.user_programs;
  let user = isolation.user.as_str();

  if !account_user(user) {
    return Err(format!("{user} is no isolation node's user"));
  }

  let units = units_of(&processes_of(uid));

  // A unit already collected, whose processes outlived its main one, is not loaded to stop: the kill below takes
  // what is left of it, so a stop that is refused is nothing to wait on.
  if !units.is_empty() {
    let mut args = vec!["stop", "--"];

    args.extend(units.iter().map(String::as_str));
    as_root(&programs.systemctl, &args).await;
  }

  // pkill ends with 1 where no process matched, which is nothing to do.
  let killed = as_root(&programs.pkill, &["-KILL", "-u", user]).await;

  if killed.code > 1 {
    return Err(format!("the processes of {user} could not be killed: {}", said_tail(&killed.stderr)));
  }

  let bound = tokio::time::Instant::now() + PROCESSES_END_WITHIN;

  while !processes_of(uid).is_empty() {
    if tokio::time::Instant::now() >= bound {
      return Err(format!("the processes of {user} did not end once killed"));
    }

    tokio::time::sleep(Duration::from_millis(100)).await;
  }

  Ok(())
}

// The user taken away with its home, once its programs have ended. Done only once the user, its home and its group
// no longer stand; whether its group stood on after the user and was taken away by itself.
async fn remove_user(isolation: &Isolation) -> Result<bool, String> {
  let user = isolation.user.as_str();

  if !account_user(user) {
    return Err(format!("{user} is no isolation node's user"));
  }

  let userdel = ACCOUNT_ISOLATION.user_programs.userdel.as_str();
  let removed = past_user_lock(user_lock_within(), || root_command(userdel, &["--remove", user])).await;

  // A user taken away whose home stood on, a folder laid in it meanwhile, has its home taken away by itself.
  if uid_of(user).await.is_none() {
    remove_home(isolation).await?;
  }

  if uid_of(user).await.is_some() || isolation.home.symlink_metadata().is_ok() {
    return Err(format!(
      "the user {user} could not be taken away with its home: {}",
      said_tail(&removed.stderr)
    ));
  }

  remove_group(isolation).await
}

// Whether a system group of the name stands; getent ends with 2 where none does.
async fn group_stands(group: &str) -> Result<bool, String> {
  let mut command = tokio::process::Command::new("getent");

  command.args(["group", group]);

  let asked = captured(command).await;

  match asked.code {
    0 => Ok(true),
    2 => Ok(false),
    _ => Err(format!("the group {group} could not be looked up: {}", said_tail(&asked.stderr))),
  }
}

// The group of an isolation node's user, named after it, taken away where it stands with no user left, as a removal
// broken between the user list's two files leaves it; whether it stood.
async fn remove_group(isolation: &Isolation) -> Result<bool, String> {
  let group = isolation.user.as_str();

  if !account_user(group) {
    return Err(format!("{group} is no isolation node's group"));
  }

  if !group_stands(group).await? {
    return Ok(false);
  }

  let groupdel = ACCOUNT_ISOLATION.user_programs.groupdel.as_str();
  let removed = past_user_lock(user_lock_within(), || root_command(groupdel, &[group])).await;

  if group_stands(group).await? {
    return Err(format!("the group {group} could not be taken away: {}", said_tail(&removed.stderr)));
  }

  Ok(true)
}

// The home of an isolation node's user taken away where it stands with no user left to own it, run as root by the
// policy's path, never across a mount and never through a link; whether it stood.
async fn remove_home(isolation: &Isolation) -> Result<bool, String> {
  let user = isolation.user.as_str();

  if !account_user(user) {
    return Err(format!("{user} is no isolation node's user"));
  }

  let Ok(meta) = isolation.home.symlink_metadata() else {
    return Ok(false);
  };

  if !meta.file_type().is_dir() {
    return Err(format!("{} is no folder, so it is left as it stands", isolation.home.display()));
  }

  let home = isolation.home.display().to_string();
  let removed =
    as_root(&ACCOUNT_ISOLATION.user_programs.rm, &["-r", "--one-file-system", "--", &home]).await;

  if isolation.home.symlink_metadata().is_ok() {
    return Err(format!("the home {home} could not be taken away: {}", said_tail(&removed.stderr)));
  }

  Ok(true)
}

/// An isolation node's user's firewall table, named after the user, taken away; whether it stood.
pub(crate) async fn drop_firewall(user: &str) -> Result<bool, String> {
  if !account_user(user) {
    return Err(format!("{user} is no isolation node's user"));
  }

  let dropped = as_root(&ACCOUNT_ISOLATION.user_programs.nft, &["delete", "table", "inet", user]).await;

  match dropped.code {
    0 => Ok(true),
    _ if dropped.stderr.contains(NO_TABLE) => Ok(false),
    _ => Err(format!(
      "the firewall table of {user} could not be taken away: {}",
      said_tail(&dropped.stderr)
    )),
  }
}
