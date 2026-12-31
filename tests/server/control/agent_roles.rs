//! The roles and their agents, asked of a running server (docs/api.md, 「roles」; docs/role-agents.md): the
//! seeded roles with their agents and prompts, a role added, changed and removed, its agents added, changed
//! and removed, and each refusal with nothing written.

use agency_server::order::Entry;
use agency_server::role_agents;
use serde_json::{Value, json};

use crate::support::access;
use crate::support::grounds;
use crate::support::scratch::Scratch;
use crate::support::standing;

const TOKEN: &str = "secret";

async fn ask(method: reqwest::Method, port: u16, path: &str, body: Option<Value>) -> (u16, Value) {
  let mut request = reqwest::Client::new()
    .request(method, format!("http://127.0.0.1:{port}{path}"))
    .bearer_auth(TOKEN);

  if let Some(body) = body {
    request = request.json(&body);
  }

  let answer = request.send().await.unwrap();

  (answer.status().as_u16(), answer.json().await.unwrap_or(Value::Null))
}

fn role<'a>(listing: &'a Value, name: &str) -> Option<&'a Value> {
  listing["roles"].as_array().unwrap().iter().find(|role| role["name"] == name)
}

#[tokio::test(flavor = "multi_thread")]
async fn a_role_is_added_changed_and_removed_on_the_control_port() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let data = home.path().join("data");

  std::fs::create_dir_all(&data).unwrap();
  grounds::deepseek_road(home.path());

  grounds::settled(scratch.db(), home.path()).await;

  let server = standing::stand_server(home.path(), &data, &scratch.address(), TOKEN);
  let port = server.port;

  let listing = the_seeded_roles_stand(port).await;

  the_coder_stands_beside_the_worker(&listing).await;

  refused_roles_write_nothing(&scratch, port).await;

  a_role_is_added_and_moved(port).await;

  a_role_is_changed_and_names_skills(port, &listing).await;

  provider_prompts_are_set_and_taken_away(port).await;

  an_agent_is_added_and_advised(port).await;

  a_road_names_its_subagent_model(port).await;

  a_second_agent_follows_and_is_switched_off(port).await;

  refused_agents_write_nothing(&scratch, port).await;

  the_agents_and_the_role_are_removed(&scratch, port).await;
}

async fn the_seeded_roles_stand(port: u16) -> Value {
  // The seeded roles stand in the store, the coder beside the worker on the worker line, and the translator's
  // prompt its file's text.
  let (status, listing) = ask(reqwest::Method::GET, port, "/roles", None).await;
  assert_eq!(status, 200, "{listing}");
  assert_eq!(listing["roles"].as_array().unwrap().len(), 17, "{listing}");
  assert_eq!(role(&listing, "worker").unwrap()["followsSupervisor"], false);
  assert_eq!(role(&listing, "worker").unwrap()["maxConcurrent"], 3);
  // A seeded role's agents are as many as its declared count, each on the road it declares, in their order.
  let workers = role(&listing, "worker").unwrap()["agents"].as_array().unwrap().clone();

  assert_eq!(
    workers
      .iter()
      .map(|agent| (agent["name"].as_str().unwrap(), agent["model"].as_str().unwrap()))
      .collect::<Vec<_>>(),
    [
      ("worker-01", "deepseek-flash"),
      ("worker-02", "deepseek-flash"),
      ("worker-03", "deepseek-flash")
    ]
  );
  // The scout and the verifier stand seeded with one agent each, on no road, and with the text of their prompt
  // files (docs/agent-roles.md, 「The scout and verifier roles」).
  for name in ["scout", "verifier"] {
    let seeded = role(&listing, name).unwrap_or_else(|| panic!("{name} is not seeded: {listing}"));
    let prompt =
      std::fs::read_to_string(format!("{}/prompts/roles/{name}.md", env!("CARGO_MANIFEST_DIR"))).unwrap();

    assert_eq!(seeded["maxConcurrent"], 1, "{seeded}");
    assert_eq!(seeded["agents"].as_array().unwrap().len(), 1, "{seeded}");
    assert_eq!(seeded["followsSupervisor"], true, "{seeded}");
    assert_eq!(seeded["prompt"], prompt, "{name}");
  }
  // Whether a run keeps its session and the share its session is folded at are each agent's own, given by its
  // role's declaration and answered on no role.
  let settings = |name: &str, field: &str| -> Vec<Value> {
    role(&listing, name).unwrap()["agents"]
      .as_array()
      .unwrap()
      .iter()
      .map(|agent| agent[field].clone())
      .collect()
  };

  assert!(settings("worker", "sessions").iter().all(|sessions| sessions == "keep"));
  assert!(settings("worker", "foldRatio").iter().all(Value::is_number));
  for field in ["sessions", "foldRatio"] {
    assert_eq!(role(&listing, "worker").unwrap().get(field), None, "{field}");
  }

  listing
}

async fn the_coder_stands_beside_the_worker(listing: &Value) {
  // The coder is seeded beside the worker, on the worker line, with the same bundles and as many agents, each
  // on no road: its road follows the supervisor that asks it until the owner sets an agent one.
  let coder = role(listing, "coder").unwrap();

  assert_eq!((&coder["line"], &coder["maxConcurrent"]), (&json!("worker"), &json!(3)), "{coder}");
  assert!(
    coder["providerPrompts"]["claude-code"]
      .as_str()
      .is_some_and(|text| text.contains("subagent")),
    "the coder's Claude Code runs carry its provider prompt: {coder}"
  );
  assert_eq!(
    coder["bundles"]
      .as_array()
      .unwrap()
      .iter()
      .map(|bundle| bundle["name"].as_str().unwrap())
      .collect::<Vec<_>>(),
    ["queue.read", "web.read", "brain.lessons"],
    "{coder}"
  );
  assert_eq!(coder["followsSupervisor"], true, "{coder}");
  assert_eq!((&coder["provider"], &coder["waitingFor"]), (&Value::Null, &Value::Null), "{coder}");

  // Its agents name no road, which a screen shows.
  let coders = coder["agents"].as_array().unwrap();

  assert_eq!(coders.len(), 3, "{coders:?}");
  assert!(
    coders.iter().all(|agent| agent["provider"].is_null() && agent["enabled"] == true),
    "{coders:?}"
  );

  let coder_prompt =
    std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/prompts/roles/coder.md")).unwrap();
  assert_eq!(coder["prompt"], coder_prompt);

  let translator =
    std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/prompts/roles/translator.md")).unwrap();
  assert_eq!(role(listing, "translator").unwrap()["prompt"], translator);
}

