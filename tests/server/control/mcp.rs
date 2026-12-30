//! The harness plugin's MCP server as a harness starts it: `bmo-agency mcp` over pipes, its tools listed as
//! the OpenAPI document states them; and its tools called on a running server, each reaching its route.

use std::io::{BufRead, BufReader, Write};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::http::StatusCode;
use axum::routing::post;
use axum::{Json, Router};
use serde_json::{Value, json};

use agency_server::door;

use crate::support::binary;
use crate::support::scratch::Scratch;
use crate::support::standing;

/// A started plugin, killed however the test ends, which ends the read a blocking thread holds on its output.
struct Plugin(Child);

impl Plugin {
  fn start(command: &mut Command) -> Self {
    Self(command.stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().expect("the plugin starts"))
  }

  fn pipes(&mut self) -> (ChildStdin, BufReader<ChildStdout>) {
    let input = self.0.stdin.take().expect("its standard input");
    let output = BufReader::new(self.0.stdout.take().expect("its standard output"));

    (input, output)
  }
}

impl Drop for Plugin {
  fn drop(&mut self) {
    let _ = self.0.kill();
    let _ = self.0.wait();
  }
}

#[tokio::test(flavor = "multi_thread")]
async fn the_mcp_server_starts_and_lists_exactly_the_document_s_tools() {
  let binary = binary::path("bmo-agency");

  let mut plugin = Plugin::start(
    Command::new(binary)
      .args(["mcp", "--agent", "chat-agent"])
      .env("AGENCY_URL", "http://[::1]:1")
      .env("AGENCY_CONTROL_TOKEN", "secret")
      .stderr(Stdio::null()),
  );
  let (mut input, mut output) = plugin.pipes();
  let listed = tokio::task::spawn_blocking(move || {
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

    let mut tools = Vec::new();

    for _ in 0..20 {
      let mut line = String::new();

      if output.read_line(&mut line).unwrap_or(0) == 0 {
        break;
      }
      let Ok(answer) = serde_json::from_str::<Value>(&line) else { continue };

      if answer["id"] == json!(2) {
        tools = answer["result"]["tools"].as_array().expect("tools are listed").clone();
        break;
      }
    }

    tools
  });

  let tools = tokio::time::timeout(Duration::from_secs(30), listed)
    .await
    .expect("the plugin answers")
    .expect("the reader runs");
  let names: Vec<&str> =
    tools.iter().map(|tool| tool["name"].as_str().expect("a tool has a name")).collect();

  for tool in &tools {
    for side in ["inputSchema", "outputSchema"] {
      assert_definitions_are_used(tool["name"].as_str().unwrap(), side, &tool[side]);
    }
  }

  // A server started for an agent files that agent's items.
  assert_eq!(
    names,
    [
      "file_item",
      "rewrite_item",
      "stop_job",
      "move_job",
      "review_job",
      "close_overrun",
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

// A listed schema carries the definitions it refers to and no other: each `$defs` name is reached by a `$ref`
// from outside `$defs`, followed through the definitions it reaches, and every `$ref` finds its definition.
fn assert_definitions_are_used(tool: &str, side: &str, schema: &Value) {
  let definitions = schema.get("$defs").and_then(Value::as_object).cloned().unwrap_or_default();
  let mut outside = schema.clone();

  if let Some(object) = outside.as_object_mut() {
    object.remove("$defs");
  }
  let mut reached = std::collections::BTreeSet::new();
  let mut pending = references(&outside);

  while let Some(name) = pending.pop() {
    if !reached.insert(name.clone()) {
      continue;
    }
    let definition = definitions
      .get(&name)
      .unwrap_or_else(|| panic!("{tool} {side}: {name} has no definition"));
    pending.extend(references(definition));
  }
  let kept: std::collections::BTreeSet<String> = definitions.keys().cloned().collect();

  assert_eq!(kept, reached, "{tool} {side}: the definitions kept and the ones reached differ");
}

fn references(value: &Value) -> Vec<String> {
  let mut found = Vec::new();
  let mut stack = vec![value];

  while let Some(value) = stack.pop() {
    match value {
      Value::Object(object) => {
        if let Some(Value::String(reference)) = object.get("$ref") {
          found.push(reference.strip_prefix("#/$defs/").unwrap_or(reference).to_owned());
        }
        stack.extend(object.values());
      }
      Value::Array(values) => stack.extend(values),
      _ => {}
    }
  }
  found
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
  tool_after_pushes(plugin_args, route, name, arguments, &[]).await
}

// The same call, the run in the place having had the room messages `pushed` pushed into it since it started.
async fn tool_after_pushes(
  plugin_args: &'static [&'static str],
  route: &'static str,
  name: &'static str,
  arguments: Value,
  pushed: &[i64],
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
      "env": { "BMO_RUN_CHAT": "-7", "BMO_RUN_MESSAGES": "11", "BMO_RUN_NAME": "chat:-7:1",
               "BMO_RUN_SESSION": "chat-agent@live--7" } })
    .to_string(),
  )
  .unwrap();

  if !pushed.is_empty() {
    door::place_run::note_pushed(&place, "chat:-7:1", pushed).unwrap();
  }

  let data = root.path().to_path_buf();
  let mut plugin = Plugin::start(
    Command::new(binary)
      .args(["mcp", "--agent", "chat-agent"])
      .args(plugin_args)
      .env("AGENCY_URL", &agency)
      .env("AGENCY_CONTROL_TOKEN", "secret")
      .env("BMO_AGENT_PLACE", &place)
      .env("BMO_DATA_DIR", &data)
      .env_remove("WEB_ADDRESS")
      .env_remove("WEB_TOKEN")
      .stderr(Stdio::null()),
  );
  let (mut input, mut output) = plugin.pipes();
  let answered = tokio::task::spawn_blocking(move || {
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

    answer
  });

  let answer = tokio::time::timeout(Duration::from_secs(30), answered)
    .await
    .expect("the plugin answers")
    .expect("the reader runs");

  drop(plugin);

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
    json!({ "title": "t", "goal": "g", "queueName": "q", "project": "none" }),
  )
  .await;

  assert_eq!(asked.len(), 1, "agency was asked the filing once");
  assert_eq!(asked[0]["room"], -7);
  assert_eq!(asked[0]["messages"], json!([11]));
  assert_eq!(asked[0]["project"], "none");
}

