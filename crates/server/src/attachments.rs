//! The skills and MCP servers an account attaches to its agents (docs/person-nodes.md, 「Attaching skills and MCP
//! servers」): the holders an account has — its supervisors and its role agents — and what is attached to each,
//! kept in `agent_attachments`; the attached skills a launch places on a line that takes them, refused on one that
//! does not, and none where they do not read whole; agency's own record of the account's MCP servers, `mcp_servers`;
//! and the keys of the account's MCP servers a record's holder is not attached to, which its withheld-apps file
//! names, every one where what is attached cannot be known.

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;
use std::sync::LazyLock;

use axum::http::StatusCode;
use bmo_agency_client::{
  AttachableItem, AttachmentBuiltIn, AttachmentBuiltInSet, AttachmentBuiltIns, AttachmentHolder,
  AttachmentList, AttachmentTakes,
};
use policy::run_lines::RUN_LINES;
use sea_orm::ConnectionTrait;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use store::{all, run};

use crate::Refusal;
use crate::control::Refused;
use crate::places::Ground;
use crate::supervisor_run::room_settings::{self, Changes, Extensions};

/// The kinds of holder an item is attached to.
pub const SUPERVISOR: &str = "supervisor";
pub const AGENT: &str = "agent";

/// The kinds of item attached.
pub const SKILL: &str = "skill";
pub const MCP: &str = "mcp";

/// The line every supervisor's program goes out on.
pub const SUPERVISOR_LINE: &str = "chat";

/// The head of the key the person's own MCP server stands under at home.
pub const OWN_KEY_HEAD: &str = "own-";

/// The head of the key an MCP server held in a shared plugin stands under at home.
pub const PART_KEY_HEAD: &str = "part-";

/// The head of a shared app's key.
const SHARED_KEY_HEAD: &str = "shared-";

/// The most an app key holds.
const APP_KEY_MOST: usize = 50;

/// One holder an item is attached to: a supervisor, or a role's agent.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Holder {
  pub kind: String,
  pub name: String,
}

impl Holder {
  pub fn supervisor(name: &str) -> Self {
    Self {
      kind: SUPERVISOR.to_owned(),
      name: name.to_owned(),
    }
  }

  pub fn agent(name: &str) -> Self {
    Self {
      kind: AGENT.to_owned(),
      name: name.to_owned(),
    }
  }
}

/// The key the person's own MCP server stands under at home (docs/person-nodes.md, 「MCP servers」):
/// `own-<account>-<name>`, `_` written `-`, the name written as the first twelve hex digits of its SHA-256 where the
/// whole is longer than an app key holds.
pub fn own_key(account: &str, name: &str) -> String {
  keyed(OWN_KEY_HEAD, account, name)
}

/// The key a copy of an MCP server held in a shared plugin stands under, so its switching off leaves the plugin's
/// apps standing: `part-<account>-<name>`, held to the length of an own key.
pub fn part_key(account: &str, name: &str) -> String {
  keyed(PART_KEY_HEAD, account, name)
}

fn keyed(head: &str, account: &str, name: &str) -> String {
  use sha2::{Digest, Sha256};

  let lower = |text: &str| text.to_ascii_lowercase().replace('_', "-");
  let whole = format!("{head}{}-{}", lower(account), lower(name));

  if whole.len() <= APP_KEY_MOST {
    return whole;
  }

  let digest: String = Sha256::digest(name.as_bytes())
    .iter()
    .take(6)
    .map(|byte| format!("{byte:02x}"))
    .collect();

  format!("{head}{}-{digest}", lower(account))
}

/// The holders an item of the account's is attached to, by name.
pub async fn holders_of<C: ConnectionTrait>(
  db: &C,
  account: &str,
  item_kind: &str,
  item: &str,
) -> Result<Vec<String>, store::Fault> {
  all(
    db,
    r#"SELECT "holder" FROM "agent_attachments" WHERE "account" = $1 AND "item_kind" = $2 AND "item" = $3
       ORDER BY "holder""#,
    vec![account.into(), item_kind.into(), item.into()],
  )
  .await?
  .iter()
  .map(|row| Ok(row.try_get("", "holder")?))
  .collect()
}

/// Every attachment of an item of the account's taken away, as the item goes.
pub async fn forget_item<C: ConnectionTrait>(
  db: &C,
  account: &str,
  item_kind: &str,
  item: &str,
) -> Result<(), store::Fault> {
  run(
    db,
    r#"DELETE FROM "agent_attachments" WHERE "account" = $1 AND "item_kind" = $2 AND "item" = $3"#,
    vec![account.into(), item_kind.into(), item.into()],
  )
  .await?;
  Ok(())
}

