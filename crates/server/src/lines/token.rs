//! A resident program's session token: issued by the tool
//! host for a record naming the line, the role of the agent it is issued for, the capabilities the line
//! declares with the bundles that role gives, the namespaces it may use and the entries it shows by name,
//! the checkout, the data root and archive, and the place each call reads its run
//! from; carried in the program's own environment and taken back once no written program carries it.
//!
//! The records, the reads of a namespace and the paragraph on finding and using tools go through the tool
//! host's published client (`bmo-pocket-client`), with the issuer token the host keeps under the data root.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::time::Duration;

use bmo_pocket_client::{Failure, Granted, Pocket, Runner, SessionRequest, Tool};
use policy::roles::ROLES;
use policy::run_lines::RUN_LINES;
use policy::supervisors::SUPERVISORS;
use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};
use tool_call::secret_space;

use super::fault;
use crate::Refusal;
use crate::control::supervisor_settings::Settings;
use crate::person_nodes::{Caller, acting_for};
use crate::places::Ground;

/// The variable a program carries its token in, which every configuration's bearer header reads.
pub const TOKEN_VARIABLE: &str = "BMO_MCP_TOKEN";

/// The variable a launcher may name the issuer token file in, where a deployment keeps it elsewhere.
pub const ISSUER_TOKEN_VARIABLE: &str = "BMO_MCP_HOST_ISSUER_TOKEN";

// How often a launch asks again while the host is restarting under a deployment: it waits for the host to
// answer however long that takes.
const RETRY_EVERY: Duration = Duration::from_millis(200);

/// The tool host's control socket: the one the environment names, or `bmo/mcp-host.sock` under the
/// user's runtime directory.
pub fn host_socket(ground: &Ground) -> PathBuf {
  host_socket_in(ground.vars())
}

/// The tool host's control socket as these variables name it.
pub fn host_socket_in(vars: &BTreeMap<String, String>) -> PathBuf {
  if let Some(named) = vars.get("BMO_MCP_HOST_SOCKET") {
    return PathBuf::from(named);
  }

  let runtime = vars.get("XDG_RUNTIME_DIR").map_or_else(
    // SAFETY: `getuid` reads the process's own user id and cannot fail.
    || PathBuf::from(format!("/run/user/{}", unsafe { libc::getuid() })),
    PathBuf::from,
  );

  runtime.join("bmo").join("mcp-host.sock")
}

/// The issuer token a launcher asks the host with: the one the environment names, else the host's own
/// under the data root, which it makes at its first start.
fn issuer_token(ground: &Ground) -> Option<String> {
  issuer_token_in(&ground.roots.data, ground.vars())
}

fn issuer_token_in(data_root: &Path, vars: &BTreeMap<String, String>) -> Option<String> {
  vars
    .get(ISSUER_TOKEN_VARIABLE)
    .filter(|token| !token.is_empty())
    .cloned()
    .or_else(|| std::fs::read_to_string(data_root.join("tool-host").join("issuer-token")).ok())
    .map(|token| token.trim().to_owned())
    .filter(|token| !token.is_empty())
}

// The client the host is asked with, where the issuer's token stands: under agency's key where the data root holds
// one, and under the issuer's token where the host refuses the key.
fn pocket(data_root: &Path, vars: &BTreeMap<String, String>, issuer: String) -> Pocket {
  match tool_call::account_service::identity_key(data_root) {
    Some(key) => Pocket::at(host_socket_in(vars), key).with_fallback(Some(issuer)),
    None => Pocket::at(host_socket_in(vars), issuer),
  }
}

/// The client the host is asked with as the issuer, none where the issuer token is not there.
pub(crate) fn issuer_pocket(ground: &Ground) -> Option<Pocket> {
  issuer_pocket_in(&ground.roots.data, ground.vars())
}

/// The same for a process that holds no ground, as a shell verb does.
pub(crate) fn issuer_pocket_in(data_root: &Path, vars: &BTreeMap<String, String>) -> Option<Pocket> {
  issuer_token_in(data_root, vars).map(|token| pocket(data_root, vars, token))
}

/// What the placed tools say the run line of this name takes, asked as the issuer.
pub async fn line_part(ground: &Ground, line: &str) -> Result<bmo_pocket_client::Line, String> {
  let socket = host_socket(ground);
  let Some(token) = issuer_token(ground) else {
    return Err(format!("mcp-host at {}: the issuer token is not there", socket.display()));
  };

  pocket(&ground.roots.data, ground.vars(), token)
    .line(line)
    .await
    .map_err(|why| format!("mcp-host at {}: {why}", socket.display()))
}

/// What a namespace's owner says of it beside its tools, as the tool host keeps it, or none where it says
/// nothing or the host does not answer.
pub async fn facts(ground: &Ground, namespace: &str) -> Option<Value> {
  let socket = host_socket(ground);
  let Some(token) = issuer_token(ground) else {
    eprintln!("mcp-host at {}: no {namespace} facts: the issuer token is not there", socket.display());
    return None;
  };

  match pocket(&ground.roots.data, ground.vars(), token).namespace(namespace).await {
    Ok(namespace) => Some(Value::Object(namespace.facts)),
    Err(Failure::Refused { status, .. }) => {
      eprintln!("mcp-host at {}: no {namespace} facts ({status})", socket.display());
      None
    }
    Err(why) => {
      eprintln!("mcp-host at {}: no {namespace} facts: {why}", socket.display());
      None
    }
  }
}

/// The namespaces the tool host saw a client of this session token reach since the token was issued, or none
/// where it saw none, which a host started since then answers as well, or does not answer.
pub async fn connected(ground: &Ground, token: &str) -> Option<Vec<String>> {
  let socket = host_socket(ground);
  let issuer = issuer_token(ground)?;

  match pocket(&ground.roots.data, ground.vars(), issuer).tool_session(token).await {
    Ok(session) => {
      let reached: Vec<String> = session.connected.into_iter().map(|reached| reached.namespace).collect();

      (!reached.is_empty()).then_some(reached)
    }
    Err(why) => {
      eprintln!("mcp-host at {}: the session's servers were not read: {why}", socket.display());
      None
    }
  }
}

