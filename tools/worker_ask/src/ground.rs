//! How far one `worker_ask` reaches on this machine, and the folder it may set a run to work in
//! (docs/account-isolation.md, 「A hosted entry's path」; docs/tools.md, 「The worker ask」).
//!
//! A worker run is the deployment's own hand at whatever folder it works in, so a folder the caller names is
//! judged before anything is made of it: the folders `GET /acting-account` of the receiver answers for the
//! account the call acts for, and nothing else. The way down from one of those folders is walked by holding
//! every folder of it and refusing a link at each step, so a link laid inside a folder leads nowhere out and
//! `..` climbs nothing. What the slot is handed is the place the made folder stands at, since a run reads it
//! in another process.
//!
//! A hand that keeps the machine whole names a folder the tool makes as it always did: a call acting for no
//! account and a run carrying the job runner's marker, with nothing asked of any unit, and a call acting for an
//! account the account service's relations answer `admin` on the platform. Any other account's folders are the
//! receiver's answer; where the relations or the receiver cannot answer, the ask reaches no further than an
//! account's own folders, and is refused where those cannot be read rather than reaching the machine.

use std::collections::BTreeMap;
use std::io::ErrorKind;
use std::path::{Component, Path, PathBuf};

use bmo_app_transport::Ground;
use credential::Credential;
use serde_json::Value;
use tool_call::account_service::{AccountService, Mode};
use tool_call::relations::Relations;
use tool_call::{Session, Turn};

use crate::unit_credential;

/// The variables a call reads where its record names none: this process's environment as the tool runs, and
/// whatever a caller hands in its place, so a test's answer does not turn on the shell it runs in.
pub type Environment = dyn Fn(&str) -> Option<String> + Send + Sync;

/// This process's own environment, the one a placed tool reads.
pub fn process_environment(name: &str) -> Option<String> {
  std::env::var(name).ok()
}

/// The job runner's marker: a run carrying it is the deployment's own hand and keeps the machine whole.
const JOB_VARIABLE: &str = "BMO_TASK_LOCKED";

/// Where a call finds the receiver when its record and environment name nothing: this file under the data
/// root, which the receiver writes as it is deployed.
const RECEIVER_FILE: &str = "env/receiver.env";
const RECEIVER_ADDRESS: &str = "RECEIVER_ADDRESS";
const RECEIVER_TOKEN: &str = "RECEIVER_TOKEN";

/// The one sentence answering every folder the caller's ground does not reach. It says nothing of whether a
/// folder stands there, so one that stands and one that does not are answered alike, and so is a path led out
/// by a link.
pub const OUTSIDE: &str = "path-outside: the path is not one of the caller's own";

/// What a call whose ground cannot be read is refused with.
pub const UNKNOWN: &str = "ground-unknown";

/// How far one call reaches on this machine.
pub enum Reach {
  /// The caller keeps the machine whole: a folder is made where its own words point, as it always was.
  Machine,
  /// The caller makes folders beneath these of its own, and nowhere else.
  Own {
    ground: Ground,
    folders: Vec<PathBuf>,
  },
}

impl Reach {
  /// The reach of the call the record stands for: the machine whole for a hand acting for no account, for a
  /// run carrying the job runner's marker, and for an account the relations answer `admin` on the platform;
  /// those folders of its own for every other account, read from the receiver once, for the turn's supervisor.
  /// A variable the record does not name is read from `environment`.
  pub async fn of(session: &Session, environment: &Environment) -> Result<Self, String> {
    if !names_account(session) || stands(session, environment, JOB_VARIABLE) {
      return Ok(Self::Machine);
    }

    if platform_administrator(session, environment).await? {
      return Ok(Self::Machine);
    }

    let agent = turn_agent(session, environment).ok_or_else(|| {
      format!(
        "{UNKNOWN}: the call acts for an account but names no supervisor's turn, so whose folders are its own \
         cannot be read"
      )
    })?;
    let (address, credential) = receiver(session, environment)?.ok_or_else(|| {
      format!(
        "{UNKNOWN}: the receiver is named nowhere this call reads, so whose folders are the caller's own cannot \
         be read; it stands in {RECEIVER_FILE} under the data root, or in {RECEIVER_ADDRESS} and {RECEIVER_TOKEN}"
      )
    })?;
    let answered = acting_account(&address, &credential, &agent).await?;
    let folders = folders_of(&answered);

    if folders.is_empty() {
      return Err(format!(
        "{UNKNOWN}: the receiver answered no folder of {agent}'s own, so no folder is made rather than reaching \
         the whole machine"
      ));
    }

    Ok(Self::Own {
      ground: Ground::Own(folders.clone()),
      folders,
    })
  }