/// What is attached to a holder: each item's account, kind and name.
pub async fn attached_to<C: ConnectionTrait>(
  db: &C,
  holder: &Holder,
) -> Result<Vec<(String, String, String)>, store::Fault> {
  all(
    db,
    r#"SELECT "account", "item_kind", "item" FROM "agent_attachments" WHERE "holder_kind" = $1 AND "holder" = $2
       ORDER BY "item_kind", "item""#,
    vec![holder.kind.clone().into(), holder.name.clone().into()],
  )
  .await?
  .iter()
  .map(|row| Ok((row.try_get("", "account")?, row.try_get("", "item_kind")?, row.try_get("", "item")?)))
  .collect()
}

/// The skills attached to a holder, each its name and its folder at home, for a launch on `line`: none where none
/// is attached, and the launch refused where some are and the line's carries take no attached skill. None either
/// where they do not read whole (docs/person-nodes.md, 「Attaching skills and MCP servers」): the holder's
/// attachments unread, or an attached skill's folder, which the log says once.
pub async fn attached_skills(
  ground: &Ground,
  line: &str,
  holder: &Holder,
) -> Result<Vec<(String, PathBuf)>, Refusal> {
  attached_in(ground, line, holder, None).await
}

// `attached_skills`, with what a room takes away from them and adds to them.
async fn attached_in(
  ground: &Ground,
  line: &str,
  holder: &Holder,
  room: Option<&Changes>,
) -> Result<Vec<(String, PathBuf)>, Refusal> {
  let skills = match skills_read(ground, holder, room).await {
    Ok(skills) => skills,
    Err(why) => {
      eprintln!(
        "agency: the skills attached to the {} {} are withheld from its launch: {why}",
        holder.kind, holder.name
      );
      Vec::new()
    }
  };

  place_on(line, &holder.name, skills)
}

// The skills attached to a holder, each read whole, or why they were not. A room takes some of them away and
// adds those the supervisor owner's account still holds.
async fn skills_read(
  ground: &Ground,
  holder: &Holder,
  room: Option<&Changes>,
) -> Result<Vec<(String, PathBuf)>, String> {
  let mut wanted: Vec<(String, String)> = attached_to(&ground.db, holder)
    .await
    .map_err(|why| format!("its attachments were not read: {}", why.detail))?
    .into_iter()
    .filter(|(_, kind, _)| kind == SKILL)
    .map(|(account, _, name)| (account, name))
    .collect();

  if let Some(room) = room {
    wanted.retain(|(_, name)| !room.removed(false).any(|removed| removed == name));

    if let Some(account) = owner_of(ground, &holder.name).await? {
      let held: BTreeSet<String> = crate::skills::held(&ground.roots.data, &account)
        .into_iter()
        .map(|held| held.name)
        .collect();
      let added: Vec<(String, String)> = room
        .added(false)
        .filter(|name| held.contains(*name) && !wanted.iter().any(|(_, held)| held == *name))
        .map(|name| (account.clone(), name.clone()))
        .collect();

      wanted.extend(added);
    }
  }

  let mut skills = Vec::new();

  for (account, name) in wanted {
    let folder = crate::skills::folder_of(&ground.roots.data, &account).join(&name);

    reads_whole(&folder).map_err(|why| format!("the skill {name} does not read: {why}"))?;
    skills.push((name, folder));
  }

  Ok(skills)
}

// Whether a skill's folder reads whole: its `SKILL.md`, and every folder and file under it.
fn reads_whole(folder: &std::path::Path) -> Result<(), String> {
  let said = |path: &std::path::Path, why: std::io::Error| format!("{}: {why}", path.display());
  let skill_file = folder.join(crate::skills::SKILL_FILE);

  std::fs::read(&skill_file).map_err(|why| said(&skill_file, why))?;

  let mut open = vec![folder.to_owned()];

  while let Some(dir) = open.pop() {
    for entry in std::fs::read_dir(&dir).map_err(|why| said(&dir, why))? {
      let path = entry.map_err(|why| said(&dir, why))?.path();

      if path.is_dir() {
        open.push(path);
      } else {
        std::fs::File::open(&path).map_err(|why| said(&path, why))?;
      }
    }
  }

  Ok(())
}

/// The attached skills a launch on `line` places, refused where there are some and the line takes none.
pub fn place_on(
  line: &str,
  holder: &str,
  skills: Vec<(String, PathBuf)>,
) -> Result<Vec<(String, PathBuf)>, Refusal> {
  if !skills.is_empty() && !RUN_LINES.carries(line).takes_attached_skills() {
    return Err(Refusal::new(
      StatusCode::CONFLICT,
      "line-takes-none",
      format!("{holder} holds attached skills, and the {line} line carries none"),
    ));
  }

  Ok(skills)
}

