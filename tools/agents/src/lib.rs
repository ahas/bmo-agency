//! `agents`: a role's agents, and the providers their roads go out on, listed, shown, added, changed and removed for
//! the owner's supervisors alone, acting as the deployment (docs/tools.md, 「The role agent tools」;
//! docs/role-agents.md, 「Changing the agents」; docs/providers.md, 「Where it is changed」). Each call is one
//! `/role-agents` or `/providers` route of agency's server, asked at home under agency's key with its control token
//! behind it.

use reqwest::{Method, RequestBuilder, Url};
use schemars::JsonSchema;
use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::{Map, Value, json};
use tool_call::{Answer, Asked, Control, Handed, Session};

/// The namespace the entries are shown under.
pub const NAMESPACE: &str = "agency";

/// The capability a session must hold to be shown them, which the records of the owner's supervisors alone hold
/// (docs/person-nodes.md, 「Who reaches a node」).
pub const CAPABILITY: &str = "agents.manage";

/// What a session that is none of the owner's supervisors is answered, before agency is asked.
pub const NOT_THE_OWNERS: &str = "only the owner's supervisors manage a role's agents, and this session is none of them: ask the owner, or change the agents in the console's roles section";

/// The same refusal for a provider entry.
pub const NOT_THE_OWNERS_PROVIDERS: &str = "only the owner's supervisors manage the providers, and this session is none of them: ask the owner, or change the providers in the console";

/// One entry: its name, title and description, and its input's schema file beside the manifest.
pub struct Entry {
  pub name: &'static str,
  pub title: &'static str,
  pub description: &'static str,
  pub input: &'static str,
}

/// The entries the manifest declares, in its order.
pub const ENTRIES: [Entry; 9] = [
  Entry {
    name: "role_agent_list",
    title: "List role agents",
    description: "List every agent, or one role's, with every field of its row, whether it carries a run now and whether it is busy, taking no other run.",
    input: "role_agent_list.json",
  },
  Entry {
    name: "role_agent_show",
    title: "Show a role agent",
    description: "Show one agent by its name, with every field of its row, whether it carries a run now and whether it is busy, taking no other run.",
    input: "role_agent_show.json",
  },
  Entry {
    name: "role_agent_add",
    title: "Add a role agent",
    description: "Add an agent to a role, with the name and the fields of its row given and the rest left to its role.",
    input: "role_agent_add.json",
  },
  Entry {
    name: "role_agent_set",
    title: "Change a role agent",
    description: "Change the fields of an agent's row the call names, every other field left as it stands.",
    input: "role_agent_set.json",
  },
  Entry {
    name: "role_agent_remove",
    title: "Remove a role agent",
    description: "Remove an agent that carries no run.",
    input: "role_agent_remove.json",
  },
  Entry {
    name: "provider_list",
    title: "List providers",
    description: "List every provider, built-in and custom, with its switch, its form and what it has left.",
    input: "provider_list.json",
  },
  Entry {
    name: "provider_add",
    title: "Add a provider",
    description: "Add a custom provider from its whole form: its name, label, protocol, key file, addresses and models.",
    input: "provider_add.json",
  },
  Entry {
    name: "provider_set",
    title: "Change a provider",
    description: "Change the fields of a provider's form the call names; a built-in provider takes its switch and its workspace alone.",
    input: "provider_set.json",
  },
  Entry {
    name: "provider_remove",
    title: "Remove a provider",
    description: "Remove a custom provider that leaves no model something names without an address.",
    input: "provider_remove.json",
  },
];

/// `role_agent_list`'s arguments.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ListAgents {
  /// The role whose agents are listed; every agent where none is named.
  #[serde(default)]
  pub role: Option<String>,
}

/// `role_agent_show`'s and `role_agent_remove`'s arguments.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct NamedAgent {
  /// The agent's name, its key.
  pub name: String,
}

/// `role_agent_add`'s arguments.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AddAgent {
  /// The role the agent is a seat of.
  pub role: String,
  /// Its key, kebab-case; the role and a number where none is named.
  #[serde(default)]
  pub name: Option<String>,
  /// The fields of its row, by their names in the row.
  #[serde(default)]
  pub fields: Map<String, Value>,
}

/// `role_agent_set`'s arguments.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SetAgent {
  /// The agent's name, its key.
  pub name: String,
  /// The fields that change, by their names in the row; null clears one.
  pub fields: Map<String, Value>,
}

/// `provider_list`'s arguments: none.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct NoArguments {}

/// `provider_set`'s and `provider_remove`'s provider, by its name.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct NamedProvider {
  /// The provider's name, its key.
  pub name: String,
}