async fn refused_roles_write_nothing(scratch: &Scratch, port: u16) {
  // Each refusal is 422 with one sentence, and nothing is written: a role names no order and no cap.
  for body in [
    json!({ "name": "Not_Kebab", "label": "X", "bundles": [], "line": "worker" }),
    json!({ "name": "producer", "label": "X", "bundles": [], "line": "worker" }),
    json!({ "name": "auditor", "label": "", "bundles": [], "line": "worker" }),
    json!({ "name": "auditor", "label": "Auditor", "line": "worker" }),
    json!({ "name": "auditor", "label": "Auditor", "bundles": ["web.everything"], "line": "worker" }),
    json!({ "name": "auditor", "label": "Auditor", "bundles": [], "line": "nowhere" }),
    json!({ "name": "auditor", "label": "Auditor", "bundles": [], "line": "worker", "sessions": "keep" }),
    json!({ "name": "auditor", "label": "Auditor", "bundles": [], "line": "worker", "foldRatio": 0.5 }),
    json!({ "name": "auditor", "label": "Auditor", "bundles": [], "line": "worker",
      "providerPrompts": { "nowhere": "x" } }),
    json!({ "name": "auditor", "label": "Auditor", "bundles": [], "line": "worker", "maxConcurrent": 1 }),
    json!({ "name": "auditor", "label": "Auditor", "bundles": [], "line": "worker",
      "order": [{ "provider": "claude-code", "model": "claude-sonnet-4-6" }] }),
  ] {
    let (status, refused) = ask(reqwest::Method::POST, port, "/roles", Some(body.clone())).await;

    assert_eq!(status, 422, "{body}: {refused}");
    assert!(refused["error"].as_str().unwrap().ends_with('.'), "{refused}");
  }
  assert_eq!(scratch.count(r#"SELECT count(*) FROM "roles""#, vec![]).await, 17);
}

async fn a_role_is_added_and_moved(port: u16) {
  // A role added, its bundles once each: it holds no agent yet, so it carries no run.
  let (status, added) = ask(
    reqwest::Method::POST,
    port,
    "/roles",
    Some(json!({
      "name": "auditor",
      "label": "Auditor",
      "bundles": ["web.read", "queue.read", "web.read"],
      "line": "worker",
      "prompt": "Review what you are handed.",
    })),
  )
  .await;
  assert_eq!(status, 201, "{added}");
  assert_eq!(added["bundles"].as_array().unwrap().len(), 2);
  assert_eq!((&added["maxConcurrent"], &added["agents"]), (&json!(0), &json!([])));

  // A role moved in the roles' order lands at the position named, the others keeping their order; a position past
  // the last is refused naming the bounds.
  let (status, moved) =
    ask(reqwest::Method::POST, port, "/roles/auditor/move", Some(json!({ "to": 0 }))).await;
  assert_eq!(status, 200, "{moved}");
  let (_, listed) = ask(reqwest::Method::GET, port, "/roles", None).await;
  let order: Vec<&str> = listed["roles"]
    .as_array()
    .unwrap()
    .iter()
    .map(|role| role["name"].as_str().unwrap())
    .collect();
  assert_eq!(order[0], "auditor", "{listed}");
  assert_eq!(order.len(), 18);
  let (status, refused) =
    ask(reqwest::Method::POST, port, "/roles/auditor/move", Some(json!({ "to": 18 }))).await;
  assert_eq!(status, 422, "{refused}");
  assert!(refused["error"].as_str().unwrap().contains("0 to 17"), "{refused}");
}

async fn a_role_is_changed_and_names_skills(port: u16, listing: &Value) {
  // A change names only what it changes.
  let (status, changed) = ask(
    reqwest::Method::PATCH,
    port,
    "/roles/auditor",
    Some(json!({ "label": "Checker of work", "prompt": null })),
  )
  .await;
  assert_eq!(status, 200, "{changed}");
  assert_eq!(changed["label"], "Checker of work");
  assert_eq!(changed["bundles"].as_array().unwrap().len(), 2);
  assert_eq!(changed["prompt"], Value::Null);

  // A role names the skills its runs carry among those a plugin of the release carries, each once, and null
  // leaves its runs the whole plugin the release places for it again.
  let carried: Vec<String> = listing["skills"]
    .as_array()
    .unwrap()
    .iter()
    .map(|skill| skill.as_str().unwrap().to_owned())
    .collect();

  assert!(carried.len() >= 2, "the release carries skills a role may name: {listing}");
  assert_eq!(changed["skills"], Value::Null, "a role added with none sets none");

  let (status, skilled) = ask(
    reqwest::Method::PATCH,
    port,
    "/roles/auditor",
    Some(json!({ "skills": [carried[1], carried[0], carried[1]] })),
  )
  .await;
  assert_eq!(status, 200, "{skilled}");
  assert_eq!(skilled["skills"], json!([carried[1], carried[0]]));
  assert_eq!(skilled["label"], "Checker of work", "a change of the skills leaves every other field");

  let (_, relabelled) = ask(
    reqwest::Method::PATCH,
    port,
    "/roles/auditor",
    Some(json!({ "description": "Checks work." })),
  )
  .await;
  assert_eq!(
    relabelled["skills"],
    json!([carried[1], carried[0]]),
    "a change that names no skills keeps them"
  );

  let (status, cleared) =
    ask(reqwest::Method::PATCH, port, "/roles/auditor", Some(json!({ "skills": null }))).await;
  assert_eq!((status, &cleared["skills"]), (200, &Value::Null), "{cleared}");
}

async fn provider_prompts_are_set_and_taken_away(port: u16) {
  // A provider prompt is set by its provider and taken away as null, every other provider's left as it stands.
  let (status, prompted) = ask(
    reqwest::Method::PATCH,
    port,
    "/roles/auditor",
    Some(json!({ "providerPrompts": { "claude-code": "Open subagents.", "deepseek": "Search first." } })),
  )
  .await;
  assert_eq!(
    (status, &prompted["providerPrompts"]),
    (200, &json!({ "claude-code": "Open subagents.", "deepseek": "Search first." })),
    "{prompted}"
  );

  let (status, prompted) = ask(
    reqwest::Method::PATCH,
    port,
    "/roles/auditor",
    Some(json!({ "providerPrompts": { "deepseek": null } })),
  )
  .await;
  assert_eq!(
    (status, &prompted["providerPrompts"]),
    (200, &json!({ "claude-code": "Open subagents." })),
    "{prompted}"
  );

  for body in [
    json!({ "sessions": "fresh" }),
    json!({ "foldRatio": 0.5 }),
    json!({ "providerPrompts": "x" }),
    json!({ "providerPrompts": { "nowhere": "x" } }),
    json!({ "providerPrompts": { "claude-code": 3 } }),
    json!({ "bundles": ["web.nothing"] }),
    json!({ "skills": ["no-such-skill"] }),
    json!({ "skills": "clean" }),
    json!({ "skills": [3] }),
    json!({ "maxConcurrent": 5 }),
    json!({ "active": { "provider": "claude-code", "model": "claude-opus-5" } }),
    json!({ "order": [] }),
  ] {
    let (status, _) = ask(reqwest::Method::PATCH, port, "/roles/auditor", Some(body.clone())).await;
    assert_eq!(status, 422, "{body}");
  }
}

async fn an_agent_is_added_and_advised(port: u16) {
  // Its agents are added one a seat: named after the role and a number where none is named, each on the road
  // it names or on none, in the order they were added.
  let (status, first) = ask(
    reqwest::Method::POST,
    port,
    "/role-agents",
    Some(json!({ "role": "auditor", "provider": "claude-code", "model": "claude-sonnet-4-6", "effort": "high" })),
  )
  .await;
  assert_eq!(status, 201, "{first}");
  assert_eq!(
    (
      &first["name"],
      &first.get("position"),
      &first["enabled"],
      &first["followsSupervisor"],
      &first["carries"]
    ),
    (&json!("auditor-01"), &None, &json!(true), &json!(false), &json!(false)),
    "{first}"
  );

  // An agent on Claude Code names an advisor its model is paired with; one ranking below its model is refused
  // with nothing written, and a road moved to another model drops the advisor it names not
  // (docs/provider-order.md, 「The advisor」).
  let (status, advised) = ask(
    reqwest::Method::PATCH,
    port,
    "/role-agents/auditor-01",
    Some(json!({ "advisor": "opus" })),
  )
  .await;
  assert_eq!((status, &advised["advisor"]), (200, &json!("opus")), "{advised}");
  // It carries no run, so the change says nothing of running work (docs/change-branches.md).
  assert_eq!(advised.get("runningWork"), None, "{advised}");

  let (status, said) = ask(
    reqwest::Method::PATCH,
    port,
    "/role-agents/auditor-01",
    Some(json!({ "advisor": "claude-haiku-4-5-20251001" })),
  )
  .await;
  assert_eq!(status, 422, "{said}");
  assert!(said.to_string().contains("advisor"), "{said}");

  let (_, moved) = ask(
    reqwest::Method::PATCH,
    port,
    "/role-agents/auditor-01",
    Some(json!({ "model": "claude-opus-4-6", "effort": "high" })),
  )
  .await;
  assert_eq!(moved["advisor"], Value::Null, "{moved}");
}

async fn a_road_names_its_subagent_model(port: u16) {
  // A road of Claude Code names the model its subagents run on, kept while the road stays with its provider; a
  // gateway provider's road is refused one, and a road moved to another provider drops it
  // (docs/provider-order.md, 「The subagent model」).
  let (status, delegating) = ask(
    reqwest::Method::PATCH,
    port,
    "/role-agents/auditor-01",
    Some(json!({ "subagentModel": "haiku" })),
  )
  .await;
  assert_eq!((status, &delegating["subagentModel"]), (200, &json!("haiku")), "{delegating}");

  let (_, remodelled) = ask(
    reqwest::Method::PATCH,
    port,
    "/role-agents/auditor-01",
    Some(json!({ "model": "claude-sonnet-4-6" })),
  )
  .await;
  assert_eq!(
    (&remodelled["subagentModel"], &remodelled["roads"][0]["subagentModel"]),
    (&json!("haiku"), &json!("haiku")),
    "{remodelled}"
  );

  let (status, gateway) = ask(
    reqwest::Method::PATCH,
    port,
    "/role-agents/auditor-01",
    Some(json!({ "provider": "deepseek", "model": "deepseek-flash", "effort": null, "subagentModel": "haiku" })),
  )
  .await;
  assert_eq!(status, 422, "{gateway}");
  assert!(gateway.to_string().contains("subagentModel: "), "{gateway}");

  let (status, gateway) = ask(
    reqwest::Method::POST,
    port,
    "/role-agents/auditor-01/roads",
    Some(json!({ "provider": "deepseek", "model": "deepseek-flash", "subagentModel": "haiku" })),
  )
  .await;
  assert_eq!(status, 422, "{gateway}");
  assert!(gateway.to_string().contains("subagentModel: "), "{gateway}");

  let (status, left) = ask(
    reqwest::Method::PATCH,
    port,
    "/role-agents/auditor-01",
    Some(json!({ "provider": "deepseek", "model": "deepseek-flash", "effort": null })),
  )
  .await;
  assert_eq!((status, &left["subagentModel"]), (200, &Value::Null), "{left}");

  let (status, back) = ask(
    reqwest::Method::PATCH,
    port,
    "/role-agents/auditor-01",
    Some(json!({ "provider": "claude-code", "model": "claude-opus-4-6", "effort": "high" })),
  )
  .await;
  assert_eq!(status, 200, "{back}");

  let (_, providers) = ask(reqwest::Method::GET, port, "/providers", None).await;
  let claude = providers["items"]
    .as_array()
    .unwrap()
    .iter()
    .find(|one| one["name"] == "claude-code")
    .unwrap();
  assert_eq!(
    (&claude["takesAdvisor"], &claude["advisorWords"]),
    (&json!(true), &json!(["fable", "opus", "sonnet"]))
  );
  assert_eq!(
    (&claude["takesSubagentModel"], &claude["subagentModelWords"]),
    (&json!(true), &json!(["haiku", "opus", "sonnet"]))
  );
}

async fn a_second_agent_follows_and_is_switched_off(port: u16) {
  let (status, second) = ask(
    reqwest::Method::POST,
    port,
    "/role-agents",
    Some(json!({ "role": "auditor", "name": "reviewer-local", "prompt": "Review as the local one." })),
  )
  .await;
  assert_eq!(status, 201, "{second}");
  assert_eq!(
    (&second["provider"], &second["followsSupervisor"], &second["prompt"]),
    (&Value::Null, &json!(true), &json!("Review as the local one.")),
    "{second}"
  );

  let (_, reviewer) = ask(reqwest::Method::GET, port, "/roles/auditor", None).await;

  assert_eq!(reviewer["maxConcurrent"], 2, "{reviewer}");
  assert_eq!(reviewer["agents"].as_array().unwrap().len(), 2, "{reviewer}");

  // An agent switched off counts for nothing; a field given as null is cleared.
  let (status, off) = ask(
    reqwest::Method::PATCH,
    port,
    "/role-agents/reviewer-local",
    Some(json!({
      "enabled": false, "prompt": null, "keepsCache": true, "bundles": ["web.read"],
      "sessions": "fresh", "foldRatio": 0.5
    })),
  )
  .await;
  assert_eq!(status, 200, "{off}");
  // An agent added with none named keeps its sessions and sets no threshold.
  assert_eq!((&second["sessions"], &second["foldRatio"]), (&json!("keep"), &Value::Null));
  assert_eq!((&off["sessions"], &off["foldRatio"]), (&json!("fresh"), &json!(0.5)));
  assert_eq!(
    (&off["enabled"], &off["prompt"], &off["keepsCache"], &off["bundles"]),
    (&json!(false), &Value::Null, &json!(true), &json!(["web.read"])),
    "{off}"
  );

  let (_, reviewer) = ask(reqwest::Method::GET, port, "/roles/auditor", None).await;

  assert_eq!(reviewer["maxConcurrent"], 1, "{reviewer}");

  let (_, listed) = ask(reqwest::Method::GET, port, "/role-agents?role=auditor", None).await;

  assert_eq!(
    listed["items"]
      .as_array()
      .unwrap()
      .iter()
      .map(|agent| agent["name"].as_str().unwrap())
      .collect::<Vec<_>>(),
    ["auditor-01", "reviewer-local"]
  );
}

async fn refused_agents_write_nothing(scratch: &Scratch, port: u16) {
  // Each refusal writes nothing: a role nobody holds, a name taken, a road that is half named, a provider
  // agency does not carry, a bundle the policy does not declare, a skill no plugin of the release carries.
  for (body, refused) in [
    (json!({ "role": "nobody" }), 422),
    (json!({ "role": "auditor", "name": "auditor-01" }), 409),
    (json!({ "role": "auditor", "name": "Not_Kebab" }), 422),
    (json!({ "role": "auditor", "provider": "claude-code" }), 422),
    (json!({ "role": "auditor", "provider": "nowhere", "model": "x" }), 422),
    (json!({ "role": "auditor", "bundles": ["web.nothing"] }), 422),
    (json!({ "role": "auditor", "skills": ["no-such-skill"] }), 422),
    (json!({ "role": "auditor", "sessions": "sometimes" }), 422),
    (json!({ "role": "auditor", "advisor": "opus" }), 422),
    (json!({ "role": "auditor", "subagentModel": "haiku" }), 422),
    (
      json!({ "role": "auditor", "provider": "claude-code", "model": "claude-opus-5-5", "advisor": "claude-sonnet-5-5" }),
      422,
    ),
  ] {
    let (status, said) = ask(reqwest::Method::POST, port, "/role-agents", Some(body.clone())).await;

    assert_eq!(status, refused, "{body}: {said}");
  }
  assert_eq!(
    scratch
      .count(r#"SELECT count(*) FROM "role_agents" WHERE "role" = 'auditor'"#, vec![])
      .await,
    2
  );
}

async fn the_agents_and_the_role_are_removed(scratch: &Scratch, port: u16) {
  let (status, _) =
    ask(reqwest::Method::PATCH, port, "/role-agents/nobody", Some(json!({ "enabled": true }))).await;
  assert_eq!(status, 404);

  let (status, _) = ask(reqwest::Method::DELETE, port, "/role-agents/reviewer-local", None).await;
  assert_eq!(status, 204);

  let (status, _) = ask(reqwest::Method::DELETE, port, "/role-agents/reviewer-local", None).await;
  assert_eq!(status, 404);

  let (status, _) = ask(reqwest::Method::PATCH, port, "/roles/nobody", Some(json!({ "label": "X" }))).await;
  assert_eq!(status, 404);

  // A role a default names stays; an unknown one is not found.
  let (status, _) = ask(reqwest::Method::DELETE, port, "/roles/worker", None).await;
  assert_eq!(status, 409);

  let (status, _) = ask(reqwest::Method::DELETE, port, "/roles/nobody", None).await;
  assert_eq!(status, 404);

  let (status, _) = ask(reqwest::Method::DELETE, port, "/roles/auditor", None).await;
  assert_eq!(status, 204);

  let (_, listing) = ask(reqwest::Method::GET, port, "/roles", None).await;
  assert!(role(&listing, "auditor").is_none());
  assert_eq!(
    scratch
      .count(r#"SELECT count(*) FROM "role_agents" WHERE "role" = 'auditor'"#, vec![])
      .await,
    0,
    "a role removed takes its agents with it"
  );
}

// An agent's roads are one list, added, changed, moved and removed one at a time, each judged as every road is, its
// account among them, and never written whole by a change of the agent (docs/role-agents.md, 「An agent's roads」).
#[tokio::test(flavor = "multi_thread")]
async fn an_agent_s_roads_are_added_changed_moved_and_removed_one_at_a_time() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let data = home.path().join("data");

  std::fs::create_dir_all(&data).unwrap();

  grounds::settled(scratch.db(), home.path()).await;

  let server = standing::stand_server(home.path(), &data, &scratch.address(), TOKEN);
  let port = server.port;
  let at = "/role-agents/worker-01/roads";
  let models = |shown: &Value| {
    shown["roads"]
      .as_array()
      .unwrap()
      .iter()
      .map(|road| {
        for key in ["account", "subagentModel"] {
          assert!(road.as_object().unwrap().contains_key(key), "{key} is answered even when empty: {road}");
        }

        road["model"].as_str().unwrap().to_owned()
      })
      .collect::<Vec<_>>()
  };
  let (status, shown) = ask(reqwest::Method::GET, port, "/role-agents?role=worker", None).await;

  assert_eq!(status, 200, "{shown}");
  assert_eq!(
    models(&shown["items"][0]),
    ["deepseek-flash"],
    "its first road is its list's first: {shown}"
  );

  let (status, own) = ask(
    reqwest::Method::POST,
    port,
    at,
    Some(json!({ "provider": "deepseek", "model": "deepseek-flash" })),
  )
  .await;
  assert_eq!(status, 422, "a road it holds already is refused: {own}");

  let (status, unregistered) = ask(
    reqwest::Method::POST,
    port,
    at,
    Some(json!({ "provider": "claude-code", "account": "nobody", "model": "claude-opus-4-6" })),
  )
  .await;
  assert_eq!(status, 422, "an account no one registered is refused: {unregistered}");

  let (status, keyless) = ask(
    reqwest::Method::POST,
    port,
    at,
    Some(json!({ "provider": "deepseek", "account": "main", "model": "deepseek-pro" })),
  )
  .await;
  assert_eq!(status, 422, "a provider that holds no logins names no account: {keyless}");

  let (status, added) = ask(
    reqwest::Method::POST,
    port,
    at,
    Some(json!({ "provider": "claude-code", "model": "claude-opus-4-6", "effort": "high" })),
  )
  .await;
  assert_eq!(status, 200, "{added}");
  assert_eq!(models(&added), ["deepseek-flash", "claude-opus-4-6"]);
  assert_eq!(added["roads"][1]["effort"], "high", "{added}");

  let (status, first) = ask(
    reqwest::Method::POST,
    port,
    at,
    Some(json!({ "provider": "claude-code", "model": "claude-sonnet-4-6", "position": 0 })),
  )
  .await;
  assert_eq!(status, 200, "{first}");
  assert_eq!(
    models(&first),
    ["claude-sonnet-4-6", "deepseek-flash", "claude-opus-4-6"],
    "added where named"
  );
  assert_eq!(first["provider"], "claude-code", "the first road stands on the row: {first}");
  assert_eq!(first["model"], "claude-sonnet-4-6", "{first}");

  let (status, changed) =
    ask(reqwest::Method::PATCH, port, &format!("{at}/2"), Some(json!({ "effort": "low" }))).await;
  assert_eq!(status, 200, "{changed}");
  assert_eq!(changed["roads"][2]["effort"], "low", "{changed}");

  let (status, moved) =
    ask(reqwest::Method::POST, port, &format!("{at}/0/move"), Some(json!({ "to": 2 }))).await;
  assert_eq!(status, 200, "{moved}");
  assert_eq!(models(&moved), ["deepseek-flash", "claude-opus-4-6", "claude-sonnet-4-6"]);
  assert_eq!(moved["model"], "deepseek-flash", "{moved}");

  let (status, whole) =
    ask(reqwest::Method::PATCH, port, "/role-agents/worker-01", Some(json!({ "roads": [] }))).await;
  assert_eq!(status, 422, "a whole list is never written: {whole}");
  assert!(whole["error"].as_str().unwrap().contains("one at a time"), "{whole}");

  let (status, none) = ask(reqwest::Method::DELETE, port, &format!("{at}/5"), None).await;
  assert_eq!(status, 404, "{none}");

  let (status, removed) = ask(reqwest::Method::DELETE, port, &format!("{at}/0"), None).await;
  assert_eq!(status, 200, "{removed}");
  assert_eq!(models(&removed), ["claude-opus-4-6", "claude-sonnet-4-6"], "{removed}");

  let (status, unknown) = ask(
    reqwest::Method::POST,
    port,
    "/role-agents/nobody/roads",
    Some(json!({ "provider": "claude-code", "model": "claude-opus-4-6" })),
  )
  .await;
  assert_eq!(status, 404, "{unknown}");
}

// An agent's road in use stays on its road through every road write: changing it moves the mark, removing it clears
// it (docs/role-agents.md, 「An agent's roads」).
#[tokio::test(flavor = "multi_thread")]
async fn an_agent_s_road_in_use_follows_its_road_through_the_road_writes() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let data = home.path().join("data");

  std::fs::create_dir_all(&data).unwrap();

  grounds::settled(scratch.db(), home.path()).await;

  let server = standing::stand_server(home.path(), &data, &scratch.address(), TOKEN);
  let port = server.port;
  let at = "/role-agents/worker-01/roads";
  let (status, shown) = ask(reqwest::Method::GET, port, "/role-agents/worker-01", None).await;

  assert_eq!((status, &shown["roadInUse"]), (200, &json!(0)), "{shown}");

  let (status, added) = ask(
    reqwest::Method::POST,
    port,
    at,
    Some(json!({ "provider": "claude-code", "model": "claude-opus-4-6", "position": 0 })),
  )
  .await;
  assert_eq!(
    (status, &added["roadInUse"]),
    (200, &json!(0)),
    "no mark: the first road is in use: {added}"
  );

  let (status, changed) =
    ask(reqwest::Method::PATCH, port, &format!("{at}/0"), Some(json!({ "effort": "low" }))).await;
  assert_eq!((status, &changed["roadInUse"]), (200, &json!(0)), "{changed}");

  let (status, first) = ask(
    reqwest::Method::POST,
    port,
    at,
    Some(json!({ "provider": "claude-code", "model": "claude-sonnet-4-6", "position": 0 })),
  )
  .await;
  assert_eq!((status, &first["roadInUse"]), (200, &json!(1)), "the mark stays on its road: {first}");

  let (status, moved) =
    ask(reqwest::Method::POST, port, &format!("{at}/1/move"), Some(json!({ "to": 2 }))).await;
  assert_eq!((status, &moved["roadInUse"]), (200, &json!(2)), "{moved}");

  let (status, removed) = ask(reqwest::Method::DELETE, port, &format!("{at}/2"), None).await;
  assert_eq!((status, &removed["roadInUse"]), (200, &json!(0)), "its mark cleared: {removed}");
  assert_eq!(removed["roads"].as_array().unwrap().len(), 2, "{removed}");
}

// "a unit declares a role of its own, takes over one nobody declared, is refused another unit's, and takes every role
// it declared away with their agents as it is removed"
#[tokio::test(flavor = "multi_thread")]
async fn a_unit_declares_its_roles_and_takes_them_away_as_it_is_removed() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let data = home.path().join("data");

  std::fs::create_dir_all(&data).unwrap();

  let server = standing::stand_server(home.path(), &data, &scratch.address(), TOKEN);
  let port = server.port;
  let declared =
    json!({ "name": "player", "label": "Player", "bundles": [], "line": "worker", "declaredBy": "stage" });

  let (status, added) = ask(reqwest::Method::POST, port, "/roles", Some(declared)).await;
  assert_eq!((status, &added["declaredBy"]), (201, &json!("stage")), "{added}");

  let (status, refused) = ask(
    reqwest::Method::POST,
    port,
    "/roles",
    Some(json!({ "name": "x", "label": "X", "bundles": [], "line": "worker", "declaredBy": "Not A Unit" })),
  )
  .await;
  assert_eq!(status, 422, "{refused}");

  // Another unit's role stays its own; a role nobody declared is taken over.
  let (status, _) = ask(
    reqwest::Method::PATCH,
    port,
    "/roles/player",
    Some(json!({ "declaredBy": "elsewhere" })),
  )
  .await;
  assert_eq!(status, 409);
  let (status, taken) =
    ask(reqwest::Method::PATCH, port, "/roles/producer", Some(json!({ "declaredBy": "stage" }))).await;
  assert_eq!((status, &taken["declaredBy"]), (200, &json!("stage")), "{taken}");

  let (status, _) = ask(
    reqwest::Method::POST,
    port,
    "/role-agents",
    Some(json!({ "role": "player", "provider": "claude-code", "model": "claude-sonnet-4-6" })),
  )
  .await;
  assert_eq!(status, 201);

  // The unit removed takes its roles with their agents, and no other role.
  let (status, removed) = ask(reqwest::Method::DELETE, port, "/roles?declaredBy=stage", None).await;
  assert_eq!(status, 200, "{removed}");
  let mut gone: Vec<String> = serde_json::from_value(removed["removed"].clone()).unwrap();
  gone.sort();
  assert_eq!(gone, ["player", "producer"]);

  let (_, listing) = ask(reqwest::Method::GET, port, "/roles", None).await;
  assert!(role(&listing, "player").is_none() && role(&listing, "producer").is_none(), "{listing}");
  assert!(role(&listing, "worker").is_some(), "{listing}");
  assert_eq!(
    scratch
      .count(r#"SELECT count(*) FROM "role_agents" WHERE "role" = 'player'"#, vec![])
      .await,
    0
  );
}

// A role's prompt follows the release. Its text is the file's and the row says whose it is; a person's text
// stands through a start, and the row can be put back to the release's at once (docs/agent-roles.md,
// 「The roles the policy seeds」).
#[tokio::test(flavor = "multi_thread")]
async fn a_roles_prompt_follows_the_release_through_a_change_and_a_start() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let data = home.path().join("data");

  std::fs::create_dir_all(&data).unwrap();

  let released = |file: &str| {
    std::fs::read_to_string(format!("{}/prompts/roles/{file}", env!("CARGO_MANIFEST_DIR"))).unwrap()
  };
  let (coder_text, coder_provider) = (released("coder.md"), released("coder-claude-code.md"));
  let mine = "A word of my own.";

  let marks = |listing: &Value, name: &str| {
    let role = role(listing, name).unwrap();

    (
      role["prompt"].clone(),
      role["promptFollowsRelease"].clone(),
      role["promptDiffersFromRelease"].clone(),
      role["providerPromptsFollowing"].clone(),
      role["providerPromptsDiffering"].clone(),
    )
  };

  {
    let server = standing::stand_server(home.path(), &data, &scratch.address(), TOKEN);
    let (_, listing) = ask(reqwest::Method::GET, server.port, "/roles", None).await;

    // The seeded row holds the release's text and says so; its Claude Code prompt does the same.
    assert_eq!(
      marks(&listing, "coder"),
      (json!(coder_text), json!(true), json!(false), json!(["claude-code"]), json!([])),
      "{}",
      role(&listing, "coder").unwrap()
    );
    // A role the release gives no prompt for holds none and has nothing to differ from.
    assert_eq!(
      marks(&listing, "worker"),
      (Value::Null, json!(true), json!(false), json!([]), json!([]))
    );

    // A text written by a person is theirs: it stands, and it differs from what the release gives.
    let (status, changed) =
      ask(reqwest::Method::PATCH, server.port, "/roles/coder", Some(json!({ "prompt": mine }))).await;

    assert_eq!(status, 200, "{changed}");
    assert_eq!(
      (
        &changed["prompt"],
        &changed["promptFollowsRelease"],
        &changed["promptDiffersFromRelease"]
      ),
      (&json!(mine), &json!(false), &json!(true))
    );

    // A provider prompt written by a person is theirs too, and its own put-back takes the release's text.
    let (_, wrote) = ask(
      reqwest::Method::PATCH,
      server.port,
      "/roles/coder",
      Some(json!({ "providerPrompts": { "claude-code": "Mine, this one." } })),
    )
    .await;
    assert_eq!(
      (&wrote["providerPromptsFollowing"], &wrote["providerPromptsDiffering"]),
      (&json!([]), &json!(["claude-code"]))
    );

    let (_, gave) = ask(
      reqwest::Method::PATCH,
      server.port,
      "/roles/coder",
      Some(json!({ "providerPromptsFollowRelease": ["claude-code"] })),
    )
    .await;
    assert_eq!(
      (
        &gave["providerPrompts"]["claude-code"],
        &gave["providerPromptsFollowing"],
        &gave["providerPromptsDiffering"]
      ),
      (&json!(coder_provider), &json!(["claude-code"]), &json!([]))
    );

    // Where the release gives a slot no text there is nothing to put back.
    let (status, refused) = ask(
      reqwest::Method::PATCH,
      server.port,
      "/roles/worker",
      Some(json!({ "promptFollowsRelease": true })),
    )
    .await;

    assert_eq!(
      (status, refused["error"].as_str().unwrap().contains("no prompt")),
      (422, true),
      "{refused}"
    );
  }

  // A start settles the store again: it writes no row a person wrote, and takes back none of their words.
  {
    let server = standing::stand_server(home.path(), &data, &scratch.address(), TOKEN);
    let (_, listed) = ask(reqwest::Method::GET, server.port, "/roles/coder", None).await;

    assert_eq!(
      (&listed["prompt"], &listed["promptFollowsRelease"], &listed["promptDiffersFromRelease"]),
      (&json!(mine), &json!(false), &json!(true))
    );

    // Put back, the row holds the release's text from that answer on.
    let (_, back) = ask(
      reqwest::Method::PATCH,
      server.port,
      "/roles/coder",
      Some(json!({ "promptFollowsRelease": true })),
    )
    .await;

    assert_eq!(
      (&back["prompt"], &back["promptFollowsRelease"], &back["promptDiffersFromRelease"]),
      (&json!(coder_text), &json!(true), &json!(false))
    );
  }
}

// A role read for the supervisor that asks a run of it answers that supervisor, and on each seat its account
// may take the supervisor's roads the seat goes out on before its own: all of them where the seat follows its
// asker, none where it does not. A supervisor the store does not hold is refused.
#[tokio::test(flavor = "multi_thread")]
async fn a_role_read_for_a_supervisor_answers_the_roads_each_seat_follows() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let data = home.path().join("data");

  std::fs::create_dir_all(&data).unwrap();

  grounds::settled(scratch.db(), home.path()).await;

  let server = standing::stand_server(home.path(), &data, &scratch.address(), TOKEN);
  let port = server.port;

  crate::support::rows::supervisor(
    scratch.db(),
    "a-supervisor",
    &[("provider", "deepseek".into()), ("model", "deepseek-reasoner".into())],
  )
  .await;
  scratch
    .run(
      r#"UPDATE "role_agents" SET "owner_account" = (SELECT "owner_account" FROM "supervisors" WHERE "name" = 'a-supervisor') WHERE "role" = 'worker'"#,
      vec![],
    )
    .await;
  scratch
    .run(r#"UPDATE "role_agents" SET "follows_asker" = 1 WHERE "name" = 'worker-01'"#, vec![])
    .await;

  let (status, read) = ask(reqwest::Method::GET, port, "/roles/worker?askedBy=a-supervisor", None).await;
  assert_eq!(status, 200, "{read}");
  assert_eq!(read["askedBy"], "a-supervisor");
  let followed: Vec<(&str, Vec<&str>)> = read["agents"]
    .as_array()
    .unwrap()
    .iter()
    .map(|agent| {
      let roads = agent["askerRoads"].as_array().unwrap();
      (
        agent["name"].as_str().unwrap(),
        roads.iter().map(|road| road["model"].as_str().unwrap()).collect(),
      )
    })
    .collect();
  assert_eq!(
    followed,
    [("worker-01", vec!["deepseek-reasoner"]), ("worker-02", vec![]), ("worker-03", vec![])],
    "{read}"
  );

  let (status, plain) = ask(reqwest::Method::GET, port, "/roles/worker", None).await;
  assert_eq!(status, 200, "{plain}");
  assert!(
    plain.get("askedBy").is_none() && plain["agents"][0].get("askerRoads").is_none(),
    "{plain}"
  );

  let (status, refused) = ask(reqwest::Method::GET, port, "/roles/worker?askedBy=nobody", None).await;
  assert_eq!((status, refused["code"].as_str()), (422, Some("unknown-supervisor")), "{refused}");
}

#[tokio::test]
async fn a_supervisors_research_road_is_kept_and_answered_on_a_role_read_for_it() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let data = home.path().join("data");

  std::fs::create_dir_all(&data).unwrap();
  crate::support::grounds::deepseek_road(home.path());

  let server = standing::stand_server(home.path(), &data, &scratch.address(), TOKEN);
  let port = server.port;

  crate::support::rows::supervisor(
    scratch.db(),
    "a-supervisor",
    &[("provider", "deepseek".into()), ("model", "deepseek-reasoner".into())],
  )
  .await;
  let researched = |read: &Value| -> Vec<String> {
    read["askerResearchRoads"]
      .as_array()
      .unwrap()
      .iter()
      .map(|road| format!("{}/{}", road["provider"].as_str().unwrap(), road["model"].as_str().unwrap()))
      .collect()
  };
  let path = "/roles/worker?askedBy=a-supervisor";

  let (_, read) = ask(reqwest::Method::GET, port, path, None).await;
  assert!(researched(&read).is_empty(), "the research agents' own road by default: {read}");

  let chosen =
    json!({ "researchRoad": { "kind": "chosen", "provider": "deepseek", "model": "deepseek-flash" } });
  let (status, changed) =
    ask(reqwest::Method::PATCH, port, "/supervisors/a-supervisor", Some(chosen)).await;
  assert_eq!(status, 200, "{changed}");
  assert_eq!(
    (changed["researchRoad"]["kind"].as_str(), changed["researchRoad"]["model"].as_str()),
    (Some("chosen"), Some("deepseek-flash"))
  );
  let (_, read) = ask(reqwest::Method::GET, port, path, None).await;
  assert_eq!(researched(&read), ["deepseek/deepseek-flash"]);

  let own = json!({ "researchRoad": { "kind": "supervisor" } });
  let (status, changed) = ask(reqwest::Method::PATCH, port, "/supervisors/a-supervisor", Some(own)).await;
  assert_eq!(status, 200, "{changed}");
  let (_, read) = ask(reqwest::Method::GET, port, path, None).await;
  assert_eq!(researched(&read), ["deepseek/deepseek-reasoner"], "the supervisor's own roads");

  let back = json!({ "researchRoad": null });
  let (status, changed) = ask(reqwest::Method::PATCH, port, "/supervisors/a-supervisor", Some(back)).await;
  assert_eq!((status, changed["researchRoad"]["kind"].as_str()), (200, Some("agent")), "{changed}");

  let wrong = json!({ "researchRoad": { "kind": "elsewhere" } });
  let (status, refused) = ask(reqwest::Method::PATCH, port, "/supervisors/a-supervisor", Some(wrong)).await;
  assert_eq!((status, refused["field"].as_str()), (400, Some("researchRoad")), "{refused}");
}