// The account a supervisor is filed under, none for one of no account.
async fn owner_of(ground: &Ground, supervisor: &str) -> Result<Option<String>, String> {
  Ok(
    crate::supervisors::named(&ground.db, supervisor)
      .await
      .map_err(|why| format!("the supervisor's row was not read: {}", why.detail))?
      .and_then(|row| row.owner_account)
      .map(|account| account.to_string()),
  )
}

// What the room of `place` sets of the supervisor's skills and MCP servers; none where it sets nothing of the kind.
async fn room_changes(
  ground: &Ground,
  supervisor: &str,
  place: &str,
  of: fn(Extensions) -> Changes,
) -> Result<Option<Changes>, String> {
  Ok(
    room_settings::at(&ground.db, supervisor, place)
      .await
      .map_err(|why| format!("the room's settings were not read: {}", why.detail))?
      .map(|own| of(own.extensions))
      .filter(|changes| !changes.is_empty()),
  )
}

/// A supervisor's plugin for its program in `place`, under the agents root: agency's own skills the release
/// carries, where its line takes them, but those it is held off, then the skills attached to it
/// (docs/supervisors.md, 「What a supervisor is handed」), with what the place's room takes away and adds, in a
/// folder of the place's own where the room does either; none where it would hold no skill.
pub async fn supervisor_plugin(
  ground: &Ground,
  supervisor: &str,
  place: &str,
) -> Result<Option<PathBuf>, Refusal> {
  let trees = crate::lines::Trees::of(ground);
  let room = room_changes(ground, supervisor, place, |own| own.skills)
    .await
    .map_err(|why| Refusal::new(StatusCode::INTERNAL_SERVER_ERROR, "failed", why))?;
  let mut skills = if RUN_LINES.carries(SUPERVISOR_LINE).takes_own_skills() {
    let mut off = match crate::builtins::supervisor_skills_off(ground, supervisor).await {
      Ok(off) => off,
      Err(why) => {
        eprintln!(
          "agency: the built-in skills the supervisor {supervisor} is held off were not read, so it is handed all: {}",
          why.error
        );
        Vec::new()
      }
    };

    if let Some(room) = &room {
      off.retain(|name| !room.added(true).any(|added| added == name));
      off.extend(room.removed(true).cloned());
    }

    crate::lines::agent_plugin::own(&trees)
      .into_iter()
      .filter(|(name, _)| !off.contains(name))
      .collect()
  } else {
    vec![]
  };

  skills
    .extend(attached_in(ground, SUPERVISOR_LINE, &Holder::supervisor(supervisor), room.as_ref()).await?);

  if skills.is_empty() {
    return Ok(None);
  }

  let whose = match room {
    Some(_) => crate::lines::agent_plugin::Whose::Room(place),
    None => crate::lines::agent_plugin::Whose::Supervisor(supervisor),
  };

  crate::lines::agent_plugin::placed(&trees, &trees.agents, whose, &[], &skills).map(Some)
}

/// The holder a record is issued for: the seat a role's run is let in on, else the supervisor of the agent's name;
/// none for anybody else.
pub async fn holder_of_run(
  ground: &Ground,
  agent: &str,
  role: Option<&str>,
  folder: Option<&str>,
) -> Result<Option<Holder>, Refusal> {
  if role.is_some() {
    return Ok(
      crate::role_agents::seated_at(&ground.db, role, folder)
        .await?
        .map(|seat| Holder::agent(&seat.name)),
    );
  }

  Ok(
    crate::supervisors::named(&ground.db, agent)
      .await
      .map_err(|why| Refusal::new(StatusCode::INTERNAL_SERVER_ERROR, "failed", why.detail))?
      .map(|supervisor| Holder::supervisor(&supervisor.name)),
  )
}

/// One MCP server of an account's: its name, the key its home copy stands under, whether it is the person's own,
/// and its text where the catalogue holds it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct McpItem {
  pub name: String,
  pub key: String,
  pub own: bool,
  pub title: Option<String>,
  pub titles: BTreeMap<String, String>,
}

// A tool under a shared key as it stands at home: the key, its name and the version put there.
type HomedTool = (String, String, String);

// The kind read for each.
static KINDS: LazyLock<std::sync::Mutex<BTreeMap<HomedTool, String>>> = LazyLock::new(Default::default);