/// The shape a provider's addresses are asked in.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum Protocol {
  /// An OpenAI-compatible chat completions address, ending in `/chat/completions`.
  Openai,
  /// An Anthropic-compatible messages address, ending in `/v1/messages`.
  Anthropic,
}

/// One address of a custom provider.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct ProviderAddress {
  /// Its node label, unique within the provider.
  pub node: String,
  /// The address itself, ending as its protocol's path does.
  pub url: String,
  /// The most requests it is sent at once, from 1; none for no limit of its own.
  #[serde(default)]
  pub most_runs: Option<u32>,
}

/// One model a custom provider lists: a registered model's key, or the key with settings saved on the model.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(untagged)]
pub enum ListedModel {
  Key(String),
  Settings(ModelSettings),
}

/// A listed model's key with the settings saved on it, which make it where the registry holds none of the key.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct ModelSettings {
  pub key: String,
  #[serde(default)]
  pub model: Option<String>,
  #[serde(default)]
  pub context_tokens: Option<u64>,
  #[serde(default)]
  pub answer_tokens: Option<u64>,
  #[serde(default)]
  pub thinking: Option<bool>,
}

/// `provider_add`'s arguments, the whole form of a custom provider (docs/providers.md, 「The form」).
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct AddProvider {
  /// Its key, by the registry's rule for a name.
  pub name: String,
  /// The name a screen shows it by; its name where none is given.
  #[serde(default)]
  pub label: Option<String>,
  pub protocol: Protocol,
  /// The file name of a secret saved under the data root's `env/`; none for addresses that take no key.
  #[serde(default)]
  pub key_file: Option<String>,
  pub addresses: Vec<ProviderAddress>,
  /// The models it lists; none where absent.
  #[serde(default)]
  pub models: Vec<ListedModel>,
  /// Whether it is on; on where none is given.
  #[serde(default)]
  pub enabled: Option<bool>,
}

/// `provider_set`'s arguments.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SetProvider {
  /// The provider's name, its key.
  pub name: String,
  /// The fields of its form that change; a list replaces the list it names whole.
  pub fields: Map<String, Value>,
}

/// An entry's full name.
pub fn full_name(name: &str) -> String {
  format!("{NAMESPACE}/{name}")
}

/// One call against agency's server as the record's data root describes it.
pub async fn call(session: &Session, entry: &str, arguments: Value) -> Answer {
  let control = match session
    .data_root()
    .and_then(|root| Control::read(&root, |name| std::env::var(name).ok()))
  {
    Ok(control) => control,
    Err(why) => return Answer::failure(why),
  };

  call_with(&control, session, entry, arguments).await
}

/// The same call against the server the caller names, for a test of the refusals and the round trip.
pub async fn call_with(control: &Control, session: &Session, entry: &str, arguments: Value) -> Answer {
  // The tool host shows the entries to a record holding the capability alone; a session that reaches the
  // executable without it, or a record held by nobody, is refused before agency is asked.
  if session.holder_name.trim().is_empty() || !session.capabilities.contains(CAPABILITY) {
    let provider = entry
      .strip_prefix(&format!("{NAMESPACE}/"))
      .is_some_and(|name| name.starts_with("provider_"));

    return Answer::failure(if provider { NOT_THE_OWNERS_PROVIDERS } else { NOT_THE_OWNERS });
  }

  let agency = match Agency::new(control) {
    Ok(agency) => agency,
    Err(why) => return Answer::failure(format!("agency's server cannot be named: {why}")),
  };
  let Some(name) = entry.strip_prefix(&format!("{NAMESPACE}/")) else {
    return Answer::failure(format!("this executable holds no entry {entry}"));
  };
  let answered = match name {
    "role_agent_list" => match read::<ListAgents>(arguments) {
      Ok(list) => agency.list(list.role.as_deref()).await,
      Err(refused) => return refused,
    },
    "role_agent_show" => match read::<NamedAgent>(arguments) {
      Ok(show) => agency.show(&show.name).await,
      Err(refused) => return refused,
    },
    "role_agent_add" => match read::<AddAgent>(arguments) {
      Ok(add) => match fields_only(&add.fields, &["role", "name"], ADD_KEYS) {
        Ok(()) => {
          let mut body = add.fields;

          body.insert("role".to_owned(), json!(add.role));
          if let Some(name) = add.name {
            body.insert("name".to_owned(), json!(name));
          }

          agency.answered(agency.request(Method::POST, &["role-agents"]).json(&body)).await
        }
        Err(refused) => return refused,
      },
      Err(refused) => return refused,
    },
    "role_agent_set" => match read::<SetAgent>(arguments) {
      Ok(set) => match fields_only(&set.fields, &["name", "role"], SET_KEYS) {
        Ok(()) => {
          let request = agency.request(Method::PATCH, &["role-agents", &set.name]).json(&set.fields);

          agency.answered(request).await
        }
        Err(refused) => return refused,
      },
      Err(refused) => return refused,
    },
    "role_agent_remove" => match read::<NamedAgent>(arguments) {
      Ok(remove) => agency
        .answered(agency.request(Method::DELETE, &["role-agents", &remove.name]))
        .await
        .map(|_| json!({ "name": remove.name, "removed": true })),
      Err(refused) => return refused,
    },
    "provider_list" => match read::<NoArguments>(arguments) {
      Ok(_) => agency.answered(agency.request(Method::GET, &["providers"])).await,
      Err(refused) => return refused,
    },
    // The form is sent as the call gave it, so a field left out stays out and takes the route's own default.
    "provider_add" => match read::<AddProvider>(arguments.clone()) {
      Ok(_) => agency.answered(agency.request(Method::POST, &["providers"]).json(&arguments)).await,
      Err(refused) => return refused,
    },
    "provider_set" => match read::<SetProvider>(arguments) {
      Ok(set) => match fields_only(&set.fields, &["name"], PROVIDER_KEY) {
        Ok(()) => {
          let request = agency.request(Method::PATCH, &["providers", &set.name]).json(&set.fields);

          agency.answered(request).await
        }
        Err(refused) => return refused,
      },
      Err(refused) => return refused,
    },
    "provider_remove" => match read::<NamedProvider>(arguments) {
      Ok(remove) => agency
        .answered(agency.request(Method::DELETE, &["providers", &remove.name]))
        .await
        .map(|_| json!({ "name": remove.name, "removed": true })),
      Err(refused) => return refused,
    },
    _ => return Answer::failure(format!("this executable holds no entry {entry}")),
  };

  match answered {
    Ok(answer) => Answer::text(answer.to_string()),
    Err(refusal) => Answer::failure(refusal.rendered(name)),
  }
}

