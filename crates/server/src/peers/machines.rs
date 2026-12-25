//! The service filling the `agency/machines` slot (docs/api.md, 「Calls agency makes」): what each machine it keeps
//! is, its standing and the pressures it tells, whether its link stands and the SSH login to each. With the slot
//! unfilled this machine is the only one.

use std::path::Path;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use bmo_app_attach::{Account, Slots};
use futures_util::StreamExt;
use futures_util::stream::BoxStream;
use node_link::spec::HubVariables;
use reqwest::{Method, RequestBuilder, StatusCode, Url};
use schemars::JsonSchema;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sse_stream::SseStream;

use super::{Asking, PeerFault};

/// The slot a service of machines fills.
pub const SLOT: &str = "agency/machines";

const PEER: &str = "machine service";

// The name the service gives its own machine.
const THIS_MACHINE: &str = "local";

/// The kind of event a machine's standing and its pressures are told as.
const MACHINE_CHANGED: &str = "machine.changed";

// How long an unfilled slot's stream of changes stands before it ends and is opened again.
const UNFILLED: Duration = Duration::from_secs(60);

/// How a node is reached: over SSH, or through a hub its agent attaches to, which offers no shell. Every kind
/// but `ssh` reads as a hub's.
#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(from = "String", into = "String")]
pub enum NodeKind {
  Ssh,
  Hub,
}

impl NodeKind {
  /// The word agency writes it as.
  pub fn word(self) -> &'static str {
    match self {
      Self::Ssh => "ssh",
      Self::Hub => "hub",
    }
  }

  /// Whether a shell, and so a job, reaches the node over SSH.
  pub fn over_ssh(self) -> bool {
    self == Self::Ssh
  }
}

impl From<String> for NodeKind {
  fn from(word: String) -> Self {
    if word == Self::Ssh.word() { Self::Ssh } else { Self::Hub }
  }
}

impl From<NodeKind> for String {
  fn from(kind: NodeKind) -> Self {
    kind.word().to_owned()
  }
}

/// One node as agency lists it, with the label it is shown under, how it is reached, its state and what it
/// says of it.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
pub struct NodeRow {
  pub node: String,
  #[serde(default)]
  pub label: Option<String>,
  pub kind: NodeKind,
  pub state: String,
  #[serde(default)]
  pub detail: Option<String>,
}

/// One node as the service's reads answer it, handed on as it stands.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct NodeRead {
  pub name: String,
  pub label: String,
  pub kind: NodeKind,
  #[serde(default)]
  pub role: Option<String>,
  pub state: String,
  #[serde(default)]
  pub checked_at: Option<i64>,
}

/// How SSH reaches an ssh node, as the service's reads answer it.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SshReach {
  pub host: String,
  pub port: u16,
  pub user: String,
  #[serde(default)]
  pub key_path: Option<String>,
  #[serde(default)]
  pub shell: Option<String>,
}

/// How a hub node is reached, as the service's reads answer it: the hub's control address, the file its
/// control token is kept in, and the name the hub knows the node's agent by.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HubReach {
  pub address: String,
  pub token_file: String,
  pub agent: String,
  /// The names of the hub's variables; none where the service names none.
  pub variables: Option<HubVariables>,
}

/// How a machine is reached: the service's own, or a node of either connection type.
#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum MachineKind {
  Local,
  Ssh,
  Hub,
}

/// A machine as the service tells it changed.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Machine {
  pub name: String,
  pub label: String,
  pub kind: MachineKind,
  /// The service's own machine as its minute look last read it; none for any other machine.
  #[serde(default)]
  pub standing: Option<Standing>,
}

/// The share of a stretch some or all tasks stood stalled, in percent, over 10, 60 and 300 seconds.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, JsonSchema)]
pub struct PressureLine {
  pub avg10: f64,
  pub avg60: f64,
  pub avg300: f64,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, JsonSchema)]
pub struct Pressure {
  pub some: PressureLine,
  pub full: Option<PressureLine>,
}