// A seat copied into a place is the whole of it under its own owner, made once (docs/role-agents.md, 「A seat copied
// into a place」); a seat of another owner is not the caller's to copy, and a declaration is never copied.
#[tokio::test(flavor = "multi_thread")]
async fn a_seat_is_copied_into_a_place_once_by_whoever_may_change_it() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let (port, _stub) = access::granted(&scratch, home.path()).await;

  access::rows(&scratch, home.path()).await;

  let db = scratch.db();
  let mut source = role_agents::named(db, "worker-seven").await.unwrap().unwrap();

  source.label = Some("Mine".to_owned());
  source.provider = Some("claude-code".to_owned());
  source.model = Some("claude-opus-5".to_owned());
  source.fallbacks = vec![Entry {
    provider: "deepseek".to_owned(),
    account: None,
    model: "deepseek-flash".to_owned(),
    effort: None,
    thinking: None,
    thinking_budget: None,
    answer_tokens: None,
    advisor: None,
    subagent_model: None,
  }];
  source.prompt = Some("Its own words.".to_owned());
  source.bundles = Some(vec!["a-bundle".to_owned()]);
  source.skills = Some(vec!["a-skill".to_owned()]);
  source.place = Some("todo".to_owned());
  source.rest = false;
  role_agents::write(db, &source).await.unwrap();

  let copy = |name: &'static str, key: Option<&'static str>, place: &'static str| {
    let path = format!("/role-agents/{name}/copies");
    let role = key.map(|_| "member");

    async move { access::send(port, reqwest::Method::POST, &path, key, role, json!({ "place": place })).await }
  };
  let (status, refused) = copy("worker-seven", Some("8"), "project-3").await;

  assert_eq!(status, 403, "{refused}");

  let (status, made) = copy("worker-seven", Some("7"), "project-3").await;

  assert_eq!(status, 201, "{made}");

  let name = made["name"].as_str().unwrap().to_owned();
  let held = role_agents::named(db, &name).await.unwrap().unwrap();

  assert_ne!(name, "worker-seven");
  assert_eq!(
    held,
    role_agents::RoleAgent {
      name: name.clone(),
      place: Some("project-3".to_owned()),
      copied_from: Some("worker-seven".to_owned()),
      added_at: held.added_at,
      ..source.clone()
    },
    "the whole row and every road, under the same owner and label"
  );
  assert_eq!(made["copiedFrom"], json!("worker-seven"));
  assert_eq!(made["roads"].as_array().unwrap().len(), 2, "{made}");

  let (status, again) = copy("worker-seven", Some("7"), "project-3").await;

  assert_eq!((status, again["name"].as_str()), (200, Some(name.as_str())), "{again}");

  let (status, elsewhere) = copy("worker-seven", None, "project-4").await;

  assert_eq!(status, 201, "{elsewhere}");
  assert_ne!(elsewhere["name"], made["name"]);

  scratch
    .run(
      r#"INSERT INTO "role_agents" ("name", "role", "declared") VALUES ('worker-declared', 'worker', 1)"#,
      vec![],
    )
    .await;

  let (status, refused) = copy("worker-declared", None, "project-3").await;

  assert_eq!(status, 422, "{refused}");

  let (status, refused) = copy("worker-seven", None, " ").await;

  assert_eq!(status, 422, "{refused}");
}

