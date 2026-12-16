//! The harness plugin's MCP server as a harness starts it: `bmo-agency mcp` over pipes, its tools listed as
//! the OpenAPI document states them; and its tools called on a running server, each reaching its route.

use std::io::{BufRead, BufReader, Write};
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::http::StatusCode;
use axum::routing::post;
use axum::{Json, Router};
use serde_json::{Value, json};

use crate::support::binary;
use crate::support::scratch::Scratch;
use crate::support::standing;

#[tokio::test(flavor = "multi_thread")]
async fn the_mcp_server_starts_and_lists_exactly_the_document_s_tools() {
  let binary = binary::path("bmo-agency");

  let listed = tokio::task::spawn_blocking(move || {
    let mut child = Command::new(binary)
      .args(["mcp", "--agent", "chat-agent"])
      .env("AGENCY_URL", "http://[::1]:1")
      .env("AGENCY_CONTROL_TOKEN", "secret")
      .stdin(Stdio::piped())
      .stdout(Stdio::piped())
      .stderr(Stdio::null())
      .spawn()
      .expect("the plugin starts");
    let mut input = child.stdin.take().expect("its standard input");
    let mut output = BufReader::new(child.stdout.take().expect("its standard output"));

    for request in [
      json!({
        "jsonrpc": "2.0", "id": 1, "method": "initialize",
        "params": {
          "protocolVersion": "2025-06-18",
          "capabilities": {},
          "clientInfo": { "name": "test", "version": "1" },
        },
      }),
      json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }),
      json!({ "jsonrpc": "2.0", "id": 2, "method": "tools/list", "params": {} }),
    ] {
      writeln!(input, "{request}").expect("the request is written");
      input.flush().expect("the request is flushed");
    }

    let mut names = Vec::new();

    for _ in 0..20 {
      let mut line = String::new();

      if output.read_line(&mut line).unwrap_or(0) == 0 {
        break;
      }
      let Ok(answer) = serde_json::from_str::<Value>(&line) else { continue };

      if answer["id"] == json!(2) {
        names = answer["result"]["tools"]
          .as_array()
          .expect("tools are listed")
          .iter()
          .map(|tool| tool["name"].as_str().expect("a tool has a name").to_owned())
          .collect();
        break;
      }
    }

    let _ = child.kill();
    let _ = child.wait();

    names
  });

  let names = tokio::time::timeout(Duration::from_secs(30), listed)
    .await
    .expect("the plugin answers")
    .expect("the reader runs");

  // A server started for an agent files that agent's items.
  assert_eq!(
    names,
    [
      "file_item",
      "rewrite_item",
      "stop_job",
      "move_job",
      "review_job",
      "agent_road_add",
      "agent_road_set",
      "agent_road_remove",
      "agent_road_move",
      "supervisor_account_list",
      "supervisor_account_add",
      "supervisor_account_set",
      "supervisor_account_remove",
      "assign_worker",
      "release_worker",
      "run_job"
    ]
  );
}

