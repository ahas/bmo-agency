//! The credential agency calls a unit with (docs/api.md, 「Calls agency makes」). A unit that takes keys is called
//! under agency's own key first. While the units of a deployment go live one after another, one that is still on its
//! old release knows only the token the deployment named for it, and refuses the key 401 or 403; the same request is
//! then sent once more under that old token, and the answer of the second try stands. A callee that refuses the old
//! token too, or a credential with no old token, keeps its refusal: never a third try.
//!
//! The request is built once and sent as built: its body is buffered, so the second try is the same request with
//! another bearer. A request whose body cannot be replayed is sent once. Neither credential is printed or logged.

use std::collections::BTreeSet;
use std::fmt;
use std::sync::{Mutex, PoisonError};

use reqwest::header::{AUTHORIZATION, HeaderValue};
use reqwest::{RequestBuilder, Response, StatusCode};

// The callees whose refusal of the key was said already, so it is said once for each in a process.
static SAID: Mutex<BTreeSet<&'static str>> = Mutex::new(BTreeSet::new());

/// Whether a status refuses the credential a request carried: unauthorized, or forbidden.
pub fn refuses_credential(status: StatusCode) -> bool {
  matches!(status, StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN)
}

/// Says that `callee` refused the key and was asked again under its old token: once for each callee in this process,
/// and with no credential in it.
pub fn say_retried(callee: &'static str) {
  let first = SAID.lock().unwrap_or_else(PoisonError::into_inner).insert(callee);

  if first {
    eprintln!("agency: the {callee} refused the key and was asked again under its old token");
  }
}

/// What a request to one callee is sent under: the credential it is sent with first, and the old token it is sent
/// with once more where that is refused.
#[derive(Clone)]
pub struct Credential {
  callee: &'static str,
  token: String,
  old: Option<String>,
}

impl Credential {
  /// A credential of `callee` with `token`, the one a request is sent with, and no other to fall back to.
  pub fn new(callee: &'static str, token: impl Into<String>) -> Self {
    Self {
      callee,
      token: token.into(),
      old: None,
    }
  }

  /// The same credential with `old` as the token a refused request is sent again with; none, an empty one, or the
  /// token itself leaves it the one credential.
  pub fn or_old(mut self, old: Option<String>) -> Self {
    self.old = old.filter(|old| !old.is_empty() && *old != self.token);
    self
  }

  /// The token a request is sent with first.
  pub fn token(&self) -> &str {
    &self.token
  }

  /// The token a refused request is sent with again, where one is named.
  pub fn old(&self) -> Option<&str> {
    self.old.as_deref()
  }

  /// `request` sent under this credential, a bearer of its own put on it here: the answer of the key, or, where the
  /// callee refused the key with 401 or 403 and an old token is named, the answer of the same request sent again
  /// under the old token.
  pub async fn send(&self, request: RequestBuilder) -> Result<Response, reqwest::Error> {
    let (client, built) = request.bearer_auth(&self.token).build_split();
    let first = built?;
    let again = self.old.as_deref().and_then(|old| Some((first.try_clone()?, bearer(old)?)));
    let answer = client.execute(first).await?;

    match again {
      Some((mut again, old)) if refuses_credential(answer.status()) => {
        say_retried(self.callee);
        again.headers_mut().insert(AUTHORIZATION, old);

        client.execute(again).await
      }
      _ => Ok(answer),
    }
  }
}

impl fmt::Debug for Credential {
  fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
    out.debug_struct("Credential").field("callee", &self.callee).finish_non_exhaustive()
  }
}

/// `request` sent under `credential` where there is one, and as it stands where there is none.
pub async fn send(
  credential: Option<&Credential>,
  request: RequestBuilder,
) -> Result<Response, reqwest::Error> {
  match credential {
    Some(credential) => credential.send(request).await,
    None => request.send().await,
  }
}

// A bearer header for `token`, kept out of every print; none where the token is no header value.
fn bearer(token: &str) -> Option<HeaderValue> {
  let mut value = HeaderValue::from_str(&format!("Bearer {token}")).ok()?;

  value.set_sensitive(true);

  Some(value)
}
