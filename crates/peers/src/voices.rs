//! The service filling the `receiver/speech` slot (docs/api.md, 「Calls agency makes」), as far as an account's own
//! voices go: which it keeps, one written and one removed. With the slot unfilled there is nothing to speak with,
//! so no voice stands anywhere.

use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use bmo_app_attach::{Account, Slots};
use reqwest::{Method, RequestBuilder, StatusCode, Url};
use serde::Deserialize;
use serde_json::{Map, Value};

use super::{Asking, PeerFault};

/// The slot a service of speech fills.
pub const SLOT: &str = "receiver/speech";

const PEER: &str = "speech service";

// An install and a removal wait on these calls, so a service that hangs is given up on; the next keeping asks again.
const WAIT: Duration = Duration::from_secs(20);

/// An account's voices at the speech service. Each call answers that the slot is unfilled rather than failing.
pub trait Voices: Send + Sync {
  /// The account's voices, none where the slot is unfilled.
  fn list<'a>(&'a self, account: &'a str) -> Asking<'a, Option<Vec<HeldVoice>>>;

  /// The voice of that name written as asked; the same body again changes nothing.
  fn put<'a>(&'a self, account: &'a str, name: &'a str, voice: &'a Value) -> Asking<'a, ()>;

  /// The voice of that name removed; one that does not stand is removed already.
  fn delete<'a>(&'a self, account: &'a str, name: &'a str) -> Asking<'a, ()>;
}

/// The default where the deployment names no account service.
pub struct NoVoices;

impl Voices for NoVoices {
  fn list<'a>(&'a self, _: &'a str) -> Asking<'a, Option<Vec<HeldVoice>>> {
    Box::pin(async { Ok(None) })
  }

  fn put<'a>(&'a self, _: &'a str, _: &'a str, _: &'a Value) -> Asking<'a, ()> {
    Box::pin(async { Ok(()) })
  }

  fn delete<'a>(&'a self, _: &'a str, _: &'a str) -> Asking<'a, ()> {
    Box::pin(async { Ok(()) })
  }
}

/// One voice the service keeps of an account.
#[derive(Clone, Debug, Deserialize)]
pub struct HeldVoice {
  pub name: String,
  #[serde(default)]
  pub kept: Option<KeptState>,
}

/// How an account's voice stands there: `fetching`, `ready` or `failed`, why it failed, and what was asked of it.
#[derive(Clone, Debug, Deserialize)]
pub struct KeptState {
  pub state: String,
  #[serde(default)]
  pub failure: Option<String>,
  #[serde(default)]
  pub asked: AskedVoice,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct AskedVoice {
  /// The plugin's item an installed voice came with; the name a person gave one of their own.
  pub item: Option<String>,
  /// One string, or one per language.
  pub title: Value,
  pub speaks: String,
  pub source: String,
  pub license: String,
  pub license_url: Option<String>,
  pub repository: String,
  pub commit: String,
  /// How it is read after its clip, in the service's own keys.
  pub reading: Map<String, Value>,
  /// Its files, each with its digest and length once in place.
  pub files: Vec<Value>,
}

impl HeldVoice {
  /// Whether the voice can be spoken in.
  pub fn ready(&self) -> bool {
    self.kept.as_ref().is_some_and(|kept| kept.state == "ready")
  }
}

#[derive(Deserialize)]
struct Page {
  items: Vec<HeldVoice>,
  more: bool,
}

/// The service filling the slot, asked under agency's key.
pub struct SlotVoices {
  slots: Slots,
  key: String,
}

impl SlotVoices {
  pub fn new(slots: Slots, key: &str) -> Self {
    Self {
      slots,
      key: key.to_owned(),
    }
  }

  // A request of the filler's `/voices` for the account, none where nothing fills the slot.
  async fn request(
    &self,
    method: Method,
    name: Option<&str>,
    account: &str,
  ) -> Result<Option<RequestBuilder>, PeerFault> {
    let Some(attached) = self.slots.first(SLOT).await.map_err(unreachable)? else {
      return Ok(None);
    };
    let mut url = Url::parse(&attached.address).map_err(malformed)?;

    if let Ok(mut path) = url.path_segments_mut() {
      path.pop_if_empty().push("voices").extend(name);
    }

    let http = bmo_app_transport::apply(reqwest::Client::builder(), &attached.address)
      .timeout(WAIT)
      .build()
      .map_err(unreachable)?;

    Ok(Some(http.request(method, url).bearer_auth(&self.key).header("Owner-Key", account)))
  }
}

impl Voices for SlotVoices {
  fn list<'a>(&'a self, account: &'a str) -> Asking<'a, Option<Vec<HeldVoice>>> {
    Box::pin(async move {
      let mut voices: Vec<HeldVoice> = Vec::new();

      loop {
        let Some(mut request) = self.request(Method::GET, None, account).await? else {
          return Ok(None);
        };

        if let Some(last) = voices.last() {
          request = request.query(&[("after", &last.name)]);
        }

        let answer = request.send().await.map_err(unreachable)?;

        if !answer.status().is_success() {
          return Err(failed(answer).await);
        }

        let page: Page = answer.json().await.map_err(malformed)?;
        let more = page.more && !page.items.is_empty();

        voices.extend(page.items);

        if !more {
          return Ok(Some(voices));
        }
      }
    })
  }

  fn put<'a>(&'a self, account: &'a str, name: &'a str, voice: &'a Value) -> Asking<'a, ()> {
    Box::pin(async move {
      let Some(request) = self.request(Method::PUT, Some(name), account).await? else {
        return Ok(());
      };
      let answer = request.json(voice).send().await.map_err(unreachable)?;

      if !answer.status().is_success() {
        return Err(failed(answer).await);
      }

      Ok(())
    })
  }

  fn delete<'a>(&'a self, account: &'a str, name: &'a str) -> Asking<'a, ()> {
    Box::pin(async move {
      let Some(request) = self.request(Method::DELETE, Some(name), account).await? else {
        return Ok(());
      };
      let answer = request.send().await.map_err(unreachable)?;

      if !answer.status().is_success() && answer.status() != StatusCode::NOT_FOUND {
        return Err(failed(answer).await);
      }

      Ok(())
    })
  }
}

fn unreachable(why: impl std::fmt::Display) -> PeerFault {
  PeerFault::Unreachable {
    peer: PEER,
    detail: why.to_string(),
  }
}

fn malformed(why: impl std::fmt::Display) -> PeerFault {
  PeerFault::Malformed {
    peer: PEER,
    detail: why.to_string(),
  }
}

async fn failed(answer: reqwest::Response) -> PeerFault {
  #[derive(Default, Deserialize)]
  #[serde(default)]
  struct Said {
    code: String,
    error: String,
  }

  let status = answer.status().as_u16();
  let said: Said = answer.json().await.unwrap_or_default();

  PeerFault::Failed {
    peer: PEER,
    status,
    code: said.code,
    error: said.error,
  }
}

/// The service filling the slot as the machine's account service names it, under agency's key of this data root;
/// none where the machine names no account service.
pub fn of_machine(data_root: &Path) -> Arc<dyn Voices> {
  match Account::of_machine(data_root, "agency") {
    Ok(Some(account)) => match tool_call::account_service::identity_key(data_root) {
      Some(key) => Arc::new(SlotVoices::new(Slots::new(account), &key)),
      None => Arc::new(NoVoices),
    },
    Ok(None) => Arc::new(NoVoices),
    Err(why) => {
      eprintln!("agency: the account service is not read, so no {SLOT} is: {why}");

      Arc::new(NoVoices)
    }
  }
}
