//! An item as one reader sees it, and the list of those they see.

use bmo_agency_client::{
  CatalogueApp, CatalogueApproval, CatalogueCopy, CatalogueList, CatalogueMay, CatalogueNotice,
  CataloguePart, CatalogueReview, CatalogueServer, CatalogueVersion,
};
use policy::organisation::ORGANISATION;
use serde::Deserialize;
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::LazyLock;

use super::{Asked, Fault, Kept, MCP, Place, Reader, adoptable, builtins, kept_json, listed, owners};
use crate::chain;
use crate::places::Ground;

// Whether a target takes the person in.
async fn takes_in(ground: &Ground, asked: &mut Asked, place: &Place, app: &Kept, target: &Value) -> bool {
  let maker_unit = app.unit().unwrap_or_default();

  if target["company"] == true {
    return true;
  }

  if target["team"] == true {
    return place.units.contains(&maker_unit);
  }

  if target["heads"] == true {
    return asked.heads(ground, place.person, maker_unit).await;
  }

  if let Some(person) = target["person"].as_i64().or_else(|| target["person"].as_str()?.parse().ok()) {
    return person == place.person;
  }

  if let Some(unit) = target["unit"].as_i64().or_else(|| target["unit"].as_str()?.parse().ok()) {
    return place.units.contains(&unit);
  }

  if let Some(group) = target["group"]
    .as_i64()
    .map(|id| id.to_string())
    .or_else(|| target["group"].as_str().map(str::to_owned))
  {
    return asked.in_group(ground, place.person, &group).await;
  }

  false
}

// Whether the reader sees the app: its maker, its owner, a head of the maker's home unit, whoever a target takes in,
// whoever holds a copy, and the administrator.
async fn sees(ground: &Ground, asked: &mut Asked, reader: &Reader, app: &Kept) -> bool {
  let Reader::Person(place) = reader else { return true };
  let account = place.person.to_string();

  if app.maker == account || app.owner == account || app.installs.contains_key(&account) {
    return true;
  }

  if asked.heads(ground, place.person, app.unit().unwrap_or_default()).await {
    return true;
  }

  for target in app.targets() {
    if takes_in(ground, asked, place, app, &target).await {
      return true;
    }
  }

  false
}

// The units on the reader's path they head, as the links a turning on or a recall is written at.
pub(super) async fn headed_links(ground: &Ground, asked: &mut Asked, reader: &Reader) -> Vec<String> {
  match reader {
    Reader::Administrator { .. } => vec!["platform".to_owned()],
    Reader::Person(place) => {
      let mut links = Vec::new();

      for unit in &place.units {
        if asked.heads(ground, place.person, *unit).await {
          links.push(format!("unit:{unit}"));
        }
      }

      links
    }
  }
}

fn review_of(value: &Value) -> CatalogueReview {
  CatalogueReview {
    state: value["state"].as_str().unwrap_or("pending").to_owned(),
    report: value["report"].as_str().map(str::to_owned),
    at: value["at"].as_i64(),
  }
}

