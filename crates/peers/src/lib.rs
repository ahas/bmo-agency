//! The services agency calls (docs/api.md, 「Calls agency makes」): the machines, the brain, the gate and the
//! speech service, each
//! by a default that calls nothing where the deployment names none.

pub mod brain;
pub mod gate;
pub mod machines;
pub mod named;
pub mod voices;

use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;

use axum::http::StatusCode;
use harness_machine::card_master::Cards;
use url::Url;

use self::brain::Brain;
use self::gate::Gate;
use self::machines::{Machines, NoMachines};
use self::voices::{NoVoices, Voices};

/// Where each service agency calls is reached, or none where the deployment names no address for it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PeerAddresses {
  pub brain: Option<PeerAddress>,
  pub gate: Option<gate::GateAddress>,
}

/// The variable naming the file a token stands in.
pub fn file_variable(name: &str) -> String {
  format!("{name}_FILE")
}

/// A token the environment holds by value, or the one the file its `_FILE` variable names holds.
pub fn token_or_file(value: Option<String>, file: Option<String>) -> Option<String> {
  value
    .map(|value| value.trim().to_owned())
    .filter(|value| !value.is_empty())
    .or_else(|| {
      file
        .filter(|path| !path.trim().is_empty())
        .and_then(|path| std::fs::read_to_string(path.trim()).ok())
        .map(|token| token.trim().to_owned())
        .filter(|token| !token.is_empty())
    })
}

/// A call's answer as a client hands it back.
pub type Asking<'a, T> = Pin<Box<dyn Future<Output = Result<T, PeerFault>> + Send + 'a>>;

/// The variable a service's address and its token are named in.
#[derive(Clone, Copy, Debug)]
pub struct Variables {
  pub url: &'static str,
  pub token: &'static str,
}

/// Where a service is reached, and the token it is called with where one is named. Under agency's key (`under_key`
/// of the configuration) the token is the key and `old_token` the one the deployment named, which a refusal of the
/// key is asked again under.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PeerAddress {
  pub url: Url,
  pub token: Option<String>,
  pub old_token: Option<String>,
}

impl PeerAddress {
  /// The address `variables` name through `variable`: none where the address is unset or blank, and a
  /// fault naming the variable where it does not read as an HTTP URL.
  pub fn read(
    variables: &Variables,
    variable: impl Fn(&str) -> Option<String>,
  ) -> Result<Option<Self>, String> {
    let set =
      |name: &str| variable(name).map(|value| value.trim().to_owned()).filter(|value| !value.is_empty());
    let Some(named) = set(variables.url) else {
      return Ok(None);
    };
    let url =
      Url::parse(&named).map_err(|why| format!("{}: {named} is not an address: {why}", variables.url))?;

    if !matches!(url.scheme(), "http" | "https") {
      return Err(format!("{}: {named} is not an HTTP address", variables.url));
    }

    Ok(Some(Self {
      url,
      token: token_or_file(set(variables.token), set(&file_variable(variables.token))),
      old_token: None,
    }))
  }

  /// The address called under `key`, the token the deployment named becoming the old token.
  pub fn under_key(mut self, key: &str) -> Self {
    self.old_token = self.token.replace(key.to_owned());
    self
  }
}

/// The status a failure of a call says the service refused the key with, none for any other failure.
pub trait Refusal {
  fn refused_key(&self) -> Option<u16>;
}

/// A published client under agency's key, and under the old token a service not yet on a release that takes keys
/// still answers to: a call whose key the service refuses is made once more under the old token, and
/// the answer of that second call stands. Without an old token the first answer stands. Neither is printed.
pub struct Keyed<C> {
  callee: &'static str,
  key: C,
  old: Option<C>,
}

impl<C> Keyed<C> {
  /// The client `of` builds for `token`, and for `old_token` where one is named.
  pub fn new<E>(
    callee: &'static str,
    token: Option<&str>,
    old_token: Option<&str>,
    of: impl Fn(&str) -> Result<C, E>,
  ) -> Result<Self, E> {
    Ok(Self {
      callee,
      key: of(token.unwrap_or_default())?,
      old: old_token.map(&of).transpose()?,
    })
  }

