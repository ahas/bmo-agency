//! The gateway's table written from the registry, and the digest that decides whether a running child
//! serves it.

use std::collections::{BTreeMap, HashMap};

use llm_gateway::supply::PersonalKey;
use llm_gateway::table::{
  HOOKS, Member, Owner, Table, gateway_table, gateway_table_with_members, gateway_table_with_personal,
  laid_instances, owners, personal_members, table_digest,
};
use serde_json::{Value, json};
use store::registry::{RegisteredAddress, Registration};

fn registration(name: &str, addresses: Vec<RegisteredAddress>) -> Registration {
  Registration {
    name: name.into(),
    label: name.into(),
    model: "served-model".into(),
    context_tokens: Some(32_768),
    answer_tokens: 4_096,
    thinking: false,
    walked: false,
    keeps_research: false,
    card_service: None,
    role_files: false,
    owner_account: None,
    owner_unit: None,
    most_runs: None,
    reranker: false,
    addresses,
  }
}

fn address(node: &str, url: &str, key_file: Option<&str>) -> RegisteredAddress {
  RegisteredAddress {
    node: node.into(),
    url: url.into(),
    protocol: "openai".into(),
    provider: None,
    provider_node: None,
    most_runs: None,
    key_file: key_file.map(str::to_owned),
    key_owned: false,
    placed_at: None,
    role_files: false,
    reach_port: None,
    headers: Default::default(),
  }
}

fn nodes() -> Registration {
  Registration {
    model: "RVN-model".into(),
    ..registration(
      "nodes",
      vec![
        address("alpha", "http://127.0.0.1:18021/v1/chat/completions", Some("alpha-llm.token")),
        address("bravo", "http://127.0.0.1:18023/v1/chat/completions", None),
      ],
    )
  }
}

fn single() -> Registration {
  registration(
    "single",
    vec![address(
      "example-node",
      "https://llm.example.com/v1/chat/completions",
      Some("registered/single-example-node.key"),
    )],
  )
}

fn table() -> Table {
  gateway_table(&[nodes(), single(), registration("addressless", vec![])])
}

#[test]
fn each_registration_is_served_under_its_name_and_each_node_of_several_on_its_own() {
  let config: Value = serde_json::from_str(&table().text).unwrap();
  let served: Vec<(String, String)> = config["model_list"]
    .as_array()
    .unwrap()
    .iter()
    .map(|entry| {
      (
        entry["model_name"].as_str().unwrap().to_owned(),
        entry["litellm_params"]["api_base"].as_str().unwrap().to_owned(),
      )
    })
    .collect();
  let named = |name: &str, base: &str| (name.to_owned(), base.to_owned());
  assert_eq!(
    served,
    [
      named("nodes", "http://127.0.0.1:18021/v1"),
      named("nodes@alpha", "http://127.0.0.1:18021/v1"),
      named("nodes", "http://127.0.0.1:18023/v1"),
      named("nodes@bravo", "http://127.0.0.1:18023/v1"),
      named("single", "https://llm.example.com/v1"),
    ]
  );
}

// "a person's local AI is asked at its port of this machine's loopback, its path kept, never at the host it names"
#[test]
fn a_local_ai_reached_through_its_owner_s_pc_is_asked_at_its_loopback_port() {
  let mut reached = address("pc", "http://localhost:11434/v1/chat/completions", Some("users/7/ollama-key"));

  reached.reach_port = Some(47_300);

  let config: Value =
    serde_json::from_str(&gateway_table(&[registration("u7-ollama", vec![reached])]).text).unwrap();
  let entry = &config["model_list"][0];

  assert_eq!(entry["model_name"], "u7-ollama");
  assert_eq!(entry["litellm_params"]["api_base"], "http://127.0.0.1:47300/v1");
}

