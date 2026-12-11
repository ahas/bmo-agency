//! The account service as agency's code reaches it (docs/api.md, 「Calls agency makes」): its base address and its
//! token, read from the process's environment or from the web unit's env file under the data root, and the platform
//! mode the deployment judges permissions in, read from its own file under the data root
//! (docs/account-isolation.md, 「The platform mode」).

use std::collections::BTreeMap;
use std::path::Path;

/// The variables naming the account service's base address and its bearer token, and the env file under the data
/// root the web unit writes them into.
pub const ADDRESS_VARIABLE: &str = "WEB_ADDRESS";
pub const TOKEN_VARIABLE: &str = "WEB_TOKEN";
pub const ENV_FILE: &str = "env/web.env";

/// The file under the data root the install keeps the platform mode in, the bare word.
pub const MODE_FILE: &str = "env/platform-mode";

/// The namespace agency's objects stand in and the key every process of agency calls under is named by: the file
/// `env/identity/<namespace>.token` of the data root, made by the testbed's `identity` step.
pub const NAMESPACE: &str = "agency";

/// The key agency calls under, read from the data root: none where the file is missing or empty, in which case a
/// call carries no `Caller-Key` and stands on the service token alone.
pub fn identity_key(data_root: &Path) -> Option<String> {
  std::fs::read_to_string(data_root.join("env/identity").join(format!("{NAMESPACE}.token")))
    .ok()
    .map(|key| key.trim().to_owned())
    .filter(|key| !key.is_empty())
}

/// How permissions are judged: `Standalone` judges none, every check allowed with no account service asked;
/// `Console` allows only what an explicit relation tuple of the account service says, and nothing it cannot ask.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Mode {
  Standalone,
  #[default]
  Console,
}

impl Mode {
  /// The mode the data root's `env/platform-mode` keeps, its text trimmed: `standalone` or `console`. A file
  /// missing, unreadable or empty, or holding any other word, is console mode, said in one line naming the file;
  /// standalone is never a fallback. A process reads it once as it starts and keeps it.
  pub fn read(data_root: &Path) -> Self {
    let file = data_root.join(MODE_FILE);

    match std::fs::read_to_string(&file).as_deref().map(str::trim) {
      Ok("standalone") => Self::Standalone,
      Ok("console") => Self::Console,
      _ => {
        eprintln!(
          "agency: {} names no platform mode, so permissions are judged as console mode",
          file.display()
        );
        Self::Console
      }
    }
  }
}

/// The account service as a caller reaches it: its base address and its token, the key agency calls under, and the
/// mode its permissions are judged in.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AccountService {
  pub address: String,
  pub token: String,
  /// The key every call carries as `Caller-Key`, none where the deployment made none.
  pub key: Option<String>,
  pub mode: Mode,
}

impl AccountService {
  /// The account service a data root names, judged in `mode`: each variable `variable` answers standing first,
  /// else the web unit's env file; the token by value or in the file `WEB_TOKEN_FILE` names.
  pub fn read(data_root: &Path, mode: Mode, variable: impl Fn(&str) -> Option<String>) -> Self {
    let file = env_file(&data_root.join(ENV_FILE));
    let named = |name: &str| {
      variable(name)
        .or_else(|| file.get(name).cloned())
        .map(|value| value.trim().to_owned())
        .filter(|value| !value.is_empty())
    };
    let token = named(TOKEN_VARIABLE).or_else(|| {
      named(&format!("{TOKEN_VARIABLE}_FILE"))
        .and_then(|path| std::fs::read_to_string(path).ok())
        .map(|token| token.trim().to_owned())
        .filter(|token| !token.is_empty())
    });

    Self {
      address: named(ADDRESS_VARIABLE).unwrap_or_default().trim_end_matches('/').to_owned(),
      token: token.unwrap_or_default(),
      key: identity_key(data_root),
      mode,
    }
  }
}

// An env file's `NAME=value` lines.
fn env_file(path: &Path) -> BTreeMap<String, String> {
  std::fs::read_to_string(path)
    .unwrap_or_default()
    .lines()
    .filter(|line| !line.trim_start().starts_with('#'))
    .filter_map(|line| {
      let (name, value) = line.split_once('=')?;

      Some((name.trim().to_owned(), value.trim().trim_matches('"').to_owned()))
    })
    .collect()
}