// The company a shared app's key names.
fn company_of(key: &str) -> Option<&str> {
  key.strip_prefix(SHARED_KEY_HEAD).and_then(|rest| rest.split('-').next())
}

/// The account's MCP servers (docs/person-nodes.md, 「MCP servers」): of its personal tools as the tool host lists
/// them, each standing under an own key or a plugin's MCP server's, and each whose shared key is a catalogue record's
/// holding an MCP server of its name, its company read off the key. `texts` reads each shared one's text from the catalogue as well.
pub async fn mcp_items(ground: &Ground, account: &str, texts: bool) -> Result<Vec<McpItem>, String> {
  let tools = listed(ground, account).await?;

  Ok(mcp_items_of(ground, account, &tools, texts).await)
}

// The account's personal tools as the tool host lists them, or why they were not read.
async fn listed(ground: &Ground, account: &str) -> Result<Vec<Value>, String> {
  crate::personal_apps::listed_tools(ground, account)
    .await
    .map_err(|fault| Refused::from(fault).error)
}

// The MCP servers among the personal tools listed.
async fn mcp_items_of(ground: &Ground, account: &str, tools: &[Value], texts: bool) -> Vec<McpItem> {
  let mut items = Vec::new();
  let plugins = if texts {
    server_plugins(&ground.db, account).await.unwrap_or_default()
  } else {
    BTreeMap::new()
  };

  for tool in tools {
    let (Some(name), Some(key)) = (tool["name"].as_str(), tool["app"].as_str()) else {
      continue;
    };
    let item = |own: bool, title: Option<String>, titles: BTreeMap<String, String>| McpItem {
      name: name.to_owned(),
      key: key.to_owned(),
      own,
      title,
      titles,
    };

    if key.starts_with(OWN_KEY_HEAD) {
      items.push(item(true, first_title(tool), BTreeMap::new()));
      continue;
    }

    // A plugin's MCP server's own key is an MCP server's by that alone; its plugin names its text.
    if key.starts_with(PART_KEY_HEAD) {
      let plugin = plugins.get(key);
      let record = match plugin.and_then(|plugin| Some((company_of(plugin)?, plugin))) {
        Some((company, plugin)) => {
          crate::catalogue::item_of_key(ground, company, plugin, account, name).await
        }
        None => None,
      };

      items.push(match record {
        Some(record) => item(false, Some(record.title), record.titles),
        None => item(false, first_title(tool), BTreeMap::new()),
      });
      continue;
    }

    let Some(company) = company_of(key) else {
      continue;
    };
    let read = (key.to_owned(), name.to_owned(), tool["version"].as_str().unwrap_or_default().to_owned());
    let known = KINDS.lock().unwrap_or_else(std::sync::PoisonError::into_inner).get(&read).cloned();

    if known.as_deref().is_some_and(|kind| kind != MCP) {
      continue;
    }

    if known.is_some() && !texts {
      items.push(item(false, None, BTreeMap::new()));
      continue;
    }

    let Some(record) = crate::catalogue::item_of_key(ground, company, key, account, name).await else {
      continue;
    };

    KINDS
      .lock()
      .unwrap_or_else(std::sync::PoisonError::into_inner)
      .insert(read, record.kind.clone());

    if record.kind == MCP {
      items.push(item(false, Some(record.title), record.titles));
    }
  }

  items
}

fn first_title(tool: &Value) -> Option<String> {
  tool["entries"][0]["title"].as_str().map(str::to_owned)
}

/// Agency's own record of the account's MCP servers (docs/person-nodes.md, 「MCP servers」): each server's name and
/// the key its home copy stands under.
pub async fn recorded_servers<C: ConnectionTrait>(
  db: &C,
  account: &str,
) -> Result<BTreeMap<String, String>, store::Fault> {
  all(
    db,
    r#"SELECT "name", "key" FROM "mcp_servers" WHERE "account" = $1"#,
    vec![account.into()],
  )
  .await?
  .iter()
  .map(|row| Ok((row.try_get("", "name")?, row.try_get("", "key")?)))
  .collect()
}

/// The plugin each of the account's plugin MCP servers came in, by the server's key.
pub async fn server_plugins<C: ConnectionTrait>(
  db: &C,
  account: &str,
) -> Result<BTreeMap<String, String>, store::Fault> {
  all(
    db,
    r#"SELECT "key", "plugin" FROM "mcp_servers" WHERE "account" = $1 AND "plugin" IS NOT NULL"#,
    vec![account.into()],
  )
  .await?
  .iter()
  .map(|row| Ok((row.try_get("", "key")?, row.try_get("", "plugin")?)))
  .collect()
}