// A room the model names travels beside the run's own room, which it does not replace.
#[tokio::test(flavor = "multi_thread")]
async fn a_file_item_call_naming_the_room_asked_in_carries_it_beside_the_turn_s_room() {
  let (_, asked) = tool_through_the_plugin(
    &[],
    "/item-filings",
    "file_item",
    json!({ "title": "t", "goal": "g", "queueName": "q", "answersNone": true, "askedIn": -9 }),
  )
  .await;

  assert_eq!(asked.len(), 1, "agency was asked the filing once");
  assert_eq!((&asked[0]["askedIn"], &asked[0]["room"]), (&json!(-9), &json!(-7)));
  assert!(asked[0].get("messages").is_none(), "{}", asked[0]);
}

// A run takes messages in after it started; each filing and each rewrite names the one it answers and carries
// that one alone, however many the run holds.
#[tokio::test(flavor = "multi_thread")]
async fn a_filing_and_a_rewrite_carry_only_the_messages_they_name_among_those_the_run_holds() {
  for number in [21, 22] {
    let (_, asked) = tool_after_pushes(
      &[],
      "/item-filings",
      "file_item",
      json!({ "title": "t", "goal": "g", "queueName": "q", "answering": [number] }),
      &[21, 22],
    )
    .await;

    assert_eq!(asked.len(), 1, "agency was asked the filing once");
    assert_eq!(asked[0]["room"], -7);
    assert_eq!(asked[0]["messages"], json!([number]));
  }

  let (_, asked) = tool_after_pushes(
    &[],
    "/item-rewrites",
    "rewrite_item",
    json!({ "itemId": 5, "answering": [22, 22] }),
    &[21, 22],
  )
  .await;

  assert_eq!(asked.len(), 1, "agency was asked the rewrite once");
  assert_eq!(asked[0]["messages"], json!([22]));

  // The message the run started on is one of its own as well.
  let (_, asked) = tool_after_pushes(
    &[],
    "/item-filings",
    "file_item",
    json!({ "title": "t", "goal": "g", "queueName": "q", "answering": [11, 21] }),
    &[21, 22],
  )
  .await;

  assert_eq!(asked[0]["messages"], json!([11, 21]));
}