/// The holder of the standing record a session token names and the capabilities the record holds, as the tool
/// host answers them to the issuer: none where the host keeps no such record, the issuer token is not there, or
/// the host does not answer.
pub async fn holder_of(ground: &Ground, token: &str) -> Option<(String, BTreeSet<String>)> {
  let issuer = issuer_token(ground)?;

  match pocket(&ground.roots.data, ground.vars(), issuer).tool_session(token).await {
    Ok(session) => Some((session.holder_name, session.capabilities)),
    Err(Failure::Refused { .. }) => None,
    Err(why) => {
      eprintln!("mcp-host at {}: a session token was not read: {why}", host_socket(ground).display());
      None
    }
  }
}

/// Whether a record issued for `holder` now would hold `capability` among the capabilities that operate the
/// platform: a supervisor, the holder by its own name, the administrator's grant reaches, its tool limit naming the
/// capability where it names any. A record keeps what was true when it was issued, so a route that lets such a
/// capability in reads this beside the record's own (docs/repositories.md, 「Removing a repository」).
pub async fn operates_now(ground: &Ground, holder: &str, capability: &str) -> Result<bool, Refusal> {
  // The holder itself is the supervisor: a session place's run under a role of its own holds no operating capability.
  if crate::supervisors::named(&ground.db, holder).await?.is_none() {
    return Ok(false);
  }

  let caller = Caller {
    agent: holder,
    role: None,
    checkout: None,
  };

  let lines = super::plugged::current(ground).await;

  if !acting_for(&ground.db, &ground.roots.data, caller, Some(&crate::relations::of(ground)))
    .await?
    .capabilities(&lines)
    .iter()
    .any(|held| held == capability)
  {
    return Ok(false);
  }

  let limits = crate::supervisor_limits::Limits::of(ground, holder).await?;

  Ok(!limits.narrowed(vec![capability.to_owned()]).is_empty())
}

/// What a record issued for an agent on a line reaches: the role it holds, its capabilities, the one road the
/// supervisor's own row names where it is a supervisor's record, and the namespaces and the entries shown by name.
struct Reach {
  role: Option<String>,
  capabilities: Vec<String>,
  standing: Option<crate::order::Entry>,
  namespaces: Vec<String>,
  shown: Vec<String>,
  /// Whether the record is a supervisor of one room's, whose entries are named one by one.
  bound: bool,
}

/// What a record issued for `agent` on `line` reaches (docs/agent-roles.md, 「Where the role is read」): the line's
/// capabilities, then the bundles the run's role gives — or the supervisor bundles for a supervisor, with the
/// capabilities that operate the platform where it is the administrator's (docs/person-nodes.md, 「Who reaches a
/// node」) — each once and narrowed by a supervisor's settings, and the line's namespaces and shown entries, with
/// the tool host's entries carrying its servers' work — those standing in where a supervisor's program stands on a
/// node (docs/person-nodes.md, 「A supervisor's tools on a node」) and those it carries beside its servers at home —
/// and the namespaces the capabilities that operate the platform stand under where it holds them.
async fn capabilities(
  ground: &Ground,
  line: &str,
  agent: &str,
  checkout: &str,
  run_role: Option<&str>,
) -> Result<Reach, Refusal> {
  // The role a run names holds its own bundles; a thrown-away session's place holds its session's role; a
  // supervisor holds the supervisor bundles; a checkout's run and a branch place hold the job role's
  // (docs/agent-roles.md, 「Where the role is read」).
  let named = match crate::apart_places::session_agent(&ground.roots.data, agent) {
    Some(of_session) => of_session,
    None => agent.to_owned(),
  };
  let held = match run_role {
    Some(role) => crate::agent_roles::holds(&ground.db, role).await?,
    None => false,
  };
  let row = crate::supervisors::named(&ground.db, &named).await?;
  // Read whatever role the run holds: a supervisor of one room reaches no more under a role than without one.
  let bound = row.as_ref().is_some_and(|row| row.bound_room.is_some());
  let standing = match held {
    true => None,
    false => row,
  };
  let supervisor = standing.is_some();
  let role = if held {
    run_role.map(str::to_owned)
  } else if supervisor {
    None
  } else if crate::agent_roles::holds(&ground.db, &named).await? {
    Some(named.clone())
  } else if crate::places::branch::place_of(&ground.roots.data, checkout).is_some()
    || crate::queue::workers::repository_of(&ground.db, &named).await?.is_some()
  {
    Some(ROLES.job.clone())
  } else {
    None
  };
  let bundles = match role.as_deref() {
    Some(role) => crate::role_agents::bundles_at(&ground.db, role, Some(checkout)).await?,
    None if supervisor => ROLES.supervisor.clone(),
    None => vec![],
  };
  let lines = super::plugged::current(ground).await;
  let line_capabilities = lines.capabilities(line);
  // The capabilities that operate the platform, and the namespaces their entries stand under, on a line that hands
  // its runs tools, where the supervisor is the administrator's.
  let (operating, operating_namespaces) = match supervisor && !line_capabilities.is_empty() {
    true => {
      let caller = Caller {
        agent: &named,
        role: None,
        checkout: None,
      };
      let relations = crate::relations::of(ground);
      let acting = acting_for(&ground.db, &ground.roots.data, caller, Some(&relations)).await?;

      (acting.capabilities(&lines), acting.namespaces())
    }
    false => (vec![], vec![]),
  };
  let mut held: Vec<String> = Vec::new();

  for capability in line_capabilities.iter().chain(&bundles).chain(&operating) {
    if !held.contains(capability) {
      held.push(capability.clone());
    }
  }

  let mut namespaces = lines.namespaces(line);
  let mut shown = lines.shown(line);

  // A supervisor's settings close what its brain switch and its tool limit close (docs/supervisors.md, 「Its
  // settings」), and its record holds the capabilities of the tool host's entries carrying its servers' work: those
  // standing in for the servers its configuration leaves out where the program stands on a node, and those standing
  // beside the servers it keeps where the tool host carries work they do not.
  if supervisor {
    let limits = crate::supervisor_limits::Limits::of(ground, &named).await?;

    held = limits.narrowed(held);

    for hosted in limits.carried(line) {
      for capability in &hosted.capabilities {
        if !held.contains(capability) {
          held.push(capability.clone());
        }
      }
    }

    namespaces = limits.namespaces(line);
    shown = limits.shown(line);
  }

  for namespace in operating_namespaces {
    if !namespaces.contains(&namespace) {
      namespaces.push(namespace);
    }
  }

  Ok(Reach {
    role,
    capabilities: held,
    standing: standing.and_then(|one| one.road()),
    namespaces,
    shown,
    bound,
  })
}