// The app as the reader sees it, or none where they do not.
pub(super) async fn view(
  ground: &Ground,
  asked: &mut Asked,
  reader: &Reader,
  app: &Kept,
  headed: &[String],
  editable: bool,
) -> Option<CatalogueApp> {
  let latest = app.latest()?;

  if !sees(ground, asked, reader, app).await {
    return None;
  }

  let account = reader.account();
  let person = reader.person();
  let administrator = matches!(reader, Reader::Administrator { .. });
  let copy = app.installs.get(&account);
  let from = copy.and_then(|copy| app.version(&copy.version));
  let update_waiting = copy.is_some_and(|copy| copy.version != latest.version);
  let grown = from.is_some_and(|from| app.grows(from, latest));
  let maker_unit = app.unit().unwrap_or_default();
  let heads_maker = !administrator && asked.heads(ground, person, maker_unit).await;
  let open = app.withdrawn.is_none() && latest.approved();
  let mut may = CatalogueMay::default();

  if reader.member().is_some() {
    let install = asked.flag(ground, person, ORGANISATION.personal_apps.install.key.as_str(), true).await;
    let offered = asked.flag(ground, person, &app.setting("offered"), true).await;

    may.install = copy.is_none() && app.maker != account && open && install && offered;
    may.update = update_waiting && latest.approved();
    may.uninstall = copy.is_some();
    may.clone = from.is_some_and(|from| adoptable(&app.parts(from)));
  }

  if !administrator {
    may.approve = latest.approval.required && latest.approval.by.is_none() && heads_maker;
    may.promote = app.maker == account || app.owner == account || heads_maker;
  }

  may.withdraw = app.withdrawn.is_none() && (administrator || app.maker == account || app.owner == account);
  may.text = editable;
  may.translate = may.text || heads_maker;
  may.recall = headed.to_vec();
  may.turn_on = if open && !administrator { headed.to_vec() } else { Vec::new() };

  let mut parts: Vec<CataloguePart> = app.parts(latest).iter().map(|part| part.wire(&app.key)).collect();

  if parts.iter().any(|part| part.kind == MCP) {
    let mut servers = servers_of(ground, reader.company(), &app.id, &latest.version).await;

    for part in parts.iter_mut().filter(|part| part.kind == MCP) {
      part.server = servers.remove(&part.path);
    }
  }

  let server = parts.first().filter(|_| app.kind == MCP).and_then(|part| part.server.clone());

  Some(CatalogueApp {
    id: app.id.clone(),
    kind: app.kind.clone(),
    key: app.key.clone(),
    name: app.name.clone(),
    title: app.title.clone(),
    description: app.description.clone(),
    language: app.language.clone(),
    titles: app.titles.clone(),
    descriptions: app.descriptions.clone(),
    machine: app.machine.clone(),
    server,
    parts,
    left_out: latest.left_out.clone(),
    listing: app.listing.clone(),
    shared_at: app.shared_at,
    extension: latest.extension.clone(),
    maker: app.maker.clone(),
    owner: app.owner.clone(),
    targets: app.targets(),
    version: latest.version.clone(),
    versions: app
      .versions
      .iter()
      .map(|one| CatalogueVersion {
        version: one.version.clone(),
        shared_at: one.shared_at,
        source_hash: one.source_hash.clone(),
        permissions: one.permissions.wire(),
        memories: one.lessons(),
        review: review_of(&one.review),
        parts: app.parts(one).iter().map(|part| part.wire(&app.key)).collect(),
        left_out: one.left_out.clone(),
      })
      .collect(),
    permissions: latest.permissions.wire(),
    memories: latest.lessons(),
    review: review_of(&latest.review),
    approval: CatalogueApproval {
      required: latest.approval.required,
      approved: latest.approval.by.is_some(),
    },
    installs: app.installs.len() as i64,
    withdrawn: app.withdrawn,
    promotion: app.promotion.clone(),
    installed: copy.map(|copy| CatalogueCopy {
      version: copy.version.clone(),
      how: copy.how.clone(),
    }),
    built_in: false,
    on: None,
    origin: crate::catalogue_github::origin_of(ground, reader.company(), &app.id).await,
    registry_origin: crate::catalogue_registry::origin_of(ground, reader.company(), &app.id).await,
    update_waiting,
    permissions_grown: grown,
    may,
  })
}

// How each MCP server of a version is reached, by its folder, read once off their `mcp.toml`: a version's source never
// changes.
static SERVERS: LazyLock<std::sync::Mutex<BTreeMap<String, Servers>>> = LazyLock::new(Default::default);

type Servers = BTreeMap<String, CatalogueServer>;

// The `[server]` of an MCP server's `mcp.toml`, as the console shows how it is reached.
#[derive(Deserialize)]
struct McpFile {
  server: McpServer,
}

#[derive(Deserialize)]
struct McpServer {
  transport: String,
  #[serde(default)]
  url: Option<String>,
  #[serde(default)]
  auth: Option<String>,
  #[serde(default)]
  header: Option<String>,
  #[serde(default)]
  secret: Option<String>,
  #[serde(default)]
  command: Option<Vec<String>>,
}

/// How an MCP server's `mcp.toml` says it is reached, where it reads.
pub fn server_in(mcp_toml: &str) -> Option<CatalogueServer> {
  let read: McpFile = toml::from_str(mcp_toml).ok()?;
  let server = read.server;

  Some(CatalogueServer {
    transport: server.transport,
    url: server.url,
    auth: server.auth,
    header: server.header,
    secret: server.secret,
    command: server.command,
  })
}

async fn servers_of(ground: &Ground, company: i64, id: &str, version: &str) -> Servers {
  let held = format!("{company}/{id}@{version}");

  if let Some(known) = SERVERS.lock().unwrap_or_else(std::sync::PoisonError::into_inner).get(&held) {
    return known.clone();
  }

  let company = company.to_string();
  let Ok(source) = kept_json(ground, &["source", "--company", &company, id, "--version", version]).await
  else {
    return Servers::new();
  };
  let servers: Servers = source["files"]
    .as_object()
    .into_iter()
    .flatten()
    .filter_map(|(path, text)| {
      let folder = match path.strip_suffix("mcp.toml")? {
        "" => "",
        folder => folder.strip_suffix('/')?,
      };

      Some((folder.to_owned(), server_in(text.as_str()?)?))
    })
    .collect();

  SERVERS
    .lock()
    .unwrap_or_else(std::sync::PoisonError::into_inner)
    .insert(held, servers.clone());
  servers
}

