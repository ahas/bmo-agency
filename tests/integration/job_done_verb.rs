//! A job's word that its work is done, said from the job's own shell (docs/job-review.md, 「The worker's word that
//! the work is done」): a job's send a standing program carries keeps no run's own variables in the program's
//! environment, so `bmo job done` reads the job's run from the run standing in the program's place, as every verb
//! reads a run's own variables; a process in no job's run is refused.

use std::sync::{Arc, Mutex};

use agency_server::door::place_run::begin_run;
use serde_json::{Value, json};

use crate::support::binary;

// A stand-in for agency's server that keeps every word of work done it is told and answers it kept.
async fn server(told: Arc<Mutex<Vec<Value>>>) -> u16 {
  let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
  let port = listener.local_addr().unwrap().port();
  let app = axum::Router::new().route(
    "/work-done",
    axum::routing::post(move |axum::Json(asked): axum::Json<Value>| {
      let told = told.clone();

      async move {
        told.lock().unwrap().push(asked.clone());

        (
          axum::http::StatusCode::CREATED,
          axum::Json(json!({
            "jobId": 7,
            "heads": {},
            "liveChecks": asked.get("liveChecks").cloned().unwrap_or_else(|| json!([])),
            "parts": asked.get("parts").cloned().unwrap_or_else(|| json!([])),
            "blocked": asked.get("blocked"),
            "results": asked.get("results").cloned().unwrap_or_else(|| json!([])),
          })),
        )
      }
    }),
  );

  tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
  port
}

// `bmo job done` as a job's shell runs it, with the variables given and none of the run's own of the caller's.
fn done(
  data: &std::path::Path,
  port: u16,
  env: &[(&str, String)],
  parts: &[&str],
  part_in: &[&str],
  did_part: Option<&str>,
) -> (i32, String) {
  let mut command = std::process::Command::new(binary::path("bmo-agency"));

  command.args(["job", "done", "--live-check", "the filter offers the four categories"]);

  for part in parts {
    command.args(["--part", part]);
  }

  for repository in part_in {
    command.args(["--part-in", repository]);
  }

  if let Some(number) = did_part {
    command.args(["--did-part", number]);
  }

  let ran = command
    .env("BMO_DATA_DIR", data)
    .env("AGENCY_CONTROL_PORT", port.to_string())
    .env("BMO_MCP_TOKEN", "a-job-token")
    .env_remove("BMO_RUN_NAME")
    .env_remove("BMO_AGENT_PLACE")
    .env_remove("AGENCY_CONTROL_TOKEN")
    .env_remove("AGENCY_CONTROL_TOKEN_FILE")
    .envs(env.iter().map(|(name, value)| (*name, value.as_str())))
    .stdin(std::process::Stdio::null())
    .output()
    .unwrap();

  (
    ran.status.code().unwrap_or(-1),
    format!("{}{}", String::from_utf8_lossy(&ran.stdout), String::from_utf8_lossy(&ran.stderr)),
  )
}