// A seat's place use is on by default; off, it is copied into no project, its standing copies are switched off,
// and a copy may not be switched on until it comes back on (docs/role-agents.md, 「A seat copied into a place」).
#[tokio::test(flavor = "multi_thread")]
async fn place_use_off_stops_copies_and_switches_the_standing_ones_with_it() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let (port, _stub) = access::granted(&scratch, home.path()).await;

  access::rows(&scratch, home.path()).await;

  let db = scratch.db();
  let mut source = role_agents::named(db, "worker-seven").await.unwrap().unwrap();

  source.enabled = true;
  source.place = Some("todo".to_owned());
  source.place_use = true;
  role_agents::write(db, &source).await.unwrap();

  let copy = |place: &'static str| async move {
    access::send(
      port,
      reqwest::Method::POST,
      "/role-agents/worker-seven/copies",
      Some("7"),
      Some("member"),
      json!({ "place": place }),
    )
    .await
  };
  let change = |path: String, body: Value| async move {
    access::send(port, reqwest::Method::PATCH, &path, Some("7"), Some("member"), body).await
  };

  let (status, first) = copy("project-3").await;

  assert_eq!(status, 201, "{first}");

  let (status, second) = copy("project-4").await;

  assert_eq!(status, 201, "{second}");
  assert_eq!(first["placeUse"], json!(true), "place use is on by default");

  let names = [first["name"].as_str().unwrap().to_owned(), second["name"].as_str().unwrap().to_owned()];
  let enabled = |name: String| {
    let db = db.clone();

    async move { role_agents::named(&db, &name).await.unwrap().unwrap().enabled }
  };

  assert!(enabled(names[0].clone()).await);
  assert!(enabled(names[1].clone()).await);

  let (status, off) = change("/role-agents/worker-seven".to_owned(), json!({ "placeUse": false })).await;

  assert_eq!(status, 200, "{off}");
  assert_eq!(off["placeUse"], json!(false));
  assert!(!enabled(names[0].clone()).await, "a standing copy is switched off");
  assert!(!enabled(names[1].clone()).await, "every standing copy is switched off");

  let (status, refused) = copy("project-5").await;

  assert_eq!((status, refused["code"].as_str()), (409, Some("place-use-off")), "{refused}");
  assert!(
    role_agents::every(db)
      .await
      .unwrap()
      .iter()
      .all(|agent| agent.place.as_deref() != Some("project-5")),
    "no copy is made into another project while place use is off"
  );

  let (status, refused) = change(format!("/role-agents/{}", names[0]), json!({ "enabled": true })).await;

  assert_eq!((status, refused["code"].as_str()), (409, Some("place-use-off")), "{refused}");
  assert!(!enabled(names[0].clone()).await, "the refused switch writes nothing");

  let (status, back) = change("/role-agents/worker-seven".to_owned(), json!({ "placeUse": true })).await;

  assert_eq!(status, 200, "{back}");
  assert_eq!(back["placeUse"], json!(true));
  assert!(enabled(names[0].clone()).await, "every copy comes back on");
  assert!(enabled(names[1].clone()).await);
}

