//! The secret request (docs/tools.md, 「The secret request」): a saved secret is answered by its name and path and
//! never its value; where none is saved, the console's link for the send's room, each value escaped and the
//! person named where the session acts for one; a name no secret's file may carry is refused. Its manifest is
//! held to the tool.

use std::path::Path;

use secret_request_tool::{RequestInput, console_address, request_with};
use serde_json::{Value, json};
use tool_call::{CHAT_VARIABLE, DATA_ROOT_VARIABLE, Session};

fn session(data: &Path, owner: Option<&str>, chat: Option<&str>) -> Session {
  let mut variables =
    std::collections::BTreeMap::from([(DATA_ROOT_VARIABLE.to_owned(), data.display().to_string())]);

  if let Some(chat) = chat {
    variables.insert(CHAT_VARIABLE.to_owned(), chat.to_owned());
  }

  let mut session = Session {
    variables,
    owner_account: owner.map(str::to_owned),
    ..Session::default()
  };

  // The space a record names a person, and the platform's for a caller of no account.
  session.labels.secrets =
    Some(owner.map_or_else(|| "platform".to_owned(), |owner| format!("users/{owner}")));
  session
}

fn fields(name: &str, fields: &[&str]) -> RequestInput {
  RequestInput {
    name: name.to_owned(),
    kind: None,
    fields: Some(fields.iter().map(|field| (*field).to_owned()).collect()),
    purpose: "reading the inbox".to_owned(),
  }
}

fn text(answer: &tool_call::Answer) -> String {
  serde_json::to_string(answer).unwrap()
}

// "where none is saved, the console's link for the send's room, each value escaped, `*` among them"
#[test]
fn an_unsaved_secret_is_answered_with_the_console_link_for_the_send_s_room() {
  let data = tempfile::tempdir().unwrap();
  let answer = text(&request_with(
    &session(data.path(), None, Some("-1001")),
    &fields("mail-imap", &["USER", "PASSWORD*"]),
    Some("https://console.example/"),
  ));

  assert!(
    answer.contains(
      "https://console.example/rooms/-1001?secret=mail-imap&fields=USER%2CPASSWORD%2A&for=reading%20the%20inbox"
    ),
    "{answer}"
  );
  assert!(
    !answer.contains("user="),
    "no person is named for a session that acts for none: {answer}"
  );
  assert!(!answer.contains("\"isError\":true"), "{answer}");

  let no_room = text(&request_with(
    &session(data.path(), None, None),
    &fields("mail-imap", &["USER"]),
    Some("https://console.example"),
  ));

  assert!(no_room.contains("answers no room's send"), "{no_room}");

  let no_address = text(&request_with(
    &session(data.path(), None, Some("-1001")),
    &fields("mail-imap", &["USER"]),
    None,
  ));

  assert!(no_address.contains("console's address is not set"), "{no_address}");
  assert!(!no_address.contains("rooms/"), "{no_address}");
}

// "a saved secret is answered by its name and path, and never its value"
#[test]
fn a_saved_secret_is_answered_by_its_name_and_path_never_its_value() {
  let data = tempfile::tempdir().unwrap();
  let env = data.path().join("env");

  std::fs::create_dir_all(&env).unwrap();
  std::fs::write(env.join("github.token"), "the-value").unwrap();

  let answer = text(&request_with(
    &session(data.path(), None, Some("-1001")),
    &RequestInput {
      name: "github.token".to_owned(),
      kind: Some("github-token".to_owned()),
      fields: None,
      purpose: "pushing".to_owned(),
    },
    Some("https://console.example"),
  ));

  assert!(answer.contains("is saved at"), "{answer}");
  assert!(answer.contains(&env.join("github.token").display().to_string()), "{answer}");
  assert!(!answer.contains("the-value"), "{answer}");
  assert!(!answer.contains("rooms/"), "{answer}");
}

// "a session that acts for a person saves into that person's own space and names them on the link"
#[test]
fn a_person_s_session_reads_their_own_space_and_names_them_on_the_link() {
  let data = tempfile::tempdir().unwrap();

  std::fs::create_dir_all(data.path().join("env")).unwrap();
  std::fs::write(data.path().join("env").join("mail-imap"), "x").unwrap();

  let answer = text(&request_with(
    &session(data.path(), Some("8"), Some("-1001")),
    &fields("mail-imap", &["USER"]),
    Some("https://console.example"),
  ));

  assert!(
    answer.contains("No secret mail-imap is saved"),
    "the platform's own file is not the person's: {answer}"
  );
  assert!(answer.contains("&user=8"), "{answer}");

  let own = data.path().join("env").join("users").join("8");

  std::fs::create_dir_all(&own).unwrap();
  std::fs::write(own.join("mail-imap"), "x").unwrap();

  let saved = text(&request_with(
    &session(data.path(), Some("8"), Some("-1001")),
    &fields("mail-imap", &["USER"]),
    Some("https://console.example"),
  ));

  assert!(saved.contains(&own.join("mail-imap").display().to_string()), "{saved}");
}