/// A plugin's MCP server recorded with the plugin it came in.
pub async fn record_part<C: ConnectionTrait>(
  db: &C,
  account: &str,
  name: &str,
  key: &str,
  plugin: &str,
) -> Result<(), store::Fault> {
  run(
    db,
    r#"INSERT INTO "mcp_servers" ("account", "name", "key", "recorded_at", "plugin") VALUES ($1, $2, $3, $4, $5)
       ON CONFLICT ("account", "name") DO UPDATE SET "key" = EXCLUDED."key", "recorded_at" = EXCLUDED."recorded_at",
                                                     "plugin" = EXCLUDED."plugin""#,
    vec![account.into(), name.into(), key.into(), crate::now_ms().into(), plugin.into()],
  )
  .await?;
  Ok(())
}

/// The account's MCP server of the name recorded under its key, as it is put at home.
pub async fn record_server<C: ConnectionTrait>(
  db: &C,
  account: &str,
  name: &str,
  key: &str,
) -> Result<(), store::Fault> {
  run(
    db,
    r#"INSERT INTO "mcp_servers" ("account", "name", "key", "recorded_at") VALUES ($1, $2, $3, $4)
       ON CONFLICT ("account", "name") DO UPDATE SET "key" = EXCLUDED."key", "recorded_at" = EXCLUDED."recorded_at",
         "plugin" = CASE WHEN "mcp_servers"."key" = EXCLUDED."key" THEN "mcp_servers"."plugin" END"#,
    vec![account.into(), name.into(), key.into(), crate::now_ms().into()],
  )
  .await?;
  Ok(())
}

/// The account's MCP server of the name taken out of the record, as it leaves home or an app stands in its name.
pub async fn forget_server<C: ConnectionTrait>(
  db: &C,
  account: &str,
  name: &str,
) -> Result<(), store::Fault> {
  run(
    db,
    r#"DELETE FROM "mcp_servers" WHERE "account" = $1 AND "name" = $2"#,
    vec![account.into(), name.into()],
  )
  .await?;
  Ok(())
}

// The record made to agree with the tool host's listing: every server listed written, and every row whose key the
// listing holds no tool of taken away.
async fn reconcile(
  ground: &Ground,
  account: &str,
  recorded: &mut BTreeMap<String, String>,
  tools: &[Value],
  items: &[McpItem],
) -> Result<(), store::Fault> {
  let keys: BTreeSet<&str> = tools.iter().filter_map(|tool| tool["app"].as_str()).collect();
  let gone: Vec<String> = recorded
    .iter()
    .filter(|(_, key)| !keys.contains(key.as_str()))
    .map(|(name, _)| name.clone())
    .collect();

  for name in gone {
    forget_server(&ground.db, account, &name).await?;
    recorded.remove(&name);
  }

  for item in items {
    if recorded.get(&item.name) != Some(&item.key) {
      record_server(&ground.db, account, &item.name, &item.key).await?;
      recorded.insert(item.name.clone(), item.key.clone());
    }
  }

  Ok(())
}

/// What a record withholds of the account's MCP servers: their keys, and why the attached ones are among them where
/// they are.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct WithheldMcp {
  pub keys: BTreeSet<String>,
  /// Each plugin's MCP server's key with its plugin's, withheld as well where the plugin's is.
  pub of_plugins: BTreeSet<(String, String)>,
  pub why: Option<String>,
}