// An Anthropic-compatible address is asked at its Messages API, its base the address without the
// `/v1/messages` LiteLLM puts after it, the reach port still standing in for its host, and with no chat template's
// settings; a registration of two addresses keeps its entry for each node.
#[test]
fn an_anthropic_address_is_served_as_anthropic_at_its_base_without_the_messages_path() {
  let mut messages = address("box-gpu", "http://localhost:8080/v1/messages", Some("box.key"));
  let mut reached = address("pc", "http://localhost:9000/api/v1/messages", None);

  messages.protocol = "anthropic".into();
  reached.protocol = "anthropic".into();
  reached.reach_port = Some(47_301);

  let config: Value =
    serde_json::from_str(&gateway_table(&[registration("boxed", vec![messages, reached])]).text).unwrap();
  let entries = config["model_list"].as_array().unwrap();

  assert_eq!(
    entries.iter().map(|entry| entry["model_name"].as_str().unwrap()).collect::<Vec<_>>(),
    ["boxed", "boxed@box-gpu", "boxed", "boxed@pc"]
  );
  assert_eq!(
    entries[1]["litellm_params"],
    json!({
      "model": "anthropic/served-model",
      "api_base": "http://localhost:8080",
      "api_key": "os.environ/BMO_KEY_BOX_KEY",
      "additional_drop_params": ["chat_template_kwargs"],
    })
  );
  assert_eq!(entries[3]["litellm_params"]["api_base"], "http://127.0.0.1:47301/api");
}

#[test]
fn each_address_is_asked_for_the_model_with_no_wait_and_thinking_off_and_keys_named_by_variable() {
  let table = table();
  let config: Value = serde_json::from_str(&table.text).unwrap();
  assert_eq!(
    config["model_list"][0]["litellm_params"],
    json!({
      "model": "openai/RVN-model",
      "api_base": "http://127.0.0.1:18021/v1",
      "api_key": "os.environ/BMO_KEY_ALPHA_LLM_TOKEN",
      "chat_template_kwargs": { "enable_thinking": false },
    })
  );
  assert_eq!(config["model_list"][2]["litellm_params"]["api_key"], "no-key");
  assert_eq!(
    table.key_files,
    BTreeMap::from([
      ("BMO_KEY_ALPHA_LLM_TOKEN".to_owned(), "alpha-llm.token".to_owned()),
      (
        "BMO_KEY_REGISTERED_SINGLE_EXAMPLE_NODE_KEY".to_owned(),
        "registered/single-example-node.key".to_owned()
      ),
    ])
  );
  assert_eq!(
    config["litellm_settings"],
    json!({
      "drop_params": true,
      "use_chat_completions_url_for_anthropic_messages": true,
      "callbacks": ["thinking.handler", "sampling.handler", "reminders.handler", "long_tools.handler", "roles.handler", "unclocked.handler", "costs.handler"],
      "num_retries": 0,
    })
  );
  assert_eq!(config["general_settings"], json!({ "master_key": "os.environ/LLM_GATEWAY_KEY" }));
}

#[test]
fn the_table_is_written_in_its_fixed_form_byte_for_byte() {
  // The fixture is the table these registrations give, held byte for byte: its key order, its
  // indentation and its closing line break are what LiteLLM is started on.
  assert_eq!(table().text, include_str!("fixtures/table.json"));
}

#[test]
fn a_key_given_again_is_a_new_table_and_the_same_table_otherwise() {
  let table = table();
  let mut keys = HashMap::from([("alpha-llm.token", "first"), ("registered/single-example-node.key", "k")]);
  let digest = |keys: &HashMap<&str, &str>, table: &Table| {
    table_digest(table, |file| keys.get(file).map(|key| (*key).to_owned()), &[])
  };
  let before = digest(&keys, &table);
  assert_eq!(digest(&keys, &table), before);
  assert_eq!(digest(&keys, &gateway_table(&[nodes(), single()])), before);
  keys.insert("alpha-llm.token", "second");
  assert_ne!(digest(&keys, &table), before);
  assert!(!table.text.contains("first"));
}