/// The capabilities and namespaces a record of `supervisor`'s chat line holds.
pub(crate) async fn supervisor_reach(
  ground: &Ground,
  supervisor: &str,
) -> Result<(Vec<String>, Vec<String>), Refusal> {
  let reach = capabilities(ground, crate::attachments::SUPERVISOR_LINE, supervisor, "", None).await?;

  Ok((reach.capabilities, reach.namespaces))
}

/// What the tool host serves: every entry, and by full name those whose facts list them under `beyond_room`, as
/// reaching past a room.
pub(crate) struct Served {
  pub tools: Vec<Tool>,
  pub beyond_room: BTreeSet<String>,
}

/// Every entry the tool host serves, or why they were not read.
pub(crate) async fn every_tool(ground: &Ground) -> Result<Served, String> {
  let token = issuer_token(ground).ok_or("the tool host's issuer token is not there")?;
  let host = pocket(&ground.roots.data, ground.vars(), token);
  let said = |why: Failure| format!("the tool host's entries were not read: {why}");
  let mut served = Served {
    tools: Vec::new(),
    beyond_room: BTreeSet::new(),
  };

  for namespace in host.every_namespace(None).await.map_err(said)? {
    let listed = namespace.facts.get("beyond_room").and_then(Value::as_array).into_iter().flatten();

    served.beyond_room.extend(
      listed
        .filter_map(|item| item["name"].as_str())
        .map(|name| format!("{}/{name}", namespace.name)),
    );
    served.tools.extend(host.every_tool(&namespace.name, None).await.map_err(said)?);
  }

  Ok(served)
}

// The entries a record of a supervisor of one room reaches, by full name: every entry the tool host serves but
// those no such supervisor reaches, by the policy's list or by their own facts, and those of the MCP servers
// attached to it, which the issuer's listing does not hold. None is issued where either cannot be read.
async fn room_entries(ground: &Ground, supervisor: &str) -> Result<BTreeSet<String>, Refusal> {
  let unread = |why: String| fault(format!("No record was issued for {supervisor}: {why}"));
  let served = every_tool(ground).await.map_err(unread)?;
  let reached = |entry: &str| !SUPERVISORS.bound.withholds(entry) && !served.beyond_room.contains(entry);
  let mut entries: BTreeSet<String> = served
    .tools
    .iter()
    .map(|tool| format!("{}/{}", tool.namespace, tool.name))
    .filter(|entry| reached(entry))
    .collect();
  let holder = crate::attachments::Holder::supervisor(supervisor);
  let attached = crate::attachments::attached_to(&ground.db, &holder)
    .await
    .map_err(|why| unread(why.to_string()))?;

  for (account, kind, server) in attached {
    if kind != crate::attachments::MCP {
      continue;
    }

    let tools = crate::personal_apps::listed_tools(ground, &account)
      .await
      .map_err(|why| unread(crate::control::Refused::from(why).error))?;

    entries.extend(
      tools
        .iter()
        .filter(|tool| tool["name"] == server.as_str())
        .flat_map(|tool| tool["entries"].as_array().into_iter().flatten())
        .filter_map(|entry| entry["name"].as_str())
        .filter(|entry| reached(entry))
        .map(str::to_owned),
    );
  }

  Ok(entries)
}

// The record's `reads` label: the media the model the run goes out on reads natively, written under the
// road its caller names, or under the one its standing supervisor's row names where it names none, and left
// off the record entirely where the run reads nothing (docs/provider-order.md, 「The media a model reads」).
async fn reads_label(
  ground: &Ground,
  road: Option<(&str, &str)>,
  standing: Option<crate::order::Entry>,
  labels: &mut Map<String, Value>,
) {
  let (provider, model) = match road {
    Some((provider, model)) => (provider.to_owned(), model.to_owned()),
    None => match standing {
      Some(entry) => (entry.provider, entry.model),
      None => return,
    },
  };
  let media = crate::road::reads(ground, &provider, &model).await;

  if !media.is_empty() {
    labels.insert("reads".to_owned(), json!(media.iter().map(|media| media.word()).collect::<Vec<_>>()));
  }
}

// A record for a run held by `holder`, with the namespaces, capabilities and shown entries it reaches, the grants
// its caller holds, the data root every call reads, and the labels agency's tools read.
fn record(
  holder: &str,
  reach: Reach,
  grants: Vec<String>,
  variables: BTreeMap<String, String>,
  labels: Map<String, Value>,
  ttl_ms: Option<u64>,
) -> SessionRequest {
  SessionRequest {
    holder_name: holder.to_owned(),
    namespaces: reach.namespaces.into_iter().collect(),
    capabilities: reach.capabilities.into_iter().collect(),
    grants: grants.into_iter().map(|resource| Granted { resource }).collect(),
    shown: reach.shown.into_iter().collect(),
    // A run reaches every entry its lines' namespaces and capabilities give it; a supervisor of one room's is
    // narrowed by the caller (「room_entries」).
    entries: None,
    slots: Default::default(),
    variables,
    variables_file: None,
    // Named by the issue that resolves the apps the record's person reaches, where it acts for one.
    withheld_apps_file: None,
    // Named by the issue that judges the account its caller acts for (「owned」).
    owner_account: None,
    runner: None,
    secret_space: None,
    labels,
    ttl_ms,
  }
}

/// The variable a record turns the platform's base off by for its brain tools' readings (the brain's
/// `docs/boundary-api.md`, 「Its tool」).
pub const BRAIN_BASE: &str = "BMO_BRAIN_BASE";

