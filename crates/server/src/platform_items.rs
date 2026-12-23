//! Every tool and skill the platform holds, with who uses each (docs/api.md, 「platform items」): the tool host's
//! entries, the skills of agency's own, of the release's plugins and of the built-in extensions, and, for an account
//! in reach, its own skills and MCP servers. A holder is judged by what its record would be handed: its line's
//! namespaces and capabilities, its bundles, its settings, what it is held off and the apps off for its account.

use std::collections::{BTreeMap, BTreeSet};

use axum::http::StatusCode;
use bmo_agency_client::{PlatformItem, PlatformItems, PlatformUser};
use bmo_pocket_client::Tool;
use policy::run_lines::RUN_LINES;
use tool_call::account_service::Mode;

use crate::attachments::{AGENT, Holder, MCP, SKILL, SUPERVISOR};
use crate::control::Refused;
use crate::lines::{Trees, agent_plugin};
use crate::organisation::resources::Reach;
use crate::places::Ground;
use crate::{agent_roles, builtins, role_agents, skills, supervisors};

const ROLE: &str = "role";
const HOST_UNREAD: &str = "tool-host-unread";

// One holder of skills and tools, and what it is handed.
#[derive(Default)]
struct User {
  kind: &'static str,
  name: String,
  label: Option<String>,
  /// The role an agent holds, by which it is left out of what that role uses already.
  role: Option<String>,
  namespaces: BTreeSet<String>,
  capabilities: BTreeSet<String>,
  apps_off: BTreeSet<String>,
  own_skills: BTreeSet<String>,
  release_skills: BTreeSet<String>,
  attached: BTreeSet<(String, String, String)>,
}

impl User {
  // As the tool host shows a record an entry: in its namespace, held whole or in one of its bundle forms, and of no
  // app the record is held off.
  fn sees(&self, tool: &Tool) -> bool {
    !tool.system
      && self.namespaces.contains(&tool.namespace)
      && (tool.capabilities.iter().all(|one| self.capabilities.contains(one))
        || tool.bundles.iter().any(|one| self.capabilities.contains(one)))
      && tool.app.as_ref().is_none_or(|app| !self.apps_off.contains(app))
  }
}

// The holders among `every` that have an item, an agent only where its role does not.
fn using(every: &[User], has: impl Fn(&User) -> bool) -> Vec<PlatformUser> {
  let roles: BTreeSet<&str> = every
    .iter()
    .filter(|user| user.kind == ROLE && has(user))
    .map(|user| user.name.as_str())
    .collect();

  every
    .iter()
    .filter(|user| user.role.as_deref().is_none_or(|role| !roles.contains(role)) && has(user))
    .map(|user| PlatformUser {
      kind: user.kind.to_owned(),
      name: user.name.clone(),
      label: user.label.clone(),
    })
    .collect()
}

// The apps off for each account, asked of the account service once an account; none where nothing judges them.
#[derive(Default)]
struct AppsOff(BTreeMap<i64, BTreeSet<String>>);

impl AppsOff {
  async fn of(&mut self, ground: &Ground, account: Option<i64>) -> Result<BTreeSet<String>, Refused> {
    let Some(account) = account else { return Ok(BTreeSet::new()) };
    let service = crate::apps::service(ground);

    if service.mode != Mode::Console {
      return Ok(BTreeSet::new());
    }

    if let Some(known) = self.0.get(&account) {
      return Ok(known.clone());
    }

    // An app whose settings could not be asked is not said to be in use.
    let off = crate::apps::resolve(&service, &account.to_string()).await.map_err(|why| {
      unread("apps-unread", format!("the apps off for account {account} were not read: {why}"))
    })?;

    self.0.insert(account, off.clone());

    Ok(off)
  }
}

fn names(list: &[String]) -> BTreeSet<String> {
  list.iter().cloned().collect()
}

