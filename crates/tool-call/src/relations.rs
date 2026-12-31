//! The account service's relation tuples as agency's code reaches them (docs/account-isolation.md, 「Relations」):
//! who stands in which relation to an agency object or to the platform, asked and written there. Agency keeps no
//! permission rule of its own; every access and ownership decision is a check here, and an answer that cannot be
//! read is a refusal. The platform mode is held here alone: in standalone mode every check is allowed and nothing is
//! written or removed, with no account service asked; in console mode a check is allowed only where the service
//! answers that the tuple holds.

use std::fmt;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::account_service::{AccountService, Mode};

/// The header a call names the key of agency in.
const CALLER_KEY: &str = "Caller-Key";

/// How long one relation call waits on the account service before it is answered unreadable.
const ASK_SECONDS: u64 = 10;

/// The object platform standing is a relation on: `admin` on it is a platform administrator's.
pub const PLATFORM: &str = "platform:root";

/// Who stands in a relation: a person's account, an organisation unit, the platform's own subject, one of agency's
/// runs, by its id in the ledger, a supervisor, or an outside sender named as a service.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Subject {
  User(i64),
  Unit(i64),
  /// `system:root`, which owns a row no person and no unit owns.
  System,
  /// A run, `agency/run:<id>`, the subject of the right to act for its owner.
  Run(i64),
  /// A supervisor, `agency/supervisor:<name>`, the subject of the right to read another's memory.
  Supervisor(String),
  /// `service:<name>`, a sender from outside judged by a relation the unit declares for it.
  Service(&'static str),
}

impl fmt::Display for Subject {
  fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
    match self {
      Self::User(user) => write!(formatter, "user:{user}"),
      Self::Unit(unit) => write!(formatter, "unit:{unit}"),
      Self::System => formatter.write_str("system:root"),
      Self::Run(run) => write!(formatter, "agency/run:{run}"),
      Self::Supervisor(name) => write!(formatter, "agency/supervisor:{name}"),
      Self::Service(name) => write!(formatter, "service:{name}"),
    }
  }
}

/// A relation the account service answers. `owner` implies `editor` and `viewer`; a unit's relation extends to the
/// unit's members.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Relation {
  Owner,
  Member,
  Viewer,
  Editor,
  Admin,
  /// The right of a subject to act for the people it names: a run on its owner.
  ActFor,
}

impl Relation {
  /// The relation's name on the wire.
  pub fn name(self) -> &'static str {
    match self {
      Self::Owner => "owner",
      Self::Member => "member",
      Self::Viewer => "viewer",
      Self::Editor => "editor",
      Self::Admin => "admin",
      Self::ActFor => "act_for",
    }
  }
}

/// The kinds of agency object a relation names.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Kind {
  Supervisor,
  Agent,
  ClaudeLogin,
  Key,
  Model,
  Repository,
  Node,
  Provider,
  /// A supervisor's memory as another supervisor reads it, `agency/memory:<name>`.
  Memory,
  /// A shared plugin, `agency/plugin:<company>-<id>`.
  Plugin,
  /// A person as the object of `act_for`, `agency/user:<id>`.
  User,
}

impl Kind {
  /// The kind's name in an object, `agency/<kind>:<id>`.
  pub fn name(self) -> &'static str {
    match self {
      Self::Supervisor => "supervisor",
      Self::Agent => "agent",
      Self::ClaudeLogin => "claude-login",
      Self::Key => "key",
      Self::Model => "model",
      Self::Repository => "repository",
      Self::Node => "node",
      Self::Provider => "provider",
      Self::Memory => "memory",
      Self::Plugin => "plugin",
      Self::User => "user",
    }
  }

  /// The object of one row of this kind.
  pub fn object(self, id: impl fmt::Display) -> String {
    format!("agency/{}:{id}", self.name())
  }
}

/// One relation tuple: a subject standing in a relation to an object.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Tuple {
  pub subject: Subject,
  pub relation: Relation,
  pub object: String,
}

impl Tuple {
  pub fn new(subject: Subject, relation: Relation, object: impl Into<String>) -> Self {
    Self {
      subject,
      relation,
      object: object.into(),
    }
  }

  /// A person's platform standing: `admin` on the platform.
  pub fn admin(user: i64) -> Self {
    Self::new(Subject::User(user), Relation::Admin, PLATFORM)
  }

  fn body(&self) -> serde_json::Value {
    json!({ "subject": self.subject.to_string(), "relation": self.relation.name(), "object": self.object })
  }
}

/// The account service did not answer a relation call readably, so nothing is allowed on it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Unanswered(pub String);

impl fmt::Display for Unanswered {
  fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
    write!(formatter, "the account service did not answer the relation call: {}", self.0)
  }
}

impl std::error::Error for Unanswered {}

/// The codes the account service names a subject that does not exist by.
const MISSING: [&str; 2] = ["no-such-user", "no-such-unit"];

/// Why a write or a removal of a tuple was not made.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Untaken {
  /// The account service answered that the subject does not exist, so asking again changes nothing.
  NoSubject(String),
  Unanswered(Unanswered),
}

impl fmt::Display for Untaken {
  fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
    match self {
      Self::NoSubject(why) => write!(formatter, "the account service holds no such subject: {why}"),
      Self::Unanswered(why) => why.fmt(formatter),
    }
  }
}

impl std::error::Error for Untaken {}

impl From<Unanswered> for Untaken {
  fn from(why: Unanswered) -> Self {
    Self::Unanswered(why)
  }
}

