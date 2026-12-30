//! The skills and MCP tools the system hands an agent of its own, its built-ins (docs/person-nodes.md, 「Built-in
//! skills and MCP tools」): a role agent's skills are those of its role's plugin, held on the agent's own list; a
//! supervisor's are agency's own; and every built-in extension that contributes tools is a set of MCP tools a holder
//! may be held off by name. What a holder is handed is listed with whether it uses each, and set whole.

use std::collections::{BTreeMap, BTreeSet};

use axum::http::StatusCode;
use bmo_agency_client::{AttachmentBuiltIn, AttachmentBuiltInSet, AttachmentBuiltIns};
use policy::run_lines::RUN_LINES;
use sea_orm::ConnectionTrait;
use serde::Deserialize;
use store::{one, run};

use crate::attachments::{AGENT, Holder, SUPERVISOR, SUPERVISOR_LINE};
use crate::control::Refused;
use crate::lines::Trees;
use crate::lines::agent_plugin;
use crate::places::Ground;
use crate::role_agents::{self, Group, RoleAgent};

/// The contribution point a built-in extension names its tools under.
const TOOLS_POINT: &str = "tools";

/// One built-in extension as the tool host's record gives it, the fields read here alone.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Extension {
  pub(crate) name: String,
  #[serde(default)]
  pub(crate) title: Option<String>,
  #[serde(default)]
  pub(crate) description: Option<String>,
  #[serde(default)]
  pub(crate) titles: BTreeMap<String, String>,
  #[serde(default)]
  pub(crate) descriptions: BTreeMap<String, String>,
  #[serde(default)]
  pub(crate) repository: Option<String>,
  #[serde(default)]
  pub(crate) contributes: BTreeMap<String, Vec<String>>,
  /// What the tool host tells of each item it contributes, by point and name.
  #[serde(default)]
  pub(crate) about: BTreeMap<String, BTreeMap<String, String>>,
  #[serde(default)]
  pub(crate) publisher: Option<String>,
}

/// The built-in extensions as the tool host records them, or why they were not read.
pub(crate) async fn extensions(ground: &Ground) -> Result<Vec<Extension>, String> {
  let said = crate::personal_apps::pocket(ground, &["extension", "list"])
    .await
    .map_err(|why| format!("the built-in extensions were not read: {why:?}"))?;

  serde_json::from_str(&said)
    .map_err(|why| format!("the tool host's record of the built-in extensions does not read: {why}"))
}

/// The built-in extensions that contribute tools, each a set of MCP tools a holder may be held off, in the tool
/// host's order; none where its record cannot be read, which the log says.
pub async fn tool_sets(ground: &Ground) -> Vec<AttachmentBuiltIn> {
  let extensions = match extensions(ground).await {
    Ok(extensions) => extensions,
    Err(why) => {
      eprintln!("agency: {why}");
      return Vec::new();
    }
  };

  extensions
    .into_iter()
    .filter(|extension| extension.contributes.get(TOOLS_POINT).is_some_and(|tools| !tools.is_empty()))
    .map(|extension| AttachmentBuiltIn {
      name: extension.name,
      title: extension.title,
      titles: extension.titles,
      description: extension.description,
      on: true,
    })
    .collect()
}

/// The skills a role hands this account's agent that names none of its own: the list the account lays over the role,
/// else the role's where it names one, else every skill its runs are handed with no list; those kept for
/// maintainers only where `maintainer` says the account is one.
pub async fn role_skills(
  ground: &Ground,
  role: &str,
  account: Option<i64>,
  maintainer: bool,
) -> Result<Vec<String>, Refused> {
  let named = crate::agent_roles::named(&ground.db, role)
    .await?
    .and_then(|held| held.skills_for(account).map(<[String]>::to_vec));
  let trees = Trees::of(ground);
  let base = crate::lines::worker::role_plugin(&trees, Some(role));

  Ok(match named {
    Some(named) => agent_plugin::for_audience(&trees, &base, named, maintainer),
    None => agent_plugin::bundle_skills(&trees, &base, maintainer),
  })
}