  /// Whether this call may work a folder at all, judged from its words alone and with nothing of the disk
  /// touched: a folder beyond the ground is refused before its name is carried to any unit, and a call whose
  /// ground cannot be read is refused rather than reaching the machine.
  pub async fn judge(session: &Session, environment: &Environment, named: &str) -> Result<Self, String> {
    let reach = Self::of(session, environment).await?;

    reach.reaches(named)?;

    Ok(reach)
  }

  /// The words of a folder this call may work, as the path it names: absolute, folded to where its own words
  /// carry it, and standing beneath one of the folders of its ground. Nothing of the disk is asked, so a folder
  /// that does not stand yet is judged as one that does.
  fn reaches(&self, named: &str) -> Result<PathBuf, String> {
    match self {
      Self::Machine => Ok(PathBuf::from(named)),
      Self::Own { folders, .. } => {
        let written = PathBuf::from(named);

        if !written.is_absolute() {
          return Err(OUTSIDE.to_owned());
        }

        let folded = fold(&written);

        if folders.iter().any(|folder| folded.starts_with(folder)) {
          return Ok(folded);
        }

        Err(OUTSIDE.to_owned())
      }
    }
  }

  /// The folder a run is set to work in, made where this call reaches and answered as the place it stands at.
  pub fn work_folder(&self, named: &str) -> Result<PathBuf, String> {
    let words = named.trim();

    if words.is_empty() {
      return Err("the call names no folder".to_owned());
    }

    match self {
      Self::Machine => made_plainly(words),
      Self::Own { ground, folders } => own_folder(ground, folders, &self.reaches(words)?),
    }
  }
}

/// A folder made as this tool always made it, with nothing asked of any unit: a hand whose ground is this
/// machine whole makes the folder its own words point at this way, and so does the entry make the folder it
/// derived for itself from an app's name, which no caller named.
pub fn made_plainly(words: &str) -> Result<PathBuf, String> {
  let written = PathBuf::from(words);

  std::fs::create_dir_all(&written).map_err(|why| refuse(why, &written))?;

  Ok(written)
}

/// The folders the receiver answered for one account, as they stand: absolute paths, none of them empty.
fn folders_of(answered: &Value) -> Vec<PathBuf> {
  answered
    .get("folders")
    .and_then(Value::as_array)
    .map(|held| {
      held
        .iter()
        .filter_map(Value::as_str)
        .map(str::trim)
        .filter(|one| !one.is_empty())
        .map(PathBuf::from)
        .collect()
    })
    .unwrap_or_default()
}

/// The folder a call named, made beneath one of the folders of its own ground and nowhere else, answered as
/// the place it stands at. The way down is held at every step and no step takes a link; the place is then
/// read to where it stands, since the slot carries that road to another process and the folder judged and the
/// folder a run works in have to be one folder.
fn own_folder(ground: &Ground, folders: &[PathBuf], named: &Path) -> Result<PathBuf, String> {
  let Some(holding) = folders
    .iter()
    .filter(|folder| named.starts_with(folder))
    .max_by_key(|folder| folder.components().count())
  else {
    return Err(OUTSIDE.to_owned());
  };

  // The folder the walk starts from is the receiver's own answer and never the caller's words, so it is
  // stood up plainly first: a ground folder is answered whether or not it stands yet, and nothing can be
  // held beneath a folder that does not.
  std::fs::create_dir_all(holding).map_err(|why| refuse(why, holding))?;

  if let Err(why) = ground.create_dir_all(named) {
    return Err(if why.kind() == ErrorKind::PermissionDenied {
      OUTSIDE.to_owned()
    } else {
      refuse(why, named)
    });
  }

  let place = std::fs::canonicalize(named).map_err(|why| refuse(why, named))?;

  if folders.iter().any(|folder| beneath(&place, folder)) {
    return Ok(place);
  }

  Err(OUTSIDE.to_owned())
}

/// Why a folder the caller's own ground reaches would not be made, said of the folder and not of the ground.
fn refuse(why: std::io::Error, named: &Path) -> String {
  format!("{} could not be made: {why}", named.display())
}

/// Whether the record names an account the call acts for.
fn names_account(session: &Session) -> bool {
  session.owner_account.as_deref().is_some_and(|account| !account.trim().is_empty())
}

/// One variable of the call: the record's own variables name it first, then the environment.
fn variable(session: &Session, environment: &Environment, name: &str) -> Option<String> {
  let held =
    |value: Option<String>| value.map(|value| value.trim().to_owned()).filter(|value| !value.is_empty());

  held(session.variables.get(name).cloned()).or_else(|| held(environment(name)))
}