#[test]
fn a_changed_hook_is_a_new_table() {
  let table = table();
  let hooks = |reminders: &str| -> Vec<(String, Vec<u8>)> {
    HOOKS
      .iter()
      .map(|hook| {
        (
          (*hook).to_owned(),
          if *hook == "reminders" { reminders } else { "same" }.as_bytes().to_vec(),
        )
      })
      .collect()
  };
  let digest = |hooks: &[(String, Vec<u8>)]| table_digest(&table, |_| None, hooks);
  assert_eq!(digest(&hooks("first")), digest(&hooks("first")));
  assert_ne!(digest(&hooks("first")), digest(&hooks("second")));
}

#[test]
fn an_address_that_keeps_role_files_says_so_on_every_entry_it_stands_behind_and_no_other_does() {
  let mut kept = address("alpha", "http://127.0.0.1:18021/v1/chat/completions", None);

  kept.role_files = true;

  let table = gateway_table(&[registration(
    "nodes",
    vec![kept, address("bravo", "http://127.0.0.1:18023/v1/chat/completions", None)],
  )]);
  let read: serde_json::Value = serde_json::from_str(&table.text).unwrap();
  let infos: Vec<(String, serde_json::Value)> = read["model_list"]
    .as_array()
    .unwrap()
    .iter()
    .map(|entry| (entry["model_name"].as_str().unwrap().to_owned(), entry["model_info"].clone()))
    .collect();
  let on = serde_json::json!({ "role_files": true });

  assert_eq!(
    infos,
    [
      ("nodes".to_owned(), on.clone()),
      ("nodes@alpha".to_owned(), on),
      ("nodes".to_owned(), serde_json::Value::Null),
      ("nodes@bravo".to_owned(), serde_json::Value::Null),
    ]
  );
  assert!(
    read["litellm_settings"]["callbacks"]
      .as_array()
      .unwrap()
      .contains(&"roles.handler".into())
  );
}

#[test]
fn members_are_served_under_their_own_names_on_their_providers() {
  let members = [
    Member {
      name: "deepseek-flash".into(),
      road: Some("deepseek".into()),
      label: Some("DeepSeek V4.1 Flash".into()),
      provider: "deepseek".into(),
      model: "deepseek-flash".into(),
      api_base: Some("https://api.deepseek.com/v1".into()),
      key_file: "deepseek.key".into(),
      headers: Default::default(),
      context_tokens: Some(1_048_576),
      answer_tokens: Some(32_768),
      thinking: Some(true),
      free: None,
      account: None,
      unit: None,
    },
    Member {
      name: "openrouter-deepseek-flash".into(),
      road: Some("openrouter".into()),
      label: Some("DeepSeek V4.1 Flash on OpenRouter".into()),
      provider: "openrouter".into(),
      model: "deepseek/deepseek-v4.1-flash-1017".into(),
      api_base: Some("https://openrouter.ai/api/v1".into()),
      key_file: "openrouter.key".into(),
      headers: Default::default(),
      context_tokens: Some(1_048_576),
      answer_tokens: Some(32_768),
      thinking: Some(true),
      free: None,
      account: None,
      unit: None,
    },
  ];
  let table = gateway_table_with_members(&[], &members).unwrap();
  let config: Value = serde_json::from_str(&table.text).unwrap();
  let entries = config["model_list"].as_array().unwrap();

  assert_eq!(entries.len(), 2);
  assert_eq!(entries[0]["model_name"], "deepseek-flash");
  assert_eq!(entries[0]["litellm_params"]["model"], "deepseek/deepseek-flash");
  assert_eq!(entries[1]["model_name"], "openrouter-deepseek-flash");
  assert_eq!(entries[1]["litellm_params"]["model"], "openrouter/deepseek/deepseek-v4.1-flash-1017");
  assert_eq!(entries[1]["litellm_params"]["api_key"], "os.environ/BMO_KEY_OPENROUTER_KEY");
  assert_eq!(
    entries[0]["litellm_params"]["chat_template_kwargs"],
    json!({ "enable_thinking": false })
  );
  assert!(entries[0]["litellm_params"].get("additional_drop_params").is_none());
  assert_eq!(
    table.key_files.get("BMO_KEY_OPENROUTER_KEY").map(String::as_str),
    Some("openrouter.key")
  );
}