  /// The client calls are made with first.
  pub fn key(&self) -> &C {
    &self.key
  }

  /// The client a refused call is made with once more, where an old token is named.
  pub fn old(&self) -> Option<&C> {
    self.old.as_ref()
  }

  /// What is said of the service when it refuses the key.
  pub fn callee(&self) -> &'static str {
    self.callee
  }
}

/// One call of a `Keyed` client, a future to await: `$call` is a future that asks `$client` and answers a `Result` whose
/// error is a `Refusal`, made under the key and once more under the old token where the key is refused, `$name` being
/// what the retry's line calls it. The call is
/// written once and stands twice, so a future that borrows the client needs no closure to be handed to.
macro_rules! keyed_call {
  ($keyed:expr, $name:literal, $client:ident => $call:expr) => {
    async {
      let keyed = &$keyed;
      let answer = {
        let $client = keyed.key();

        $call.await
      };

      let refused = answer.as_ref().err().and_then($crate::Refusal::refused_key);

      match (refused, keyed.old()) {
        (Some(status), Some(old)) => {
          credential::say_retried(keyed.callee(), $name, status);

          let $client = old;

          $call.await
        }
        _ => answer,
      }
    }
  };
}

pub(crate) use keyed_call;

/// Why a call came back without its answer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PeerFault {
  /// The service was not reached, or its answer did not arrive.
  Unreachable { peer: &'static str, detail: String },
  /// The service understood the call and would not carry it out.
  Refused {
    peer: &'static str,
    code: String,
    message: String,
  },
  /// The service answered with a status that is not a success.
  Failed {
    peer: &'static str,
    status: u16,
    code: String,
    error: String,
  },
  /// The service answered in a shape the call does not read.
  Malformed { peer: &'static str, detail: String },
}

impl std::fmt::Display for PeerFault {
  fn fmt(&self, out: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
    match self {
      Self::Unreachable { peer, detail } => write!(out, "the {peer} could not be reached: {detail}"),
      Self::Refused {
        peer,
        code,
        message,
      } => write!(out, "the {peer} refused: {message} ({code})"),
      Self::Failed {
        peer,
        status,
        code,
        error,
      } => write!(out, "the {peer} failed with {status} {code}: {error}"),
      Self::Malformed { peer, detail } => write!(out, "the {peer} answered out of shape: {detail}"),
    }
  }
}

impl std::error::Error for PeerFault {}

impl From<PeerFault> for server_base::Refusal {
  fn from(fault: PeerFault) -> Self {
    let (status, code) = match &fault {
      PeerFault::Refused { .. } => (StatusCode::CONFLICT, "peer-refused"),
      PeerFault::Unreachable { .. } => (StatusCode::BAD_GATEWAY, "peer-unreachable"),
      PeerFault::Failed { .. } | PeerFault::Malformed { .. } => (StatusCode::BAD_GATEWAY, "peer-failed"),
    };

    Self::new(status, code, fault.to_string())
  }
}

/// The services agency calls, each by the client its address chose.
#[derive(Clone)]
pub struct Peers {
  /// Filled by `machines::of_machine` where the process has a data root.
  pub machines: Arc<dyn Machines>,
  /// Filled by `Cards::of_machine` where the process has a data root.
  pub cards: Cards,
  pub brain: Arc<dyn Brain>,
  pub gate: Arc<dyn Gate>,
  /// Filled by `voices::of_machine` where the process has a data root.
  pub voices: Arc<dyn Voices>,
}

impl Peers {
  /// Each service called over HTTP where its address is named, and answered by its default where not.
  pub fn of(addresses: &PeerAddresses) -> Self {
    Self {
      machines: Arc::new(NoMachines),
      cards: Cards::None,
      brain: brain::client(addresses.brain.clone()),
      gate: gate::client(addresses.gate.clone()),
      voices: Arc::new(NoVoices),
    }
  }
}