/// The keys of the account's MCP servers a record withholds (docs/tools.md, 「The apps a person reaches」), and of the
/// built-in extensions whose tools its holder is held off: every server
/// not attached to its holder, and every one where its line takes no attached MCP server or it names no holder. The
/// servers are agency's record's and the tool host's listing's together, the record made to agree with the listing
/// where it reads; where the listing or the holder's attachments cannot be read, every one the record holds, the
/// attached among them, and why. A supervisor's record in a room's `place` takes what the room takes away and
/// adds, a server added only of the supervisor owner's own account. Agency's own record or the room's settings
/// unread is the error, which withholds every app.
pub async fn withheld_mcp(
  ground: &Ground,
  account: &str,
  holder: Option<&Holder>,
  line: Option<&str>,
  place: Option<&str>,
) -> Result<WithheldMcp, String> {
  let supervisor = holder.filter(|holder| *holder == &Holder::supervisor(&holder.name));
  let room = match (supervisor, place) {
    (Some(holder), Some(place)) => room_changes(ground, &holder.name, place, |own| own.mcp).await?,
    _ => None,
  };
  let mut recorded = recorded_servers(&ground.db, account)
    .await
    .map_err(|why| format!("agency's record of the account's MCP servers was not read: {}", why.detail))?;
  let mut listed_items = Vec::new();
  let mut why = None;

  match listed(ground, account).await {
    Ok(tools) => {
      listed_items = mcp_items_of(ground, account, &tools, false).await;

      if let Err(fault) = reconcile(ground, account, &mut recorded, &tools, &listed_items).await {
        eprintln!(
          "agency: the record of account {account}'s MCP servers was not made to agree with the tool host: {}",
          fault.detail
        );
      }
    }
    Err(fault) => {
      why = Some(format!("the tool host's listing of the account's personal tools was not read: {fault}"));
    }
  }

  // Each server by its name and its key: a name the record and the listing key apart withholds both keys.
  let servers: BTreeSet<(String, String)> = recorded
    .into_iter()
    .chain(listed_items.into_iter().map(|item| (item.name, item.key)))
    .collect();
  // The built-in extensions whose tools the holder is held off, each withheld under its own key
  // (docs/person-nodes.md, 「Built-in skills and MCP tools」).
  let mut held_off: BTreeSet<String> =
    crate::builtins::mcp_held_off(ground, holder).await?.into_iter().collect();

  if let Some(room) = &room {
    for name in room.added(true) {
      held_off.remove(name);
    }

    held_off.extend(room.removed(true).cloned());
  }

  if servers.is_empty() {
    return Ok(WithheldMcp {
      keys: held_off,
      of_plugins: BTreeSet::new(),
      why,
    });
  }

  let takes = line.is_some_and(|line| RUN_LINES.carries(line).takes_attached_mcp());
  let mut attached: BTreeSet<String> = match holder.filter(|_| takes && why.is_none()) {
    Some(holder) => match attached_to(&ground.db, holder).await {
      Ok(rows) => rows
        .into_iter()
        .filter(|(of, kind, _)| of == account && kind == MCP)
        .map(|(_, _, name)| name)
        .collect(),
      Err(fault) => {
        why = Some(format!("the holder's attachments were not read: {}", fault.detail));
        BTreeSet::new()
      }
    },
    None => BTreeSet::new(),
  };

  if let (Some(room), Some(holder)) = (&room, supervisor)
    && takes
    && why.is_none()
  {
    attached.retain(|name| !room.removed(false).any(|removed| removed == name));

    if owner_of(ground, &holder.name).await?.as_deref() == Some(account) {
      attached.extend(room.added(false).cloned());
    }
  }

  let plugins = server_plugins(&ground.db, account)
    .await
    .map_err(|why| format!("agency's record of the account's MCP servers was not read: {}", why.detail))?;
  let of_plugins = servers
    .iter()
    .filter_map(|(_, key)| Some((plugins.get(key)?.clone(), key.clone())))
    .collect();

  Ok(WithheldMcp {
    of_plugins,
    keys: servers
      .into_iter()
      // A plugin's server whose plugin is not known cannot be switched with it, so it is withheld.
      .filter(|(name, key)| {
        !attached.contains(name) || (key.starts_with(PART_KEY_HEAD) && !plugins.contains_key(key))
      })
      .map(|(_, key)| key)
      .chain(held_off)
      .collect(),
    why,
  })
}

// One holder of the account's as its row reads, before what is attached to it.
struct Row {
  kind: &'static str,
  name: String,
  label: Option<String>,
  role: Option<String>,
  line: String,
  /// A supervisor of one room, which the account's listing leaves out.
  bound: bool,
}

// The account's holders: its supervisors, the oldest first, then its role agents by name.
async fn rows(ground: &Ground, account: &str) -> Result<Vec<Row>, Refused> {
  let number: Option<i64> = account.parse().ok();
  let supervisors = all(
    &ground.db,
    r#"SELECT "name", "label", "bound_room_id" FROM "supervisors"
       WHERE "owner_account" = $1 ORDER BY "created_at", "name""#,
    vec![number.into()],
  )
  .await?;
  let agents = all(
    &ground.db,
    r#"SELECT a."name", a."role", r."line" FROM "role_agents" a LEFT JOIN "roles" r ON r."name" = a."role"
       WHERE a."owner_account" = $1 ORDER BY a."name""#,
    vec![number.into()],
  )
  .await?;
  let mut found = Vec::new();

  for row in supervisors {
    found.push(Row {
      kind: SUPERVISOR,
      name: row.try_get("", "name").map_err(Refused::failed)?,
      label: row.try_get::<Option<String>>("", "label").ok().flatten(),
      role: None,
      line: SUPERVISOR_LINE.to_owned(),
      bound: row.try_get::<Option<i64>>("", "bound_room_id").map_err(Refused::failed)?.is_some(),
    });
  }

  for row in agents {
    found.push(Row {
      kind: AGENT,
      name: row.try_get("", "name").map_err(Refused::failed)?,
      label: None,
      role: row.try_get::<Option<String>>("", "role").ok().flatten(),
      line: row.try_get::<Option<String>>("", "line").ok().flatten().unwrap_or_default(),
      bound: false,
    });
  }

  Ok(found)
}