async fn attached(
  ground: &Ground,
  kind: &str,
  name: &str,
) -> Result<BTreeSet<(String, String, String)>, Refused> {
  let holder = Holder {
    kind: kind.to_owned(),
    name: name.to_owned(),
  };

  Ok(crate::attachments::attached_to(&ground.db, &holder).await?.into_iter().collect())
}

// Every supervisor, role and role agent the caller reaches, a role with no owner being everyone's.
async fn users(ground: &Ground, reach: &mut Reach<'_>, account: Option<i64>) -> Result<Vec<User>, Refused> {
  let mut apps = AppsOff::default();
  let mut found = Vec::new();

  for supervisor in supervisors::every(&ground.db).await? {
    if !reach.reaches_row(supervisor.owner_account, None).await? {
      continue;
    }

    let (capabilities, namespaces) =
      crate::lines::token::supervisor_reach(ground, &supervisor.name).await?;
    let built = builtins::of_supervisor(ground, &supervisor.name, &[]).await?;
    let mut apps_off = apps
      .of(ground, supervisor.owner_account.filter(|_| !supervisor.serves_platform))
      .await?;
    let holder = Holder {
      kind: SUPERVISOR.to_owned(),
      name: supervisor.name.clone(),
    };

    apps_off.extend(builtins::mcp_held_off(ground, Some(&holder)).await.map_err(Refused::failed)?);
    found.push(User {
      kind: SUPERVISOR,
      attached: attached(ground, SUPERVISOR, &supervisor.name).await?,
      name: supervisor.name,
      label: supervisor.label,
      namespaces: names(&namespaces),
      capabilities: names(&capabilities),
      apps_off,
      own_skills: built.skills.into_iter().filter(|skill| skill.on).map(|skill| skill.name).collect(),
      ..User::default()
    });
  }

  let roles = agent_roles::every(&ground.db).await?;

  for role in &roles {
    if role.owner_account.is_some() && !reach.reaches_row(role.owner_account, None).await? {
      continue;
    }

    let account = role.owner_account.or(account);
    let carries = RUN_LINES.carries(&role.line);
    let release_skills = match carries.takes_role_skills() {
      true => names(&builtins::role_skills(ground, &role.name, account).await?),
      false => BTreeSet::new(),
    };
    let mut capabilities = names(RUN_LINES.capabilities(&role.line));

    capabilities.extend(role.bundles_for(account).iter().cloned());
    found.push(User {
      kind: ROLE,
      name: role.name.clone(),
      label: Some(role.label.clone()),
      namespaces: names(RUN_LINES.namespaces(&role.line)),
      capabilities,
      apps_off: apps.of(ground, account).await?,
      release_skills,
      ..User::default()
    });
  }

  for agent in role_agents::every(&ground.db).await? {
    let Some(role) = roles.iter().find(|role| role.name == agent.role) else { continue };

    if agent.declared || !agent.enabled || !reach.reaches_row(agent.owner_account, agent.owner_unit).await?
    {
      continue;
    }

    let mut capabilities = names(RUN_LINES.capabilities(&role.line));

    capabilities.extend(
      agent
        .bundles
        .as_deref()
        .unwrap_or(role.bundles_for(agent.owner_account))
        .iter()
        .cloned(),
    );

    let built = builtins::of_agent(ground, &agent, &role.line, &[]).await?;
    let mut apps_off = apps.of(ground, agent.owner_account).await?;

    apps_off.extend(agent.mcp_off.iter().cloned());
    found.push(User {
      kind: AGENT,
      attached: attached(ground, AGENT, &agent.name).await?,
      role: Some(agent.role),
      name: agent.name,
      label: agent.label,
      namespaces: names(RUN_LINES.namespaces(&role.line)),
      capabilities,
      apps_off,
      release_skills: built.skills.into_iter().filter(|skill| skill.on).map(|skill| skill.name).collect(),
      ..User::default()
    });
  }

  Ok(found)
}