#[test]
fn a_member_naming_a_registration_refuses_the_table() {
  let member = Member {
    name: "taken".into(),
    road: None,
    label: None,
    provider: "deepseek".into(),
    model: "taken-model".into(),
    api_base: None,
    key_file: "deepseek.key".into(),
    headers: Default::default(),
    context_tokens: None,
    answer_tokens: None,
    thinking: None,
    free: None,
    account: None,
    unit: None,
  };
  let refused = gateway_table_with_members(&[registration("taken", vec![])], &[member]);

  assert!(refused.is_err());
}

#[test]
fn a_registration_naming_a_card_service_is_served_by_the_master_s_standing_instances_each_by_its_node() {
  let carded = Registration {
    card_service: Some("arena".into()),
    role_files: true,
    ..registration("flash", vec![])
  };
  let picture = json!({
    "services": [{
      "serviceName": "arena", "nodeNames": ["n3", "n4"],
      "instances": [{ "nodeName": "n3", "address": "http://127.0.0.1:18021/v1/chat/completions", "keyFile": "/keys/arena.key" }],
    }],
    "nodes": [],
  });
  let laid = laid_instances(vec![carded.clone()], Some(&picture));

  assert_eq!(laid[0].addresses.len(), 1);
  assert!(laid[0].addresses[0].role_files, "an instance keeps role files as its registration says");

  let table = gateway_table(&laid);
  let read: Value = serde_json::from_str(&table.text).unwrap();
  let names: Vec<&str> = read["model_list"]
    .as_array()
    .unwrap()
    .iter()
    .map(|entry| entry["model_name"].as_str().unwrap())
    .collect();

  assert_eq!(names, vec!["flash", "flash@n3"], "one standing instance is still served under its node");
  assert_eq!(read["model_list"][1]["model_info"]["role_files"], true);

  for entry in read["model_list"].as_array().unwrap() {
    let params = &entry["litellm_params"];

    assert!(
      params.get("timeout").is_none() && params.get("stream_timeout").is_none(),
      "no entry names a wait: {entry}"
    );
  }

  assert!(
    read["litellm_settings"]["callbacks"]
      .as_array()
      .unwrap()
      .contains(&"unclocked.handler".into())
  );
  assert_eq!(table.key_files.values().next().map(String::as_str), Some("/keys/arena.key"));

  for nothing in [None, Some(json!({ "services": [] }))] {
    let laid = laid_instances(vec![carded.clone()], nothing.as_ref());

    assert!(laid[0].addresses.is_empty(), "with no picture of it, it is served nowhere");
  }
}

fn road_member(name: &str, road: Option<&str>) -> Member {
  Member {
    name: name.into(),
    road: road.map(str::to_owned),
    label: Some(format!("{name} label")),
    provider: "openrouter".into(),
    model: format!("{name}-model"),
    api_base: Some("https://openrouter.ai/api/v1".into()),
    key_file: format!("{name}.key"),
    headers: Default::default(),
    context_tokens: Some(131_072),
    answer_tokens: Some(8_192),
    thinking: Some(false),
    free: None,
    account: None,
    unit: None,
  }
}

fn personal_key(id: i64, owner_account: i64, road: &str, secret: &str, place: i64) -> PersonalKey {
  PersonalKey {
    id,
    owner_account: Some(owner_account),
    owner_unit: None,
    road: road.into(),
    secret: secret.into(),
    place,
    enabled: true,
    refused_at: None,
  }
}

