//! `person-nodes`: the records of the nodes an account stands on listed, shown, added, changed and removed for the
//! owner's supervisors alone, acting as the deployment (docs/tools.md, 「The person-node tools」; docs/person-nodes.md,
//! 「Working an account's records」). Each call asks the `/person-nodes` routes of agency's server, at home under
//! agency's key with its control token behind it.

use reqwest::{Method, RequestBuilder, Url};
use schemars::JsonSchema;
use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use tool_call::{Answer, Asked, Control, Handed, Session};

/// The namespace the entries are shown under.
pub const NAMESPACE: &str = "agency";

/// The capability a session must hold to be shown them, which the records of the owner's supervisors alone hold
/// (docs/person-nodes.md, 「Who reaches a node」).
pub const CAPABILITY: &str = "nodes.manage";

/// What a session that is none of the owner's supervisors is answered, before agency is asked.
pub const NOT_THE_OWNERS: &str = "only the owner's supervisors manage the nodes an account stands on, and this session is none of them: ask the owner, or set the records from the console's node screen";

/// One entry: its name, title and description, and its input's schema file beside the manifest.
pub struct Entry {
  pub name: &'static str,
  pub title: &'static str,
  pub description: &'static str,
  pub input: &'static str,
}

/// The entries the manifest declares, in its order.
pub const ENTRIES: [Entry; 5] = [
  Entry {
    name: "person_node_list",
    title: "List node records",
    description: "List the records of the nodes accounts stand on, every account's or one's, with each record's marks.",
    input: "person_node_list.json",
  },
  Entry {
    name: "person_node_show",
    title: "Show a node record",
    description: "Show one account's record on one node, with its marks and whether the node's link is up.",
    input: "person_node_show.json",
  },
  Entry {
    name: "person_node_add",
    title: "Add a node record",
    description: "Put an account onto a node it does not stand on yet, marked own, co-owned or default as named.",
    input: "person_node_add.json",
  },
  Entry {
    name: "person_node_set",
    title: "Change a node record",
    description: "Change the marks of an account's record on a node the call names, every other mark kept as it stands.",
    input: "person_node_set.json",
  },
  Entry {
    name: "person_node_remove",
    title: "Remove a node record",
    description: "Take an account's record on one node away, its other records standing.",
    input: "person_node_remove.json",
  },
];

/// `person_node_list`'s arguments.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ListRecords {
  /// The account whose records are listed, its decimal id; every account's where none is named.
  #[serde(default)]
  pub account: Option<String>,
}

/// `person_node_show`'s and `person_node_remove`'s arguments.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct NamedRecord {
  /// The account, its decimal id.
  pub account: String,
  /// The node, by its key, never its label.
  pub node: String,
}

/// `person_node_add`'s arguments.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct AddRecord {
  /// The account, its decimal id.
  pub account: String,
  /// The node, by its key, never its label.
  pub node: String,
  /// Whether the node is the account's own machine; false where left out.
  #[serde(default)]
  pub own: Option<bool>,
  /// Whether the node is co-owned with other accounts; false where left out.
  #[serde(default)]
  pub co_owned: Option<bool>,
  /// Whether the node is the account's default node, the one its runs are placed on; false where left out.
  #[serde(default)]
  pub default: Option<bool>,
}