/// The supervisor whose turn the call is made in: the run a resident program's place names, since one record
/// serves every turn of that program, else the record's variables, else the environment. A person's turn at a
/// resident program names none from its place.
fn turn_agent(session: &Session, environment: &Environment) -> Option<String> {
  Turn::of(session)
    .agent
    .or_else(|| variable(session, environment, tool_call::AGENT_VARIABLE))
}

/// Whether the account the call acts for stands `admin` on the platform, as the account service's relations
/// answer, the service read where the record's variables, the environment or the web unit's env file under the
/// data root name it, in the platform mode the data root keeps. In console mode a service named nowhere or not
/// answering answers no: the call is then judged on the account's own folders; in standalone mode it answers yes.
async fn platform_administrator(session: &Session, environment: &Environment) -> Result<bool, String> {
  let Some(user) = session.owner_account.as_deref().and_then(|account| account.trim().parse::<i64>().ok())
  else {
    return Ok(false);
  };
  let data_root = session.data_root()?;
  let service =
    AccountService::read(&data_root, Mode::read(&data_root), |name| variable(session, environment, name));
  let relations = Relations::new(service);

  Ok(relations.is_admin(user).await.unwrap_or(false))
}

/// Whether a marker of the call's own stands.
fn stands(session: &Session, environment: &Environment, name: &str) -> bool {
  variable(session, environment, name).is_some()
}

/// The receiver's boundary, as a placed tool finds it: the record's variables, then the environment, then
/// this file under the call's data root. Each line's value is taken after its first `=` as it stands, since a
/// token holds `#` and `$`. It is asked under agency's key first, the receiver's token behind it.
fn receiver(session: &Session, environment: &Environment) -> Result<Option<(String, Credential)>, String> {
  let kept = env_file(&session.data_root()?.join(RECEIVER_FILE));
  let named = |name: &str| {
    variable(session, environment, name)
      .or_else(|| kept.get(name).cloned())
      .filter(|value| !value.trim().is_empty())
  };

  Ok(named(RECEIVER_ADDRESS).and_then(|address| {
    let credential = unit_credential(session, "receiver", named(RECEIVER_TOKEN))?;

    Some((address, credential))
  }))
}

/// The `KEY=VALUE` lines of one file, empty where the file does not stand.
fn env_file(path: &Path) -> BTreeMap<String, String> {
  let read = std::fs::read_to_string(path).unwrap_or_default();

  read
    .lines()
    .filter_map(|line| {
      let (key, value) = line.split_once('=')?;
      let (key, value) = (key.trim(), value.trim());

      (!key.is_empty() && !value.is_empty()).then(|| (key.to_owned(), value.to_owned()))
    })
    .collect()
}

/// The receiver's answer for one supervisor: whose account it acts as and which folders are that account's
/// own. A receiver that will not answer is a ground that cannot be read, and is answered so.
async fn acting_account(address: &str, credential: &Credential, agent: &str) -> Result<Value, String> {
  let asked = format!("{}/acting-account", address.trim_end_matches('/'));

  let request = reqwest::Client::new().get(asked).query(&[("supervisor", agent)]);
  let answered = credential
    .send(request)
    .await
    .map_err(|why| format!("{UNKNOWN}: the receiver did not answer: {why}"))?;
  let status = answered.status();
  let body: Value = answered
    .json()
    .await
    .map_err(|why| format!("{UNKNOWN}: the receiver answered no answer that reads: {why}"))?;

  if status.is_success() && body.is_object() {
    return Ok(body);
  }

  let reason = body.get("error").and_then(Value::as_str).unwrap_or("no sentence");

  Err(format!("{UNKNOWN}: the receiver answered {status}: {reason}"))
}

/// A path as far as its own words carry it, with every `.` dropped and every `..` taken off the name before
/// it, never past the top. Nothing of the disk is asked, so no link is followed here.
fn fold(path: &Path) -> PathBuf {
  let mut parts: Vec<Component<'_>> = Vec::new();

  for part in path.components() {
    match part {
      Component::ParentDir => {
        if matches!(parts.last(), Some(Component::Normal(_))) {
          parts.pop();
        }
      }
      Component::CurDir => {}
      other => parts.push(other),
    }
  }

  parts.iter().collect()
}

/// Whether a place stands at or beneath a folder, the folder read to where it stands of its own.
fn beneath(stands: &Path, folder: &Path) -> bool {
  let place = std::fs::canonicalize(folder).unwrap_or_else(|_| folder.to_path_buf());

  stands == place || stands.starts_with(place)
}