#[test]
fn a_persons_lowest_open_key_of_a_road_lays_one_personal_member_beside_each_member_of_that_road() {
  let members = [
    road_member("router-a", Some("openrouter")),
    road_member("router-b", Some("openrouter")),
    road_member("flash", Some("deepseek")),
    road_member("by-hand", None),
  ];
  let keys = [
    personal_key(1, 7, "openrouter", "router-second", 2),
    personal_key(2, 7, "openrouter", "router-first", 1),
    PersonalKey {
      enabled: false,
      ..personal_key(3, 7, "openrouter", "router-off", 0)
    },
    PersonalKey {
      refused_at: Some(1_000),
      ..personal_key(4, 7, "deepseek", "flash-refused", 0)
    },
    personal_key(5, 7, "deepseek", "../outside", 1),
    personal_key(6, 9, "deepseek", "flash-mine", 4),
    personal_key(7, 11, "deepseek", "flash-unnamed", 0),
  ];
  let personal: Vec<_> = personal_members(&members, &keys)
    .into_iter()
    .filter(|one| !one.member.name.contains("@k"))
    .collect();
  let laid: Vec<(&str, &str, i64)> = personal
    .iter()
    .map(|one| (one.member.name.as_str(), one.member.key_file.as_str(), owner_number(one.owner)))
    .collect();

  assert_eq!(
    laid,
    [
      ("router-a@u7", "users/7/router-first", 7),
      ("router-b@u7", "users/7/router-first", 7),
      ("flash@u9", "users/9/flash-mine", 9),
      ("flash@u11", "users/11/flash-unnamed", 11),
    ],
    "a key stands in its person's own space, whatever their standing, and one turned off, found refused or \
     outside the person's folder lays none"
  );
  assert_eq!(
    personal[0].member,
    Member {
      name: "router-a@u7".into(),
      road: None,
      key_file: "users/7/router-first".into(),
      headers: Default::default(),
      account: Some(7),
      unit: None,
      ..members[0].clone()
    },
    "a personal member is its road member's copy on the person's key, of no road"
  );

  let table = gateway_table_with_personal(&[], &members, &personal).unwrap();
  let config: Value = serde_json::from_str(&table.text).unwrap();

  assert_eq!(config["model_list"][4]["model_name"], "router-a@u7");
  assert_eq!(
    config["model_list"][4]["litellm_params"]["api_key"],
    "os.environ/BMO_KEY_USERS_7_ROUTER_FIRST"
  );
  assert_eq!(
    table.key_files.get("BMO_KEY_USERS_7_ROUTER_FIRST").map(String::as_str),
    Some("users/7/router-first")
  );
  assert_eq!(
    owners(&[], &members, &personal),
    BTreeMap::from([
      ("flash@u11".to_owned(), Owner::Personal(11)),
      ("flash@u9".to_owned(), Owner::Personal(9)),
      ("router-a@u7".to_owned(), Owner::Personal(7)),
      ("router-b@u7".to_owned(), Owner::Personal(7)),
    ])
  );
}

// "Every open row lays one more beside each member of its road, `<member>@k<row>`" (docs/own-llm.md, 「Personal
// members」): a road naming one key goes out on that key alone, whatever its place, and a key turned off, found
// refused or outside its owner's folder lays none.
#[test]
fn every_open_key_lays_a_member_of_its_own_beside_each_member_of_its_road() {
  let members = [road_member("router-a", Some("openrouter")), road_member("flash", Some("deepseek"))];
  let keys = [
    personal_key(1, 7, "openrouter", "router-second", 2),
    personal_key(2, 7, "openrouter", "router-first", 1),
    PersonalKey {
      enabled: false,
      ..personal_key(3, 7, "openrouter", "router-off", 0)
    },
    PersonalKey {
      owner_account: None,
      owner_unit: Some(12),
      ..personal_key(4, 0, "deepseek", "org-flash", 0)
    },
    personal_key(5, 7, "deepseek", "../outside", 1),
  ];
  let personal = personal_members(&members, &keys);
  let named: Vec<(&str, &str, Owner)> = personal
    .iter()
    .filter(|one| one.member.name.contains("@k"))
    .map(|one| (one.member.name.as_str(), one.member.key_file.as_str(), one.owner))
    .collect();

  assert_eq!(
    named,
    [
      ("router-a@k1", "users/7/router-second", Owner::Personal(7)),
      ("router-a@k2", "users/7/router-first", Owner::Personal(7)),
      ("flash@k4", "units/12/org-flash", Owner::Organisation(12)),
    ]
  );
  assert_eq!(owners(&[], &members, &personal).get("router-a@k1"), Some(&Owner::Personal(7)));
}