/// The machine as its kernel reads, every reading that cannot be had null rather than a nought.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct KernelReading {
  pub at: i64,
  pub load1: f64,
  pub threads: i64,
  pub mem_total_gb: f64,
  pub mem_available_gb: f64,
  pub swap_total_gb: f64,
  pub swap_free_gb: f64,
  pub disk_free_gb: Option<f64>,
  pub memory: Option<Pressure>,
  pub cpu: Option<Pressure>,
}

/// A pressure standing on the machine now.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, JsonSchema)]
#[serde(tag = "cause", rename_all = "lowercase")]
pub enum Alert {
  #[serde(rename_all = "camelCase")]
  Memory {
    full_pct: f64,
    alert_pct: f64,
    minutes: i64,
  },
  #[serde(rename_all = "camelCase")]
  Disk { free_gb: f64, limit_gb: f64 },
}

impl Alert {
  /// What the alert is about, which tells one alert from another.
  pub fn cause(&self) -> &'static str {
    match self {
      Self::Memory { .. } => "memory",
      Self::Disk { .. } => "disk",
    }
  }
}

/// What the processes of one scope hold of the machine.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, JsonSchema)]
pub struct ScopeUse {
  pub scope: String,
  pub megabytes: i64,
  pub browsers: i64,
}

/// One of the largest processes.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, JsonSchema)]
pub struct Largest {
  pub pid: i64,
  pub name: String,
  pub megabytes: i64,
  pub scope: Option<String>,
}

/// The service's own machine as its minute look read it.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, JsonSchema)]
pub struct Standing {
  pub reading: Option<KernelReading>,
  pub alerts: Vec<Alert>,
  pub browsers: i64,
  pub scopes: Vec<ScopeUse>,
  pub largest: Vec<Largest>,
}

impl Standing {
  /// The standing of a machine nobody has read yet.
  pub fn unread() -> Self {
    Self {
      reading: None,
      alerts: Vec::new(),
      browsers: 0,
      scopes: Vec::new(),
      largest: Vec::new(),
    }
  }
}

/// The machines the service tells changed, as they come; a stream that drops ends.
pub type Pressures = BoxStream<'static, Result<Machine, PeerFault>>;

/// What agency asks the service of machines.
pub trait Machines: Send + Sync {
  /// The name of the service that keeps the machines, the namespace its nodes' rights stand in; none by default.
  fn service(&self) -> Asking<'_, Option<String>> {
    Box::pin(async { Ok(None) })
  }
  /// Whether a node's link is connected and was heard from lately.
  fn link_up<'a>(&'a self, node: &'a str) -> Asking<'a, bool>;
  /// Every node the service keeps, in the node list's order.
  fn node_rows(&self) -> Asking<'_, Vec<NodeRow>>;
  /// The arguments that open a batch SSH login to a node, ahead of the command, or none where the node
  /// has no SSH route.
  fn ssh_login<'a>(&'a self, node: &'a str) -> Asking<'a, Option<Vec<String>>>;
  /// The nodes as the service's reads answer them, in the node list's order; none by default.
  fn node_reads(&self) -> Asking<'_, Vec<NodeRead>> {
    Box::pin(async { Ok(vec![]) })
  }
  /// How SSH reaches a node, or none where it has no SSH reach or is not listed; none by default.
  fn ssh_reach<'a>(&'a self, _node: &'a str) -> Asking<'a, Option<SshReach>> {
    Box::pin(async { Ok(None) })
  }
  /// How a hub reaches a node, or none where it is no hub node or is not listed; none by default.
  fn hub_reach<'a>(&'a self, _node: &'a str) -> Asking<'a, Option<HubReach>> {
    Box::pin(async { Ok(None) })
  }
  /// This machine's standing as the service last read it; nothing read by default.
  fn machine_standing(&self) -> Asking<'_, Standing> {
    Box::pin(async { Ok(Standing::unread()) })
  }
  /// The machines the service tells changed from now on; by default a stream that tells none and never
  /// ends.
  fn pressures(&self) -> Asking<'_, Pressures> {
    Box::pin(async { Ok(futures_util::stream::pending().boxed()) })
  }
  /// A node taken off the service's list, answering whether it stood there; nothing taken by default.
  fn remove_node<'a>(&'a self, _node: &'a str) -> Asking<'a, bool> {
    Box::pin(async { Ok(false) })
  }
}