// Every app whose owner left passed to a head of the maker's home unit, the nearest unit up its line holding one
// who has not left; an app whose maker no longer stands in that unit, or whose unit cannot be read, stays.
async fn pass_departed(ground: &Ground, company: i64, apps: &mut [Kept]) {
  let service = crate::apps::service(ground);
  let mut leavers: BTreeMap<String, Option<String>> = BTreeMap::new();

  for app in apps.iter() {
    if app.owner != app.maker || leavers.contains_key(&app.owner) {
      continue;
    }

    let Some(unit) = app.unit() else { continue };
    let Ok(read) = chain::read(&service, &format!("/units/{unit}"), None).await else {
      continue;
    };
    let left = read.body["left"].as_array().is_some_and(|left| {
      left.iter().any(|one| one.as_i64().map(|id| id.to_string()) == Some(app.owner.clone()))
    });

    if !left {
      continue;
    }

    let mut heir = None;
    let mut line: Vec<i64> = read.body["path"]
      .as_array()
      .into_iter()
      .flatten()
      .filter_map(|step| step["id"].as_i64().or_else(|| step.as_i64()))
      .collect();

    if !line.contains(&unit) {
      line.push(unit);
    }

    for step in line.iter().rev() {
      let Ok(step_read) = chain::read(&service, &format!("/units/{step}"), None).await else {
        continue;
      };
      let gone: BTreeSet<i64> = step_read.body["left"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_i64)
        .collect();
      let found = step_read.body["heads"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_i64)
        .find(|head| !gone.contains(head) && head.to_string() != app.owner);

      if let Some(head) = found {
        heir = Some(head.to_string());
        break;
      }
    }

    leavers.insert(app.owner.clone(), heir);
  }

  let company = company.to_string();

  for (leaver, heir) in leavers {
    let Some(heir) = heir else { continue };

    if kept_json(ground, &["pass", "--company", &company, "--from", &leaver, "--to", &heir])
      .await
      .is_ok()
    {
      for app in apps.iter_mut().filter(|app| app.owner == leaver) {
        app.owner = heir.clone();
      }
    }
  }
}

/// The reader's company's catalogue as they see it.
pub async fn list(ground: &Ground, reader: &Reader) -> Result<CatalogueList, Fault> {
  let account = reader.account();
  let (mut apps, seen_at) = listed(ground, reader.company(), Some(&account)).await?;

  pass_departed(ground, reader.company(), &mut apps).await;
  let owned: Vec<(&str, &str)> = apps.iter().map(|app| (app.id.as_str(), app.owner.as_str())).collect();

  owners::file(ground, reader.company(), &owned).await;

  let editable = owners::editable(ground, reader, &apps).await;
  let mut asked = Asked::default();
  let headed = headed_links(ground, &mut asked, reader).await;
  let mut seen = Vec::new();

  for app in &apps {
    let editable = editable.contains(&app.id);

    if let Some(view) = view(ground, &mut asked, reader, app, &headed, editable).await {
      seen.push(view);
    }
  }

  // The platform's own services stand in the store beside what the company shares.
  seen.extend(builtins(ground, &mut asked, reader, &headed).await);

  let since = seen_at.unwrap_or(0);
  let mut notices = Vec::new();

  for app in &seen {
    let at = app.versions.last().map_or(0, |version| version.shared_at);

    if app.may.install && app.maker != account && at > since {
      notices.push(CatalogueNotice {
        kind: "shared".to_owned(),
        app: app.id.clone(),
        at,
      });
    }

    if app.may.update && app.permissions_grown {
      notices.push(CatalogueNotice {
        kind: "update".to_owned(),
        app: app.id.clone(),
        at,
      });
    }

    // An item installed from a repository tells of its own: the store has seen the repository move past the commit
    // the copy is pinned to.
    if app.origin.as_ref().is_some_and(|origin| origin.waiting) {
      notices.push(CatalogueNotice {
        kind: "update".to_owned(),
        app: app.id.clone(),
        at: app.installed.as_ref().map_or(at, |_| at),
      });
    }

    if app.may.approve {
      notices.push(CatalogueNotice {
        kind: "approval".to_owned(),
        app: app.id.clone(),
        at,
      });
    }
  }

  notices.sort_by_key(|notice| std::cmp::Reverse(notice.at));

  Ok(CatalogueList {
    company: reader.company().to_string(),
    ceiling: match reader {
      Reader::Person(place) => place.ceiling.clone(),
      Reader::Administrator { .. } => Vec::new(),
    },
    apps: seen,
    notices,
    seen_at,
  })
}