impl From<Untaken> for Unanswered {
  fn from(why: Untaken) -> Self {
    match why {
      Untaken::NoSubject(why) => Self(why),
      Untaken::Unanswered(why) => why,
    }
  }
}

// What the account service's refusal body names itself by.
#[derive(Default, Deserialize)]
struct Refused {
  #[serde(default)]
  code: String,
}

#[derive(Deserialize)]
struct Checked {
  allowed: bool,
}

#[derive(Deserialize)]
struct Holders {
  subjects: Vec<String>,
}

#[derive(Deserialize)]
struct CheckedAll {
  allowed: Vec<bool>,
}

#[derive(Serialize)]
struct Checks {
  checks: Vec<serde_json::Value>,
}

/// The account service's relations, reached with the service's own token.
#[derive(Clone, Debug)]
pub struct Relations {
  service: AccountService,
}

impl Relations {
  pub fn new(service: AccountService) -> Self {
    Self { service }
  }

  /// Whether the account service is named at all; a console deployment that names none answers every check
  /// unreadable.
  pub fn named(&self) -> bool {
    !self.service.address.is_empty() && !self.service.token.is_empty()
  }

  /// Whether permissions are judged at all: in standalone mode none is, and no relation store stands.
  pub fn judges(&self) -> bool {
    self.service.mode == Mode::Console
  }

  /// Whether the tuple holds; always in standalone mode.
  pub async fn check(&self, tuple: &Tuple) -> Result<bool, Unanswered> {
    if !self.judges() {
      return Ok(true);
    }

    let answer = self.send(reqwest::Method::POST, "/relations/check", tuple.body()).await?;

    serde_json::from_value::<Checked>(answer)
      .map(|checked| checked.allowed)
      .map_err(unreadable)
  }

  /// Whether each tuple holds, in the order asked; every one in standalone mode.
  pub async fn checks(&self, tuples: &[Tuple]) -> Result<Vec<bool>, Unanswered> {
    if !self.judges() {
      return Ok(vec![true; tuples.len()]);
    }

    if tuples.is_empty() {
      return Ok(Vec::new());
    }

    let body = Checks {
      checks: tuples.iter().map(Tuple::body).collect(),
    };
    let answer = self.send(reqwest::Method::POST, "/relations/checks", json!(body)).await?;
    let allowed = serde_json::from_value::<CheckedAll>(answer).map_err(unreadable)?.allowed;

    if allowed.len() != tuples.len() {
      return Err(Unanswered(format!("{} answers to {} checks", allowed.len(), tuples.len())));
    }

    Ok(allowed)
  }

  /// Whether a person stands as a platform administrator.
  pub async fn is_admin(&self, user: i64) -> Result<bool, Unanswered> {
    self.check(&Tuple::admin(user)).await
  }

  /// The platform's administrators, by account; none in standalone mode, which judges none.
  pub async fn administrators(&self) -> Result<Vec<i64>, Unanswered> {
    if !self.judges() {
      return Ok(Vec::new());
    }

    let body = json!({ "object": PLATFORM, "relation": Relation::Admin.name() });
    let answer = self.send(reqwest::Method::POST, "/relations/subjects", body).await?;
    let held = serde_json::from_value::<Holders>(answer).map_err(unreadable)?;

    Ok(
      held
        .subjects
        .iter()
        .filter_map(|subject| subject.strip_prefix("user:")?.parse().ok())
        .collect(),
    )
  }

  /// Writes the tuple; writing one that stands already changes nothing, and standalone mode writes none.
  pub async fn write(&self, tuple: &Tuple) -> Result<(), Untaken> {
    if !self.judges() {
      return Ok(());
    }

    self.send(reqwest::Method::PUT, "/relations", tuple.body()).await.map(drop)
  }

  /// Removes the tuple; removing one that stands not changes nothing, and standalone mode removes none.
  pub async fn remove(&self, tuple: &Tuple) -> Result<(), Untaken> {
    if !self.judges() {
      return Ok(());
    }

    self.send(reqwest::Method::DELETE, "/relations", tuple.body()).await.map(drop)
  }

  async fn send(
    &self,
    method: reqwest::Method,
    path: &str,
    body: serde_json::Value,
  ) -> Result<serde_json::Value, Untaken> {
    if !self.named() {
      return Err(Unanswered("no account service is named".to_owned()).into());
    }

    let url = format!("{}{path}", self.service.address);
    let client = bmo_app_transport::apply(reqwest::Client::builder(), &url)
      .timeout(Duration::from_secs(ASK_SECONDS))
      .build()
      .map_err(unreadable)?;
    let mut request = client.request(method, &url).bearer_auth(&self.service.token);

    if let Some(key) = &self.service.key {
      request = request.header(CALLER_KEY, key);
    }

    let answer = request.json(&body).send().await.map_err(unreadable)?;
    let status = answer.status();

    if !status.is_success() {
      let why = format!("{path} answered {status}");

      if status == reqwest::StatusCode::NOT_FOUND {
        let refused = answer.json::<Refused>().await.unwrap_or_default();

        if MISSING.contains(&refused.code.as_str()) {
          return Err(Untaken::NoSubject(format!("{why} {}", refused.code)));
        }
      }

      return Err(Unanswered(why).into());
    }

    Ok(answer.json::<serde_json::Value>().await.unwrap_or(serde_json::Value::Null))
  }
}

fn unreadable(error: impl fmt::Display) -> Unanswered {
  Unanswered(error.to_string())
}