async fn holder_view(
  ground: &Ground,
  account: &str,
  row: &Row,
  sets: &[AttachmentBuiltIn],
  maintainer: bool,
) -> Result<AttachmentHolder, Refused> {
  let carries = RUN_LINES.carries(&row.line);
  let (built_in, built_in_fixed) = match row.kind {
    SUPERVISOR => (crate::builtins::of_supervisor(ground, &row.name, sets).await?, false),
    _ => match crate::role_agents::named(&ground.db, &row.name).await? {
      Some(agent) => (
        crate::builtins::of_agent(ground, &agent, &row.line, sets, maintainer).await?,
        crate::builtins::fixed(ground, &agent).await?,
      ),
      None => (AttachmentBuiltIns::default(), false),
    },
  };
  let mut skills = Vec::new();
  let mut mcp = Vec::new();

  for (of, kind, item) in attached_to(
    &ground.db,
    &Holder {
      kind: row.kind.to_owned(),
      name: row.name.clone(),
    },
  )
  .await?
  {
    if of != account {
      continue;
    }

    if kind == SKILL {
      skills.push(item);
    } else if kind == MCP {
      mcp.push(item);
    }
  }

  Ok(AttachmentHolder {
    kind: row.kind.to_owned(),
    name: row.name.clone(),
    label: row.label.clone(),
    role: row.role.clone(),
    line: row.line.clone(),
    takes: AttachmentTakes {
      skills: carries.takes_attached_skills(),
      mcp: carries.takes_attached_mcp(),
    },
    skills,
    mcp,
    built_in,
    built_in_fixed,
  })
}

// The account's holder a call names: refused where the kind is no holder's, and where the holder is none of the
// account's.
async fn holder_row(
  ground: &Ground,
  account: &str,
  holder_kind: &str,
  holder: &str,
) -> Result<Row, Refused> {
  if holder_kind != SUPERVISOR && holder_kind != AGENT {
    return Err(
      Refused::new(
        StatusCode::BAD_REQUEST,
        format!("{holder_kind} is no holder's kind: supervisor or agent"),
      )
      .with_field("holderKind"),
    );
  }

  let row = rows(ground, account)
    .await?
    .into_iter()
    .find(|row| row.kind == holder_kind && row.name == holder);
  let Some(row) = row else {
    let elsewhere = match holder_kind {
      SUPERVISOR => crate::supervisors::named(&ground.db, holder).await.ok().flatten().is_some(),
      _ => crate::role_agents::named(&ground.db, holder).await.ok().flatten().is_some(),
    };

    return Err(if elsewhere {
      Refused::new(StatusCode::FORBIDDEN, format!("the {holder_kind} {holder} is not the account's"))
        .with_code("forbidden")
    } else {
      Refused::new(StatusCode::NOT_FOUND, format!("no {holder_kind} {holder} stands"))
        .with_code("not-found")
    });
  };

  Ok(row)
}

/// The account's holders, what is attached to each, and the skills and MCP servers that may be.
pub async fn listing(ground: &Ground, account: &str) -> Result<AttachmentList, Refused> {
  let mut holders = Vec::new();
  let sets = crate::builtins::tool_sets(ground).await;
  let maintainer = crate::builtins::maintains(ground, account.parse().ok()).await?;

  for row in rows(ground, account).await?.into_iter().filter(|row| !row.bound) {
    holders.push(holder_view(ground, account, &row, &sets, maintainer).await?);
  }

  let skills = crate::skills::held(&ground.roots.data, account)
    .iter()
    .map(|held| {
      let (title, titles) = held.titles();

      AttachableItem {
        name: held.name.clone(),
        title,
        titles,
        origin: held.origin().to_owned(),
      }
    })
    .collect();
  let mcp = mcp_items(ground, account, true)
    .await
    .map_err(|why| Refused::new(StatusCode::UNPROCESSABLE_ENTITY, why).with_code("app-refused"))?
    .into_iter()
    .map(|item| AttachableItem {
      name: item.name,
      title: item.title,
      titles: item.titles,
      origin: if item.own { "own" } else { "installed" }.to_owned(),
    })
    .collect();

  Ok(AttachmentList {
    holders,
    skills,
    mcp,
    may: None,
  })
}