// What a plugin started for `chat-agent` with `plugin_args` beside its own answers to a `name` call on `route`
// carrying `arguments`, and the bodies agency's stand-in was asked of it. The place the plugin stands in holds a
// run of its own answering room -7 and message 11, which a filing reads off that record.
async fn tool_through_the_plugin(
  plugin_args: &'static [&'static str],
  route: &'static str,
  name: &'static str,
  arguments: Value,
) -> (Value, Vec<Value>) {
  let binary = binary::path("bmo-agency");
  // A stand-in of agency's server which refuses with words of its own, every body it was asked kept.
  let asked = Arc::new(Mutex::new(Vec::<Value>::new()));
  let kept = asked.clone();
  let app = Router::new().route(
    route,
    post(move |Json(body): Json<Value>| {
      let kept = kept.clone();

      async move {
        kept.lock().unwrap().push(body);

        (
          StatusCode::CONFLICT,
          Json(json!({ "code": "stand-in", "error": "the stand-in took the call" })),
        )
      }
    }),
  );
  let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
  let agency = format!("http://{}", listener.local_addr().unwrap());

  tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
  let root = tempfile::tempdir().unwrap();
  let place = root.path().join("place");

  std::fs::create_dir_all(&place).unwrap();
  std::fs::write(
    place.join("run.json"),
    json!({ "name": "chat:-7:1", "person": false, "startedAt": 1,
      "env": { "BMO_TURN_CHAT": "-7", "BMO_TURN_MESSAGES": "11", "BMO_TURN_PRIVILEGED": "0" } })
    .to_string(),
  )
  .unwrap();

  let data = root.path().to_path_buf();
  let answered = tokio::task::spawn_blocking(move || {
    let mut child = Command::new(binary)
      .args(["mcp", "--agent", "chat-agent"])
      .args(plugin_args)
      .env("AGENCY_URL", &agency)
      .env("AGENCY_CONTROL_TOKEN", "secret")
      .env("BMO_AGENT_PLACE", &place)
      .env("BMO_DATA_DIR", &data)
      .env_remove("WEB_ADDRESS")
      .env_remove("WEB_TOKEN")
      .stdin(Stdio::piped())
      .stdout(Stdio::piped())
      .stderr(Stdio::null())
      .spawn()
      .expect("the plugin starts");
    let mut input = child.stdin.take().expect("its standard input");
    let mut output = BufReader::new(child.stdout.take().expect("its standard output"));

    for request in [
      json!({
        "jsonrpc": "2.0", "id": 1, "method": "initialize",
        "params": {
          "protocolVersion": "2025-06-18",
          "capabilities": {},
          "clientInfo": { "name": "test", "version": "1" },
        },
      }),
      json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }),
      json!({ "jsonrpc": "2.0", "id": 2, "method": "tools/call", "params": { "name": name, "arguments": arguments } }),
    ] {
      writeln!(input, "{request}").expect("the request is written");
      input.flush().expect("the request is flushed");
    }

    let mut answer = Value::Null;

    for _ in 0..20 {
      let mut line = String::new();

      if output.read_line(&mut line).unwrap_or(0) == 0 {
        break;
      }
      let Ok(read) = serde_json::from_str::<Value>(&line) else { continue };

      if read["id"] == json!(2) {
        answer = read;
        break;
      }
    }

    let _ = child.kill();
    let _ = child.wait();

    answer
  });

  let answer = tokio::time::timeout(Duration::from_secs(30), answered)
    .await
    .expect("the plugin answers")
    .expect("the reader runs");
  let asked = asked.lock().unwrap().clone();

  (answer, asked)
}