/// The delegation chain's kind saying whether the platform's base is read for a person, which the brain's
/// deployment declares (the brain's `docs/design.md`, 「The layers a reading takes」).
const BASE_LAYER: &str = "brain.global";

// The record's variables told to turn the base off where it acts for a person whose chain says the base is not read
// for them (docs/tools.md, 「A tool's folder」); nothing where it reads, where the kind is not declared or
// where the account service cannot be asked.
async fn base_off(ground: &Ground, person: Option<&str>, variables: &mut BTreeMap<String, String>) {
  let Some(person) = person.and_then(|person| person.parse::<i64>().ok()) else {
    return;
  };

  match crate::chain::resolve(
    &crate::apps::service(ground),
    BASE_LAYER,
    crate::chain::Subject::Person(person),
  )
  .await
  {
    Ok(answer) if !crate::chain::flag(answer.as_ref(), true) => {
      variables.insert(BRAIN_BASE.to_owned(), "off".to_owned());
    }
    Ok(_) => {}
    Err(why) => {
      eprintln!("agency: whether account {person} reads the platform's base was not resolved: {why}")
    }
  }
}

/// The variable a record turns the step recall off by for its brain tools (docs/supervisors.md, 「Its settings」).
pub const BRAIN_LOOP_RECALL: &str = "BMO_BRAIN_LOOP_RECALL";

// The record's variables told to turn the step recall off where the supervisor whose brain its tools read, the
// one `BRAIN_AGENT` names or else the send's agent, has the switch off.
async fn loop_recall_off(
  ground: &Ground,
  agent: &str,
  variables: &mut BTreeMap<String, String>,
) -> Result<(), Refusal> {
  let supervisor = variables
    .get(BRAIN_AGENT)
    .or_else(|| variables.get("BMO_RUN_AGENT"))
    .map_or(agent, String::as_str);
  let settings = Settings::of(&ground.db, supervisor).await.map_err(|refused| {
    Refusal::failed(format!("{supervisor}'s settings could not be read: {}", refused.error))
  })?;

  if !settings.loop_recall_on {
    variables.insert(BRAIN_LOOP_RECALL.to_owned(), "off".to_owned());
  }

  Ok(())
}

// The record named the file its withheld apps stand in, written first, where it acts for an account: a person's
// by the chain, and a supervisor's serving the platform with the MCP servers its holder is not attached to alone
// (docs/tools.md, 「The apps a person reaches」).
async fn withhold(
  ground: &Ground,
  request: &mut SessionRequest,
  apps: Option<crate::apps::AppsOf>,
  issued: &crate::apps::Issued,
  file: impl FnOnce() -> PathBuf,
) {
  let Some(apps) = apps else { return };
  let file = file();

  match &apps {
    crate::apps::AppsOf::Person(person) => crate::apps::write_for(ground, &file, person, issued).await,
    crate::apps::AppsOf::Platform(account) => {
      crate::apps::write_for_platform(ground, &file, account, issued).await
    }
  }
  request.withheld_apps_file = Some(file);
}

// Whom a record is issued for: the holder its run is let in on or stands for, and its line.
async fn issued_for(
  ground: &Ground,
  line: &str,
  agent: &str,
  role: Option<&str>,
  folder: &str,
  place: Option<String>,
) -> crate::apps::Issued {
  let holder = crate::attachments::holder_of_run(ground, agent, role, Some(folder))
    .await
    .unwrap_or_else(|why| {
      eprintln!("agency: the holder of {agent}'s record was not read: {}", why.detail);
      None
    });

  crate::apps::Issued {
    holder,
    line: Some(line.to_owned()),
    place,
  }
}

// The record named the account its caller acts for, the runner that account's personal tools run on and the folder
// their secrets are read from (docs/tools.md, 「The owner and the runner a record names」): the account a person's
// caller acts for, the administrator's among them; none for the deployment's own callers. A person's tools run on
// their PC, through its link's runner socket, where the PC's link spec names the account as the one it runs
// personal tools for; the administrator's on this machine, under this deployment's node link, until such a link
// stands; and any other account on a shared PC or with no PC is named no runner. The secret space is the
// one 「Whose secret space」 answers, named under the `secrets` label as well; a record of the deployment's own names
// none, and agency reads no platform space for it.
async fn owned(ground: &Ground, request: &mut SessionRequest, caller: Caller<'_>) -> Result<(), Refusal> {
  let acting = acting_for(&ground.db, &ground.roots.data, caller, None).await?;
  let account = acting.account;

  unit_labels(ground, &mut request.labels, acting.unit).await;
  // The space is agency's to name: a label the request came with never stands in for it.
  request.labels.remove(secret_space::LABEL);

  // A caller no account and no unit owns is named no space: agency reads none of the platform's for it.
  let space = match (acting.unit, &account) {
    (Some(unit), _) => crate::secret_spaces::of_unit(unit),
    (None, Some(account)) => {
      crate::secret_spaces::named(&crate::secret_spaces::of_person(ground, account).await)
        .ok_or_else(|| Refusal::failed("the person has no secret space"))?
    }
    (None, None) => return Ok(()),
  };

  request.labels.insert(secret_space::LABEL.to_owned(), json!(space.to_string()));
  request.secret_space = Some(space.folder(&ground.roots.data));

  if let Some(account) = &account {
    request.runner = runner_of(ground, account).await?;
    request.owner_account = Some(account.clone());
  }

  Ok(())
}

// The labels naming the organisation unit a caller's agent row stands filed under and the company it stands in
// (docs/tools.md, 「A tool's folder」), which the secret request answers a unit's place by; none where the row is
// filed under no unit, whatever a caller's own labels said. The company is the account service's answer, left out
// where it cannot be read.
async fn unit_labels(ground: &Ground, labels: &mut Map<String, Value>, unit: Option<i64>) {
  labels.remove("unit");
  labels.remove("company");

  let Some(unit) = unit else { return };

  labels.insert("unit".to_owned(), json!(unit));

  let service = crate::apps::service(ground);

  if let Ok(read) = crate::chain::read(&service, &format!("/units/{unit}"), None).await
    && let Some(company) = read.body["company"]["id"].as_i64()
  {
    labels.insert("company".to_owned(), json!(company));
  }
}