// "an administrator's secret in the platform space is found": the record names an administrator's session the
// platform space, so the file the console saved into `env/` itself is answered saved, and an unsaved one's link names
// the person, whose save the console puts in that same space
#[test]
fn an_administrator_s_session_reads_the_platform_space() {
  let data = tempfile::tempdir().unwrap();
  let administrator = || {
    let mut session = session(data.path(), Some("7"), Some("-1001"));

    session.labels.secrets = Some("platform".to_owned());
    session
  };
  let env = data.path().join("env");

  std::fs::create_dir_all(&env).unwrap();
  std::fs::write(env.join("demo-token"), "the-value").unwrap();

  let saved = text(&request_with(
    &administrator(),
    &fields("demo-token", &["TOKEN"]),
    Some("https://console.example"),
  ));

  assert!(saved.contains(&format!("is saved at {}", env.join("demo-token").display())), "{saved}");
  assert!(!saved.contains("the-value"), "{saved}");

  let unsaved = text(&request_with(
    &administrator(),
    &fields("other-token", &["TOKEN"]),
    Some("https://console.example"),
  ));

  assert!(unsaved.contains("No secret other-token is saved"), "{unsaved}");
  assert!(unsaved.contains("&user=7"), "{unsaved}");
}

// "a record of an account naming no space it knows is answered as unreadable and never as missing": it says
// nothing of whether the secret is saved, names no path and writes no link, wherever a file of the name stands
#[test]
fn an_account_s_session_naming_no_known_space_is_answered_unreadable() {
  let data = tempfile::tempdir().unwrap();
  let env = data.path().join("env");

  std::fs::create_dir_all(env.join("users").join("8")).unwrap();
  std::fs::write(env.join("mail-imap"), "x").unwrap();
  std::fs::write(env.join("users").join("8").join("mail-imap"), "x").unwrap();

  for label in [None, Some("users/../7"), Some("")] {
    let mut unread = session(data.path(), Some("8"), Some("-1001"));

    unread.labels.secrets = label.map(str::to_owned);

    let answer =
      text(&request_with(&unread, &fields("mail-imap", &["USER"]), Some("https://console.example")));

    assert!(answer.contains("cannot be read now"), "{label:?}: {answer}");
    assert!(!answer.contains("No secret") && !answer.contains("saved at"), "{label:?}: {answer}");
    assert!(
      !answer.contains("rooms/") && !answer.contains(&env.display().to_string()),
      "{label:?}: {answer}"
    );
  }
}

// "a record of the deployment's own names no space, its space being the platform's"
#[test]
fn the_deployment_s_own_session_reads_the_platform_s_space() {
  let data = tempfile::tempdir().unwrap();

  std::fs::create_dir_all(data.path().join("env")).unwrap();
  std::fs::write(data.path().join("env").join("mail-imap"), "x").unwrap();

  let mut own = session(data.path(), None, Some("-1001"));

  own.labels.secrets = None;

  let answer = text(&request_with(&own, &fields("mail-imap", &["USER"]), Some("https://console.example")));

  assert!(answer.contains("saved at"), "{answer}");
}

// "a unit's session is answered its unit's own place instead": its space is the unit's, and an unsaved secret is
// answered the unit's secret store on the console's organisation screen with what to save there, needing no room;
// with no company named, no link is written
#[test]
fn a_unit_s_session_reads_the_unit_s_space_and_is_answered_its_secret_store() {
  let data = tempfile::tempdir().unwrap();
  let unit = |company: Option<i64>| {
    let mut session = session(data.path(), None, None);

    session.labels.unit = Some(12);
    session.labels.company = company;
    session.labels.secrets = Some("units/12".to_owned());
    session
  };
  let own = data.path().join("env").join("units").join("12");

  std::fs::create_dir_all(data.path().join("env")).unwrap();
  std::fs::write(data.path().join("env").join("mail-imap"), "x").unwrap();

  let answer = text(&request_with(
    &unit(Some(3)),
    &fields("mail-imap", &["USER", "PASSWORD*"]),
    Some("https://console.example/"),
  ));

  assert!(
    answer.contains("No secret mail-imap is saved in organisation unit 12's space"),
    "the platform's own file is not the unit's: {answer}"
  );
  assert!(
    answer.contains("https://console.example/organization?company=3&unit=12&tab=secrets"),
    "{answer}"
  );
  assert!(answer.contains("with the fields USER, PASSWORD*, for reading the inbox"), "{answer}");
  assert!(answer.contains(&own.join("mail-imap").display().to_string()), "{answer}");
  assert!(!answer.contains("?secret=") && !answer.contains("user="), "{answer}");
  assert!(!answer.contains("\"isError\":true"), "{answer}");

  let no_company = text(&request_with(
    &unit(None),
    &fields("mail-imap", &["USER"]),
    Some("https://console.example"),
  ));

  assert!(no_company.contains("company could not be read"), "{no_company}");
  assert!(!no_company.contains("organization?"), "{no_company}");

  std::fs::create_dir_all(&own).unwrap();
  std::fs::write(own.join("mail-imap"), "x").unwrap();

  let saved = text(&request_with(
    &unit(Some(3)),
    &fields("mail-imap", &["USER"]),
    Some("https://console.example"),
  ));

  assert!(saved.contains("is saved at"), "{saved}");
  assert!(saved.contains(&own.join("mail-imap").display().to_string()), "{saved}");
}