#[tokio::test(flavor = "multi_thread")]
async fn a_chat_agent_s_run_job_reaches_agency_with_the_agent_as_holder() {
  let (answer, asked) = tool_through_the_plugin(
    &[],
    "/jobs",
    "run_job",
    json!({
      "assignmentId": 1, "itemId": 2, "leaseId": 3, "holderName": "another-supervisor",
      "item": { "title": "t", "goal": "b", "stage": "the first step", "labels": {}, "scope": null },
    }),
  )
  .await;
  let text = answer.to_string();

  // No account service is named, and none is asked: the job goes to agency, whose answer is the tool's.
  assert!(text.contains("the stand-in took the call"), "{text}");
  assert!(!text.contains("not-permitted"), "{text}");
  assert_eq!(asked.len(), 1, "agency was asked the job once");
  // A server started for an agent launches as that agent alone, whatever holder the call named.
  assert_eq!(asked[0]["holderName"], "chat-agent");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_run_job_with_resume_reaches_agency_with_resume_kept() {
  let (_, asked) = tool_through_the_plugin(
    &[],
    "/jobs",
    "run_job",
    json!({
      "assignmentId": 1, "itemId": 2, "leaseId": 3, "holderName": "another-supervisor",
      "item": { "title": "t", "goal": "b", "stage": "the first step", "labels": {}, "scope": null },
      "resume": true,
    }),
  )
  .await;

  assert_eq!(asked.len(), 1, "agency was asked the job once");
  assert_eq!(asked[0]["resume"], true);
}

// The filing reads the room and the messages off the run standing in the place the plugin was started for, not
// off anything the model writes: the run.json names room -7 and message 11, and the ask carries them.
#[tokio::test(flavor = "multi_thread")]
async fn a_file_item_call_carries_the_room_and_messages_of_the_run_standing_in_the_place() {
  let (_, asked) = tool_through_the_plugin(
    &[],
    "/item-filings",
    "file_item",
    json!({ "title": "t", "goal": "g", "queueName": "q" }),
  )
  .await;

  assert_eq!(asked.len(), 1, "agency was asked the filing once");
  assert_eq!(asked[0]["room"], -7);
  assert_eq!(asked[0]["messages"], json!([11]));
}

#[tokio::test(flavor = "multi_thread")]
async fn the_supervisor_account_tools_list_add_change_and_remove_through_a_running_server() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let data = home.path().join("data");
  let token = "secret";

  std::fs::create_dir_all(&data).unwrap();
  crate::support::rows::supervisor(scratch.db(), "agent-a", &[]).await;

  let server = standing::stand_server(home.path(), &data, &scratch.address(), token);
  let client =
    bmo_agency_client::AgencyClient::new(&format!("http://127.0.0.1:{}", server.port), token).unwrap();
  let tools = agency_server::mcp::tools(None);
  let call = |name: &str, arguments: Value| {
    let tool = tools.iter().find(|tool| tool.name == name).expect("the tool is listed");

    tool.call(client.clone(), arguments)
  };

  let added = call(
    "supervisor_account_add",
    json!({ "supervisor": "agent-a", "service": "chat-x", "number": "1001", "secret": "bot-a" }),
  )
  .await
  .unwrap();

  assert_eq!(added, json!({ "service": "chat-x", "number": "1001", "secret": "bot-a" }));

  let changed = call(
    "supervisor_account_set",
    json!({ "supervisor": "agent-a", "service": "chat-x", "secret": "bot-b" }),
  )
  .await
  .unwrap();

  assert_eq!(changed, json!({ "service": "chat-x", "number": "1001", "secret": "bot-b" }));
  assert_eq!(
    call("supervisor_account_list", json!({ "supervisor": "agent-a" })).await.unwrap(),
    json!({ "items": [changed] })
  );
  assert_eq!(
    call("supervisor_account_remove", json!({ "supervisor": "agent-a", "service": "chat-x" }))
      .await
      .unwrap(),
    json!({ "supervisor": "agent-a", "service": "chat-x" })
  );

  drop(server);
}

// A server started before a deployment asks a server of the next one: the save is made, and its answer stands in a
// shape this build's type of it does not read, a field it requires gone and one it never knew added. The tool
// answers the save as the server gave it rather than failing on the shape.
#[tokio::test(flavor = "multi_thread")]
async fn a_tool_hands_on_an_answer_whose_shape_this_build_does_not_read() {
  let saved = json!({
    "item": 7, "title": "Mend the guard", "goal": "The guard refuses a good command once.",
    "background": null, "conversation": [], "owes": "The goal as the save left it.",
    "standing": "a field this build never knew",
  });
  let answer = saved.clone();
  let mut stale = saved.clone();

  stale.as_object_mut().unwrap().remove("owes");
  assert!(serde_json::from_value::<bmo_agency_client::ItemRewritten>(stale.clone()).is_err());

  let given = Arc::new(Mutex::new(answer));
  let gives = given.clone();
  let app = Router::new().route(
    "/item-rewrites",
    post(move |Json(_): Json<Value>| {
      let gives = gives.clone();

      async move { Json(gives.lock().unwrap().clone()) }
    }),
  );
  let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
  let agency = format!("http://{}", listener.local_addr().unwrap());

  tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });

  let client = bmo_agency_client::AgencyClient::new(&agency, "secret").unwrap();
  let tools = agency_server::mcp::tools(Some("chat-agent"));
  let rewrite = tools.iter().find(|tool| tool.name == "rewrite_item").expect("the tool is listed");
  let arguments = json!({ "itemId": 7, "goal": "The guard refuses a good command once." });

  *given.lock().unwrap() = stale.clone();

  assert_eq!(rewrite.call(client.clone(), arguments.clone()).await.unwrap(), stale);

  *given.lock().unwrap() = saved.clone();

  assert_eq!(rewrite.call(client, arguments).await.unwrap(), saved);
}