/// No service of machines: no link stands, no node is kept, none is logged in to, this machine is unread and no
/// change is told.
pub struct NoMachines;

impl Machines for NoMachines {
  fn link_up<'a>(&'a self, _node: &'a str) -> Asking<'a, bool> {
    Box::pin(async { Ok(false) })
  }

  fn node_rows(&self) -> Asking<'_, Vec<NodeRow>> {
    Box::pin(async { Ok(vec![]) })
  }

  fn ssh_login<'a>(&'a self, _node: &'a str) -> Asking<'a, Option<Vec<String>>> {
    Box::pin(async { Ok(None) })
  }
}

/// A node as the service answers it, the fields agency reads.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Node {
  name: String,
  label: String,
  kind: NodeKind,
  #[serde(default)]
  role: Option<String>,
  state: String,
  #[serde(default)]
  detail: Option<String>,
  #[serde(default)]
  checked_at: Option<i64>,
  #[serde(default)]
  up: bool,
}

#[derive(Deserialize)]
struct NodePage {
  items: Vec<Node>,
  more: bool,
}

/// How to reach a node, the fields of the other connection type null.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Target {
  #[serde(default)]
  host: Option<String>,
  #[serde(default)]
  port: Option<u16>,
  #[serde(default)]
  user: Option<String>,
  #[serde(default)]
  key_path: Option<String>,
  #[serde(default)]
  shell: Option<String>,
  #[serde(default)]
  ssh_args: Vec<String>,
  #[serde(default)]
  hub_address: Option<String>,
  #[serde(default)]
  hub_token_file: Option<String>,
  #[serde(default)]
  agent_name: Option<String>,
  #[serde(default)]
  hub_variables: Option<NamedVariables>,
}

/// A hub's variables as the service answers them, read name by name so an answer short of one refuses its own node
/// alone.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct NamedVariables {
  #[serde(default)]
  key: Option<String>,
  #[serde(default)]
  credential: Option<String>,
  #[serde(default)]
  port: Option<String>,
  #[serde(default)]
  stream_ports: Option<String>,
}

impl NamedVariables {
  fn whole(self) -> Option<HubVariables> {
    Some(HubVariables {
      key: self.key?,
      credential: self.credential?,
      port: self.port?,
      stream_ports: self.stream_ports?,
    })
  }
}

#[derive(Deserialize)]
struct Event {
  kind: String,
  data: Value,
}

/// The body of an answer that is not the route's own.
#[derive(Deserialize)]
struct Refused {
  code: String,
  error: String,
}

fn row_of(node: Node) -> NodeRow {
  NodeRow {
    node: node.name,
    label: Some(node.label),
    kind: node.kind,
    state: node.state,
    detail: node.detail,
  }
}

fn read_of(node: Node) -> NodeRead {
  NodeRead {
    name: node.name,
    label: node.label,
    kind: node.kind,
    role: node.role,
    state: node.state,
    checked_at: node.checked_at,
  }
}

fn unreachable(why: impl std::fmt::Display) -> PeerFault {
  PeerFault::Unreachable {
    peer: PEER,
    detail: why.to_string(),
  }
}

fn malformed(why: impl std::fmt::Display) -> PeerFault {
  PeerFault::Malformed {
    peer: PEER,
    detail: why.to_string(),
  }
}

async fn failed(answer: reqwest::Response) -> PeerFault {
  let status = answer.status().as_u16();
  let body = answer.text().await.unwrap_or_default();

  match serde_json::from_str::<Refused>(&body) {
    Ok(said) => PeerFault::Failed {
      peer: PEER,
      status,
      code: said.code,
      error: said.error,
    },
    Err(_) => malformed(format!("{status}: {body}")),
  }
}