/// Whether the account's person has the maintainer's switch on, read as a run of theirs reads it.
pub async fn maintains(ground: &Ground, account: Option<i64>) -> Result<bool, Refused> {
  let service = crate::apps::service(ground);
  let layers = crate::prompt_layers::of(&ground.db, &service, account, false)
    .await
    .map_err(Refused::failed)?;

  Ok(layers.maintainer)
}

// A skill of the release, by its folder's front matter: its description where it reads.
fn skill_item(folder: Option<std::path::PathBuf>, name: &str, on: bool) -> AttachmentBuiltIn {
  let description = folder
    .and_then(|folder| std::fs::read_to_string(folder.join(crate::skills::SKILL_FILE)).ok())
    .and_then(|text| crate::skills::shown_description(&text));

  AttachmentBuiltIn {
    name: name.to_owned(),
    title: None,
    titles: BTreeMap::new(),
    description,
    on,
  }
}

// The tool sets with whether the holder uses each: every one but those it is held off.
fn sets_used(sets: &[AttachmentBuiltIn], off: &[String]) -> Vec<AttachmentBuiltIn> {
  sets
    .iter()
    .map(|set| AttachmentBuiltIn {
      on: !off.contains(&set.name),
      ..set.clone()
    })
    .collect()
}

/// What a role agent is handed, on `line`: its role's skills, and the ones its own list names beyond them, where the
/// line carries its role's plugin; the tool sets where the line reaches its own MCP configuration.
pub async fn of_agent(
  ground: &Ground,
  agent: &RoleAgent,
  line: &str,
  sets: &[AttachmentBuiltIn],
  maintainer: bool,
) -> Result<AttachmentBuiltIns, Refused> {
  let carries = RUN_LINES.carries(line);
  let mut view = AttachmentBuiltIns::default();

  if carries.takes_role_skills() {
    let trees = Trees::of(ground);
    let base = crate::lines::worker::role_plugin(&trees, Some(&agent.role));
    let handed = role_skills(ground, &agent.role, agent.owner_account, maintainer).await?;
    let uses = match &agent.skills {
      Some(own) => agent_plugin::for_audience(&trees, &base, own.clone(), maintainer),
      None => handed.clone(),
    };
    let mut names = handed;

    for name in &uses {
      if !names.contains(name) {
        names.push(name.clone());
      }
    }

    view.skills = names
      .iter()
      .map(|name| skill_item(agent_plugin::found(&trees, &base, name), name, uses.contains(name)))
      .collect();
  }

  if carries.takes_line_mcp() {
    view.mcp = sets_used(sets, &agent.mcp_off);
  }

  Ok(view)
}

// The built-ins a supervisor is held off: its skills and its tool sets.
pub(crate) async fn supervisor_off(
  ground: &Ground,
  supervisor: &str,
) -> Result<(Vec<String>, Vec<String>), Refused> {
  let row = one(
    &ground.db,
    r#"SELECT "skills_off", "mcp_off" FROM "supervisors" WHERE "name" = $1"#,
    vec![supervisor.into()],
  )
  .await?;
  let list = |name: &str| -> Vec<String> {
    row
      .as_ref()
      .and_then(|row| row.try_get::<Option<String>>("", name).ok().flatten())
      .and_then(|kept| serde_json::from_str(&kept).ok())
      .unwrap_or_default()
  };

  Ok((list("skills_off"), list("mcp_off")))
}

/// What a supervisor is handed: agency's own skills, where its line carries them, and the tool sets where its line
/// reaches its own MCP configuration.
pub async fn of_supervisor(
  ground: &Ground,
  supervisor: &str,
  sets: &[AttachmentBuiltIn],
) -> Result<AttachmentBuiltIns, Refused> {
  let (skills_off, mcp_off) = supervisor_off(ground, supervisor).await?;

  Ok(handed_to_supervisors(ground, sets, &skills_off, &mcp_off))
}