// An item with nothing told of it beyond its kind, name and source.
fn item(kind: &str, name: &str, source: &str) -> PlatformItem {
  PlatformItem {
    kind: kind.to_owned(),
    name: name.to_owned(),
    title: None,
    titles: BTreeMap::new(),
    description: None,
    app: None,
    source: source.to_owned(),
    maker: None,
    system: false,
    users: Vec::new(),
  }
}

fn described(folder: &std::path::Path) -> Option<String> {
  std::fs::read_to_string(folder.join(skills::SKILL_FILE))
    .ok()
    .and_then(|text| skills::shown_description(&text))
}

// The refusal of a listing a source of which did not answer, so no short or wrong one stands for the whole.
fn unread(code: &str, why: String) -> Refused {
  eprintln!("agency: {why}");

  Refused::new(StatusCode::SERVICE_UNAVAILABLE, why).with_code(code)
}

// The account's own and installed skills and MCP servers, with the holders each is attached to.
async fn personal(ground: &Ground, account: &str, users: &[User]) -> Result<Vec<PlatformItem>, Refused> {
  let holders = |kind: &str, name: &str| {
    let wanted = (account.to_owned(), kind.to_owned(), name.to_owned());

    using(users, |user| user.attached.contains(&wanted))
  };
  let mut found = Vec::new();

  for held in skills::held(&ground.roots.data, account) {
    let (title, titles) = held.titles();

    found.push(PlatformItem {
      title,
      titles,
      description: Some(held.front.description.clone()),
      maker: held.received.is_none().then(|| account.to_owned()),
      users: holders(SKILL, &held.name),
      ..item("skill", &held.name, held.origin())
    });
  }

  for server in crate::attachments::mcp_items(ground, account, true)
    .await
    .map_err(|why| unread(HOST_UNREAD, why))?
  {
    found.push(PlatformItem {
      title: server.title,
      titles: server.titles,
      maker: server.own.then(|| account.to_owned()),
      users: holders(MCP, &server.name),
      ..item("tool", &server.name, if server.own { "own" } else { "installed" })
    });
  }

  Ok(found)
}

/// Every tool and skill, its users those `reach` holds; `account`'s own items beside them where it is given.
pub async fn listing(
  ground: &Ground,
  reach: &mut Reach<'_>,
  account: Option<i64>,
) -> Result<PlatformItems, Refused> {
  let tools = crate::lines::token::every_tool(ground).await.map_err(|why| unread(HOST_UNREAD, why))?;
  let extensions = builtins::extensions(ground).await.map_err(|why| unread(HOST_UNREAD, why))?;
  let users = users(ground, reach, account).await?;
  let trees = Trees::of(ground);
  let mut items = Vec::new();

  for tool in &tools {
    let name = format!("{}/{}", tool.namespace, tool.name);

    items.push(PlatformItem {
      title: tool.title.clone(),
      description: Some(tool.description.clone()),
      app: tool.app.clone(),
      maker: tool.service.clone(),
      system: tool.system,
      users: using(&users, |user| user.sees(tool)),
      ..item("tool", &name, "tool-host")
    });
  }

  for (name, folder) in agent_plugin::own(&trees) {
    items.push(PlatformItem {
      description: described(&folder),
      maker: Some("agency".to_owned()),
      users: using(&users, |user| user.own_skills.contains(&name)),
      ..item("skill", &name, "agency")
    });
  }

  for (name, folder) in agent_plugin::carried_folders(&trees) {
    items.push(PlatformItem {
      description: described(&folder),
      maker: Some("agency".to_owned()),
      users: using(&users, |user| user.release_skills.contains(&name)),
      ..item("skill", &name, "agency")
    });
  }

  for extension in extensions {
    for name in extension.contributes.get("skills").into_iter().flatten() {
      items.push(PlatformItem {
        description: extension.about.get("skills").and_then(|said| said.get(name)).cloned(),
        app: Some(extension.name.clone()),
        maker: extension.publisher.clone(),
        ..item("skill", name, "extension")
      });
    }
  }

  if let Some(account) = account {
    items.extend(personal(ground, &account.to_string(), &users).await?);
  }

  Ok(PlatformItems { items })
}
