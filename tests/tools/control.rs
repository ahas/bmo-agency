//! How a placed tool reaches agency's server (docs/tools.md, 「Agency's server as a tool reaches it」): the port and
//! the token its own environment or the data root's `env/agency.env` name, and the refusals where either cannot be
//! read, each naming what is missing.

use std::path::Path;

use tool_call::Control;

fn none(_: &str) -> Option<String> {
  None
}

fn root_with(env_file: &str) -> tempfile::TempDir {
  let root = tempfile::tempdir().unwrap();

  std::fs::create_dir_all(root.path().join("env")).unwrap();
  std::fs::write(root.path().join("env").join("agency.env"), env_file).unwrap();
  root
}

fn read(root: &Path) -> Result<Control, String> {
  Control::read(root, none)
}

#[test]
fn the_file_and_the_environment_name_the_server_and_a_named_port_is_the_declared_one_where_none_is_named() {
  let root = root_with("AGENCY_CONTROL_TOKEN=\"from-file\"\n");

  assert_eq!(
    read(root.path()).unwrap(),
    Control {
      port: 3220,
      token: "from-file".into()
    }
  );

  let named = Control::read(root.path(), |name| match name {
    "AGENCY_CONTROL_PORT" => Some("4001".into()),
    "AGENCY_CONTROL_TOKEN" => Some("from-env".into()),
    _ => None,
  });

  assert_eq!(
    named.unwrap(),
    Control {
      port: 4001,
      token: "from-env".into()
    }
  );
}

#[test]
fn a_missing_file_names_nothing_and_a_file_that_stands_unread_is_refused_with_its_path() {
  let root = tempfile::tempdir().unwrap();
  let from_env =
    Control::read(root.path(), |name| (name == "AGENCY_CONTROL_TOKEN").then(|| "t".to_owned()));

  assert_eq!(from_env.unwrap().token, "t");

  let unread = root.path().join("env").join("agency.env");

  std::fs::create_dir_all(&unread).unwrap();

  let why = read(root.path()).unwrap_err();

  assert!(why.contains(&unread.display().to_string()), "{why}");
}

#[test]
fn a_port_that_is_no_number_is_refused_naming_the_variable() {
  let root = root_with("AGENCY_CONTROL_PORT=http\nAGENCY_CONTROL_TOKEN=t\n");
  let why = read(root.path()).unwrap_err();

  assert!(why.contains("AGENCY_CONTROL_PORT"), "{why}");
}

#[test]
fn a_token_named_nowhere_is_refused_naming_both_variables() {
  let root = root_with("AGENCY_CONTROL_PORT=3220\n");
  let why = read(root.path()).unwrap_err();

  assert!(
    why.contains("AGENCY_CONTROL_TOKEN") && why.contains("AGENCY_CONTROL_TOKEN_FILE"),
    "{why}"
  );
}

#[test]
fn a_token_file_that_cannot_be_read_or_holds_nothing_is_refused_naming_the_file() {
  let root = root_with("");
  let gone = root.path().join("gone.token");
  let empty = root.path().join("empty.token");

  std::fs::write(&empty, "\n").unwrap();

  for file in [&gone, &empty] {
    let file = file.display().to_string();
    let why =
      Control::read(root.path(), |name| (name == "AGENCY_CONTROL_TOKEN_FILE").then(|| file.clone()))
        .unwrap_err();

    assert!(why.contains(&file) && why.contains("AGENCY_CONTROL_TOKEN_FILE"), "{why}");
  }
}

#[tokio::test]
async fn a_tool_called_under_a_record_naming_no_data_root_is_refused_before_agency_is_asked() {
  let answer =
    jobs_tool::call(&tool_call::Session::default(), "bmo/file_item", serde_json::json!({})).await;

  assert!(answer.is_error);
  assert!(answer.plain().contains("BMO_DATA_DIR"), "{}", answer.plain());
}