#[tokio::test(flavor = "multi_thread")]
async fn a_job_s_shell_in_a_standing_program_s_place_says_its_work_is_done_for_the_run_standing_there() {
  let data = tempfile::tempdir().unwrap();
  let place = tempfile::tempdir().unwrap();
  let told = Arc::new(Mutex::new(Vec::new()));
  let port = server(told.clone()).await;

  // The run standing in the place is the job's, its own variables kept there rather than in the program's.
  begin_run(
    place.path(),
    "job-7",
    "the job's send",
    1,
    [("BMO_RUN_NAME".to_owned(), "job-7".to_owned())].into(),
  )
  .unwrap();

  let (code, said) = done(
    data.path(),
    port,
    &[("BMO_AGENT_PLACE", place.path().to_string_lossy().into_owned())],
    &[],
    &[],
    None,
  );

  assert_eq!(code, 0, "{said}");
  assert!(said.contains("job 7 said its work is done"), "{said}");
  assert_eq!(
    told.lock().unwrap().iter().map(|asked| asked["runName"].clone()).collect::<Vec<_>>(),
    [json!("job-7")],
    "the word names the job's run"
  );

  // The parts an investigation names go to the server, and the lines say what the work runs in.
  let (code, said) = done(
    data.path(),
    port,
    &[("BMO_AGENT_PLACE", place.path().to_string_lossy().into_owned())],
    &["Mend the guard", "Mend its test"],
    &["bmo-agency", "bmo-pipeline"],
    Some("2"),
  );

  assert_eq!(code, 0, "{said}");
  assert!(said.contains("the work runs in 2 parts"), "{said}");
  assert!(said.contains("Mend the guard") && said.contains("Mend its test"), "{said}");
  assert_eq!(told.lock().unwrap()[1]["parts"], json!(["Mend the guard", "Mend its test"]));
  assert_eq!(told.lock().unwrap()[1]["partRepositories"], json!(["bmo-agency", "bmo-pipeline"]));
  assert!(told.lock().unwrap()[0].get("partRepositories").is_none(), "no repository, no field");
  assert_eq!(told.lock().unwrap()[1]["didPart"], json!(2));
  assert!(told.lock().unwrap()[0].get("didPart").is_none(), "no part number, no field");

  // A blocked word goes to the server, and the line says the job waits for the supervisor's answer.
  let ran = std::process::Command::new(binary::path("bmo-agency"))
    .args(["job", "done", "--blocked", "which of the two keys to keep"])
    .env("BMO_DATA_DIR", data.path())
    .env("AGENCY_CONTROL_PORT", port.to_string())
    .env("BMO_MCP_TOKEN", "a-job-token")
    .env("BMO_AGENT_PLACE", place.path())
    .env_remove("BMO_RUN_NAME")
    .env_remove("AGENCY_CONTROL_TOKEN")
    .env_remove("AGENCY_CONTROL_TOKEN_FILE")
    .stdin(std::process::Stdio::null())
    .output()
    .unwrap();
  let said = String::from_utf8_lossy(&ran.stdout);

  assert!(ran.status.success(), "{said}{}", String::from_utf8_lossy(&ran.stderr));
  assert!(said.contains("the job waits for the answer: which of the two keys to keep"), "{said}");
  assert_eq!(told.lock().unwrap()[2]["blocked"], json!("which of the two keys to keep"));

  // The files an investigation says its steps change go to the server by repository and path, and a word that
  // names no repository is refused before anything is told.
  let changing = |given: &str| {
    std::process::Command::new(binary::path("bmo-agency"))
      .args(["job", "done", "--changes", given])
      .env("BMO_DATA_DIR", data.path())
      .env("AGENCY_CONTROL_PORT", port.to_string())
      .env("BMO_MCP_TOKEN", "a-job-token")
      .env("BMO_AGENT_PLACE", place.path())
      .env_remove("BMO_RUN_NAME")
      .env_remove("AGENCY_CONTROL_TOKEN")
      .env_remove("AGENCY_CONTROL_TOKEN_FILE")
      .stdin(std::process::Stdio::null())
      .output()
      .unwrap()
  };

  assert!(changing("bmo-agency:src/a:b.rs").status.success());
  assert_eq!(
    told.lock().unwrap()[3]["changes"],
    json!([{ "repository": "bmo-agency", "path": "src/a:b.rs" }])
  );
  assert!(told.lock().unwrap()[0].get("changes").is_none(), "no file named, no field");

  for wrong in ["src/lib.rs", ":src/lib.rs", "bmo-agency:"] {
    assert!(!changing(wrong).status.success(), "{wrong}");
  }

  // A process in no run of a job is refused, and nothing is told.
  let (code, said) = done(data.path(), port, &[], &[], &[], None);

  assert_ne!(code, 0, "{said}");
  assert!(said.contains("not run inside one"), "{said}");
  assert_eq!(told.lock().unwrap().len(), 4);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_result_file_is_named_by_what_it_holds_and_one_that_is_no_file_is_refused() {
  let data = tempfile::tempdir().unwrap();
  let made = tempfile::tempdir().unwrap();
  let told = Arc::new(Mutex::new(Vec::new()));
  let port = server(told.clone()).await;
  let clip = made.path().join("clip.mp4");
  let link = made.path().join("latest");

  std::fs::write(&clip, "abc").unwrap();
  std::os::unix::fs::symlink(&clip, &link).unwrap();

  let say = |result: &std::path::Path| {
    std::process::Command::new(binary::path("bmo-agency"))
      .args(["job", "done", "--result"])
      .arg(result)
      .env("BMO_DATA_DIR", data.path())
      .env("AGENCY_CONTROL_PORT", port.to_string())
      .env("BMO_MCP_TOKEN", "a-job-token")
      .env_remove("BMO_AGENT_PLACE")
      .env("BMO_RUN_NAME", "job-7")
      .env_remove("AGENCY_CONTROL_TOKEN")
      .env_remove("AGENCY_CONTROL_TOKEN_FILE")
      .stdin(std::process::Stdio::null())
      .output()
      .unwrap()
  };
  let ran = say(&link);
  let said = String::from_utf8_lossy(&ran.stdout);
  let sha256 = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";

  assert!(ran.status.success(), "{said}{}", String::from_utf8_lossy(&ran.stderr));
  assert!(said.contains("result kept: clip.mp4"), "{said}");
  assert_eq!(
    told.lock().unwrap()[0]["results"],
    json!([{ "path": std::fs::canonicalize(&clip).unwrap(), "name": "clip.mp4", "sha256": sha256 }])
  );

  for wrong in [made.path().join("missing.png"), made.path().to_path_buf()] {
    let ran = say(&wrong);
    let said = String::from_utf8_lossy(&ran.stderr);

    assert!(!ran.status.success() && said.contains("the result"), "{said}");
  }

  assert_eq!(told.lock().unwrap().len(), 1, "a refused result tells nothing");
}