// The person or the unit a laid member is for, as a number.
fn owner_number(owner: Owner) -> i64 {
  match owner {
    Owner::Personal(number) | Owner::Owned(number) | Owner::Organisation(number) => number,
  }
}

// "An organisation unit's key is laid the same way" (docs/own-llm.md, 「Personal members」): the unit's lowest
// open key of a road lays `<member>@o<unit>` on its own folder's secret, owned by the unit, which no payer's key
// is admitted to by the name alone.
#[test]
fn a_units_lowest_open_key_of_a_road_lays_one_member_of_the_unit_beside_each_member_of_that_road() {
  let members = [road_member("router-a", Some("openrouter")), road_member("flash", Some("deepseek"))];
  let unit_key = |id: i64, secret: &str, place: i64| PersonalKey {
    owner_account: None,
    owner_unit: Some(12),
    ..personal_key(id, 0, "openrouter", secret, place)
  };
  let keys = [
    unit_key(1, "org-second", 2),
    unit_key(2, "org-first", 1),
    personal_key(3, 7, "deepseek", "mine", 1),
  ];
  let personal: Vec<_> = personal_members(&members, &keys)
    .into_iter()
    .filter(|one| !one.member.name.contains("@k"))
    .collect();
  let laid: Vec<(&str, &str, Owner)> = personal
    .iter()
    .map(|one| (one.member.name.as_str(), one.member.key_file.as_str(), one.owner))
    .collect();

  assert_eq!(
    laid,
    [
      ("flash@u7", "users/7/mine", Owner::Personal(7)),
      ("router-a@o12", "units/12/org-first", Owner::Organisation(12)),
    ]
  );
  assert_eq!(personal[1].member.account, None, "a unit's member belongs to no account");
  assert!(!Owner::Organisation(12).admits(llm_gateway::supply::Payer::Account(12)));
  assert!(!Owner::Organisation(12).admits(llm_gateway::supply::Payer::Platform));
}

// A member of the members file or a registration filed under a unit stands in the owners' reading as the
// unit's, under each name it is served by — no payer's key is admitted to it by the name alone, and the front
// opens it only to an account holding that unit's reservation (docs/own-llm.md, 「The gateway's members」).
#[test]
fn rows_filed_under_a_unit_stand_owned_by_the_unit_under_every_name_they_are_served_by() {
  let filed = Member {
    unit: Some(4),
    ..road_member("team-flash", Some("openrouter"))
  };
  let unit_registration = Registration {
    owner_unit: Some(4),
    ..nodes()
  };
  let person_registration = Registration {
    owner_account: Some(7),
    ..single()
  };

  assert_eq!(
    owners(&[unit_registration, person_registration], &[filed], &[]),
    BTreeMap::from([
      ("nodes".to_owned(), Owner::Organisation(4)),
      ("nodes@alpha".to_owned(), Owner::Organisation(4)),
      ("nodes@bravo".to_owned(), Owner::Organisation(4)),
      ("single".to_owned(), Owner::Owned(7)),
      ("single@example-node".to_owned(), Owner::Owned(7)),
      ("team-flash".to_owned(), Owner::Organisation(4)),
    ]),
    "one row has one owner: the account it is owned by, or the unit it is filed under, on every name it is served by"
  );
}