/// The runner an account's personal tools run on (docs/person-nodes.md, 「Personal tools on a PC」): the runner
/// socket of its PC's link, where its spec names the account as the one it runs personal tools for, for every
/// account alike. Until their PC link names them so, the tools of an account the relations answer `admin` on the
/// platform keep running on this machine, as a command of this deployment's node link over the data root's own
/// folder of them; any other account with no such link is named none.
pub async fn runner_of(ground: &Ground, account: &str) -> Result<Option<Runner>, Refusal> {
  let roots = &ground.roots;
  let socket = match crate::person_nodes::pc_of(&ground.db, account).await? {
    Some(node) => node_link::spec::Spec::read(&roots.spec_path(&node)).ok().and_then(|spec| {
      match (spec.runner, spec.runner_owner) {
        (Some(socket), Some(owner)) if owner == account => Some(Runner::Socket(socket)),
        _ => None,
      }
    }),
    None => None,
  };

  let administrator = match account.parse::<i64>() {
    Ok(user) => crate::relations::is_admin(ground, user).await.unwrap_or_else(|why| {
      eprintln!("whether account {account} stands as a platform administrator went unanswered: {why}");
      false
    }),
    Err(_) => false,
  };

  if socket.is_some() || !administrator {
    return Ok(socket);
  }

  let words = [
    roots.deploy.join("bin").join("node-link").to_string_lossy().into_owned(),
    "runner".to_owned(),
    "--root".to_owned(),
    roots.data.join(node_link::runner::PERSONAL_TOOLS).to_string_lossy().into_owned(),
    "--owner".to_owned(),
    account.to_owned(),
    "--kit".to_owned(),
    roots.deploy.join(node_link::runner::SCREEN_KIT).to_string_lossy().into_owned(),
  ];

  Ok(Some(Runner::Command(words.to_vec())))
}

/// How long a screen session stands (docs/api.md, 「personal-apps」).
pub const SCREEN_SESSION_MS: u64 = 10 * 60 * 1000;

/// The holder a screen session is held under, which names its account.
pub const SCREEN_HOLDER: &str = "personal-screens";

/// A short-lived session a console reads and calls `account`'s personal screens under (docs/person-nodes.md,
/// 「Personal screens」): the namespace `my` alone, no capability and no grant, the account and the runner its
/// records name, and the file of the apps the person does not reach; its token and when it lapses, or none where
/// the account has no runner.
pub async fn issue_screen_session(
  ground: &Ground,
  account: &str,
) -> Result<Option<(String, u64)>, Refusal> {
  let Some(runner) = runner_of(ground, account).await? else {
    return Ok(None);
  };
  let now = u64::try_from(crate::now_ms()).unwrap_or_default();
  let lapses = now + SCREEN_SESSION_MS;
  let mut labels = Map::new();

  labels.insert("account".to_owned(), json!(account));

  let mut request = SessionRequest {
    holder_name: format!("{SCREEN_HOLDER}:{account}"),
    namespaces: ["my".to_owned()].into(),
    capabilities: Default::default(),
    grants: Default::default(),
    shown: Default::default(),
    entries: None,
    slots: Default::default(),
    variables: BTreeMap::new(),
    variables_file: None,
    withheld_apps_file: None,
    owner_account: Some(account.to_owned()),
    runner: Some(runner),
    secret_space: Some(
      crate::secret_spaces::named(&crate::secret_spaces::of_person(ground, account).await)
        .ok_or_else(|| Refusal::failed("the person has no secret space"))?
        .folder(&ground.roots.data),
    ),
    labels,
    ttl_ms: Some(SCREEN_SESSION_MS),
  };

  withhold(
    ground,
    &mut request,
    Some(crate::apps::AppsOf::Person(account.to_owned())),
    &Default::default(),
    || crate::apps::run_file(&ground.roots.data, lapses, now),
  )
  .await;

  issue_record(ground, &request).await.map(|token| Some((token, lapses)))
}

/// A token for a resident program of `line` standing in `place` for `agent` and working in `checkout`, or
/// none where the line needs none: one whose record holds no capability. A host that does not answer
/// within its wait, or one that refuses the record, refuses the program. `road` names the provider and model
/// its runs go out on where its caller holds one; none takes the supervisor's own row's road, and none takes
/// no `reads` label at all.
pub async fn issue(
  ground: &Ground,
  line: &str,
  agent: &str,
  place: &Path,
  checkout: &Path,
  road: Option<(&str, &str)>,
) -> Result<Option<String>, Refusal> {
  let mut reach = capabilities(ground, line, agent, &checkout.to_string_lossy(), None).await?;

  if reach.capabilities.is_empty() {
    return Ok(None);
  }

  if crate::supervisor_run::own_rooms::live_place_room(
    crate::apps::place_name(place).as_deref().unwrap_or_default(),
  )
  .is_some()
  {
    reach.shown.extend(RUN_LINES.live_shown(line).iter().cloned());
  }

  let role = reach.role.clone();
  let standing = reach.standing.take();
  let bound = reach.bound;

  let data_root = ground.roots.data.to_string_lossy().into_owned();
  let mut variables = BTreeMap::from([("BMO_DATA_DIR".to_owned(), data_root)]);

  variables.extend(line_variables(ground, line));

  // A thrown-away session's place stands no agent row, so its calls name the supervisor its line's brain
  // tools write for, the one agency's research setting names for the agent's account, as every run of the
  // line does (docs/agent-roles.md, 「The voyager and the seeker roles」).
  let account = agent_account(ground, agent).await;

  if crate::apart_places::session_agent(&ground.roots.data, agent).is_some()
    && RUN_LINES.writes_agent_brain(line)
    && let Some(supervisor) = research_supervisor(ground, account).await?
  {
    variables.insert("BMO_RUN_AGENT".to_owned(), supervisor);
  }

  if let Some(supervisor) = brain_supervisor(ground, line, account, None).await? {
    variables.insert(BRAIN_AGENT.to_owned(), supervisor);
  }

  let mut labels = Map::new();

  labels.insert("line".to_owned(), json!(line));
  labels.insert("checkout".to_owned(), json!(checkout));
  labels.insert("archive".to_owned(), json!(crate::archive_place(&ground.roots.data)));
  labels.insert("place".to_owned(), json!(place));

  let folder = checkout.to_string_lossy();
  let caller = Caller {
    agent,
    role: role.as_deref(),
    checkout: Some(&folder),
  };
  let grants = granted(ground, caller).await?;
  let apps = crate::apps::apps_of(ground, caller).await?;

  if let Some(role) = &role {
    labels.insert("role".to_owned(), json!(role));
  }

  reads_label(ground, road, standing, &mut labels).await;
  base_off(ground, apps.as_ref().and_then(crate::apps::AppsOf::person), &mut variables).await;
  loop_recall_off(ground, agent, &mut variables).await?;

  let mut request = record(agent, reach, grants, variables, labels, None);
  let issued =
    issued_for(ground, line, agent, role.as_deref(), &folder, crate::apps::place_name(place)).await;

  request.variables_file = Some(crate::verbs::session_key::variables_file(place));

  if bound {
    request.entries = Some(room_entries(ground, agent).await?);
  }

  owned(ground, &mut request, caller).await?;
  withhold(ground, &mut request, apps, &issued, || crate::apps::place_file(place)).await;
  issue_record(ground, &request).await.map(Some)
}