// The service filling the slot now: where it is and the client that reaches it.
#[derive(Clone)]
struct Filler {
  base: Url,
  http: reqwest::Client,
}

impl Filler {
  fn request(&self, method: Method, segments: &[&str], key: &str) -> RequestBuilder {
    let mut url = self.base.clone();

    if let Ok(mut path) = url.path_segments_mut() {
      path.pop_if_empty().extend(segments);
    }

    self.http.request(method, url).bearer_auth(key)
  }
}

/// The service filling the slot, asked under agency's key.
pub struct SlotMachines {
  slots: Slots,
  key: String,
  kept: Mutex<Option<(String, Filler)>>,
}

impl SlotMachines {
  pub fn new(slots: Slots, key: &str) -> Self {
    Self {
      slots,
      key: key.to_owned(),
      kept: Mutex::default(),
    }
  }

  async fn filler(&self) -> Result<Option<Filler>, PeerFault> {
    let Some(attached) = self.slots.first(SLOT).await.map_err(unreachable)? else {
      return Ok(None);
    };
    let mut kept = self.kept.lock().unwrap_or_else(PoisonError::into_inner);

    if let Some((address, filler)) = kept.as_ref()
      && *address == attached.address
    {
      return Ok(Some(filler.clone()));
    }

    let base = Url::parse(&attached.address).map_err(malformed)?;
    let http = bmo_app_transport::apply(reqwest::Client::builder(), &attached.address)
      .build()
      .map_err(unreachable)?;
    let filler = Filler { base, http };

    *kept = Some((attached.address, filler.clone()));

    Ok(Some(filler))
  }

  // The answer of one route, none where nothing fills the slot or nothing stands at the path's key.
  async fn answer<T: DeserializeOwned>(
    &self,
    segments: &[&str],
    query: &[(&str, &str)],
  ) -> Result<Option<T>, PeerFault> {
    let Some(filler) = self.filler().await? else {
      return Ok(None);
    };
    let request = filler.request(Method::GET, segments, &self.key).query(query);
    let answer = request.send().await.map_err(unreachable)?;

    if answer.status() == StatusCode::NOT_FOUND {
      return Ok(None);
    }

    if !answer.status().is_success() {
      return Err(failed(answer).await);
    }

    answer.json().await.map(Some).map_err(malformed)
  }

  async fn listed(&self) -> Result<Vec<Node>, PeerFault> {
    let mut nodes: Vec<Node> = vec![];
    let mut after = String::new();

    loop {
      let query: &[(&str, &str)] = if after.is_empty() { &[] } else { &[("after", &after)] };
      let Some(page) = self.answer::<NodePage>(&["nodes"], query).await? else {
        return Ok(nodes);
      };
      let more = page.more;
      let last = page.items.last().map(|node| node.name.clone());

      nodes.extend(page.items);

      match last {
        Some(last) if more => after = last,
        _ => return Ok(nodes),
      }
    }
  }

  async fn target(&self, node: &str) -> Result<Option<Target>, PeerFault> {
    self.answer(&["nodes", node, "target"], &[]).await
  }
}