/// What a supervisor held off these skills and tool sets is handed.
pub fn handed_to_supervisors(
  ground: &Ground,
  sets: &[AttachmentBuiltIn],
  skills_off: &[String],
  mcp_off: &[String],
) -> AttachmentBuiltIns {
  let carries = RUN_LINES.carries(SUPERVISOR_LINE);
  let mut view = AttachmentBuiltIns::default();

  if carries.takes_own_skills() {
    view.skills = agent_plugin::own(&Trees::of(ground))
      .into_iter()
      .map(|(name, folder)| {
        let on = !skills_off.contains(&name);

        skill_item(Some(folder), &name, on)
      })
      .collect();
  }

  if carries.takes_line_mcp() {
    view.mcp = sets_used(sets, mcp_off);
  }

  view
}

/// The skills of agency's own a supervisor is held off, which its plugin leaves out.
pub async fn supervisor_skills_off(ground: &Ground, supervisor: &str) -> Result<Vec<String>, Refused> {
  Ok(supervisor_off(ground, supervisor).await?.0)
}

/// Whether a role agent's built-ins are held: its extensions group fixed on it.
pub async fn fixed(ground: &Ground, agent: &RoleAgent) -> Result<bool, Refused> {
  Ok(
    !crate::organisation::declared::held_fixed(ground, agent, &[Group::Extensions])
      .await?
      .is_empty(),
  )
}

/// The names of the built-in extensions whose tools a record's holder is held off, which its withheld-apps file
/// names beside the apps the chain withholds; none for no holder.
pub async fn mcp_held_off(ground: &Ground, holder: Option<&Holder>) -> Result<Vec<String>, String> {
  let Some(holder) = holder else {
    return Ok(Vec::new());
  };
  let said =
    |why: Refused| format!("the built-in MCP tools the holder is held off were not read: {}", why.error);

  match holder.kind.as_str() {
    SUPERVISOR => Ok(supervisor_off(ground, &holder.name).await.map_err(said)?.1),
    AGENT => Ok(
      role_agents::named(&ground.db, &holder.name)
        .await
        .map_err(|why| said(why.into()))?
        .map(|agent| agent.mcp_off)
        .unwrap_or_default(),
    ),
    _ => Ok(Vec::new()),
  }
}

// The names a holder is held off once it uses `asked` of those it is handed: those it is handed and does not use,
// and those it was held off that it is not handed now, kept as they stood.
pub(crate) fn held_off(handed: &[AttachmentBuiltIn], asked: &[String], before: &[String]) -> Vec<String> {
  let handed_names: BTreeSet<&String> = handed.iter().map(|item| &item.name).collect();

  before
    .iter()
    .filter(|name| !handed_names.contains(name))
    .chain(handed.iter().map(|item| &item.name).filter(|name| !asked.contains(name)))
    .cloned()
    .collect::<BTreeSet<String>>()
    .into_iter()
    .collect()
}

// The refusal of a name the holder is not handed.
fn not_handed(kind: &str, name: &str, holder: &str) -> Refused {
  Refused::new(StatusCode::NOT_FOUND, format!("{holder} is handed no built-in {kind} {name}"))
    .with_code("not-found")
    .with_field("builtIn")
}

// Each name asked of a kind among those handed.
fn judged(handed: &AttachmentBuiltIns, asked: &AttachmentBuiltInSet, holder: &str) -> Result<(), Refused> {
  for (kind, list, names) in
    [("skill", &handed.skills, &asked.skills), ("MCP tool set", &handed.mcp, &asked.mcp)]
  {
    if let Some(name) = names.iter().find(|name| !list.iter().any(|item| &item.name == *name)) {
      return Err(not_handed(kind, name, holder));
    }
  }

  Ok(())
}