// The administrator's grants a record for `caller` holds: the policy's where it is a supervisor of an account the
// relations answer `admin` on the platform, none for any other (docs/person-nodes.md, 「Who reaches a node」).
async fn granted(ground: &Ground, caller: Caller<'_>) -> Result<Vec<String>, Refusal> {
  Ok(
    acting_for(&ground.db, &ground.roots.data, caller, Some(&crate::relations::of(ground)))
      .await?
      .grants(),
  )
}

/// The deployment's variables the line hands every record of its runs, each the deployment sets.
pub fn line_variables(ground: &Ground, line: &str) -> Vec<(String, String)> {
  RUN_LINES
    .variables(line)
    .iter()
    .filter_map(|name| {
      let value = ground.vars().get(name).map(|value| value.trim()).filter(|value| !value.is_empty())?;

      Some((name.clone(), value.to_owned()))
    })
    .collect()
}

// The variables of a run's own, which its calls read their send from.
fn run_variable(name: &str) -> bool {
  ["BMO_RUN_NAME", "BMO_TASK_LOCKED", "BMO_WORK_ORDER_STEP"].contains(&name) || name.starts_with("BMO_RUN_")
}

/// The variable a run carries the labels its thrown-away session's caller named in, a JSON object's text,
/// which its record carries under each key (docs/api.md, 「sessions」).
pub const RECORD_LABELS: &str = "BMO_RECORD_LABELS";

/// The variable a run carries the capabilities its thrown-away session's caller lets its record keep in, a
/// JSON list's text.
pub const RECORD_TOOLS: &str = "BMO_RECORD_TOOLS";

/// The variable a role's run carries the role it holds in, whose bundles its record is given whatever the
/// name the run is carried under (docs/agent-roles.md, 「Where the role is read」). It is a send's variable, so
/// every road hands it to the program its run stands.
pub const RUN_ROLE: &str = "BMO_RUN_ROLE";

/// The variables a role's session's send carries of its role and of the record its caller named: its labels
/// and the capabilities it keeps, each where the start named it.
pub fn record_variables(apart: &agent_session::Apart) -> Vec<(String, String)> {
  let mut variables = Vec::new();

  if let Some(role) = apart.role.as_deref().filter(|role| !role.is_empty()) {
    variables.push((RUN_ROLE.to_owned(), role.to_owned()));
  }

  if let Some(labels) = &apart.labels {
    variables.push((RECORD_LABELS.to_owned(), labels.clone()));
  }

  if let Some(allowed) = &apart.tools_allowed {
    variables.push((RECORD_TOOLS.to_owned(), json!(allowed).to_string()));
  }

  variables
}

/// The variables a run names the record its caller asked for in, beside its role: its labels and the
/// capabilities it keeps. Every road hands them to the program its run stands.
pub const RECORD_VARIABLES: [&str; 2] = [RECORD_LABELS, RECORD_TOOLS];

/// Whether a run's variables name a record of its own: its role, or labels or the capabilities its caller lets
/// it keep.
pub fn names_record(env: &BTreeMap<String, String>) -> bool {
  [RUN_ROLE]
    .iter()
    .chain(RECORD_VARIABLES.iter())
    .any(|name| env.get(*name).is_some_and(|value| !value.is_empty()))
}

// The labels a run's caller named, an object's keys and values; none where it named none or they do not read
// as an object.
fn named_labels(env: &BTreeMap<String, String>) -> Map<String, Value> {
  env
    .get(RECORD_LABELS)
    .and_then(|text| serde_json::from_str::<Value>(text).ok())
    .and_then(|value| match value {
      Value::Object(labels) => Some(labels),
      _ => None,
    })
    .unwrap_or_default()
}

// The capabilities a run's caller lets its record keep; none where it named no list, which keeps them all.
fn named_tools(env: &BTreeMap<String, String>) -> Option<Vec<String>> {
  env.get(RECORD_TOOLS).and_then(|text| serde_json::from_str::<Vec<String>>(text).ok())
}