// A role's provider and its wait are judged on its seats' roads with each seat owner's logins, so a reader of no
// account is told the road a run would go out on: a seat's first road before any seat's fallback, and where no
// seat's road answers, why, seat by seat.
#[tokio::test(flavor = "multi_thread")]
async fn a_roles_wait_is_judged_with_its_seat_owners_logins_whoever_reads_it() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let data = home.path().join("data");

  std::fs::create_dir_all(&data).unwrap();
  crate::support::grounds::owned_machine_login(scratch.db(), home.path()).await;
  crate::support::grounds::deepseek_road(home.path());
  crate::support::rows::seats(scratch.db(), "producer", &[("claude-code", "claude-opus-5-5")]).await;
  crate::support::grounds::deepseek_balance(
    &crate::support::grounds::ground_on(scratch.db().clone(), home.path()),
    5.0,
  )
  .await;

  let server = standing::stand_server(home.path(), &data, &scratch.address(), TOKEN);
  let port = server.port;
  let read = async || {
    let (status, read) = ask(reqwest::Method::GET, port, "/roles/producer", None).await;

    assert_eq!(status, 200, "{read}");
    (read["provider"].clone(), read["waitingFor"].clone())
  };

  assert_eq!(read().await, (json!("claude-code"), Value::Null));

  // The login moved to another owner, the seat's owner holds none.
  scratch
    .run(
      r#"UPDATE "claude_accounts" SET "owner_account" = $1"#,
      vec![(crate::support::grounds::SEED_OWNER + 1).into()],
    )
    .await;

  let (provider, waiting_for) = read().await;

  assert_eq!(provider, Value::Null);
  assert!(
    waiting_for.as_str().is_some_and(|why| why.starts_with("producer-01: ")),
    "{waiting_for}"
  );

  // A seat's fallback stands for the role while no seat's first road answers.
  scratch
    .run(
      r#"UPDATE "role_agents" SET "fallbacks" = '[{"provider":"deepseek","model":"deepseek-flash"}]'
         WHERE "name" = 'producer-01'"#,
      vec![],
    )
    .await;
  assert_eq!(read().await, (json!("deepseek"), Value::Null));

  // Another seat's first road goes before that fallback.
  scratch
    .run(
      r#"INSERT INTO "role_agents" ("name", "role", "provider", "model", "owner_account")
         VALUES ('producer-02', 'producer', 'claude-code', 'claude-opus-5-5', $1)"#,
      vec![(crate::support::grounds::SEED_OWNER + 1).into()],
    )
    .await;
  assert_eq!(read().await, (json!("claude-code"), Value::Null));
}

