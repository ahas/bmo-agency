//! Agency's server as a placed tool reaches it (docs/tools.md, 「Agency's server as a tool reaches it」): the port and the token the
//! tool's own environment names, else those the data root's `env/agency.env` names, the file the server's unit
//! takes its environment from. The tool host hands a placed tool a clean environment, so the file is what a
//! deployment's tool reads. A file that stands and cannot be read, a port that is no number and a token that is
//! named nowhere or cannot be read are refused, each naming what is missing; only the port has a declared default.

use std::io::ErrorKind;
use std::path::Path;

const DEFAULT_PORT: u16 = 3220;
const PORT: &str = "AGENCY_CONTROL_PORT";
const TOKEN: &str = "AGENCY_CONTROL_TOKEN";

/// Where agency's control routes answer, and the token they are asked with.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Control {
  pub port: u16,
  pub token: String,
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
    let token = match (named(TOKEN), named(&token_file)) {
      (Some(token), _) => token,
      (None, Some(file)) => {
        let token = std::fs::read_to_string(&file)
          .map_err(|why| format!("{token_file} names {file}, which cannot be read: {why}"))?;

        match token.trim() {
          "" => return Err(format!("{token_file} names {file}, which holds no token")),
          token => token.to_owned(),
        }
      }
      (None, None) => {
        return Err(format!("agency's control token is named by neither {TOKEN} nor {token_file}"));
      }
    };

    Ok(Self { port, token })
  }

  /// The base address the control routes stand at.
  pub fn base(&self) -> String {
    format!("http://127.0.0.1:{}", self.port)
  }
}