// Why a field the entry takes as an argument of its own, or one no change takes, stands in `fields`.
const ADD_KEYS: &str = "the agent's role and name are arguments of their own, beside `fields`";
const SET_KEYS: &str = "an agent's name is its key and its role never changes: rename it by setting `label`, and move it to another role by adding an agent there and removing this one";
const PROVIDER_KEY: &str = "a provider's name is its key and never changes: rename it by setting `label`";

// The fields hold none of the keys the entry takes otherwise, or a failed call saying why.
fn fields_only(fields: &Map<String, Value>, keys: &[&str], why: &str) -> Result<(), Answer> {
  match keys.iter().find(|key| fields.contains_key(**key)) {
    Some(key) => Err(Answer::failure(format!("`fields` names `{key}`: {why}"))),
    None => Ok(()),
  }
}

// The arguments as the entry takes them, or a failed call saying why they do not fit; a call handed none reads as
// one handed an empty object.
fn read<T: DeserializeOwned>(arguments: Value) -> Result<T, Answer> {
  let arguments = if arguments.is_null() { json!({}) } else { arguments };

  serde_json::from_value(arguments)
    .map_err(|why| Answer::failure(format!("the arguments are not the shape this tool takes: {why}")))
}

// Agency's server at the control port, asked with its token; the typed client holds none of the `/role-agents` and
// `/providers` routes but the fallbacks', so each is asked here through the same HTTP stack.
struct Agency {
  http: reqwest::Client,
  base: Url,
  control: Control,
}

impl Agency {
  fn new(control: &Control) -> Result<Self, String> {
    let base =
      Url::parse(&control.base()).map_err(|why| format!("{} is no address: {why}", control.base()))?;

    Ok(Self {
      http: reqwest::Client::new(),
      base,
      control: control.clone(),
    })
  }

  fn request(&self, method: Method, segments: &[&str]) -> RequestBuilder {
    let mut url = self.base.clone();

    if let Ok(mut path) = url.path_segments_mut() {
      path.clear().extend(segments);
    }

    self.http.request(method, url)
  }

  async fn list(&self, role: Option<&str>) -> Result<Value, Refusal> {
    let mut request = self.request(Method::GET, &["role-agents"]);

    if let Some(role) = role {
      request = request.query(&[("role", role)]);
    }

    self.answered(request).await
  }

  // `GET /role-agents` holds every agent, and no route answers one alone, so the one named is picked from it.
  async fn show(&self, name: &str) -> Result<Value, Refusal> {
    let listed = self.list(None).await?;
    let found = listed["items"].as_array().into_iter().flatten().find(|agent| agent["name"] == name);

    found.cloned().ok_or_else(|| Refusal::Answered {
      status: 404,
      code: Some("not-found".to_owned()),
      field: None,
      error: format!("No agent is named {name}."),
    })
  }

