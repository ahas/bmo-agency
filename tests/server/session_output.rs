//! What a session's run has written so far (docs/api.md, 「Sessions」, the output read): the text blocks
//! its answers wrote in the record, in order; read while the run goes and after it was stopped, begun
//! again by an attempt that goes out again and by the session's next run; held under the session, so
//! each session keeps its current or last run's words; and nothing found for a session that never
//! carried a run.

use std::collections::HashMap;
use std::sync::Arc;

use crate::support::grounds::deployment;
use agency_server::Service;
use agency_server::config::Config;
use agency_server::herdr_backend::HerdrSessions;
use agency_server::job_run::claude::send::assistant_texts;
use agency_server::places::{Ground, Places};
use agency_server::session_output::Outputs;
use agent_session::{Apart, FaultKind, Output, Scope, SessionId, Sessions, Start};
use harness_providers::Machine;
use serde_json::json;

use crate::support::scratch::Scratch;

fn said(texts: &[&str]) -> String {
  json!({
    "type": "assistant",
    "message": { "content": texts.iter().map(|text| json!({ "type": "text", "text": text })).collect::<Vec<_>>() },
  })
  .to_string()
}

#[test]
fn what_a_send_wrote_is_every_text_block_its_answers_wrote_in_order() {
  let lines = [
    said(&["TITLE: the angle"]),
    json!({ "type": "assistant", "message": { "content": [{ "type": "tool_use", "name": "Bash" }] } })
      .to_string(),
    json!({ "type": "user", "message": { "content": [{ "type": "text", "text": "a tool's result" }] } })
      .to_string(),
    "not a record line".to_owned(),
    said(&["first finding", "second finding"]),
  ];

  assert_eq!(assistant_texts(&lines), ["TITLE: the angle", "first finding", "second finding"]);
}

fn session() -> SessionId {
  SessionId("branch-a@run:1".into())
}

#[test]
fn a_running_runs_words_are_read_as_they_are_written_and_stand_once_it_is_stopped() {
  let outputs = Outputs::default();

  assert_eq!(outputs.read(&session()), None, "a run the session never carried has nothing to read");

  outputs.begun(&session(), "bmo-research-7");
  outputs.wrote(&session(), &["TITLE: the angle".into()]);
  outputs.wrote(&session(), &["first finding".into()]);

  assert_eq!(
    outputs.read(&session()),
    Some(Output {
      run: "bmo-research-7".into(),
      running: true,
      text: "TITLE: the angle\n\nfirst finding".into(),
      waiting: None,
    })
  );

  outputs.ended(&session(), "bmo-research-7");

  assert_eq!(
    outputs.read(&session()),
    Some(Output {
      run: "bmo-research-7".into(),
      running: false,
      text: "TITLE: the angle\n\nfirst finding".into(),
      waiting: None,
    }),
    "a run stopped from outside leaves what it wrote"
  );

  outputs.forget(&session());

  assert_eq!(outputs.read(&session()), None, "an ended session takes its words with it");
}

#[test]
fn the_end_of_another_run_leaves_the_run_the_session_carries_going() {
  let outputs = Outputs::default();

  outputs.begun(&session(), "run-2");
  outputs.wrote(&session(), &["words".into()]);
  outputs.ended(&session(), "run-1");

  assert!(
    outputs.read(&session()).unwrap().running,
    "a run that was not the one named is not ended"
  );
}

#[test]
fn an_attempt_that_goes_out_again_and_the_next_run_begin_the_words_again() {
  let outputs = Outputs::default();

  outputs.begun(&session(), "run-1");
  outputs.wrote(&session(), &["on the first login".into()]);
  outputs.attempted(&session());
  outputs.wrote(&session(), &["on the next one".into()]);

  assert_eq!(outputs.read(&session()).unwrap().text, "on the next one");

  outputs.ended(&session(), "bmo-research-7");
  outputs.begun(&session(), "run-2");

  assert_eq!(
    outputs.read(&session()),
    Some(Output {
      run: "run-2".into(),
      running: true,
      text: String::new(),
      waiting: None,
    })
  );
  outputs.wrote(&SessionId("branch-b@run:2".into()), &["elsewhere".into()]);
  assert_eq!(outputs.read(&session()).unwrap().text, "", "words are their own session's alone");
}

#[tokio::test]
async fn every_scope_answers_a_send_it_never_carried_as_nothing_found() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let at = |path: std::path::PathBuf| path.to_string_lossy().into_owned();
  let machine = Machine::with_env(
    [
      ("HOME".to_owned(), at(home.path().to_path_buf())),
      ("PATH".to_owned(), "/usr/bin:/bin".to_owned()),
    ],
    home.path().join("data"),
  );

  store::seed::settle(scratch.db(), &deployment(&machine)).await.unwrap();

  let variables: HashMap<String, String> = HashMap::new();
  let service =
    Service::new(scratch.db().clone(), Config::read(|name| variables.get(name).cloned()).unwrap());
  let sessions = HerdrSessions::new(Places::new(Ground::new(&service, &machine, None), Arc::default()));
  let apart = sessions
    .start(Start {
      agent: "branch-a".into(),
      scope: Scope::Apart(Apart {
        provider: "claude-code".into(),
        model: "claude-sonnet-5".into(),
        cwd: "/tmp/run".into(),
        todo: None,
        role: None,
        ..Apart::default()
      }),
    })
    .await
    .unwrap();

  assert_eq!(sessions.output(&apart.id).await.unwrap_err().kind, FaultKind::Unknown);
  assert_eq!(
    sessions.output(&SessionId("branch-a@run:99".into())).await.unwrap_err().kind,
    FaultKind::Unknown,
    "a session never started names nothing"
  );
}