/// `person_node_set`'s arguments: at least one mark, every other kept as the record holds it.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct SetRecord {
  /// The account, its decimal id.
  pub account: String,
  /// The node, by its key, never its label.
  pub node: String,
  /// Whether the node is the account's own machine; kept where left out.
  #[serde(default)]
  pub own: Option<bool>,
  /// Whether the node is co-owned with other accounts; kept where left out.
  #[serde(default)]
  pub co_owned: Option<bool>,
  /// Whether the node is the account's default node; kept where left out.
  #[serde(default)]
  pub default: Option<bool>,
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
    return Answer::failure(NOT_THE_OWNERS);
  }

  let agency = match Agency::new(control) {
    Ok(agency) => agency,
    Err(why) => return Answer::failure(format!("agency's server cannot be named: {why}")),
  };
  let Some(name) = entry.strip_prefix(&format!("{NAMESPACE}/")) else {
    return Answer::failure(format!("this executable holds no entry {entry}"));
  };
  let answered = match name {
    "person_node_list" => match read::<ListRecords>(arguments) {
      Ok(ListRecords { account }) => match account.as_deref().map(account_only).transpose() {
        Ok(account) => agency.list(account.as_deref()).await,
        Err(refused) => return refused,
      },
      Err(refused) => return refused,
    },
    "person_node_show" => match read::<NamedRecord>(arguments).and_then(|named| named.checked()) {
      Ok(show) => agency.record(&show.account, &show.node).await,
      Err(refused) => return refused,
    },
    "person_node_add" => match read::<AddRecord>(arguments) {
      Ok(add) => match (NamedRecord {
        account: add.account,
        node: add.node,
      })
      .checked()
      {
        Ok(named) => {
          let marks = Marks {
            own: add.own.unwrap_or(false),
            co_owned: add.co_owned.unwrap_or(false),
            default: add.default.unwrap_or(false),
          };

          agency.add(&named, marks).await
        }
        Err(refused) => return refused,
      },
      Err(refused) => return refused,
    },
    "person_node_set" => match read::<SetRecord>(arguments) {
      Ok(set) if set.own.is_none() && set.co_owned.is_none() && set.default.is_none() => {
        return Answer::failure(NO_MARK);
      }
      Ok(set) => match (NamedRecord {
        account: set.account,
        node: set.node,
      })
      .checked()
      {
        Ok(named) => agency.set(&named, set.own, set.co_owned, set.default).await,
        Err(refused) => return refused,
      },
      Err(refused) => return refused,
    },
    "person_node_remove" => match read::<NamedRecord>(arguments).and_then(|named| named.checked()) {
      Ok(remove) => {
        let request = agency
          .request(Method::DELETE, &["person-nodes", &remove.account])
          .query(&[("node", remove.node.as_str())]);

        agency
          .answered(request)
          .await
          .map(|_| json!({ "account": remove.account, "node": remove.node, "removed": true }))
      }
      Err(refused) => return refused,
    },
    _ => return Answer::failure(format!("this executable holds no entry {entry}")),
  };

  match answered {
    Ok(answer) => Answer::text(answer.to_string()),
    Err(refusal) => Answer::failure(refusal.rendered(name)),
  }
}

// Why a change naming no mark is refused, and the step past it.
const NO_MARK: &str = "a change names at least one of `own`, `coOwned` and `default`: name the marks that change, each true or false, and call again";

impl NamedRecord {
  // The record named with its account a decimal id and its node no blank, trimmed, or a failed call saying why: a
  // blank node would make a removal take every record of the account.
  fn checked(self) -> Result<Self, Answer> {
    let account = account_only(&self.account)?;
    let node = self.node.trim();

    if node.is_empty() {
      return Err(Answer::failure(
        "`node` is blank: name the node by its key, as agency/person_node_list lists it",
      ));
    }

    Ok(Self {
      account,
      node: node.to_owned(),
    })
  }
}

// The account as the routes take it, a decimal id, or a failed call saying why.
fn account_only(account: &str) -> Result<String, Answer> {
  let account = account.trim();

  if account.is_empty() || !account.bytes().all(|byte| byte.is_ascii_digit()) {
    return Err(Answer::failure(format!(
      "`account` is {account:?}, no decimal id: name the account by its id, as agency/person_node_list lists it"
    )));
  }

  Ok(account.to_owned())
}

// The arguments as the entry takes them, or a failed call saying why they do not fit.
fn read<T: DeserializeOwned>(arguments: Value) -> Result<T, Answer> {
  serde_json::from_value(arguments)
    .map_err(|why| Answer::failure(format!("the arguments are not the shape this tool takes: {why}")))
}

// The three marks a record is written with; the route takes every one, false where left out.
#[derive(Clone, Copy)]
struct Marks {
  own: bool,
  co_owned: bool,
  default: bool,
}