impl Machines for SlotMachines {
  fn service(&self) -> Asking<'_, Option<String>> {
    Box::pin(async move {
      let filling = self.slots.first(SLOT).await.map_err(unreachable)?;

      Ok(filling.map(|attached| attached.service))
    })
  }

  fn remove_node<'a>(&'a self, node: &'a str) -> Asking<'a, bool> {
    Box::pin(async move {
      let Some(filler) = self.filler().await? else {
        return Ok(false);
      };
      let request = filler.request(Method::DELETE, &["nodes", node], &self.key);
      let answer = request.send().await.map_err(unreachable)?;

      match answer.status() {
        status if status.is_success() => Ok(true),
        StatusCode::NOT_FOUND => Ok(false),
        _ => Err(failed(answer).await),
      }
    })
  }

  fn link_up<'a>(&'a self, node: &'a str) -> Asking<'a, bool> {
    Box::pin(
      async move { Ok(self.answer::<Node>(&["nodes", node], &[]).await?.is_some_and(|node| node.up)) },
    )
  }

  fn node_rows(&self) -> Asking<'_, Vec<NodeRow>> {
    Box::pin(async move { Ok(self.listed().await?.into_iter().map(row_of).collect()) })
  }

  fn ssh_login<'a>(&'a self, node: &'a str) -> Asking<'a, Option<Vec<String>>> {
    Box::pin(async move {
      let Some(target) = self.target(node).await? else {
        return Ok(None);
      };

      Ok((!target.ssh_args.is_empty()).then_some(target.ssh_args))
    })
  }

  fn node_reads(&self) -> Asking<'_, Vec<NodeRead>> {
    Box::pin(async move { Ok(self.listed().await?.into_iter().map(read_of).collect()) })
  }

  fn ssh_reach<'a>(&'a self, node: &'a str) -> Asking<'a, Option<SshReach>> {
    Box::pin(async move {
      let Some(target) = self.target(node).await? else {
        return Ok(None);
      };
      let (Some(host), Some(port), Some(user)) = (target.host, target.port, target.user) else {
        return Ok(None);
      };

      Ok(Some(SshReach {
        host,
        port,
        user,
        key_path: target.key_path,
        shell: target.shell,
      }))
    })
  }

  fn hub_reach<'a>(&'a self, node: &'a str) -> Asking<'a, Option<HubReach>> {
    Box::pin(async move {
      let Some(target) = self.target(node).await? else {
        return Ok(None);
      };
      let (Some(address), Some(token_file), Some(agent)) =
        (target.hub_address, target.hub_token_file, target.agent_name)
      else {
        return Ok(None);
      };

      Ok(Some(HubReach {
        address,
        token_file,
        agent,
        variables: target.hub_variables.and_then(NamedVariables::whole),
      }))
    })
  }

  fn machine_standing(&self) -> Asking<'_, Standing> {
    Box::pin(async move {
      let machine = self.answer::<Machine>(&["machines", THIS_MACHINE], &[]).await?;

      Ok(machine.and_then(|machine| machine.standing).unwrap_or_else(Standing::unread))
    })
  }

  fn pressures(&self) -> Asking<'_, Pressures> {
    Box::pin(async move {
      let Some(filler) = self.filler().await? else {
        let later = futures_util::stream::once(tokio::time::sleep(UNFILLED));

        return Ok(later.filter_map(|()| async { None }).boxed());
      };
      let request = filler
        .request(Method::GET, &["events"], &self.key)
        .query(&[("kinds", MACHINE_CHANGED), ("machineName", THIS_MACHINE)]);
      let answer = request.send().await.map_err(unreachable)?;

      if !answer.status().is_success() {
        return Err(failed(answer).await);
      }

      let told = SseStream::from_bytes_stream(answer.bytes_stream()).filter_map(|event| async move {
        // A comment line carries no data.
        let data = match event {
          Ok(event) => event.data?,
          Err(why) => return Some(Err(unreachable(why))),
        };
        let read = serde_json::from_str::<Event>(&data).and_then(|event| {
          (event.kind == MACHINE_CHANGED).then(|| serde_json::from_value(event.data)).transpose()
        });

        read.map_err(malformed).transpose()
      });

      Ok(told.boxed())
    })
  }
}

/// The service filling the slot as the machine's account service names it, under agency's key of this data root;
/// none where the machine names no account service.
pub fn of_machine(data_root: &Path) -> Arc<dyn Machines> {
  match Account::of_machine(data_root, "agency") {
    Ok(Some(account)) => match tool_call::account_service::identity_key(data_root) {
      Some(key) => Arc::new(SlotMachines::new(Slots::new(account), &key)),
      None => Arc::new(NoMachines),
    },
    Ok(None) => Arc::new(NoMachines),
    Err(why) => {
      eprintln!("agency: the account service is not read, so no {SLOT} is: {why}");

      Arc::new(NoMachines)
    }
  }
}