/// A token for one run of `line` carried in `agent`'s host, working in `cwd` on `env`, standing until
/// `deadline` at most; none where the line needs none. Its record carries its line's capabilities with its
/// agent's role's bundles, narrowed to those the run's caller lets it keep, and the labels that caller
/// named. The agent is the send's where the run names one, and the one it is carried for otherwise. `road`
/// names the provider and model the run goes out on, for its record's `reads` label; none leaves that to the
/// standing supervisor's row and then to nothing.
pub async fn issue_for_run(
  ground: &Ground,
  line: &str,
  agent: &str,
  cwd: &str,
  env: &BTreeMap<String, String>,
  road: Option<(&str, &str)>,
  deadline: u64,
) -> Result<Option<String>, Refusal> {
  let given = |name: &str| env.get(name).filter(|value| !value.is_empty()).cloned();
  // The account the carrier's row stands on, read before the send's agent takes its name (docs/api.md,
  // 「settings」).
  let account = agent_account(ground, agent).await;
  let agent = given("BMO_RUN_AGENT").map_or_else(|| agent.to_owned(), |named| named.trim().to_owned());
  let run_role = given(RUN_ROLE);
  let mut reach = capabilities(ground, line, &agent, cwd, run_role.as_deref()).await?;

  if let Some(allowed) = named_tools(env) {
    reach.capabilities.retain(|capability| allowed.contains(capability));
  }

  if reach.capabilities.is_empty() {
    return Ok(None);
  }

  let role = reach.role.clone();
  let standing = reach.standing.take();
  let bound = reach.bound;

  let data_root = given("BMO_DATA_DIR").unwrap_or_else(|| ground.roots.data.to_string_lossy().into_owned());
  let mut variables: BTreeMap<String, String> = env
    .iter()
    .filter(|(name, _)| run_variable(name))
    .map(|(name, value)| (name.clone(), value.clone()))
    .collect();

  variables.insert("BMO_DATA_DIR".to_owned(), data_root);
  variables.extend(line_variables(ground, line));

  // A runner line's brain tools write the brain of the supervisor agency's research setting names for the
  // account the run stands on. The record names that supervisor as the send its tools run for, while the run
  // itself stays the runner's (docs/agent-roles.md, 「The voyager and the seeker roles」).
  if RUN_LINES.writes_agent_brain(line)
    && let Some(supervisor) = research_supervisor(ground, account).await?
  {
    variables.insert("BMO_RUN_AGENT".to_owned(), supervisor);
  }

  if let Some(supervisor) =
    brain_supervisor(ground, line, account, given("BMO_RUN_NAME").as_deref()).await?
  {
    variables.insert(BRAIN_AGENT.to_owned(), supervisor);
  }

  let caller = Caller {
    agent: &agent,
    role: role.as_deref(),
    checkout: Some(cwd),
  };
  let grants = granted(ground, caller).await?;
  let apps = crate::apps::apps_of(ground, caller).await?;
  let mut labels = Map::new();
  labels.insert("line".to_owned(), json!(line));
  labels.insert("checkout".to_owned(), json!(cwd));
  labels.insert("archive".to_owned(), json!(crate::archive_place(&ground.roots.data)));

  if let Some(role) = &role {
    labels.insert("role".to_owned(), json!(role));
  }

  if let Some(place) = given("BMO_AGENT_PLACE") {
    labels.insert("place".to_owned(), json!(place));
  }

  for (key, value) in named_labels(env) {
    labels.entry(key).or_insert(value);
  }

  reads_label(ground, road, standing, &mut labels).await;
  base_off(ground, apps.as_ref().and_then(crate::apps::AppsOf::person), &mut variables).await;
  loop_recall_off(ground, &agent, &mut variables).await?;

  let now = u64::try_from(crate::now_ms()).unwrap_or_default();
  let place = given("BMO_AGENT_PLACE");
  let mut request = record(&agent, reach, grants, variables, labels, Some(deadline.saturating_sub(now)));

  let in_place = place.as_deref().and_then(|place| crate::apps::place_name(Path::new(place)));
  let issued = issued_for(ground, line, &agent, role.as_deref(), cwd, in_place).await;

  if bound {
    request.entries = Some(room_entries(ground, &agent).await?);
  }

  owned(ground, &mut request, caller).await?;

  withhold(ground, &mut request, apps, &issued, || match place {
    Some(place) => crate::apps::place_file(Path::new(&place)),
    None => crate::apps::run_file(&ground.roots.data, deadline, now),
  })
  .await;
  issue_record(ground, &request).await.map(Some)
}

/// The token a standing program is handed, issued as it is written into its place: where the run it stands
/// for names a record of its own — its role, labels or the capabilities its caller lets it keep — one issued
/// for that run, and otherwise the place's resident record. The run's variables of `run_env` are laid over
/// the program's own environment first, since a program's environment holds no send's variables and the role
/// a run holds stands among them: a record issued from the program's environment alone would hold none of
/// its role's bundles. `road` names the provider and model the program's sends go out on, for the record's
/// `reads` label.
#[allow(clippy::too_many_arguments)]
pub async fn issue_for_program(
  ground: &Ground,
  line: &str,
  agent: &str,
  place: &Path,
  checkout: &Path,
  program_env: &BTreeMap<String, String>,
  run_env: &BTreeMap<String, String>,
  road: Option<(&str, &str)>,
  deadline: u64,
) -> Result<Option<String>, Refusal> {
  let mut env = program_env.clone();

  env.extend(
    run_env
      .iter()
      .filter(|(name, _)| run_variable(name) || RECORD_VARIABLES.contains(&name.as_str()))
      .map(|(name, value)| (name.clone(), value.clone())),
  );

  if names_record(&env) {
    issue_for_run(ground, line, line, &checkout.to_string_lossy(), &env, road, deadline).await
  } else {
    issue(ground, line, agent, place, checkout, road).await
  }
}

// A token asked of the host for a record.
async fn issue_record(ground: &Ground, request: &SessionRequest) -> Result<String, Refusal> {
  let socket = host_socket(ground);

  loop {
    match issuer_token(ground) {
      None => {}
      Some(token) => match pocket(&ground.roots.data, ground.vars(), token).issue(request).await {
        Ok(session) => return Ok(session.token),
        Err(Failure::Refused { status, error }) => {
          return Err(host_down(&socket, format!("{status} {} ({})", error.error, error.code.as_str())));
        }
        Err(Failure::Unreadable { status, why }) => {
          return Err(host_down(&socket, format!("{status} {why}")));
        }
        Err(Failure::Unreachable(_)) => {}
      },
    }

    tokio::time::sleep(RETRY_EVERY).await;
  }
}

fn host_down(socket: &Path, why: impl Into<String>) -> Refusal {
  fault(format!(
    "The tool host did not answer at {}, so nothing ran: {}",
    socket.display(),
    why.into()
  ))
}

/// A token taken back; a host that does not answer has lost it already.
pub async fn revoke(ground: &Ground, token: &str) {
  let Some(issuer) = issuer_token(ground) else {
    return;
  };

  let _ = pocket(&ground.roots.data, ground.vars(), issuer).revoke(token).await;
}