/// One holder's attached skills and MCP servers set whole: refused where a list is not empty and the holder's line
/// takes none of its kind, where the holder or an item is none of the account's.
pub async fn set(
  ground: &Ground,
  account: &str,
  (holder_kind, holder): (&str, &str),
  skills: &[String],
  mcp: &[String],
) -> Result<AttachmentHolder, Refused> {
  let row = holder_row(ground, account, holder_kind, holder).await?;
  let carries = RUN_LINES.carries(&row.line);

  for (kind, list, takes) in [
    (SKILL, skills, carries.takes_attached_skills()),
    (MCP, mcp, carries.takes_attached_mcp()),
  ] {
    if !list.is_empty() && !takes {
      return Err(
        Refused::new(
          StatusCode::CONFLICT,
          format!("the {} line of {holder} takes no attached {kind}", row.line),
        )
        .with_code("line-takes-none")
        .with_field(if kind == SKILL { "skills" } else { "mcp" }),
      );
    }
  }

  let held_skills: BTreeSet<String> = crate::skills::held(&ground.roots.data, account)
    .into_iter()
    .map(|held| held.name)
    .collect();

  if let Some(missing) = skills.iter().find(|name| !held_skills.contains(*name)) {
    return Err(
      Refused::new(StatusCode::NOT_FOUND, format!("the account holds no skill {missing}"))
        .with_code("not-found"),
    );
  }

  if !mcp.is_empty() {
    let held_mcp: BTreeSet<String> = mcp_items(ground, account, false)
      .await
      .map_err(|why| Refused::new(StatusCode::UNPROCESSABLE_ENTITY, why).with_code("app-refused"))?
      .into_iter()
      .map(|item| item.name)
      .collect();

    if let Some(missing) = mcp.iter().find(|name| !held_mcp.contains(*name)) {
      return Err(
        Refused::new(StatusCode::NOT_FOUND, format!("the account holds no MCP server {missing}"))
          .with_code("not-found"),
      );
    }
  }

  replace(&ground.db, account, (holder_kind, holder), skills, mcp).await?;

  let sets = crate::builtins::tool_sets(ground).await;
  let maintainer = crate::builtins::maintains(ground, account.parse().ok()).await?;

  holder_view(ground, account, &row, &sets, maintainer).await
}

/// What is attached to a holder of `account` replaced by these, written as it is: the names are judged by the
/// caller.
pub async fn replace<C: ConnectionTrait>(
  db: &C,
  account: &str,
  (holder_kind, holder): (&str, &str),
  skills: &[String],
  mcp: &[String],
) -> Result<(), Refused> {
  let now = crate::now_ms();

  run(
    db,
    r#"DELETE FROM "agent_attachments" WHERE "account" = $1 AND "holder_kind" = $2 AND "holder" = $3"#,
    vec![account.into(), holder_kind.into(), holder.into()],
  )
  .await?;

  for (kind, list) in [(SKILL, skills), (MCP, mcp)] {
    for item in list.iter().collect::<BTreeSet<_>>() {
      run(
        db,
        r#"INSERT INTO "agent_attachments" ("account", "holder_kind", "holder", "item_kind", "item", "attached_at")
           VALUES ($1, $2, $3, $4, $5, $6) ON CONFLICT DO NOTHING"#,
        vec![
          account.into(),
          holder_kind.into(),
          holder.into(),
          kind.into(),
          item.clone().into(),
          now.into(),
        ],
      )
      .await?;
    }
  }

  Ok(())
}

/// One holder's built-ins set whole (docs/person-nodes.md, 「Built-in skills and MCP tools」): refused as `set` refuses
/// a holder that is none of the account's, and as the built-ins refuse what they are not handed or a declaration
/// holds fixed.
pub async fn set_built_in(
  ground: &Ground,
  account: &str,
  (holder_kind, holder): (&str, &str),
  asked: &AttachmentBuiltInSet,
) -> Result<(), Refused> {
  let row = holder_row(ground, account, holder_kind, holder).await?;

  match row.kind {
    SUPERVISOR => crate::builtins::set_supervisor(ground, &row.name, asked).await,
    _ => {
      let agent = crate::role_agents::named(&ground.db, &row.name).await?.ok_or_else(|| {
        Refused::new(StatusCode::NOT_FOUND, format!("no agent {holder} stands")).with_code("not-found")
      })?;

      crate::builtins::set_agent(ground, agent, &row.line, asked).await.map(|_| ())
    }
  }
}
