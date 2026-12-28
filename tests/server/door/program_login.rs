//! The login a status reading names and the account it counts to (docs/usage-windows.md, 「Where readings come
//! from」): a program's own environment names its login; a call a program on a node made through its home bridge
//! names the node's, which counts to an account of that node alone, while a token keeps naming its own account.

use std::collections::BTreeMap;
use std::path::Path;

use agency_server::control::claude_accounts::{Account, Credential};
use agency_server::door::resident::{account_of_login, program_login};
use node_link::bridge::NODE_CONFIG_DIR;

const MACHINE_HOME: &str = "/machine/.claude";

fn account(id: &str, credential: Credential, node: Option<&str>) -> Account {
  Account {
    workspace: None,
    id: id.into(),
    name: id.into(),
    place: 1,
    enabled: true,
    credential,
    needs_login_at: None,
    owner_account: None,
    owner_unit: None,
    node: node.map(str::to_owned),
    base_prompt: None,
    node_token_gone: None,
  }
}

fn directory(id: &str, home: &Path, node: Option<&str>) -> Account {
  account(
    id,
    Credential::Directory {
      home: home.to_path_buf(),
    },
    node,
  )
}

fn env(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
  pairs.iter().map(|(name, value)| ((*name).to_owned(), (*value).to_owned())).collect()
}

fn text(path: &Path) -> &str {
  path.to_str().expect("a scratch path reads as text")
}

#[test]
fn a_program_s_own_environment_names_its_login_and_no_node() {
  let named = program_login(Path::new(MACHINE_HOME), &env(&[("CLAUDE_CONFIG_DIR", "/h/data/env/login-a")]));

  assert_eq!(named.config_dir, "/h/data/env/login-a");
  assert_eq!(named.node, None);

  // A node named with no home the bridge carried is no call over a bridge.
  let bare = program_login(Path::new(MACHINE_HOME), &env(&[("BMO_NODE", "node-a")]));

  assert_eq!(bare.config_dir, MACHINE_HOME);
  assert_eq!(bare.node, None);
}

#[test]
fn a_call_over_a_node_s_bridge_names_the_node_s_login_and_counts_to_that_node_s_account_alone() {
  let data = tempfile::tempdir().unwrap();
  let own = data.path().join("node-logins/person-a");
  let platform = data.path().join("env/login-a");
  let accounts =
    vec![directory("platform-a", &platform, None), directory("person-a", &own, Some("node-a"))];

  // The bridge carried the node program's home under its own name and named the node; this process's own
  // home is the machine's.
  let bridged = program_login(
    Path::new(MACHINE_HOME),
    &env(&[
      (NODE_CONFIG_DIR, text(&own)),
      ("BMO_NODE", "node-a"),
      ("CLAUDE_CONFIG_DIR", MACHINE_HOME),
    ]),
  );

  assert_eq!(bridged.config_dir, text(&own));
  assert_eq!(bridged.node.as_deref(), Some("node-a"));
  assert_eq!(account_of_login(&accounts, &bridged, data.path()).as_deref(), Some("person-a"));

  // The same home named over another node's bridge, or a node naming a login of this machine's, counts to nobody.
  let elsewhere =
    program_login(Path::new(MACHINE_HOME), &env(&[(NODE_CONFIG_DIR, text(&own)), ("BMO_NODE", "node-b")]));
  let reaching = program_login(
    Path::new(MACHINE_HOME),
    &env(&[(NODE_CONFIG_DIR, text(&platform)), ("BMO_NODE", "node-a")]),
  );

  assert_eq!(account_of_login(&accounts, &elsewhere, data.path()), None);
  assert_eq!(account_of_login(&accounts, &reaching, data.path()), None);

  // Named by a program of this machine, the platform's home counts to its own account as it always did.
  let here = program_login(Path::new(MACHINE_HOME), &env(&[("CLAUDE_CONFIG_DIR", text(&platform))]));

  assert_eq!(account_of_login(&accounts, &here, data.path()).as_deref(), Some("platform-a"));
}

#[test]
fn a_token_handed_on_a_node_still_names_its_own_account() {
  let data = tempfile::tempdir().unwrap();
  let file = data.path().join("token-a");

  std::fs::write(&file, "sk-ant-oat01-a-token-of-its-own\n").unwrap();

  let accounts = vec![account("token-a", Credential::Token { file }, None)];
  let login = program_login(
    Path::new(MACHINE_HOME),
    &env(&[
      (NODE_CONFIG_DIR, "/h/data/node-logins/work"),
      ("BMO_NODE", "node-w"),
      ("CLAUDE_CODE_OAUTH_TOKEN", "sk-ant-oat01-a-token-of-its-own"),
    ]),
  );

  assert_eq!(account_of_login(&accounts, &login, data.path()).as_deref(), Some("token-a"));
}

#[test]
fn accounts_that_share_a_home_are_told_apart_by_the_id_the_program_names() {
  let data = tempfile::tempdir().unwrap();
  let home = data.path().join("env/login-a");
  let accounts = vec![
    directory("subscription", &home, None),
    account(
      "endpoint",
      Credential::Endpoint {
        home: home.clone(),
        url: "https://endpoint.test".into(),
        key_file: data.path().join("endpoint.key"),
        models: Default::default(),
      },
      None,
    ),
    directory("on-a-node", &home, Some("node-a")),
  ];
  let here = |id: Option<&str>| {
    let mut held = vec![("CLAUDE_CONFIG_DIR", text(&home))];

    held.extend(id.map(|id| ("BMO_CLAUDE_ACCOUNT", id)));
    account_of_login(&accounts[..2], &program_login(Path::new(MACHINE_HOME), &env(&held)), data.path())
  };

  assert_eq!(here(Some("subscription")).as_deref(), Some("subscription"));
  assert_eq!(here(Some("endpoint")).as_deref(), Some("endpoint"));
  assert_eq!(here(Some("gone")), None);
  assert_eq!(here(None), None);

  let bridged = program_login(
    Path::new(MACHINE_HOME),
    &env(&[
      (NODE_CONFIG_DIR, text(&home)),
      ("BMO_NODE", "node-b"),
      ("BMO_CLAUDE_ACCOUNT", "on-a-node"),
    ]),
  );

  assert_eq!(account_of_login(&accounts, &bridged, data.path()), None);
}