/// The token a replaced or taken-down resident program carried, given up (docs/sessions.md, 「A restart hands the
/// session over」): taken back at once where no asynchronous call asked under its record still runs, else left
/// standing and looked at again every `look` until none does, then taken back. Such a call wakes its agent by name
/// and room, whichever session stands then, so a deployment or a wait the session going away started
/// runs on and wakes the next one. The waiting goes on beside the caller, which never waits for it.
pub async fn let_go(ground: &Ground, token: &str, look: Duration) {
  let Some(issuer) = issuer_token(ground) else {
    return;
  };
  let host = pocket(&ground.roots.data, ground.vars(), issuer);

  if calls_running(&host, token).await == 0 {
    let _ = host.revoke(token).await;
    return;
  }

  let token = token.to_owned();

  tokio::spawn(async move {
    loop {
      tokio::time::sleep(look).await;

      if calls_running(&host, &token).await == 0 {
        let _ = host.revoke(&token).await;
        return;
      }
    }
  });
}

/// How many asynchronous calls asked under the record `token` names the tool host keeps running; none where the
/// host does not answer the read, which leaves nothing to wait for.
async fn calls_running(host: &Pocket, token: &str) -> usize {
  let record = hex::encode(Sha256::digest(token.as_bytes()));
  let read = host.ask(reqwest::Method::GET, "/uses?state=running", None).await;
  let page = read.ok().filter(|reply| reply.status.is_success()).and_then(|reply| reply.json());
  let calls = page.as_ref().and_then(|page| page["items"].as_array());

  calls.map_or(0, |calls| calls.iter().filter(|call| call["session"] == record.as_str()).count())
}

/// The checkout a program's tool session record names: its own, or for a program on a work node the shadow
/// its link keeps of that checkout here (docs/work-nodes.md, 「The link」).
pub fn record_checkout(ground: &Ground, place: &Path, cwd: &str) -> PathBuf {
  match crate::watches::links::place_node(place) {
    None => PathBuf::from(cwd),
    Some(node) => crate::watches::links::checkout_shadow(&ground.roots.data, &node, cwd),
  }
}

/// The variable a run's record names the supervisor by whose brain its brain tools read and write: the
/// supervisor that ordered the job the run is a send of, else the one agency's `research_supervisor` setting
/// names, none where neither names one (docs/agent-roles.md, 「The bundles」).
pub const BRAIN_AGENT: &str = "BMO_BRAIN_AGENT";

/// The supervisor whose brain a run of `line` works for (docs/agent-roles.md, 「The bundles」): the orderer of
/// the job the run, named `run`, is a send of, whoever launched that job, where that orderer is a supervisor;
/// else the one agency's research setting names; none for a line that works for no supervisor's brain.
pub async fn brain_supervisor(
  ground: &Ground,
  line: &str,
  account: Option<i64>,
  run: Option<&str>,
) -> Result<Option<String>, Refusal> {
  if !RUN_LINES.works_for_brain(line) {
    return Ok(None);
  }

  if let Some(run) = run
    && let Some(orderer) = job_orderer(ground, run).await?
  {
    return Ok(Some(orderer));
  }

  research_supervisor(ground, account).await
}

/// The supervisor that ordered the job a run named `run` is a send of: the job keeping that run name, else the job
/// a run of the name `job-<id>` is the first send of; none for a run of no job. The job's launcher is not its
/// orderer: a launch the ordered take carried out names the seat it ran on (`docs/agent-control.md`, 「A free seat
/// asks for the top item of its place」). A job whose item names no orderer stands as its holder, which for such a
/// launch is that seat; a seat keeps no brain, so an orderer the store holds no supervisor of is none here.
async fn job_orderer(ground: &Ground, run: &str) -> Result<Option<String>, Refusal> {
  let orderer = crate::job_facts::ORDERER_SQL;
  let row = store::one(
    &ground.db,
    &format!(
      r#"SELECT o."orderer", EXISTS (SELECT 1 FROM "supervisors" s WHERE s."name" = o."orderer") AS "supervisor"
         FROM (SELECT TRIM({orderer}) AS "orderer" FROM "jobs" j
               WHERE j."run_name" = $1 OR 'job-' || j."id"::text = $1
               ORDER BY j."id" DESC LIMIT 1) o"#
    ),
    vec![run.into()],
  )
  .await
  .map_err(|why| Refusal::failed(why.to_string()))?;

  Ok(
    row
      .filter(|row| row.try_get::<bool>("", "supervisor").unwrap_or(false))
      .and_then(|row| row.try_get::<String>("", "orderer").ok())
      .filter(|orderer| !orderer.is_empty()),
  )
}

/// The research supervisor in force for a run standing for `account`: the nearest link of that person's path
/// on the chain names it where one says so; else the platform's word, else the settings row that stood until
/// the value moved (docs/api.md, 「settings」).
pub async fn research_supervisor(ground: &Ground, account: Option<i64>) -> Result<Option<String>, Refusal> {
  let standing =
    crate::chain_settings::of(&policy::organisation::ORGANISATION.settings.research_supervisor.key)
      .ok_or_else(|| Refusal::failed("the research supervisor does not stand on the chain"))?;

  if let Some(account) = account
    && let Some(name) = crate::chain_settings::for_person(ground, standing.key, account)
      .await
      .map_err(Refusal::failed)?
  {
    return Ok(Some(name));
  }

  crate::chain_settings::text(ground, &standing).await.map_err(Refusal::failed)
}

// The account a named agent sits on: the supervisor's or the seat's row, none where it is the platform's own.
pub async fn agent_account(ground: &Ground, agent: &str) -> Option<i64> {
  if let Ok(Some(held)) = crate::supervisors::named(&ground.db, agent).await {
    return held.owner_account;
  }

  crate::role_agents::named(&ground.db, agent)
    .await
    .ok()
    .flatten()
    .and_then(|held| held.owner_account)
}

/// The settings key the research supervisor stands under.
pub const RESEARCH_SUPERVISOR: &str = "research_supervisor";