// A copy follows its source in every setting it does not hold as its own, and a source writes each of its copies
// again as it changes (docs/role-agents.md, 「A seat copied into a place」).
#[tokio::test(flavor = "multi_thread")]
async fn a_copy_follows_its_source_in_each_setting_it_does_not_hold_as_its_own() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let (port, _stub) = access::granted(&scratch, home.path()).await;

  access::rows(&scratch, home.path()).await;

  let db = scratch.db();
  let mut source = role_agents::named(db, "worker-seven").await.unwrap().unwrap();

  source.enabled = true;
  source.place = Some("todo".to_owned());
  source.place_use = true;
  source.provider = Some("claude-code".to_owned());
  source.model = Some("claude-opus-5".to_owned());
  role_agents::write(db, &source).await.unwrap();

  let (first, _) = role_agents::copy_alone(db, &source, "project-3").await.unwrap().unwrap();
  let (second, _) = role_agents::copy_alone(db, &source, "project-4").await.unwrap().unwrap();
  let read = |name: String| {
    let db = db.clone();

    async move { role_agents::named(&db, &name).await.unwrap().unwrap() }
  };

  source.label = Some("Renamed".to_owned());
  source.model = Some("claude-sonnet-5".to_owned());
  source.fallbacks = vec![Entry {
    provider: "deepseek".to_owned(),
    account: None,
    model: "deepseek-flash".to_owned(),
    effort: None,
    thinking: None,
    thinking_budget: None,
    answer_tokens: None,
    advisor: None,
    subagent_model: None,
  }];
  source.enabled = false;
  source.rest = false;
  source.provider_prompts = [("codex".to_owned(), "Work this way.".to_owned())].into();
  role_agents::write(db, &source).await.unwrap();

  for copy in [&first, &second] {
    let followed = read(copy.name.clone()).await;

    assert_eq!(followed.label.as_deref(), Some("Renamed"));
    assert_eq!(followed.model.as_deref(), Some("claude-sonnet-5"));
    assert_eq!(followed.fallbacks, source.fallbacks, "the roads follow in their order");
    assert!(!followed.enabled);
    assert!(followed.rest, "the copy's own rest does not follow");
    assert_eq!(followed.provider_prompts, source.provider_prompts);
    assert_eq!(followed.place, copy.place);
  }

  // A setting the project holds as its own stays, and the rest goes on following.
  let mut own = read(first.name.clone()).await;

  own.model = Some("claude-haiku-5".to_owned());
  own.overrides = vec!["roads".to_owned()];
  role_agents::write(db, &own).await.unwrap();
  source.label = Some("Renamed again".to_owned());
  source.model = Some("claude-opus-5".to_owned());
  role_agents::write(db, &source).await.unwrap();

  let own = read(first.name.clone()).await;

  assert_eq!(own.model.as_deref(), Some("claude-haiku-5"));
  assert_eq!(own.label.as_deref(), Some("Renamed again"));
  assert_eq!(read(second.name.clone()).await.model.as_deref(), Some("claude-opus-5"));

  // Place use off keeps every copy off; a copy switched off by itself stays off as it comes back, a copy
  // switched on by itself goes off with it and follows again afterwards.
  let mut on = read(first.name.clone()).await;

  on.enabled = true;
  on.overrides = vec!["enabled".to_owned()];
  role_agents::write(db, &on).await.unwrap();

  let mut off = read(second.name.clone()).await;

  off.enabled = false;
  off.overrides = vec!["enabled".to_owned()];
  role_agents::write(db, &off).await.unwrap();
  source.enabled = true;
  role_agents::write(db, &source).await.unwrap();

  assert!(read(first.name.clone()).await.enabled, "a switch the project set follows no source");
  assert!(!read(second.name.clone()).await.enabled);

  let change = |body: Value| async move {
    access::send(
      port,
      reqwest::Method::PATCH,
      "/role-agents/worker-seven",
      Some("7"),
      Some("member"),
      body,
    )
    .await
  };
  let (status, off) = change(json!({ "placeUse": false })).await;

  assert_eq!(status, 200, "{off}");

  let (kept_on, kept_off) = (read(first.name.clone()).await, read(second.name.clone()).await);

  assert!(!kept_on.enabled && !kept_off.enabled);
  assert!(kept_on.overrides.is_empty(), "the mark of a switch on goes with place use");
  assert_eq!(kept_off.overrides, ["enabled"], "the mark of a switch off stays");

  let (status, back) = change(json!({ "placeUse": true })).await;

  assert_eq!(status, 200, "{back}");
  assert!(read(first.name.clone()).await.enabled, "it follows its source's switch again");
  assert!(!read(second.name.clone()).await.enabled, "a switch off the project set stays off");
}