// "a name no secret's file may carry, and a request naming both a kind and fields, are refused"
#[test]
fn a_bad_name_and_a_request_naming_kind_and_fields_are_refused() {
  let data = tempfile::tempdir().unwrap();
  let asked = |name: &str| {
    text(&request_with(
      &session(data.path(), None, Some("-1001")),
      &fields(name, &["USER"]),
      Some("https://console.example"),
    ))
  };

  for name in [".hidden", "key.previous", "a/b", "", "space name"] {
    let answer = asked(name);

    assert!(answer.contains("\"isError\":true"), "{name}: {answer}");
    assert!(answer.contains("no secret's name"), "{name}: {answer}");
  }

  let both = text(&request_with(
    &session(data.path(), None, Some("-1001")),
    &RequestInput {
      name: "mail-imap".to_owned(),
      kind: Some("imap".to_owned()),
      fields: Some(vec!["USER".to_owned()]),
      purpose: "x".to_owned(),
    },
    Some("https://console.example"),
  ));

  assert!(both.contains("not both"), "{both}");
}

// "it still gives the link, and says it opens only on the server, for a room and for a unit"
#[test]
fn a_link_on_an_address_naming_the_server_alone_says_so() {
  let data = tempfile::tempdir().unwrap();
  let mut unit = session(data.path(), None, None);

  unit.labels.unit = Some(12);
  unit.labels.company = Some(3);
  unit.labels.secrets = Some("units/12".to_owned());

  let room = session(data.path(), None, Some("-1001"));
  let addresses = [
    ("http://127.0.0.1:3000/bmo/", "http://127.0.0.1:3000/bmo/", true),
    ("http://localhost", "http://localhost/", true),
    ("http://console.localhost", "http://console.localhost/", true),
    ("http://[::1]/", "http://[::1]/", true),
    ("http://0.0.0.0", "http://0.0.0.0/", true),
    ("https://console.example", "https://console.example/", false),
  ];

  for (address, base, alone) in addresses {
    for (asking, path) in [(&room, "rooms/-1001?secret="), (&unit, "organization?company=3")] {
      let answer = text(&request_with(asking, &fields("mail-imap", &["USER"]), Some(address)));

      assert!(answer.contains(&format!("{base}{path}")), "{address}: {answer}");
      assert_eq!(answer.contains("only in a browser on the server itself"), alone, "{address}: {answer}");
    }
  }
}

#[test]
fn the_console_address_is_the_variable_else_agency_s_settings() {
  let data = tempfile::tempdir().unwrap();

  assert_eq!(console_address(data.path(), |_| None), None);

  std::fs::create_dir_all(data.path().join("env")).unwrap();
  std::fs::write(data.path().join("env").join("agency.env"), "BMO_CONSOLE_ADDRESS=https://from.file/\n")
    .unwrap();

  assert_eq!(console_address(data.path(), |_| None).as_deref(), Some("https://from.file/"));
  assert_eq!(
    console_address(data.path(), |_| Some("https://from.env".to_owned())).as_deref(),
    Some("https://from.env")
  );
}

#[test]
fn the_secret_request_entry_is_declared_as_its_tool_answers_it() {
  let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("tools").join("secret_request");
  let manifest: toml::Value =
    toml::from_str(&std::fs::read_to_string(folder.join("tool.toml")).unwrap()).unwrap();
  let entry = &manifest["entry"].as_array().unwrap()[0];

  assert_eq!(entry["namespace"].as_str(), Some(secret_request_tool::NAMESPACE));
  assert_eq!(entry["name"].as_str(), Some(secret_request_tool::NAME));
  assert_eq!(entry["title"].as_str(), Some(secret_request_tool::TITLE));
  assert_eq!(entry["description"].as_str(), Some(secret_request_tool::DESCRIPTION));
  assert!(folder.join(entry["manual"].as_str().unwrap()).is_file());

  let schema: Value =
    serde_json::from_str(&std::fs::read_to_string(folder.join("secret_request.json")).unwrap()).unwrap();

  assert_eq!(schema["required"], json!(["name", "for"]));
  assert_eq!(schema["additionalProperties"], false);
}