// A member's headers go with every request to its provider, beside its key; a member naming none carries none.
#[test]
fn a_member_s_headers_ride_with_its_requests() {
  let mut workspace = Member {
    name: "claude-sonnet-5".into(),
    road: Some("anthropic".into()),
    label: None,
    provider: "anthropic".into(),
    model: "claude-sonnet-5".into(),
    api_base: Some("https://api.anthropic.com".into()),
    key_file: "anthropic-api-key".into(),
    headers: Default::default(),
    context_tokens: Some(200_000),
    answer_tokens: Some(32_000),
    thinking: Some(false),
    free: None,
    account: None,
    unit: None,
  };
  let plain = Member {
    name: "claude-plain".into(),
    ..workspace.clone()
  };

  workspace.headers.insert("anthropic-workspace-id".into(), "wrkspc_example".into());

  let table = gateway_table_with_members(&[], &[workspace, plain]).unwrap();
  let config: Value = serde_json::from_str(&table.text).unwrap();
  let params = |name: &str| {
    config["model_list"]
      .as_array()
      .unwrap()
      .iter()
      .find(|entry| entry["model_name"] == name)
      .unwrap()["litellm_params"]
      .clone()
  };

  assert_eq!(params("claude-sonnet-5")["extra_headers"]["anthropic-workspace-id"], "wrkspc_example");
  assert!(params("claude-plain").get("extra_headers").is_none());
  assert!(params("claude-plain").get("chat_template_kwargs").is_none());
  assert_eq!(params("claude-plain")["additional_drop_params"], json!(["chat_template_kwargs"]));
}

// An address a custom provider laid carries the provider's headers with every request to it, beside its key, under
// the registration's name and under its node; a model's own address carries none (docs/providers.md, 「The form」).
#[test]
fn a_custom_provider_s_headers_ride_with_every_request_to_the_addresses_it_laid() {
  let mut laid = address("lab-gpu", "http://127.0.0.1:18031/v1/chat/completions", None);
  let own = address("own", "http://127.0.0.1:18032/v1/chat/completions", None);

  laid.provider = Some("lab".into());
  laid.provider_node = Some("gpu".into());
  laid.headers.insert("x-engine-mode".into(), "steady".into());

  let config: Value =
    serde_json::from_str(&gateway_table(&[registration("served", vec![laid, own])]).text).unwrap();
  let entries = config["model_list"].as_array().unwrap();
  let headers = |node: &str| {
    entries.iter().find(|entry| entry["model_name"] == format!("served@{node}")).unwrap()["litellm_params"]
      .get("extra_headers")
      .cloned()
  };

  assert_eq!(headers("lab-gpu"), Some(json!({ "x-engine-mode": "steady" })));
  assert_eq!(entries[0]["litellm_params"]["extra_headers"], json!({ "x-engine-mode": "steady" }));
  assert_eq!(headers("own"), None);
}

#[test]
fn a_registration_marked_as_a_reranker_is_served_as_hosted_vllm_at_its_base_with_no_chat_template() {
  let reranker = Registration {
    reranker: true,
    ..registration(
      "reranker",
      vec![address("alpha", "http://127.0.0.1:18021/v1/chat/completions", Some("alpha-llm.token"))],
    )
  };
  let table = gateway_table(&[reranker, single()]);
  let read: Value = serde_json::from_str(&table.text).unwrap();
  let entries = read["model_list"].as_array().unwrap();
  let entry = |name: &str| entries.iter().find(|entry| entry["model_name"] == name).unwrap().clone();

  assert_eq!(
    entry("reranker")["litellm_params"],
    json!({
      "model": "hosted_vllm/served-model",
      "api_base": "http://127.0.0.1:18021/v1",
      "api_key": "os.environ/BMO_KEY_ALPHA_LLM_TOKEN",
    })
  );
  assert_eq!(entry("single")["litellm_params"]["model"], "openai/served-model");
  assert_eq!(
    entry("single")["litellm_params"]["chat_template_kwargs"],
    json!({ "enable_thinking": false })
  );
}