// A copy is never copied again.
#[tokio::test(flavor = "multi_thread")]
async fn a_copy_is_not_copied_again() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let (port, _stub) = access::granted(&scratch, home.path()).await;

  access::rows(&scratch, home.path()).await;

  let db = scratch.db();
  let mut source = role_agents::named(db, "worker-seven").await.unwrap().unwrap();

  source.place = Some("todo".to_owned());
  role_agents::write(db, &source).await.unwrap();

  let (copy, _) = role_agents::copy_alone(db, &source, "project-3").await.unwrap().unwrap();
  let (status, refused) = access::send(
    port,
    reqwest::Method::POST,
    &format!("/role-agents/{}/copies", copy.name),
    None,
    None,
    json!({ "place": "project-4" }),
  )
  .await;

  assert_eq!(status, 422, "{refused}");
}

// A change lays the provider prompts it names alone: an empty text is kept as none for its provider, and null gives
// the role's back (docs/role-agents.md, 「What an agent row holds」).
#[tokio::test(flavor = "multi_thread")]
async fn an_agent_s_provider_prompts_are_changed_provider_by_provider() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let (port, _stub) = access::granted(&scratch, home.path()).await;

  access::rows(&scratch, home.path()).await;

  let change = |named: Value| async move {
    let body = json!({ "providerPrompts": named });

    access::send(
      port,
      reqwest::Method::PATCH,
      "/role-agents/worker-seven",
      Some("7"),
      Some("member"),
      body,
    )
    .await
  };
  let kept = || async {
    role_agents::named(scratch.db(), "worker-seven")
      .await
      .unwrap()
      .unwrap()
      .provider_prompts
  };

  for refused in [json!({ "no-provider": "Words." }), json!({ "codex": 1 }), json!("Words."), Value::Null] {
    let (status, answer) = change(refused.clone()).await;

    assert_eq!(status, 422, "{refused}: {answer}");
  }

  let (status, set) = change(json!({ "claude-code": "Own words.", "codex": "  " })).await;

  assert_eq!(status, 200, "{set}");
  assert_eq!(
    kept().await,
    [("claude-code".to_owned(), "Own words.".to_owned()), ("codex".to_owned(), String::new())].into()
  );

  let (status, back) = change(json!({ "claude-code": null })).await;

  assert_eq!(status, 200, "{back}");
  assert_eq!(kept().await, [("codex".to_owned(), String::new())].into());
}

// A setting changed on a copy is held as its project's own, and `follow` hands it back to its source.
#[tokio::test(flavor = "multi_thread")]
async fn a_copy_changed_by_hand_holds_that_setting_until_it_is_handed_back() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let (ground, _stub) = access::ground(&scratch, home.path()).await;
  let port = access::front(ground.clone()).await;

  access::rows(&scratch, home.path()).await;

  let db = scratch.db();
  let mut source = role_agents::named(db, "worker-seven").await.unwrap().unwrap();

  source.enabled = true;
  source.place = Some("todo".to_owned());
  source.place_use = true;
  source.provider = Some("claude-code".to_owned());
  source.model = Some("claude-opus-5".to_owned());
  role_agents::write(db, &source).await.unwrap();

  let (copy, _) = role_agents::copy_alone(db, &source, "project-3").await.unwrap().unwrap();
  let path = format!("/role-agents/{}", copy.name);
  let change = |path: String, body: Value| async move {
    access::send(port, reqwest::Method::PATCH, &path, Some("7"), Some("member"), body).await
  };
  let read = || async { role_agents::named(db, &copy.name).await.unwrap().unwrap() };

  let (status, same) = change(path.clone(), json!({ "model": "claude-opus-5" })).await;

  assert_eq!(status, 200, "{same}");
  assert!(read().await.overrides.is_empty(), "a change to the value it holds marks nothing");

  let (status, changed) = change(path.clone(), json!({ "model": "claude-haiku-5" })).await;

  assert_eq!(status, 200, "{changed}");
  assert_eq!(read().await.overrides, ["roads"]);

  source.label = Some("Renamed".to_owned());
  source.model = Some("claude-sonnet-5".to_owned());
  role_agents::write(db, &source).await.unwrap();

  let held = read().await;

  assert_eq!(held.label.as_deref(), Some("Renamed"), "the name follows");
  assert_eq!(held.model.as_deref(), Some("claude-haiku-5"), "the road its project set stays");

  let (status, refused) = change(path.clone(), json!({ "follow": ["nothing"] })).await;

  assert_eq!(status, 422, "{refused}");

  let (status, refused) =
    change("/role-agents/worker-seven".to_owned(), json!({ "follow": ["roads"] })).await;

  assert_eq!(status, 422, "a source has nothing to follow: {refused}");

  let (status, back) = change(path.clone(), json!({ "follow": ["roads"] })).await;

  assert_eq!(status, 200, "{back}");

  let held = read().await;

  assert_eq!(held.model.as_deref(), Some("claude-sonnet-5"));
  assert!(held.overrides.is_empty());

  source.model = Some("claude-opus-5".to_owned());
  role_agents::write(db, &source).await.unwrap();
  assert_eq!(read().await.model.as_deref(), Some("claude-opus-5"), "it follows again");

  let (status, changed) =
    change(path.clone(), json!({ "providerPrompts": { "codex": "Project way." } })).await;

  assert_eq!(status, 200, "{changed}");
  source.provider_prompts = [("codex".to_owned(), "Source way.".to_owned())].into();
  role_agents::write(db, &source).await.unwrap();
  assert_eq!(read().await.provider_prompts["codex"], "Project way.", "the project's own stays");
}

// A source removed takes its copies with it: a resting one at once, one at work once its work ends; a source changed
// outside the routes reaches its copies at the next pass.
#[tokio::test(flavor = "multi_thread")]
async fn a_copy_of_a_removed_source_is_removed_once_its_work_ends() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let (ground, _stub) = access::ground(&scratch, home.path()).await;
  let port = access::front(ground.clone()).await;

  access::rows(&scratch, home.path()).await;

  let db = scratch.db();
  let mut source = role_agents::named(db, "worker-seven").await.unwrap().unwrap();

  source.enabled = true;
  source.place = Some("todo".to_owned());
  source.place_use = true;
  source.provider = Some("claude-code".to_owned());
  source.model = Some("claude-opus-5".to_owned());
  role_agents::write(db, &source).await.unwrap();

  let (resting, _) = role_agents::copy_alone(db, &source, "project-3").await.unwrap().unwrap();
  let (working, _) = role_agents::copy_alone(db, &source, "project-4").await.unwrap().unwrap();

  scratch
    .run(
      r#"UPDATE "role_agents" SET "model" = 'claude-haiku-5' WHERE "name" = 'worker-seven'"#,
      vec![],
    )
    .await;
  assert_eq!(role_agents::settle_copies(&ground).await.unwrap(), 0);
  assert_eq!(
    role_agents::named(db, &working.name).await.unwrap().unwrap().model.as_deref(),
    Some("claude-haiku-5"),
    "a source changed by hand reaches its copies at the pass"
  );

  scratch
    .run(
      r#"INSERT INTO "role_slot_requests" ("token", "request_key", "owner", "source", "role", "provider", "model",
           "effort", "capacity", "state", "enqueued_at", "account", "seat")
         VALUES ('t1', 'k1', 'job:1', 'job', $1, 'claude-code', 'claude-sonnet-5', 'high', 1, 'active', 1,
           '7', $2)"#,
      vec![source.role.clone().into(), working.name.clone().into()],
    )
    .await;

  let (status, deleted) =
    access::send(port, reqwest::Method::DELETE, "/role-agents/worker-seven", None, None, Value::Null).await;

  assert_eq!(status, 204, "{deleted}");
  assert!(
    role_agents::named(db, &resting.name).await.unwrap().is_none(),
    "a resting copy goes at once"
  );

  let kept = role_agents::named(db, &working.name).await.unwrap().unwrap();

  assert!(kept.ending && !kept.enabled, "a copy at work stays, off");

  let (status, refused) = access::send(
    port,
    reqwest::Method::PATCH,
    &format!("/role-agents/{}", working.name),
    Some("7"),
    Some("member"),
    json!({ "enabled": true }),
  )
  .await;

  assert_eq!(status, 409, "{refused}");
  assert_eq!(refused["code"], "source-removed");

  scratch.run(r#"DELETE FROM "role_slot_requests""#, vec![]).await;
  assert_eq!(role_agents::settle_copies(&ground).await.unwrap(), 1);
  assert!(role_agents::named(db, &working.name).await.unwrap().is_none());
}

// A new copy starts with no road in use, which is the agent's own state: the source's mark is not copied, and a
// change of the source does not carry it over.
#[tokio::test(flavor = "multi_thread")]
async fn a_new_copy_starts_with_no_road_in_use() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let (_port, _stub) = access::granted(&scratch, home.path()).await;

  access::rows(&scratch, home.path()).await;

  let db = scratch.db();
  let mut source = role_agents::named(db, "worker-seven").await.unwrap().unwrap();

  source.place = Some("todo".to_owned());
  source.place_use = true;
  role_agents::write(db, &source).await.unwrap();
  scratch
    .run(
      r#"UPDATE "role_agents" SET "road_in_use" = '{"provider":"deepseek","model":"deepseek-flash","account":null}'
         WHERE "name" = 'worker-seven'"#,
      vec![],
    )
    .await;

  let source = role_agents::named(db, "worker-seven").await.unwrap().unwrap();

  assert!(source.road_in_use.is_some());

  let (copy, _) = role_agents::copy_alone(db, &source, "project-3").await.unwrap().unwrap();

  assert!(copy.road_in_use.is_none());
  assert!(!source.changed_from(&copy).contains(&"roads"));
}

