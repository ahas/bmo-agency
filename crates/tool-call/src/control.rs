//! Agency's server as a placed tool reaches it (docs/tools.md, 「Agency's server as a tool reaches it」): the port and the token the
//! tool's own environment names, else those the data root's `env/agency.env` names, the file the server's unit
//! takes its environment from. The tool host hands a placed tool a clean environment, so the file is what a
//! deployment's tool reads. A file that stands and cannot be read, a port that is no number and a token that is
//! named nowhere or cannot be read are refused, each naming what is missing; only the port has a declared default.

use std::io::ErrorKind;
use std::path::Path;

use credential::Credential;
use serde_json::Value;

use crate::answer::Answer;
use crate::session::Session;

const DEFAULT_PORT: u16 = 3220;
const PORT: &str = "AGENCY_CONTROL_PORT";
const TOKEN: &str = "AGENCY_CONTROL_TOKEN";

// What agency's server is called in what is said of it.
const SERVER: &str = "agency server";

/// Where agency's control routes answer, and the credential they are asked with: the key every process of agency
/// calls under (`service:agency`) where the data root holds one, with the control token the deployment still
/// accepts beside it as the old token a refusal of the key is asked again under (the `credential` crate); else the
/// control token alone.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Control {
  pub port: u16,
  pub token: String,
  pub old_token: Option<String>,
}

impl Control {
  /// The server the data root's `env/agency.env` describes, each variable `variable` answers standing first. A
  /// file that is not there names nothing; one that stands and cannot be read is refused with its path.
  pub fn read(data_root: &Path, variable: impl Fn(&str) -> Option<String>) -> Result<Self, String> {
    let path = data_root.join("env").join("agency.env");
    let file = match dotenvy::from_path_iter(&path) {
      Ok(pairs) => pairs
        .collect::<Result<Vec<(String, String)>, _>>()
        .map_err(|why| format!("{} cannot be read: {why}", path.display()))?,
      Err(dotenvy::Error::Io(why)) if why.kind() == ErrorKind::NotFound => Vec::new(),
      Err(why) => return Err(format!("{} cannot be read: {why}", path.display())),
    };
    let named = |name: &str| {
      variable(name)
        .filter(|value| !value.trim().is_empty())
        .or_else(|| file.iter().find(|(key, _)| key == name).map(|(_, value)| value.clone()))
        .map(|value| value.trim().to_owned())
        .filter(|value| !value.is_empty())
    };

    let port = match named(PORT) {
      Some(port) => port.parse().map_err(|_| format!("{PORT} is no port number: {port}"))?,
      None => DEFAULT_PORT,
    };
    // The token by value, else the file its `_FILE` variable names.
    let token_file = format!("{TOKEN}_FILE");
    let control = match (named(TOKEN), named(&token_file)) {
      (Some(token), _) => Some(token),
      (None, Some(file)) => {
        let token = std::fs::read_to_string(&file)
          .map_err(|why| format!("{token_file} names {file}, which cannot be read: {why}"))?;

        match token.trim() {
          "" => return Err(format!("{token_file} names {file}, which holds no token")),
          token => Some(token.to_owned()),
        }
      }
      (None, None) => None,
    };

    // The key first, the control token behind it.
    let (token, old_token) = match crate::account_service::identity_key(data_root) {
      Some(key) => {
        let old = control.filter(|control| *control != key);

        (key, old)
      }
      None => {
        let control = control
          .ok_or_else(|| format!("agency's control token is named by neither {TOKEN} nor {token_file}"))?;

        (control, None)
      }
    };

    Ok(Self {
      port,
      token,
      old_token,
    })
  }

  /// The server `session`'s data root describes, this process's variables standing first.
  pub fn of(session: &Session) -> Result<Self, String> {
    Self::read(&session.data_root()?, |name| std::env::var(name).ok())
  }

  /// The credential a call is made under.
  pub fn credential(&self) -> Credential {
    Credential::new(SERVER, self.token.clone()).or_old(self.old_token.clone())
  }

  /// `request` sent under the credential: the key, and once more the old token where the server refuses the key
  /// 401 or 403.
  pub async fn send(&self, request: reqwest::RequestBuilder) -> Result<reqwest::Response, reqwest::Error> {
    credential::send(Some(&self.credential()), request).await
  }

  /// `request` sent for `action` on `what` and answered with the route's body; where it could not be asked, or
  /// the route refused it, the failed call saying so, `done` the word for what was not done.
  pub async fn asked(
    &self,
    request: reqwest::RequestBuilder,
    what: &str,
    action: &str,
    done: &str,
  ) -> Result<Value, Answer> {
    let answered = self
      .send(request)
      .await
      .map_err(|why| Answer::failure(format!("agency could not be asked to {action} {what}: {why}")))?;
    let status = answered.status();
    let body: Value = answered.json().await.unwrap_or(Value::Null);

    if !status.is_success() {
      let why = body.get("error").and_then(Value::as_str).unwrap_or("no reason given");

      return Err(Answer::failure(format!("{what} was not {done}: {why}")));
    }

    Ok(body)
  }

  /// The base address the control routes stand at.
  pub fn base(&self) -> String {
    format!("http://127.0.0.1:{}", self.port)
  }
}