/// A role agent's built-ins set whole: the skills it uses written as its own list, none where they are its role's,
/// and the tool sets it does not use held off; refused where a name is none it is handed, and where the declaration
/// it is given of holds its extensions fixed and the change would move them.
pub async fn set_agent(
  ground: &Ground,
  mut agent: RoleAgent,
  line: &str,
  asked: &AttachmentBuiltInSet,
) -> Result<RoleAgent, Refused> {
  let sets = tool_sets(ground).await;
  let maintainer = maintains(ground, agent.owner_account).await?;
  let handed = of_agent(ground, &agent, line, &sets, maintainer).await?;

  judged(&handed, asked, &agent.name)?;

  let before = (agent.skills.clone(), agent.mcp_off.clone());
  let held = agent.clone();

  if !handed.skills.is_empty() {
    let role = role_skills(ground, &agent.role, agent.owner_account, maintainer).await?;
    let uses: Vec<String> = handed
      .skills
      .iter()
      .map(|item| item.name.clone())
      .filter(|name| asked.skills.contains(name))
      .collect();
    let same = uses.iter().collect::<BTreeSet<_>>() == role.iter().collect::<BTreeSet<_>>();
    // A skill of its own list that its person is not shown stays in it, for when they maintain the system.
    let own = agent.skills.clone().unwrap_or_default();
    let base = crate::lines::worker::role_plugin(&Trees::of(ground), Some(&agent.role));
    let shown = agent_plugin::for_audience(&Trees::of(ground), &base, own.clone(), maintainer);
    let unshown: Vec<String> = own.iter().filter(|name| !shown.contains(name)).cloned().collect();

    if unshown.is_empty() {
      agent.skills = if same { None } else { Some(uses) };
    } else {
      let kept: Vec<String> = uses.into_iter().chain(unshown).collect();

      if kept.iter().collect::<BTreeSet<_>>() != own.iter().collect::<BTreeSet<_>>() {
        agent.skills = Some(kept);
      }
    }
  }

  agent.mcp_off = held_off(&handed.mcp, &asked.mcp, &agent.mcp_off);

  if (agent.skills.clone(), agent.mcp_off.clone()) == before {
    return Ok(agent);
  }

  crate::organisation::declared::fixed_guard(ground, &agent, &[Group::Extensions]).await?;
  agent.hold_changes(&held);
  role_agents::write(&ground.db, &agent).await?;

  Ok(agent)
}

/// A supervisor's built-ins set whole: those it does not use held off; refused where a name is none it is handed.
pub async fn set_supervisor(
  ground: &Ground,
  supervisor: &str,
  asked: &AttachmentBuiltInSet,
) -> Result<(), Refused> {
  let sets = tool_sets(ground).await;
  let handed = of_supervisor(ground, supervisor, &sets).await?;

  judged(&handed, asked, supervisor)?;

  let (skills_before, mcp_before) = supervisor_off(ground, supervisor).await?;
  write_off(
    &ground.db,
    supervisor,
    held_off(&handed.skills, &asked.skills, &skills_before),
    held_off(&handed.mcp, &asked.mcp, &mcp_before),
  )
  .await
}

/// The skills and tool sets a supervisor is held off, written.
pub async fn write_off<C: ConnectionTrait>(
  db: &C,
  supervisor: &str,
  skills: Vec<String>,
  mcp: Vec<String>,
) -> Result<(), Refused> {
  let kept =
    |list: Vec<String>| (!list.is_empty()).then(|| serde_json::to_string(&list).unwrap_or_default());

  run(
    db,
    r#"UPDATE "supervisors" SET "skills_off" = $2, "mcp_off" = $3 WHERE "name" = $1"#,
    vec![supervisor.into(), kept(skills).into(), kept(mcp).into()],
  )
  .await?;

  Ok(())
}