// `own` marks settings as the copy's own at the value they have after the request's other fields: a project is
// archived by switching its copies off and marking the switch, whatever their sources say.
#[tokio::test(flavor = "multi_thread")]
async fn own_marks_a_copy_s_settings_as_its_project_s_own_whatever_its_source_says() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let (ground, _stub) = access::ground(&scratch, home.path()).await;
  let port = access::front(ground.clone()).await;

  access::rows(&scratch, home.path()).await;

  let db = scratch.db();
  let mut source = role_agents::named(db, "worker-seven").await.unwrap().unwrap();

  source.enabled = true;
  source.place = Some("todo".to_owned());
  source.place_use = true;
  source.provider = Some("claude-code".to_owned());
  source.model = Some("claude-opus-5".to_owned());
  role_agents::write(db, &source).await.unwrap();

  let (copy, _) = role_agents::copy_alone(db, &source, "project-3").await.unwrap().unwrap();
  let path = format!("/role-agents/{}", copy.name);
  let change = |path: String, body: Value| async move {
    access::send(port, reqwest::Method::PATCH, &path, Some("7"), Some("member"), body).await
  };
  let read = || async { role_agents::named(db, &copy.name).await.unwrap().unwrap() };

  for body in [
    json!({ "own": ["nothing"] }),
    json!({ "own": "enabled" }),
    json!({ "own": ["enabled"], "follow": ["enabled"] }),
  ] {
    let (status, refused) = change(path.clone(), body).await;

    assert_eq!(status, 422, "{refused}");
  }

  let (status, refused) =
    change("/role-agents/worker-seven".to_owned(), json!({ "own": ["enabled"] })).await;

  assert_eq!(status, 422, "a source has nothing to own: {refused}");
  assert!(read().await.overrides.is_empty());

  // The source's place use is off: the copy is off with no mark, and `own` marks the switch.
  source.place_use = false;
  role_agents::write(db, &source).await.unwrap();
  assert!(!read().await.enabled && read().await.overrides.is_empty());

  let (status, marked) = change(path.clone(), json!({ "enabled": false, "own": ["enabled"] })).await;

  assert_eq!(status, 200, "{marked}");
  assert_eq!(read().await.overrides, ["enabled"]);

  source.place_use = true;
  role_agents::write(db, &source).await.unwrap();
  assert!(!read().await.enabled, "switching the source's place use on leaves the marked copy off");

  // A plain request with an equal value marks nothing, and `own` marks a setting at the value it holds.
  let (status, plain) = change(path.clone(), json!({ "model": "claude-opus-5" })).await;

  assert_eq!(status, 200, "{plain}");
  assert_eq!(read().await.overrides, ["enabled"]);

  let (status, held) = change(path.clone(), json!({ "own": ["roads", "enabled"] })).await;

  assert_eq!(status, 200, "{held}");
  assert_eq!(read().await.overrides, ["enabled", "roads"]);
}

// A copy whose source is gone takes the mark too, and the others after it are switched off.
#[tokio::test(flavor = "multi_thread")]
async fn own_marks_the_switch_of_a_copy_whose_source_is_gone() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let (ground, _stub) = access::ground(&scratch, home.path()).await;
  let port = access::front(ground.clone()).await;

  access::rows(&scratch, home.path()).await;

  let db = scratch.db();
  let mut source = role_agents::named(db, "worker-seven").await.unwrap().unwrap();

  source.enabled = true;
  source.place = Some("todo".to_owned());
  source.place_use = true;
  role_agents::write(db, &source).await.unwrap();

  let (working, _) = role_agents::copy_alone(db, &source, "project-4").await.unwrap().unwrap();

  scratch
    .run(
      r#"INSERT INTO "role_slot_requests" ("token", "request_key", "owner", "source", "role", "provider", "model",
           "effort", "capacity", "state", "enqueued_at", "account", "seat")
         VALUES ('t1', 'k1', 'job:1', 'job', $1, 'claude-code', 'claude-sonnet-5', 'high', 1, 'active', 1,
           '7', $2)"#,
      vec![source.role.clone().into(), working.name.clone().into()],
    )
    .await;

  let (status, deleted) =
    access::send(port, reqwest::Method::DELETE, "/role-agents/worker-seven", None, None, Value::Null).await;

  assert_eq!(status, 204, "{deleted}");
  assert!(role_agents::named(db, &working.name).await.unwrap().unwrap().ending);

  let (status, marked) = access::send(
    port,
    reqwest::Method::PATCH,
    &format!("/role-agents/{}", working.name),
    Some("7"),
    Some("member"),
    json!({ "enabled": false, "own": ["enabled"] }),
  )
  .await;

  assert_eq!(status, 200, "{marked}");
  assert_eq!(role_agents::named(db, &working.name).await.unwrap().unwrap().overrides, ["enabled"]);
}

#[tokio::test(flavor = "multi_thread")]
async fn an_agent_resting_at_peak_says_when_it_is_free_and_can_be_told_to_work_now() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let (port, _stub) = access::granted(&scratch, home.path()).await;

  access::rows(&scratch, home.path()).await;

  let db = scratch.db();
  let mut agent = role_agents::named(db, "worker-seven").await.unwrap().unwrap();

  agent.provider = Some("claude-code".to_owned());
  agent.model = Some("claude-opus-5".to_owned());
  agent.place = Some("todo".to_owned());
  role_agents::write(db, &agent).await.unwrap();
  crate::support::rows::no_rest_windows(&scratch).await;
  crate::support::rows::rest_window(&scratch, None, Some(&["claude-code"]), "00:00", "00:00").await;

  let change = async |body: Value| {
    access::send(port, reqwest::Method::PATCH, "/role-agents/worker-seven", None, None, body).await
  };
  let (status, refused) = change(json!({ "peakWork": true })).await;

  assert_eq!((status, &refused["code"]), (409, &json!("not-peak-resting")), "{refused}");

  let (status, resting) = change(json!({ "peakRest": true })).await;

  assert_eq!(status, 200, "{resting}");
  assert!(resting["peakRestUntil"].is_i64(), "{resting}");
  assert_eq!(resting["peakWorkUntil"], Value::Null);

  let (status, working) = change(json!({ "peakWork": true })).await;

  assert_eq!(status, 200, "{working}");
  assert!(working["peakWorkUntil"].is_i64(), "{working}");
  assert_eq!(working["peakRestUntil"], Value::Null);

  // A project's copy follows the setting, not the word to work through this peak.
  let source = role_agents::named(db, "worker-seven").await.unwrap().unwrap();
  let (copy, _) = role_agents::copy_alone(db, &source, "project-3").await.unwrap().unwrap();

  assert_eq!((copy.peak_rest, copy.peak_work_until), (true, None));

  let (status, off) = change(json!({ "peakRest": false })).await;

  assert_eq!(status, 200, "{off}");
  assert_eq!((&off["peakRestUntil"], &off["peakWorkUntil"]), (&Value::Null, &Value::Null));
  assert!(!role_agents::named(db, &copy.name).await.unwrap().unwrap().peak_rest);
}

// The Anthropic API's road takes an advisor: a member of the road named by its API id, never a family word
// (docs/provider-order.md, 「The advisor」).
#[tokio::test(flavor = "multi_thread")]
async fn an_agent_on_the_anthropic_api_names_a_member_as_its_advisor() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let data = home.path().join("data");

  std::fs::create_dir_all(&data).unwrap();
  grounds::deepseek_road(home.path());

  let members = data.join("llm-gateway/members.json");
  let mut listed: Vec<Value> = serde_json::from_slice(&std::fs::read(&members).unwrap()).unwrap();

  for model in ["claude-sonnet-5-5", "claude-opus-5-5"] {
    listed.push(json!({
      "name": model, "road": "anthropic", "provider": "anthropic", "model": model, "key_file": "anthropic.key",
      "context_tokens": 200_000, "answer_tokens": 32_000, "thinking": true,
    }));
  }
  std::fs::write(&members, json!(listed).to_string()).unwrap();
  std::fs::write(data.join("env/anthropic.key"), "a key\n").unwrap();

  let server = standing::stand_server(home.path(), &data, &scratch.address(), TOKEN);
  let port = server.port;
  let path = "/role-agents/worker-01";

  let (status, advised) = ask(
    reqwest::Method::PATCH,
    port,
    path,
    Some(json!({ "provider": "anthropic", "model": "claude-sonnet-5-5", "effort": null, "advisor": "claude-opus-5-5" })),
  )
  .await;
  assert_eq!((status, &advised["advisor"]), (200, &json!("claude-opus-5-5")), "{advised}");

  let (status, refused) = ask(reqwest::Method::PATCH, port, path, Some(json!({ "advisor": "opus" }))).await;
  assert_eq!(status, 422, "{refused}");
  assert!(refused.to_string().contains("advisor: "), "{refused}");

  let (_, listing) = ask(reqwest::Method::GET, port, "/roles", None).await;
  let worker = &role(&listing, "worker").unwrap()["agents"][0];

  assert_eq!(worker["advisor"], json!("claude-opus-5-5"), "{worker}");
}