  // The route's answer, its JSON, or `null` where it answered no body; a refusal with agency's status, code and
  // sentence otherwise.
  async fn answered(&self, request: RequestBuilder) -> Result<Value, Refusal> {
    let answer = self.control.send(request).await.map_err(|why| Refusal::Unreachable(why.to_string()))?;
    let status = answer.status();
    let bytes = answer.bytes().await.map_err(|why| Refusal::Unreachable(why.to_string()))?;
    let body: Option<Value> = serde_json::from_slice(&bytes).ok();

    if status.is_success() {
      return Ok(body.unwrap_or(Value::Null));
    }

    let said = |field: &str| body.as_ref().and_then(|body| body[field].as_str()).map(str::to_owned);

    Err(Refusal::Answered {
      status: status.as_u16(),
      code: said("code"),
      field: said("field"),
      error: said("error").unwrap_or_else(|| format!("agency answered {status}")),
    })
  }
}

// What a call came to short of the route's answer.
enum Refusal {
  Answered {
    status: u16,
    code: Option<String>,
    field: Option<String>,
    error: String,
  },
  Unreachable(String),
}

impl Refusal {
  // The refusal as the job tools word one, the route's status, code, sentence and the field it names where it
  // names one, with the step past it.
  fn rendered(&self, entry: &str) -> String {
    match self {
      Self::Answered {
        status,
        code,
        field,
        error,
      } => {
        let mut rendered = json!({
          "status": status,
          "code": code,
          "error": error,
          "next": next(entry, *status, code.as_deref()),
        });

        if let Some(field) = field {
          rendered["field"] = json!(field);
        }

        rendered.to_string()
      }
      Self::Unreachable(why) => json!({
        "error": format!("agency's server did not answer: {why}"),
        "next": "Call again once agency's server answers, or tell the owner.",
      })
      .to_string(),
    }
  }
}

// The step past a refusal of the route an entry asks.
fn next(entry: &str, status: u16, code: Option<&str>) -> &'static str {
  if entry.starts_with("provider_") {
    return provider_next(status, code);
  }

  match (entry, status, code) {
    (_, 404, _) => "Call agency/role_agent_list and name the agent exactly as it lists it.",
    (_, _, Some("unknown-role")) => {
      "Name a role the store holds: agency/role_agent_list shows each agent under its role."
    }
    (_, _, Some("label-taken")) => {
      "Choose another label, or change the label of the agent the sentence names first."
    }
    ("role_agent_add", 409, _) => "Choose another name, or change that agent with agency/role_agent_set.",
    ("role_agent_remove", 409, _) => {
      "Wait for its run to end and remove it again, or set `enabled` false with agency/role_agent_set so it takes no further run."
    }
    (_, 422, _) => {
      "Fix the field the sentence names and call again; a road is changed one at a time with agent_road_add, agent_road_set, agent_road_remove or agent_road_move."
    }
    (_, 401, _) => "Agency's server refused the tool's credential; tell the owner.",
    _ => "Act on what the sentence says, or tell the owner.",
  }
}

// The step past a refusal of a `/providers` route.
fn provider_next(status: u16, code: Option<&str>) -> &'static str {
  match (status, code) {
    (404, _) => "Call agency/provider_list and name the provider exactly as it lists it.",
    (_, Some("built-in")) => {
      "A built-in provider is never removed and takes `enabled` alone, and `workspace` where it takes one: change those, or add a custom provider with agency/provider_add."
    }
    (_, Some("provider-name-taken")) => {
      "Choose another name: agency/provider_list shows the names the providers hold."
    }
    (400, _) => {
      "Fix the field the sentence names and call again; where it names what names a model, change that first."
    }
    (422, _) => {
      "Fix what the sentence names and call again; a provider that takes no workspace takes none."
    }
    (401, _) => "Agency's server refused the tool's credential; tell the owner.",
    _ => "Act on what the sentence says, or tell the owner.",
  }
}

pub async fn answer(handed: Handed) -> Result<Value, String> {
  let answered = match handed.asked {
    Asked::Call { entry, arguments } => call(&handed.session, &entry, arguments).await,
    Asked::ResourcesList => return Ok(json!({ "resources": [] })),
    Asked::ResourcesRead { .. } => return Ok(json!({ "error": "this executable serves no resources" })),
    Asked::Other => return Err("this executable answers calls alone".to_owned()),
  };

  serde_json::to_value(answered).map_err(|why| format!("the answer could not be written: {why}"))
}