// Agency's server at the control port, asked with its token through the same HTTP stack every tool here uses.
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

  // `GET /person-nodes` holds every account's records and takes no account, so the one named is kept from it.
  async fn list(&self, account: Option<&str>) -> Result<Value, Refusal> {
    let listed = self.answered(self.request(Method::GET, &["person-nodes"])).await?;
    let items: Vec<Value> = listed["items"]
      .as_array()
      .into_iter()
      .flatten()
      .filter(|record| account.is_none_or(|account| record["ownerAccount"] == account))
      .cloned()
      .collect();

    Ok(json!({ "items": items }))
  }

  // No route answers one record alone, so the one named is picked from the listing.
  async fn found(&self, account: &str, node: &str) -> Result<Option<Value>, Refusal> {
    let listed = self.list(Some(account)).await?;

    Ok(
      listed["items"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|record| record["node"] == node)
        .cloned(),
    )
  }

  async fn record(&self, account: &str, node: &str) -> Result<Value, Refusal> {
    self.found(account, node).await?.ok_or_else(|| not_found(account, node))
  }

  async fn add(&self, named: &NamedRecord, marks: Marks) -> Result<Value, Refusal> {
    if self.found(&named.account, &named.node).await?.is_some() {
      return Err(Refusal::Answered {
        status: 409,
        code: Some("record-stands".to_owned()),
        error: format!("Account {} already stands on {}.", named.account, named.node),
      });
    }

    self.put(named, marks).await
  }

  async fn set(
    &self,
    named: &NamedRecord,
    own: Option<bool>,
    co_owned: Option<bool>,
    default: Option<bool>,
  ) -> Result<Value, Refusal> {
    let record = self.record(&named.account, &named.node).await?;
    let kept = |field: &str| record[field].as_bool().unwrap_or(false);
    let marks = Marks {
      own: own.unwrap_or_else(|| kept("own")),
      co_owned: co_owned.unwrap_or_else(|| kept("coOwned")),
      default: default.unwrap_or_else(|| kept("default")),
    };

    self.put(named, marks).await
  }

  // `PUT /person-nodes/{ownerAccount}`, every mark named, since the route reads one left out as false.
  async fn put(&self, named: &NamedRecord, marks: Marks) -> Result<Value, Refusal> {
    let body = json!({
      "node": named.node,
      "own": marks.own,
      "coOwned": marks.co_owned,
      "default": marks.default,
    });

    self
      .answered(self.request(Method::PUT, &["person-nodes", &named.account]).json(&body))
      .await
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
      error: said("error").unwrap_or_else(|| format!("agency answered {status}")),
    })
  }
}

fn not_found(account: &str, node: &str) -> Refusal {
  Refusal::Answered {
    status: 404,
    code: Some("not-found".to_owned()),
    error: format!("Account {account} has no record on {node}."),
  }
}

// What a call came to short of the route's answer.
enum Refusal {
  Answered {
    status: u16,
    code: Option<String>,
    error: String,
  },
  Unreachable(String),
}

impl Refusal {
  // The refusal as the job tools word one, the route's status, code and sentence, with the step past it.
  fn rendered(&self, entry: &str) -> String {
    match self {
      Self::Answered {
        status,
        code,
        error,
      } => json!({
        "status": status,
        "code": code,
        "error": error,
        "next": next(entry, *status, code.as_deref()),
      })
      .to_string(),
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
  match (entry, status, code) {
    (_, _, Some("record-stands")) => "Change its marks with agency/person_node_set.",
    ("person_node_set", 404, _) => {
      "Add the record with agency/person_node_add, or call agency/person_node_list and name a node it lists."
    }
    (_, 404, _) => "Call agency/person_node_list with the account and name a node it lists for it.",
    (_, _, Some("node-taken")) => {
      "Mark both records co-owned, the other account's on its owner's call, or choose another node."
    }
    (_, _, Some("not-a-hub-node")) => {
      "Name a node the console's node screen lists, by its key: any account holds a node the node service keeps \
       unless it reserves that node for a service, which is a platform administrator's account's alone, and `own` or \
       `default` needs a hub node, whose link carries the account's runs."
    }
    (_, _, Some("not-in-unit")) => {
      "A unit's node takes only an account standing in a unit holding it: ask the unit's head, or tell the owner."
    }
    (_, 502, _) => "Call again once the node service answers, or tell the owner.",
    (_, 503, _) => "Call again once the account service answers, or tell the owner.",
    (_, 400, _) => "Fix the argument the sentence names and call again.",
    (_, 401, _) => "Agency's server refused the tool's credential; tell the owner.",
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