// With several messages held a call that names none is not guessed at: it is refused and no route is asked.
#[tokio::test(flavor = "multi_thread")]
async fn a_filing_or_a_rewrite_naming_no_message_is_refused_where_the_run_holds_several() {
  for (route, name, arguments) in [
    ("/item-filings", "file_item", json!({ "title": "t", "goal": "g", "queueName": "q" })),
    ("/item-rewrites", "rewrite_item", json!({ "itemId": 5 })),
  ] {
    let (answer, asked) = tool_after_pushes(&[], route, name, arguments, &[21]).await;
    let text = answer.to_string();

    assert!(asked.is_empty(), "{name} asked the route: {asked:?}");
    assert_eq!(answer["result"]["isError"], true, "{text}");
    assert!(text.contains("answering") && text.contains("answersNone"), "{text}");
    assert!(text.contains("11, 21"), "{text}");
  }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_filing_or_a_rewrite_answering_none_carries_no_message_however_many_the_run_holds() {
  for (route, name, arguments) in [
    (
      "/item-filings",
      "file_item",
      json!({ "title": "t", "goal": "g", "queueName": "q", "answersNone": true }),
    ),
    (
      "/item-rewrites",
      "rewrite_item",
      json!({ "itemId": 5, "goal": "g", "answersNone": true }),
    ),
  ] {
    let (_, asked) = tool_after_pushes(&[], route, name, arguments, &[21]).await;

    assert_eq!(asked.len(), 1, "agency was asked once by {name}");
    assert_eq!(asked[0]["room"], -7);
    assert_eq!(asked[0].get("messages"), None, "{name}");
    assert_eq!(asked[0].get("named"), None, "{name}");
  }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_filing_or_a_rewrite_answering_none_and_naming_a_message_is_refused() {
  for (route, name, arguments) in [
    (
      "/item-filings",
      "file_item",
      json!({ "title": "t", "goal": "g", "queueName": "q", "answering": [21], "answersNone": true }),
    ),
    (
      "/item-rewrites",
      "rewrite_item",
      json!({ "itemId": 5, "answering": [21], "answersNone": true }),
    ),
  ] {
    let (answer, asked) = tool_after_pushes(&[], route, name, arguments, &[21]).await;
    let text = answer.to_string();

    assert!(asked.is_empty(), "{name} asked the route: {asked:?}");
    assert_eq!(answer["result"]["isError"], true, "{text}");
    assert!(text.contains("answersNone"), "{text}");
  }
}

// The words asking for an entry to be taken out are not added in its place.
#[tokio::test(flavor = "multi_thread")]
async fn a_rewrite_that_only_takes_entries_out_adds_no_message() {
  let removing = json!([{ "messageId": 3 }, { "messageId": 4, "at": 1000 }]);

  for pushed in [&[][..], &[21][..]] {
    let (_, asked) = tool_after_pushes(
      &[],
      "/item-rewrites",
      "rewrite_item",
      json!({ "itemId": 5, "removing": removing }),
      pushed,
    )
    .await;

    assert_eq!(asked.len(), 1, "agency was asked the rewrite once");
    assert_eq!(asked[0].get("messages"), None);
    assert_eq!(asked[0]["removing"], removing);
  }

  // With another change beside it, the run's one message is the instruction's as ever.
  let (_, asked) = tool_after_pushes(
    &[],
    "/item-rewrites",
    "rewrite_item",
    json!({ "itemId": 5, "goal": "g", "removing": removing }),
    &[],
  )
  .await;

  assert_eq!(asked[0]["messages"], json!([11]));
}

// The rewrite route is told which messages the model chose and which the tool took by itself.
#[tokio::test(flavor = "multi_thread")]
async fn a_rewrite_says_whether_its_message_was_named() {
  for (arguments, named) in [
    (json!({ "itemId": 5 }), None),
    (json!({ "itemId": 5, "answering": [11] }), Some(json!(true))),
  ] {
    let (_, asked) = tool_after_pushes(&[], "/item-rewrites", "rewrite_item", arguments, &[]).await;

    assert_eq!(asked[0]["messages"], json!([11]));
    assert_eq!(asked[0].get("named"), named.as_ref());
  }
}

// Whether a named message is one of the room's is the filing's to judge: the numbers, the session that asks and
// the word that the work is separate reach it as they are.
#[tokio::test(flavor = "multi_thread")]
async fn a_filing_or_a_rewrite_hands_on_an_earlier_message_and_who_asks() {
  let (_, asked) = tool_after_pushes(
    &[],
    "/item-filings",
    "file_item",
    json!({ "title": "t", "goal": "g", "queueName": "q", "answering": [21, 3], "separate": true }),
    &[21],
  )
  .await;

  assert_eq!(asked[0]["messages"], json!([21, 3]));
  assert_eq!(asked[0]["named"], true);
  assert_eq!(asked[0]["session"], "chat-agent@live--7");
  assert_eq!(asked[0]["separate"], true);

  let (_, asked) = tool_after_pushes(
    &[],
    "/item-rewrites",
    "rewrite_item",
    json!({ "itemId": 5, "answering": [3] }),
    &[21],
  )
  .await;

  assert_eq!(asked[0]["messages"], json!([3]));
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

// An answer a road tool gives stands in the shape its own output schema declares, a road without an account or a
// subagent model among the roads.
#[tokio::test(flavor = "multi_thread")]
async fn the_agent_road_tools_answer_in_the_shape_their_output_schema_declares() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let data = home.path().join("data");
  let token = "secret";

  std::fs::create_dir_all(&data).unwrap();

  crate::support::grounds::settled(scratch.db(), home.path()).await;

  let server = standing::stand_server(home.path(), &data, &scratch.address(), token);
  let client =
    bmo_agency_client::AgencyClient::new(&format!("http://127.0.0.1:{}", server.port), token).unwrap();
  let listed = agency_server::mcp::server(client.clone(), None).listed();
  let tools = agency_server::mcp::tools(None);
  let call = async |name: &str, arguments: Value| {
    let tool = tools.iter().find(|tool| tool.name == name).expect("the tool is listed");
    let answer = tool.call(client.clone(), arguments).await.unwrap();
    let schema = listed.iter().find(|one| one.name == name).unwrap().output_schema.clone().unwrap();
    let schema = Value::Object((*schema).clone());
    let validator = jsonschema::validator_for(&schema).unwrap();

    if let Err(error) = validator.validate(&answer) {
      panic!("{name} answered {answer} against its schema: {error}");
    }

    answer
  };

  call(
    "agent_road_add",
    json!({ "agent": "worker-01", "provider": "claude-code", "model": "claude-opus-4-6", "subagentModel": "haiku" }),
  )
  .await;
  call("agent_road_set", json!({ "agent": "worker-01", "position": 1, "effort": "high" })).await;
  call("agent_road_move", json!({ "agent": "worker-01", "position": 1, "to": 0 })).await;

  let removed = call("agent_road_remove", json!({ "agent": "worker-01", "position": 0 })).await;

  assert!(
    removed["roads"]
      .as_array()
      .unwrap()
      .iter()
      .all(|road| road.get("subagentModel").is_some()),
    "{removed}"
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
