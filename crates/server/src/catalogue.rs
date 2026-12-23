//! A person's personal apps shared within their company (docs/person-nodes.md, 「Shared apps」): the company's
//! catalogue at home, kept by `bmo-pocket catalogue` (the tool host's `docs/catalogue.md`), read for each reader as the
//! delegation chain lets them see it; a share judged against the maker's ceiling and reviewed; a copy installed,
//! moved, dropped and adopted on the receiver's PC through its runner — a skill at home, with no PC
//! (docs/person-nodes.md, 「Skills at home」); an app turned on and recalled for a unit; an item's text set or filled
//! in other languages; and each person's copies kept to what the chain and the catalogue say as their PC is heard.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, LazyLock};

use axum::http::StatusCode;
use bmo_agency_client::{
  CatalogueApp, CatalogueApproval, CatalogueCopy, CatalogueIcon, CatalogueLeftOut, CatalogueLinks,
  CatalogueList, CatalogueListing, CatalogueListingEdit, CatalogueMay, CatalogueNotice, CataloguePart,
  CatalogueReview, CatalogueServer, CatalogueSource, CatalogueVersion, PersonalAppPermissions,
};
use bmo_brain_client::DeclaredMemory;
use policy::organisation::ORGANISATION;
use serde::Deserialize;
use serde_json::{Value, json};

use futures_util::stream::{self, StreamExt};
use sea_orm::ConnectionTrait;
use store::{all, run};

use crate::access::Acting;
use crate::chain::{self, Subject};
use crate::control::Refused;
use crate::personal_apps::{self, Fault as AppFault};
use crate::places::Ground;

mod owners;
mod parts;
mod publish;

pub use parts::{Part, review_inputs};
pub use publish::share;

/// Where a share stages the bundle it hands the catalogue, under the data root.
pub(crate) const STAGING: &str = "agency/catalogue";

/// The targets a share names where it names none.
const DEFAULT_TARGETS: [&str; 2] = ["team", "heads"];

/// The kinds of item the catalogue keeps.
pub const APP: &str = "app";
pub const SKILL: &str = "skill";
pub const MCP: &str = "mcp";
pub const PERSONA: &str = "persona";
pub const SYSTEM_PROMPT: &str = "system-prompt";
pub const MEMORY_PACK: &str = "memory-pack";

/// The kinds whose whole is a text an agent is given: nothing of theirs is placed on a PC or written into a folder,
/// and what stands of them stands in a brain or in a prompt while the copy stands.
pub const CONTENT: [&str; 3] = [PERSONA, SYSTEM_PROMPT, MEMORY_PACK];

/// The locales an item's text is written in, each with the language's name a translation is asked in.
pub const LOCALES: [(&str, &str); 4] =
  [("ko", "Korean"), ("en", "English"), ("ja", "Japanese"), ("zh-CN", "Simplified Chinese")];

/// The maker's language where a share names none.
pub(crate) const DEFAULT_LANGUAGE: &str = "en";

/// Why a catalogue's ask was not done.
#[derive(Debug)]
pub enum Fault {
  App(AppFault),
  ScopeWithheld(String),
  OtherCompany(String),
  InstallWithheld,
  NotFound(String),
  Withdrawn(String),
  AwaitingApproval(String),
  NotOffered(String),
  /// A dependency or pack member named by an item has no copy of its own shared with the reader.
  DependencyMissing(String),
  /// A dependency or pack member the reader sees cannot be installed for them, said whole.
  DependencyWithheld(String),
  /// Dependencies or pack members that name one another in a ring, so none could be placed first.
  DependencyCycle(String),
  NameTaken(String),
  Skill(crate::skills::Fault),
  Locked(String),
  Forbidden(String),
  BadRequest(String),
  /// An outside registry refused the call for now, said with its `Retry-After`.
  RateLimited(String),
  Unchecked,
}

impl From<AppFault> for Fault {
  fn from(fault: AppFault) -> Self {
    match fault {
      AppFault::Refused(why) if why.contains("that is no copy of") => Self::NameTaken(why),
      other => Self::App(other),
    }
  }
}

impl From<crate::skills::Fault> for Fault {
  fn from(fault: crate::skills::Fault) -> Self {
    match fault {
      crate::skills::Fault::NameTaken(why) => Self::NameTaken(why),
      crate::skills::Fault::App(fault) => Self::App(fault),
      other => Self::Skill(other),
    }
  }
}

impl From<Fault> for Refused {
  fn from(fault: Fault) -> Self {
    match fault {
      Fault::App(fault) => fault.into(),
      Fault::ScopeWithheld(scope) => Refused::new(
        StatusCode::FORBIDDEN,
        format!("The person's organisation does not let them share with {scope}"),
      )
      .with_code("scope-withheld"),
      Fault::OtherCompany(what) => {
        Refused::new(StatusCode::FORBIDDEN, format!("{what} stands outside the person's company"))
          .with_code("other-company")
      }
      Fault::InstallWithheld => Refused::new(
        StatusCode::FORBIDDEN,
        "The person's organisation does not let them install apps shared with them",
      )
      .with_code("install-withheld"),
      Fault::NotFound(what) => Refused::new(StatusCode::NOT_FOUND, what).with_code("not-found"),
      Fault::Withdrawn(id) => {
        Refused::new(StatusCode::CONFLICT, format!("the app {id} was withdrawn")).with_code("withdrawn")
      }
      Fault::AwaitingApproval(id) => Refused::new(
        StatusCode::CONFLICT,
        format!("the newest version of {id} waits for a head's approval"),
      )
      .with_code("awaiting-approval"),
      Fault::NotOffered(id) => Refused::new(
        StatusCode::FORBIDDEN,
        format!("the person's organisation does not offer the app {id} to them"),
      )
      .with_code("not-offered"),
      Fault::DependencyMissing(why) => {
        Refused::new(StatusCode::CONFLICT, why).with_code("dependency-missing")
      }
      Fault::DependencyWithheld(why) => {
        Refused::new(StatusCode::FORBIDDEN, why).with_code("dependency-withheld")
      }
      Fault::DependencyCycle(why) => Refused::new(StatusCode::CONFLICT, why).with_code("dependency-cycle"),
      Fault::NameTaken(why) => Refused::new(StatusCode::CONFLICT, why).with_code("name-taken"),
      Fault::Skill(fault) => fault.into(),
      Fault::Locked(why) => Refused::new(StatusCode::CONFLICT, why).with_code("locked"),
      Fault::Forbidden(why) => Refused::new(StatusCode::FORBIDDEN, why).with_code("forbidden"),
      Fault::BadRequest(why) => Refused::new(StatusCode::BAD_REQUEST, why),
      Fault::RateLimited(why) => Refused::new(StatusCode::TOO_MANY_REQUESTS, why).with_code("rate-limited"),
      Fault::Unchecked => crate::organisation::unchecked(),
    }
  }
}

/// What a version asks for beyond the app's own folders.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
pub struct Asks {
  #[serde(default)]
  pub network: Vec<String>,
  #[serde(default)]
  pub secrets: Vec<String>,
}

impl Asks {
  /// Whether this asks for anything `before` did not.
  pub fn grows_over(&self, before: &Self) -> bool {
    self.network.iter().any(|one| !before.network.contains(one))
      || self.secrets.iter().any(|one| !before.secrets.contains(one))
  }

  fn wire(&self) -> PersonalAppPermissions {
    PersonalAppPermissions {
      network: self.network.clone(),
      secrets: self.secrets.clone(),
    }
  }
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct KeptApproval {
  required: bool,
  #[serde(default)]
  by: Option<String>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct KeptVersion {
  version: String,
  source_hash: String,
  permissions: Asks,
  #[serde(default)]
  parts: Vec<Part>,
  #[serde(default)]
  memories: Vec<Value>,
  #[serde(default)]
  extension: Option<bmo_agency_client::CatalogueExtension>,
  shared_at: i64,
  review: Value,
  approval: KeptApproval,
  #[serde(default)]
  left_out: Vec<CatalogueLeftOut>,
}

impl KeptVersion {
  // The memory pack as a screen shows it, each lesson the tool host kept; one out of shape is left out, as the
  // brain would take none of it.
  fn lessons(&self) -> Vec<bmo_agency_client::CatalogueLesson> {
    self
      .memories
      .iter()
      .filter_map(|lesson| serde_json::from_value(lesson.clone()).ok())
      .collect()
  }

  fn approved(&self) -> bool {
    !self.approval.required || self.approval.by.is_some()
  }
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct KeptCopy {
  version: String,
  how: String,
}

/// An app's record as the catalogue keeps it (the tool host's `docs/catalogue.md`, 「An app's record」).
#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Kept {
  id: String,
  #[serde(default = "app_kind")]
  kind: String,
  key: String,
  name: String,
  title: String,
  description: String,
  #[serde(default)]
  language: Option<String>,
  #[serde(default)]
  titles: BTreeMap<String, String>,
  #[serde(default)]
  descriptions: BTreeMap<String, String>,
  #[serde(default)]
  machine: Vec<String>,
  maker: String,
  owner: String,
  unit: String,
  targets: Value,
  versions: Vec<KeptVersion>,
  #[serde(default)]
  withdrawn: Option<i64>,
  #[serde(default)]
  installs: BTreeMap<String, KeptCopy>,
  #[serde(default)]
  promotion: Option<Value>,
  #[serde(default)]
  listing: CatalogueListing,
  /// When it was first shared.
  #[serde(default)]
  shared_at: i64,
}

fn app_kind() -> String {
  APP.to_owned()
}

/// What the catalogue's record of a key says of the item of a name it holds: its kind and its text.
#[derive(Clone, Debug)]
pub struct Facts {
  pub kind: String,
  pub title: String,
  pub titles: BTreeMap<String, String>,
}

/// The item of that name in the record of the company's catalogue standing for the key, where one does: as the
/// account's installed version says it, else the newest version holding it.
pub async fn item_of_key(
  ground: &Ground,
  company: &str,
  key: &str,
  account: &str,
  name: &str,
) -> Option<Facts> {
  let company: i64 = company.parse().ok()?;
  let (apps, _) = listed(ground, company, None).await.ok()?;
  let app = apps.into_iter().find(|app| app.key == key)?;
  let installed = app.installs.get(account).and_then(|copy| app.version(&copy.version));
  let held = installed.into_iter().chain(app.versions.iter().rev()).find_map(|version| {
    let parts = app.parts(version);
    let alone = parts.len() == 1;

    parts
      .into_iter()
      .find(|part| part.name == name && part.on_pc())
      .map(|part| (part, alone))
  });
  let (kind, own) = match held {
    // An item alone is the plugin, whose text its publisher sets.
    Some((part, alone)) => (part.kind, (!alone).then_some(part.titles)),
    None => (app.kind, None),
  };
  let (title, titles) = match own {
    Some(titles) => {
      let language = app.language.as_deref().unwrap_or(DEFAULT_LANGUAGE);
      let title = titles.get(language).or_else(|| titles.values().next()).cloned();

      (title.unwrap_or_else(|| name.to_owned()), titles)
    }
    None => (app.title, app.titles),
  };

  Some(Facts {
    kind,
    title,
    titles,
  })
}

impl Kept {
  fn latest(&self) -> Option<&KeptVersion> {
    self.versions.last()
  }

  fn version(&self, name: &str) -> Option<&KeptVersion> {
    self.versions.iter().find(|one| one.version == name)
  }

  fn unit(&self) -> Option<i64> {
    self.unit.parse().ok()
  }

  fn setting(&self, setting: &str) -> String {
    format!("app.{}.{setting}", self.key)
  }

  fn targets(&self) -> Vec<Value> {
    self.targets.as_array().cloned().unwrap_or_default()
  }
}

/// Where a person stands: their company, the units from it down to their home unit, and the targets their chain
/// lets them share with.
#[derive(Clone, Debug)]
pub struct Place {
  pub person: i64,
  pub company: i64,
  pub units: Vec<i64>,
  pub ceiling: Vec<String>,
}

impl Place {
  pub(crate) fn home(&self) -> i64 {
    self.units.last().copied().unwrap_or(self.company)
  }
}

/// Who reads a catalogue: a person of the company, or the administrator, naming the company, and a member of it as
/// well where it is the company their home unit stands in, `member` their place there.
#[derive(Clone, Debug)]
pub enum Reader {
  Person(Place),
  Administrator {
    account: i64,
    company: i64,
    member: Option<Place>,
  },
}

impl Reader {
  /// Where the reader stands as a member of the company read: a person's place, or the administrator's in their own
  /// company; none for the administrator reading another.
  pub fn member(&self) -> Option<&Place> {
    match self {
      Self::Person(place) => Some(place),
      Self::Administrator { member, .. } => member.as_ref(),
    }
  }

  pub(crate) fn company(&self) -> i64 {
    match self {
      Self::Person(place) => place.company,
      Self::Administrator { company, .. } => *company,
    }
  }

  pub(crate) fn person(&self) -> i64 {
    match self {
      Self::Person(place) => place.person,
      Self::Administrator { account, .. } => *account,
    }
  }

  /// The account key the reader's copies, pieces and switches are recorded under.
  pub fn account(&self) -> String {
    self.person().to_string()
  }
}

fn units_in(path: &[String]) -> Vec<i64> {
  path.iter().filter_map(|link| link.strip_prefix("unit:")?.parse().ok()).collect()
}

fn key_of_scope() -> &'static str {
  ORGANISATION.personal_apps.share_scope.key.as_str()
}

/// Where the person stands, as their chain's path for the share scope names it, and the scope it resolves.
pub async fn place_of(ground: &Ground, person: i64) -> Result<Place, Fault> {
  let answer = chain::resolve(&crate::apps::service(ground), key_of_scope(), Subject::Person(person))
    .await
    .map_err(|_| Fault::Unchecked)?
    .ok_or(Fault::Unchecked)?;
  let units = units_in(&chain::path_of(&answer));
  let company = *units.first().ok_or_else(|| Fault::OtherCompany(format!("the person {person}")))?;
  let ceiling = answer["value"]
    .as_array()
    .map(|keys| keys.iter().filter_map(Value::as_str).map(str::to_owned).collect())
    .unwrap_or_else(|| DEFAULT_TARGETS.iter().map(|key| (*key).to_owned()).collect());

  Ok(Place {
    person,
    company,
    units,
    ceiling,
  })
}

// The units from a unit's company down to it, as its chain's path names them.
async fn unit_path(ground: &Ground, unit: i64) -> Result<Vec<i64>, Fault> {
  let answer = chain::resolve(&crate::apps::service(ground), key_of_scope(), Subject::Unit(unit))
    .await
    .map_err(|_| Fault::Unchecked)?
    .ok_or_else(|| Fault::NotFound(format!("no unit {unit} stands")))?;

  Ok(units_in(&chain::path_of(&answer)))
}

/// The reader a call names: a platform administrator, as the account service's relations answer, for the company
/// asked, else the person where they stand.
pub async fn reader(ground: &Ground, account: &str, company: Option<i64>) -> Result<Reader, Fault> {
  let person: i64 = account.parse().map_err(|_| Fault::BadRequest(format!("{account:?} is no account")))?;

  if crate::relations::is_admin(ground, person).await.map_err(|_| Fault::Unchecked)? {
    // A company named is read, and none named reads as an empty one; where it is the company the administrator's home
    // unit stands in, they read it as a member of it as well.
    let company = company.unwrap_or(0);
    let member = if company == 0 {
      None
    } else {
      place_of(ground, person).await.ok().filter(|place| place.company == company)
    };

    return Ok(Reader::Administrator {
      account: person,
      company,
      member,
    });
  }

  place_of(ground, person).await.map(Reader::Person)
}

// The words of `bmo-pocket catalogue` answered as JSON.
async fn kept_json(ground: &Ground, words: &[&str]) -> Result<Value, Fault> {
  let mut all = vec!["catalogue"];

  all.extend_from_slice(words);

  let said = personal_apps::pocket(ground, &all).await?;

  serde_json::from_str(said.trim())
    .map_err(|why| Fault::App(AppFault::Refused(format!("the catalogue's answer does not read: {why}"))))
}

async fn listed(
  ground: &Ground,
  company: i64,
  reader: Option<&str>,
) -> Result<(Vec<Kept>, Option<i64>), Fault> {
  let company = company.to_string();
  let mut words = vec!["list", "--company", company.as_str()];

  if let Some(reader) = reader {
    words.extend(["--reader", reader]);
  }

  let read = kept_json(ground, &words).await?;
  let apps = read["apps"]
    .as_array()
    .into_iter()
    .flatten()
    .filter_map(|app| serde_json::from_value(app.clone()).ok())
    .collect();

  Ok((apps, read["seenAt"].as_i64()))
}

async fn one(ground: &Ground, company: i64, id: &str) -> Result<Kept, Fault> {
  let company = company.to_string();
  let read = kept_json(ground, &["show", "--company", &company, id])
    .await
    .map_err(|_| Fault::NotFound(format!("the catalogue holds no app {id}")))?;

  serde_json::from_value(read)
    .map_err(|why| Fault::App(AppFault::Refused(format!("the app {id}'s record does not read: {why}"))))
}

// What a reader's judgement asks of the chain more than once in one reading, kept for that reading alone.
#[derive(Default)]
struct Asked {
  heads: BTreeMap<i64, bool>,
  groups: BTreeMap<String, bool>,
  flags: BTreeMap<String, Result<Option<Value>, ()>>,
}

impl Asked {
  // Whether the person heads the unit, as the chain answers a unit's link to its writers alone.
  async fn heads(&mut self, ground: &Ground, person: i64, unit: i64) -> bool {
    if let Some(known) = self.heads.get(&unit) {
      return *known;
    }

    let heads = crate::organisation::heads(ground, Acting::Person(person), key_of_scope(), unit)
      .await
      .unwrap_or(false);

    self.heads.insert(unit, heads);
    heads
  }

  // Whether the person is one of the group's members, as the chain answers the group to its company.
  async fn in_group(&mut self, ground: &Ground, person: i64, group: &str) -> bool {
    if let Some(known) = self.groups.get(group) {
      return *known;
    }

    let read =
      chain::read(&crate::apps::service(ground), &format!("/chain/groups/{group}"), Some(person)).await;
    let member = read.is_ok_and(|read| {
      read.ok()
        && read.body["members"]
          .as_array()
          .is_some_and(|members| members.iter().any(|one| one.as_i64() == Some(person)))
    });

    self.groups.insert(group.to_owned(), member);
    member
  }

  // A kind resolved for the person, its answer whole; an error where the chain did not answer.
  async fn resolved(&mut self, ground: &Ground, person: i64, key: &str) -> Result<Option<Value>, ()> {
    if let Some(known) = self.flags.get(key) {
      return known.clone();
    }

    let answer = chain::resolve(&crate::apps::service(ground), key, Subject::Person(person))
      .await
      .map_err(|why| eprintln!("agency: {key} was not resolved for person {person}: {why}"));

    self.flags.insert(key.to_owned(), answer.clone());
    answer
  }

  // A flag resolved for the person, `fallback` where the chain says nothing; a chain that does not answer allows
  // nothing, whatever the fallback.
  async fn flag(&mut self, ground: &Ground, person: i64, key: &str, fallback: bool) -> bool {
    self
      .resolved(ground, person, key)
      .await
      .is_ok_and(|answer| chain::flag(answer.as_ref(), fallback))
  }
}

// A flag resolved for the person, for a road of the store's outside this module.
pub(crate) async fn flagged(ground: &Ground, person: i64, key: &str, fallback: bool) -> bool {
  Asked::default().flag(ground, person, key, fallback).await
}

/// An item's newest version as the company's catalogue holds it.
pub(crate) struct Newest {
  pub key: String,
  pub version: String,
  pub source_hash: String,
  pub withdrawn: bool,
}

pub(crate) async fn newest_of(ground: &Ground, company: i64, id: &str) -> Option<Newest> {
  let app = one(ground, company, id).await.ok()?;
  let latest = app.latest()?;

  Some(Newest {
    version: latest.version.clone(),
    source_hash: latest.source_hash.clone(),
    withdrawn: app.withdrawn.is_some(),
    key: app.key,
  })
}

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
async fn headed_links(ground: &Ground, asked: &mut Asked, reader: &Reader) -> Vec<String> {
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
async fn view(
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

  let mut parts: Vec<CataloguePart> = app.parts(latest).iter().map(Part::wire).collect();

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
        parts: app.parts(one).iter().map(Part::wire).collect(),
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

/// One built-in extension as the tool host's record gives it (the tool host's `docs/catalogue.md`,
/// 「Built-in extensions」).
#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Built {
  name: String,
  publisher: String,
  title: String,
  description: String,
  language: String,
  #[serde(default)]
  titles: BTreeMap<String, String>,
  #[serde(default)]
  descriptions: BTreeMap<String, String>,
  #[serde(default)]
  icon_svg: Option<String>,
  #[serde(default)]
  icon_name: Option<String>,
  #[serde(default)]
  categories: Vec<String>,
  #[serde(default)]
  repository: Option<String>,
  #[serde(default)]
  version: Option<String>,
  #[serde(default)]
  engines: BTreeMap<String, String>,
  #[serde(default)]
  dependencies: Vec<String>,
  #[serde(default)]
  contributes: BTreeMap<String, Vec<String>>,
  #[serde(default)]
  about: BTreeMap<String, BTreeMap<String, String>>,
  #[serde(default)]
  memories: Vec<bmo_agency_client::CatalogueLesson>,
  service: String,
  #[serde(default)]
  category: Option<String>,
  #[serde(default)]
  details: BTreeMap<String, String>,
  #[serde(default)]
  links: CatalogueLinks,
  #[serde(default)]
  developer: Option<String>,
  #[serde(default)]
  registered_at: i64,
}

impl Built {
  // What it contributes as the items it holds, each with what the tool host told of it. A name two points of one
  // kind list is one item.
  fn parts(&self) -> Vec<CataloguePart> {
    let mut parts: Vec<CataloguePart> = Vec::new();

    for (point, kind) in BUILT_POINTS {
      for name in self.contributes.get(point).into_iter().flatten() {
        let said = self.about.get(point).and_then(|ones| ones.get(name));
        let descriptions = said
          .map(|said| (self.language.clone(), said.clone()))
          .into_iter()
          .collect::<BTreeMap<_, _>>();

        match parts.iter_mut().find(|held| held.kind == kind && held.name == *name) {
          Some(held) if held.descriptions.is_empty() => held.descriptions = descriptions,
          Some(_) => {}
          None => parts.push(CataloguePart {
            kind: kind.to_owned(),
            name: name.clone(),
            descriptions,
            ..CataloguePart::default()
          }),
        }
      }
    }

    parts
  }

  fn listing(&self) -> CatalogueListing {
    let icon = (self.icon_svg.is_some() || self.icon_name.is_some()).then(|| CatalogueIcon {
      svg: self.icon_svg.clone(),
      name: self.icon_name.clone().filter(|_| self.icon_svg.is_none()),
    });

    CatalogueListing {
      category: self.category.clone(),
      details: self.details.clone(),
      icon,
      links: self.links.clone(),
      developer: self.developer.clone(),
    }
  }
}

// The point a kind is listed under, and what a service names there.
const BUILT_POINTS: [(&str, &str); 7] = [
  ("apps", APP),
  ("tools", APP),
  ("skills", SKILL),
  ("mcp_servers", MCP),
  ("personas", PERSONA),
  ("system_prompts", SYSTEM_PROMPT),
  ("memory_packs", MEMORY_PACK),
];

// The platform's own services as the store lists them: what the tool host holds of each built-in, with the switch
// standing where the chain says it does for the reader (docs/person-nodes.md, 「Built-in extensions」).
async fn builtins(
  ground: &Ground,
  asked: &mut Asked,
  reader: &Reader,
  headed: &[String],
) -> Vec<CatalogueApp> {
  let Ok(said) = personal_apps::pocket(ground, &["extension", "list"]).await else {
    return Vec::new();
  };
  let Ok(standing) = serde_json::from_str::<Vec<Built>>(&said) else {
    return Vec::new();
  };
  let person = reader.person();
  let administrator = matches!(reader, Reader::Administrator { .. });
  let mut seen = Vec::new();

  for one in standing {
    let on = asked.flag(ground, person, &format!("app.{}.on", one.name), true).await;
    let kind = BUILT_POINTS
      .iter()
      .find(|(point, _)| one.contributes.get(*point).is_some_and(|ones| !ones.is_empty()))
      .map_or(APP, |(_, kind)| *kind);
    let mut may = CatalogueMay::default();

    if !administrator {
      may.turn_on_own = true;
      may.turn_on = headed.to_vec();
    }

    seen.push(CatalogueApp {
      id: format!("{}-{}", one.publisher, one.name),
      kind: kind.to_owned(),
      key: one.name.clone(),
      name: one.name.clone(),
      title: one.title.clone(),
      description: one.description.clone(),
      language: Some(one.language.clone()),
      titles: one.titles.clone(),
      descriptions: one.descriptions.clone(),
      machine: Vec::new(),
      server: None,
      parts: one.parts(),
      left_out: Vec::new(),
      listing: one.listing(),
      shared_at: one.registered_at,
      extension: Some(bmo_agency_client::CatalogueExtension {
        publisher: Some(one.publisher.clone()),
        version: one.version.clone(),
        icon_svg: one.icon_svg.clone(),
        icon_name: one.icon_name.clone(),
        categories: if one.categories.is_empty() { vec![kind.to_owned()] } else { one.categories.clone() },
        repository: one.repository.clone(),
        engines: one.engines.clone(),
        dependencies: one.dependencies.clone(),
        pack: Vec::new(),
        contributes: one.contributes.clone(),
        about: one.about.clone(),
      }),
      maker: one.service.clone(),
      owner: one.service.clone(),
      targets: Vec::new(),
      version: one.version.clone().unwrap_or_default(),
      versions: Vec::new(),
      permissions: PersonalAppPermissions {
        network: Vec::new(),
        secrets: Vec::new(),
      },
      memories: one.memories.clone(),
      review: CatalogueReview {
        state: "written".to_owned(),
        report: None,
        at: None,
      },
      approval: CatalogueApproval {
        required: false,
        approved: true,
      },
      installs: 0,
      withdrawn: None,
      promotion: None,
      installed: None,
      built_in: true,
      on: Some(on),
      origin: None,
      registry_origin: None,
      update_waiting: false,
      permissions_grown: false,
      may,
    });
  }

  seen
}

/// The built-in of that name as the reader sees it, or not found where no service declared it.
pub async fn builtin(ground: &Ground, reader: &Reader, name: &str) -> Result<CatalogueApp, Fault> {
  let mut asked = Asked::default();
  let headed = headed_links(ground, &mut asked, reader).await;

  builtins(ground, &mut asked, reader, &headed)
    .await
    .into_iter()
    .find(|one| one.name == name)
    .ok_or_else(|| Fault::NotFound(format!("the store holds no built-in extension {name}")))
}

/// A built-in switched off or on for the reader themselves, or for a unit they head: the app's own setting on the
/// chain, which gates its screens and the tools that stand under its key (docs/person-nodes.md,
/// 「Built-in extensions」).
pub async fn switch_builtin(
  ground: &Ground,
  reader: &Reader,
  name: &str,
  unit: Option<i64>,
  on: bool,
) -> Result<CatalogueApp, Fault> {
  let Some(place) = reader.member() else {
    return Err(Fault::Forbidden(
      "the administrator switches no built-in extension of a company".to_owned(),
    ));
  };
  let link = match unit {
    Some(unit) => link_of(ground, reader, Some(unit)).await?,
    None => format!("person:{}", place.person),
  };

  write_link(
    ground,
    reader,
    &format!("app.{name}.on"),
    &link,
    Value::Bool(on),
    if unit.is_some() { "inherit" } else { "raise" },
  )
  .await?;

  builtin(ground, reader, name).await
}

// The app as the reader sees it, or not found where they do not.
async fn seen_app(ground: &Ground, reader: &Reader, id: &str) -> Result<(Kept, CatalogueApp), Fault> {
  let app = one(ground, reader.company(), id).await?;
  let mut asked = Asked::default();
  let headed = headed_links(ground, &mut asked, reader).await;
  let editable = !owners::editable(ground, reader, std::slice::from_ref(&app)).await.is_empty();
  let view = view(ground, &mut asked, reader, &app, &headed, editable)
    .await
    .ok_or_else(|| Fault::NotFound(format!("the catalogue holds no app {id}")))?;

  Ok((app, view))
}

/// One app as the reader sees it.
pub async fn entry(ground: &Ground, reader: &Reader, id: &str) -> Result<CatalogueApp, Fault> {
  seen_app(ground, reader, id).await.map(|(_, view)| view)
}

/// A version's source, for a reader who sees the app.
pub async fn source(
  ground: &Ground,
  reader: &Reader,
  id: &str,
  version: Option<&str>,
) -> Result<CatalogueSource, Fault> {
  seen_app(ground, reader, id).await?;

  let company = reader.company().to_string();
  let mut words = vec!["source", "--company", company.as_str(), id];

  if let Some(version) = version {
    words.extend(["--version", version]);
  }

  let read = kept_json(ground, &words).await?;

  serde_json::from_value(read)
    .map_err(|why| Fault::App(AppFault::Refused(format!("the source does not read: {why}"))))
}

// What a target needs of the maker's ceiling: each scope it reaches beyond, refused where it stands outside the
// maker's company.
async fn needs(
  ground: &Ground,
  asked: &mut Asked,
  maker: &Place,
  target: &Value,
) -> Result<BTreeSet<String>, Fault> {
  let one = |scope: &str| Ok(BTreeSet::from([scope.to_owned()]));
  let home = maker.home();

  for scope in ["team", "heads", "company"] {
    if target[scope] == true {
      return one(scope);
    }
  }

  let number = |field: &str| target[field].as_i64().or_else(|| target[field].as_str()?.parse().ok());

  if let Some(person) = number("person") {
    let theirs = place_of(ground, person)
      .await
      .map_err(|_| Fault::OtherCompany(format!("the person {person}")))?;

    if theirs.company != maker.company {
      return Err(Fault::OtherCompany(format!("the person {person}")));
    }

    if theirs.home() == home {
      return one("team");
    }

    let heads = crate::organisation::heads(ground, Acting::Person(person), key_of_scope(), home)
      .await
      .unwrap_or(false);

    return one(if heads { "heads" } else { "company" });
  }

  if let Some(unit) = number("unit") {
    let path = unit_path(ground, unit).await?;

    if path.first() != Some(&maker.company) {
      return Err(Fault::OtherCompany(format!("the unit {unit}")));
    }

    return one(if path.contains(&home) { "team" } else { "company" });
  }

  if let Some(group) = number("group") {
    let read =
      chain::read(&crate::apps::service(ground), &format!("/chain/groups/{group}"), Some(maker.person))
        .await
        .map_err(|_| Fault::Unchecked)?;

    if !read.ok() {
      return Err(Fault::OtherCompany(format!("the group {group}")));
    }

    let mut all = BTreeSet::new();

    for member in read.body["members"].as_array().into_iter().flatten().filter_map(Value::as_i64) {
      let target = json!({ "person": member });

      all.extend(Box::pin(needs(ground, asked, maker, &target)).await?);
    }

    return Ok(all);
  }

  Err(Fault::BadRequest(format!(
    "{target} is no target: team, heads, company, a person, a group or a unit"
  )))
}

/// Files who owns a plugin an install from outside shared.
pub(crate) async fn file_owner(ground: &Ground, company: i64, id: &str, owner: &str) {
  owners::file(ground, company, &[(id, owner)]).await;
}

// The app offered to its maker's company alone: the platform's rule naming the company, written in the maker's
// name, whom the account service lets write that one rule as they share their app, so no other company's people
// are offered it.
pub(crate) async fn offer_to_company(
  ground: &Ground,
  key: &str,
  company: i64,
  maker: i64,
) -> Result<(), Fault> {
  let rules = json!([{ "who": format!("unit:{company}"), "value": true }]);
  let written = chain::write_rules(
    &crate::apps::service(ground),
    &format!("app.{key}.offered"),
    "platform",
    maker,
    rules,
  )
  .await
  .map_err(|_| Fault::Unchecked)?;

  if written.ok() { Ok(()) } else { Err(Fault::Unchecked) }
}

/// The review asked once a version is kept, in the background, its report written onto the version: each item it
/// holds reviewed on its own, the report failed where any one was.
pub(crate) fn spawn_review(
  ground: &Arc<Ground>,
  company: i64,
  maker: Option<i64>,
  id: &str,
  version: &str,
) {
  let ground = ground.clone();
  let (id, version) = (id.to_owned(), version.to_owned());

  tokio::spawn(async move {
    let (state, report) = match reviewed(&ground, company, maker, &id, &version).await {
      Ok(report) => ("written", report),
      Err(why) => ("failed", why),
    };

    write_review(&ground, &company.to_string(), &id, &version, state, &report).await;
  });
}

// How many of a version's items are reviewed at once.
const REVIEWS_AT_ONCE: usize = 3;

async fn reviewed(
  ground: &Ground,
  company: i64,
  maker: Option<i64>,
  id: &str,
  version: &str,
) -> Result<String, String> {
  let said = |fault: Fault| Refused::from(fault).error;
  let (_, files) = source_files(ground, &company.to_string(), id, version).await.map_err(said)?;
  let app = one(ground, company, id).await.map_err(said)?;
  let kept = app.version(version).ok_or_else(|| format!("the app {id} has no version {version}"))?;
  let inputs = review_inputs(&app.parts(kept), &kept.permissions, kept.memories.len(), &files);
  let supervisor = &crate::translate::reviewer(ground, maker).await?;
  let reports: Vec<(String, Result<String, String>)> = stream::iter(inputs)
    .map(|(heading, input)| async move {
      (heading, crate::translate::review_app(ground, supervisor, &input).await)
    })
    .buffered(REVIEWS_AT_ONCE)
    .collect()
    .await;

  if let [(_, only)] = reports.as_slice() {
    return only.clone();
  }

  let failed = reports.iter().any(|(_, report)| report.is_err());
  let joined = reports
    .into_iter()
    .map(|(heading, report)| format!("## {heading}\n\n{}", report.unwrap_or_else(|why| why)))
    .collect::<Vec<_>>()
    .join("\n\n");

  if failed { Err(joined) } else { Ok(joined) }
}

/// A review's report written onto its version; one that cannot be written is said and left pending.
pub(crate) async fn write_review(
  ground: &Ground,
  company: &str,
  id: &str,
  version: &str,
  state: &str,
  report: &str,
) {
  let file = ground
    .roots
    .data
    .join(STAGING)
    .join(format!("review-{id}-{version}-{}.txt", crate::now_ms()));
  let written = std::fs::create_dir_all(file.parent().unwrap_or(&ground.roots.data))
    .and_then(|()| std::fs::write(&file, report));

  if written.is_ok() {
    let report_file = file.to_string_lossy().into_owned();

    if let Err(why) = kept_json(
      ground,
      &[
        "review",
        "--company",
        company,
        id,
        "--version",
        version,
        "--state",
        state,
        "--report",
        &report_file,
      ],
    )
    .await
    {
      eprintln!("catalogue: the review of {id} {version} was not written: {}", Refused::from(why).error);
    }
  }

  let _ = std::fs::remove_file(&file);
}

/// Whether a review's report lets an item from an outside registry be installed: its last line is
/// `Verdict: install`. A report ending on anything else refuses.
pub fn review_installs(report: &str) -> bool {
  let last = report.lines().rev().find(|line| !line.trim().is_empty()).unwrap_or_default();

  last.replace(['*', '_', '`'], "").trim().eq_ignore_ascii_case("verdict: install")
}

/// What a shared item's review is handed (docs/launch-lines.md, 「The app review」): a first line naming its
/// kind, what it asks for beyond its own folders, how many lessons its memory pack leaves in its receivers' agents'
/// brains, then each file of its source under a line naming its path — for a skill its `SKILL.md` and its reference
/// files, for an MCP server its `mcp.toml` and its code, and `memory.toml` where it carries a pack.
pub fn review_input(kind: &str, asks: &Asks, lessons: usize, files: &Value) -> String {
  let named = |list: &[String]| if list.is_empty() { "none".to_owned() } else { list.join(", ") };
  let (first, whose) = match kind {
    SKILL => ("The item is a skill: instructions an agent's program reads.", "skill"),
    MCP => ("The item is an MCP server: a server an agent's program reaches as tools.", "server"),
    PERSONA => (
      "The item is a persona: an agent's character, stood in the brain of whoever installs it and taken away with their copy.",
      "persona",
    ),
    SYSTEM_PROMPT => (
      "The item is a system prompt: words added to the installer's own instruction layer while their copy stands.",
      "prompt",
    ),
    MEMORY_PACK => (
      "The item is a memory pack: lessons stood in the brains of whoever installs it, and let go with their copy.",
      "pack",
    ),
    _ => (
      "The item is an app: a personal tool built and run on each receiver's PC.",
      "app's manifest",
    ),
  };
  let pack = match lessons {
    0 => "It carries no memory pack.".to_owned(),
    count => format!(
      "Its memory pack, memory.toml, leaves {count} lesson{} in the brain of every agent a receiver owns.",
      if count == 1 { "" } else { "s" }
    ),
  };
  let mut input = format!(
    "{first}\nThe {whose} asks for the network at: {}.\nIt asks to be handed the secrets: {}.\n{pack}\n",
    named(&asks.network),
    named(&asks.secrets)
  );

  for (path, text) in files.as_object().into_iter().flatten() {
    input.push_str(&format!("\n=== {path} ===\n{}\n", text.as_str().unwrap_or_default()));
  }

  input
}

// A version's source as the catalogue keeps it, and the files it carries.
async fn source_files(
  ground: &Ground,
  company: &str,
  app: &str,
  version: &str,
) -> Result<(Value, BTreeMap<String, String>), Fault> {
  let source = kept_json(ground, &["source", "--company", company, app, "--version", version]).await?;
  let files = serde_json::from_value(source["files"].clone())
    .map_err(|why| Fault::App(AppFault::Refused(format!("the source does not read: {why}"))))?;

  Ok((source, files))
}

// The hold every change of an account's copy of a plugin is made under, its items placed or dropped one at a time.
fn plugin_hold(account: &str, id: &str) -> Arc<tokio::sync::Mutex<()>> {
  personal_apps::hold(account, &format!("plugin:{id}"))
}

// The account's copy moved onto a version, every item it holds placed and what it holds no more dropped; `how` is
// `self` or `unit`. A name already taken or a PC not connected places nothing; a first install that fails takes back
// what it placed, and a failed update stays as it stands until it is asked again. `seen` is the installed version the
// caller decided on: where the copy has moved since, nothing is done.
async fn install_version(
  ground: &Ground,
  account: &str,
  app: &Kept,
  version: &str,
  how: &str,
  company: i64,
  seen: Option<&str>,
) -> Result<(), Fault> {
  let held = plugin_hold(account, &app.id);
  let _held = held.lock().await;
  // Read again under the hold: another change of this copy may have ended since the caller read it.
  let app = &one(ground, company, &app.id).await?;

  if app.installs.get(account).map(|copy| copy.version.as_str()) != seen {
    return Ok(());
  }

  let kept = app
    .version(version)
    .ok_or_else(|| Fault::NotFound(format!("the app {} has no version {version}", app.id)))?;
  let parts = app.parts(kept);

  parts::check_names(ground, account, app, &parts).await?;

  let before = parts::standing(ground, account, app).await?;
  let moved = async {
    let company = company.to_string();

    // A memory pack places nothing, so a plugin of one alone needs no source.
    if parts.iter().any(|part| part.kind != MEMORY_PACK) {
      let (source, files) = source_files(ground, &company, &app.id, version).await?;
      let hash = source["sourceHash"].as_str().unwrap_or_default();
      let mut ordered: Vec<&Part> = parts.iter().collect();

      // The PC's items first: theirs are the places likeliest to refuse.
      ordered.sort_by_key(|part| !part.on_pc());

      for part in ordered {
        parts::place(ground, account, app, part, version, &files, hash).await?;
      }
    }

    for part in before.iter().filter(|old| !parts.iter().any(|part| part.same(old))) {
      parts::drop(ground, account, part).await?;
    }

    forget_pieces(ground, account, &app.key, &parts::pieces(app, &parts)).await;

    let installed = [
      "install",
      "--company",
      company.as_str(),
      app.id.as_str(),
      "--account",
      account,
      "--version",
      version,
      "--how",
      how,
    ];

    kept_json(ground, &installed).await.map(|_| ())
  }
  .await;

  if moved.is_err() && !app.installs.contains_key(account) {
    take_back(ground, account, app, &before).await;
  }

  moved
}

// What a first install placed before it failed, taken away; what cannot be is said, and the first failure stands.
async fn take_back(ground: &Ground, account: &str, app: &Kept, before: &[Part]) {
  let said = |fault: Fault| {
    eprintln!(
      "catalogue: {account}'s install of {} was not taken back whole: {}",
      app.id,
      Refused::from(fault).error
    )
  };

  match parts::standing(ground, account, app).await {
    Ok(standing) => {
      for part in standing.iter().filter(|part| !before.iter().any(|old| old.same(part))) {
        if let Err(why) = parts::drop(ground, account, part).await {
          said(why);
        }
      }
    }
    Err(why) => said(why),
  }

  forget_pieces(ground, account, &app.key, &[]).await;
}

// A copy taken off the account whole and let go in the catalogue.
async fn drop_copy(ground: &Ground, account: &str, app: &Kept, company: i64) -> Result<(), Fault> {
  let held = plugin_hold(account, &app.id);
  let _held = held.lock().await;
  // Read again under the hold, so what a version shared since holds goes too.
  let app = &one(ground, company, &app.id).await?;

  for part in parts::standing(ground, account, app).await? {
    parts::drop(ground, account, &part).await?;
  }

  forget_pieces(ground, account, &app.key, &[]).await;
  kept_json(ground, &["uninstall", "--company", &company.to_string(), &app.id, "--account", account])
    .await?;
  Ok(())
}

// Whether a copy of these items holds any to take as one's own: nothing of a content item stands on a PC or as a home
// skill.
fn adoptable(parts: &[Part]) -> bool {
  parts.iter().any(|part| !CONTENT.contains(&part.kind.as_str()))
}

// The person's own link of the app's `on` written, refused where a lock above holds it.
async fn write_own(ground: &Ground, app: &Kept, person: i64, value: Value) -> Result<(), Fault> {
  let answered = chain::write_value(
    &crate::apps::service(ground),
    &app.setting("on"),
    &format!("person:{person}"),
    person,
    value,
  )
  .await
  .map_err(|_| Fault::Unchecked)?;

  match answered.status {
    status if (200..300).contains(&status) => Ok(()),
    409 => Err(Fault::Locked(format!(
      "the person's organisation keeps the app {} as it set it",
      app.id
    ))),
    403 => Err(Fault::Forbidden(format!("the app {} is not the person's to switch", app.id))),
    _ => Err(Fault::Unchecked),
  }
}

// Whether the person's own link of the app's `on` is theirs to change now.
async fn own_is_open(ground: &Ground, app: &Kept, person: i64) -> Result<(), Fault> {
  let read =
    chain::entry(&crate::apps::service(ground), &app.setting("on"), &format!("person:{person}"), person)
      .await
      .map_err(|_| Fault::Unchecked)?;

  if read.ok() && read.body["writable"] == false {
    return Err(Fault::Locked(format!("the person's organisation keeps the app {} on for them", app.id)));
  }

  Ok(())
}

/// The app's newest version installed for the reader, with everything it stands for: its declared dependencies and
/// the members of its pack, each resolved as the reader sees it and placed for them, the whole refused with a clear
/// reason where one of them cannot be installed (docs/person-nodes.md, 「Installing one」).
pub async fn install(ground: &Ground, reader: &Reader, id: &str) -> Result<CatalogueApp, Fault> {
  let Some(place) = reader.member() else {
    return Err(Fault::Forbidden(
      "the administrator installs no shared app of a company they are no member of".to_owned(),
    ));
  };
  let (app, view) = seen_app(ground, reader, id).await?;
  let latest = app.latest().ok_or_else(|| Fault::NotFound(format!("the app {id} has no version")))?;

  if view.installed.is_some() {
    return Ok(view);
  }

  if app.withdrawn.is_some() {
    return Err(Fault::Withdrawn(id.to_owned()));
  }

  if !latest.approved() {
    return Err(Fault::AwaitingApproval(id.to_owned()));
  }

  let mut asked = Asked::default();

  if !asked
    .flag(ground, place.person, ORGANISATION.personal_apps.install.key.as_str(), true)
    .await
  {
    return Err(Fault::InstallWithheld);
  }

  if !asked.flag(ground, place.person, &app.setting("offered"), true).await {
    return Err(Fault::NotOffered(id.to_owned()));
  }

  let account = reader.account();

  // Resolve every dependency and pack member before any copy is placed, so a member that cannot be installed leaves
  // nothing of the item behind. Each is named `<publisher>.<name>` and found among the apps the reader sees by that
  // publisher and name — a shared app carries the `{account}-{name}` id, not the `{publisher}-{name}` a built-in
  // shares, so the publisher a dependency names is read off the target's own manifest.
  let resolver = members_of(ground, reader).await?;
  let members = needing(&resolver, ground, &mut asked, place.person, &account, &app).await?;

  for one in members.iter().chain([&app]) {
    if let Some(version) = one.latest() {
      parts::check_names(ground, &account, one, &one.parts(version)).await?;
    }
  }

  for member in &members {
    let Some(version) = member.latest() else {
      continue;
    };

    install_version(ground, &account, member, &version.version, "self", place.company, None).await?;
    settle_one(ground, &account, place.company, &member.id).await;
    write_own(ground, member, place.person, Value::Bool(true)).await?;
  }

  install_version(ground, &account, &app, &latest.version, "self", place.company, None).await?;
  settle_one(ground, &account, place.company, &app.id).await;
  write_own(ground, &app, place.person, Value::Bool(true)).await?;
  entry(ground, reader, id).await
}

/// The apps the reader sees, indexed by the `publisher` and `name` a dependency names. A dependency is
/// `<publisher>.<name>`, the publisher being the name an item's own manifest gives it — not the account the record
/// answers to, which is what a shared app's id carries — so this is how a named member is found. An item naming no
/// publisher is indexed under none and so named by no dependency.
async fn members_of(ground: &Ground, reader: &Reader) -> Result<BTreeMap<(String, String), Kept>, Fault> {
  let account = reader.account();
  let (apps, _) = listed(ground, reader.company(), Some(&account)).await?;
  let mut resolver = BTreeMap::new();

  for kept in apps {
    let publisher = kept
      .latest()
      .and_then(|version| version.extension.as_ref())
      .and_then(|one| one.publisher.clone());

    if let Some(publisher) = publisher {
      resolver.insert((publisher, kept.name.clone()), kept);
    }
  }

  Ok(resolver)
}

/// Every dependency and pack member `app` stands for, and each of theirs in turn, in an order that names a needed
/// item before the item that needs it, leaving out the ones the reader already holds. Each member is looked up in
/// `resolver` by its `<publisher>` and `name`: an item no copy of which is shared with the reader, has no version,
/// was withdrawn, waits for approval or is not offered refuses the whole before anything is placed; members that
/// name one another in a ring — an item naming itself among them — are refused as a cycle (docs/person-nodes.md,
/// 「Installing one」).
async fn needing(
  resolver: &BTreeMap<(String, String), Kept>,
  ground: &Ground,
  asked: &mut Asked,
  person: i64,
  account: &str,
  app: &Kept,
) -> Result<Vec<Kept>, Fault> {
  // A post-order walk over the need-graph: `Enter` reads one item's members and queues them, `Exit` adds the item to
  // the answer once its members are added, so a member stands before its dependent. `open` holds the items on the
  // path now walked, so a member leading back onto it is a cycle; `done` holds every item queued, so a member shared
  // by two dependents (a diamond) is walked once.
  enum Walk {
    Enter(Kept),
    Exit(Kept),
  }

  let mut order = Vec::new();
  let mut done: BTreeSet<String> = BTreeSet::new();
  let mut open: BTreeSet<String> = BTreeSet::new();
  let mut stack = vec![Walk::Exit(app.clone()), Walk::Enter(app.clone())];

  while let Some(walk) = stack.pop() {
    match walk {
      Walk::Exit(one) => {
        open.remove(&one.id);

        if one.id != app.id && !one.installs.contains_key(account) {
          order.push(one);
        }
      }
      Walk::Enter(one) => {
        open.insert(one.id.clone());
        let Some(extension) = one.latest().and_then(|version| version.extension.as_ref()) else {
          continue;
        };

        for member in extension.dependencies.iter().chain(extension.pack.iter()) {
          let (publisher, name) = match member.split_once('.') {
            Some((publisher, name)) => (publisher.to_owned(), name.to_owned()),
            None => {
              return Err(Fault::DependencyMissing(format!(
                "the app {} names the member {member}, which is no <publisher>.<name>",
                one.id
              )));
            }
          };

          // Found among the apps the reader sees, or it is no item shared with them and cannot be installed.
          let Some(seen) = resolver.get(&(publisher, name)).cloned() else {
            return Err(Fault::DependencyMissing(format!(
              "the app {} needs {member}, which is no item shared with you",
              one.id
            )));
          };

          if open.contains(&seen.id) {
            return Err(Fault::DependencyCycle(format!(
              "the app {} needs {member}, which leads back to an app that needs it",
              one.id
            )));
          }

          if done.contains(&seen.id) {
            continue;
          }

          done.insert(seen.id.clone());

          if !seen.installs.contains_key(account) {
            let Some(version) = seen.latest() else {
              return Err(Fault::DependencyMissing(format!(
                "the app {} needs {member}, which has no version",
                one.id
              )));
            };

            if seen.withdrawn.is_some() {
              return Err(Fault::DependencyWithheld(format!(
                "the app {} needs {member}, which was withdrawn",
                one.id
              )));
            }

            if !version.approved() {
              return Err(Fault::DependencyWithheld(format!(
                "the app {} needs {member}, whose newest version waits for a head's approval",
                one.id
              )));
            }

            if !asked.flag(ground, person, &seen.setting("offered"), true).await {
              return Err(Fault::DependencyWithheld(format!(
                "the app {} needs {member}, which is not offered to you",
                one.id
              )));
            }
          }

          stack.push(Walk::Exit(seen.clone()));
          stack.push(Walk::Enter(seen));
        }
      }
    }
  }

  Ok(order)
}

/// The reader's copy moved onto the newest version, what it asks for confirmed by asking.
pub async fn update(ground: &Ground, reader: &Reader, id: &str) -> Result<CatalogueApp, Fault> {
  let Some(place) = reader.member() else {
    return Err(Fault::Forbidden(
      "the administrator holds no copy in a company they are no member of".to_owned(),
    ));
  };
  // An item installed from a repository is read from it again first: what its ref stands on now is shared as a new
  // version, and the copy then moves onto it as any copy does.
  crate::catalogue_github::share_newest(ground, reader, id).await?;
  crate::catalogue_registry::share_newest(ground, reader, id).await?;
  let (app, _) = seen_app(ground, reader, id).await?;
  let account = reader.account();
  let copy = app
    .installs
    .get(&account)
    .ok_or_else(|| Fault::NotFound(format!("the person holds no copy of {id}")))?;
  let latest = app.latest().ok_or_else(|| Fault::NotFound(format!("the app {id} has no version")))?;

  if !latest.approved() {
    return Err(Fault::AwaitingApproval(id.to_owned()));
  }

  if copy.version != latest.version {
    install_version(ground, &account, &app, &latest.version, &copy.how, place.company, Some(&copy.version))
      .await?;
    settle_one(ground, &account, place.company, &app.id).await;
  }

  entry(ground, reader, id).await
}

// The reader's place, the app and their account, where they are a member holding a copy of it.
async fn held_copy<'a>(
  ground: &Ground,
  reader: &'a Reader,
  id: &str,
) -> Result<(&'a Place, Kept, String), Fault> {
  let Some(place) = reader.member() else {
    return Err(Fault::Forbidden(
      "the administrator holds no copy in a company they are no member of".to_owned(),
    ));
  };
  let (app, _) = seen_app(ground, reader, id).await?;
  let account = reader.account();

  if !app.installs.contains_key(&account) {
    return Err(Fault::NotFound(format!("the person holds no copy of {id}")));
  }

  Ok((place, app, account))
}

/// The reader's copy dropped, their own link of the app's `on` turned off so a unit's turning on brings it not back.
pub async fn uninstall(ground: &Ground, reader: &Reader, id: &str) -> Result<CatalogueApp, Fault> {
  let (place, app, account) = held_copy(ground, reader, id).await?;

  own_is_open(ground, &app, place.person).await?;
  write_own(ground, &app, place.person, Value::Bool(false)).await?;
  drop_copy(ground, &account, &app, place.company).await?;
  settle_one(ground, &account, place.company, &app.id).await;
  entry(ground, reader, id).await
}

/// The reader's copy adopted as their own: every item of it that can be, its content pieces let go, and no update
/// reaches it again.
pub async fn adopt(ground: &Ground, reader: &Reader, id: &str) -> Result<CatalogueApp, Fault> {
  let (place, app, account) = held_copy(ground, reader, id).await?;
  let copy = app.installs.get(&account).and_then(|copy| app.version(&copy.version));

  if !copy.is_some_and(|copy| adoptable(&app.parts(copy))) {
    return Err(Fault::Forbidden(format!("{id} holds nothing to adopt as one's own")));
  }

  own_is_open(ground, &app, place.person).await?;
  personal_apps::may_make(ground, &account).await?;

  let held = plugin_hold(&account, &app.id);
  let _held = held.lock().await;
  let app = one(ground, place.company, &app.id).await?;
  let mut standing = parts::standing(ground, &account, &app).await?;

  // The PC is asked for once and its items adopted first, so one not connected leaves every item as it was.
  standing.sort_by_key(|part| !part.on_pc());

  let runner = match standing.iter().any(Part::on_pc) {
    true => Some(personal_apps::runner(ground, &account).await?),
    false => None,
  };

  for part in standing {
    match &runner {
      Some(runner) if part.on_pc() => {
        let adopted =
          personal_apps::ask(runner, &json!({ "owner": account, "adopt": { "tool": part.name } })).await?;

        personal_apps::expect(&adopted, "adopted")?;
        personal_apps::put(ground, &account, &part.name).await?;
      }
      _ => crate::skills::adopt(&ground.roots.data, &account, &part.name)?,
    }
  }

  forget_pieces(ground, &account, &app.key, &[]).await;
  write_own(ground, &app, place.person, Value::Bool(false)).await?;
  kept_json(
    ground,
    &["uninstall", "--company", &place.company.to_string(), &app.id, "--account", &account],
  )
  .await?;
  settle_one(ground, &account, place.company, &app.id).await;
  entry(ground, reader, id).await
}

// A link the reader writes at: one the listing names for them.
async fn link_of(ground: &Ground, reader: &Reader, unit: Option<i64>) -> Result<String, Fault> {
  let mut asked = Asked::default();
  let headed = headed_links(ground, &mut asked, reader).await;
  let link = match (reader, unit) {
    (Reader::Administrator { .. }, None) => "platform".to_owned(),
    (_, Some(unit)) => format!("unit:{unit}"),
    (Reader::Person(_), None) => return Err(Fault::BadRequest("a head names the unit".to_owned())),
  };

  if headed.contains(&link) || matches!(reader, Reader::Administrator { .. }) {
    Ok(link)
  } else {
    Err(Fault::Forbidden(format!("the person heads no {link} of theirs")))
  }
}

/// Whether the organisation asks a head to approve what its people share, read for the person sharing: an item
/// reaching the shelf by any road stands under the same word (docs/person-nodes.md, 「Shared apps」).
pub(crate) async fn share_reviewed(ground: &Ground, person: i64) -> bool {
  let mut asked = Asked::default();

  asked
    .flag(ground, person, ORGANISATION.personal_apps.share_review.key.as_str(), false)
    .await
}

async fn write_link(
  ground: &Ground,
  reader: &Reader,
  key: &str,
  link: &str,
  value: Value,
  delegation: &str,
) -> Result<(), Fault> {
  let service = crate::apps::service(ground);
  let caller = reader.person();
  let judged = |answered: chain::Answered| match answered.status {
    status if (200..300).contains(&status) => Ok(()),
    409 => Err(Fault::Locked(format!("a link above {link} holds the setting {key}"))),
    403 => Err(Fault::Forbidden(format!("the person does not write {link}"))),
    _ => Err(Fault::Unchecked),
  };

  judged(
    chain::write_value(&service, key, link, caller, value)
      .await
      .map_err(|_| Fault::Unchecked)?,
  )?;
  judged(
    chain::write_delegation(&service, key, link, caller, delegation)
      .await
      .map_err(|_| Fault::Unchecked)?,
  )
}

// The people standing under a unit, as its subtree answers its head.
async fn members_under(ground: &Ground, unit: i64, head: i64) -> Vec<String> {
  let Ok(read) =
    chain::read(&crate::apps::service(ground), &format!("/units/{unit}/subtree"), Some(head)).await
  else {
    return Vec::new();
  };
  let mut people = BTreeSet::new();

  for one in read.body["units"].as_array().into_iter().flatten() {
    for member in one["members"].as_array().into_iter().flatten() {
      if member["left"] != true
        && let Some(user) = member["user"].as_i64()
      {
        people.insert(user.to_string());
      }
    }

    for head in one["heads"].as_array().into_iter().flatten() {
      if let Some(user) = head["user"].as_i64() {
        people.insert(user.to_string());
      }
    }
  }

  people.into_iter().collect()
}

/// The app turned on or off for a unit the reader heads, locked below where they ask; each member's copy is kept
/// after.
pub async fn switch_unit(
  ground: &Arc<Ground>,
  reader: &Reader,
  id: &str,
  unit: i64,
  on: bool,
  lock: bool,
) -> Result<CatalogueApp, Fault> {
  let (app, view) = seen_app(ground, reader, id).await?;
  let link = link_of(ground, reader, Some(unit)).await?;

  if on && (app.withdrawn.is_some() || !view.approval.approved && view.approval.required) {
    return Err(if app.withdrawn.is_some() {
      Fault::Withdrawn(id.to_owned())
    } else {
      Fault::AwaitingApproval(id.to_owned())
    });
  }

  if on {
    write_link(ground, reader, &app.setting("offered"), &link, Value::Null, "inherit").await?;
  }

  write_link(
    ground,
    reader,
    &app.setting("on"),
    &link,
    Value::Bool(on),
    if lock { "lock" } else { "inherit" },
  )
  .await?;
  spawn_keep(ground, members_under(ground, unit, reader.person()).await);
  entry(ground, reader, id).await
}

/// The app recalled at a unit the reader heads, or at the platform for the administrator: its `offered` off and
/// locked there, and each copy under it taken away as its PC is reached.
pub async fn recall(
  ground: &Arc<Ground>,
  reader: &Reader,
  id: &str,
  unit: Option<i64>,
) -> Result<CatalogueApp, Fault> {
  let (app, view) = seen_app(ground, reader, id).await?;
  let link = link_of(ground, reader, unit).await?;

  write_link(ground, reader, &app.setting("offered"), &link, Value::Bool(false), "lock").await?;

  // At the platform, the rule offering it to its company goes too, since a rule stands over its link's own word.
  if link == "platform" {
    let answered = chain::write_rules(
      &crate::apps::service(ground),
      &app.setting("offered"),
      "platform",
      reader.person(),
      json!([]),
    )
    .await
    .map_err(|_| Fault::Unchecked)?;

    if !answered.ok() {
      return Err(Fault::Unchecked);
    }
  }

  let people = match unit {
    Some(unit) => members_under(ground, unit, reader.person()).await,
    None => app.installs.keys().cloned().collect(),
  };

  spawn_keep(ground, people);
  Ok(entry(ground, reader, id).await.unwrap_or(view))
}

/// The app withdrawn by its owner, its maker or the administrator.
pub async fn withdraw(ground: &Ground, reader: &Reader, id: &str) -> Result<CatalogueApp, Fault> {
  let (_, view) = seen_app(ground, reader, id).await?;

  if !view.may.withdraw {
    return Err(Fault::Forbidden(format!("the app {id} is not the person's to withdraw")));
  }

  kept_json(ground, &["withdraw", "--company", &reader.company().to_string(), id]).await?;
  entry(ground, reader, id).await
}

/// A version approved by a head of the maker's home unit.
pub async fn approve(
  ground: &Ground,
  reader: &Reader,
  id: &str,
  version: &str,
) -> Result<CatalogueApp, Fault> {
  let (app, view) = seen_app(ground, reader, id).await?;

  if !view.may.approve || app.version(version).is_none() {
    return Err(Fault::Forbidden(format!(
      "the version {version} of {id} is not the person's to approve"
    )));
  }

  let by = reader.account();

  kept_json(
    ground,
    &[
      "approve",
      "--company",
      &reader.company().to_string(),
      id,
      "--version",
      version,
      "--by",
      &by,
    ],
  )
  .await?;
  entry(ground, reader, id).await
}

/// The request to make the app a platform app.
pub async fn promote(
  ground: &Ground,
  reader: &Reader,
  id: &str,
  note: &str,
) -> Result<CatalogueApp, Fault> {
  let (_, view) = seen_app(ground, reader, id).await?;

  if !view.may.promote {
    return Err(Fault::Forbidden(format!("the app {id} is not the person's to put forward")));
  }

  let by = reader.account();

  kept_json(
    ground,
    &["promote", "--company", &reader.company().to_string(), id, "--by", &by, "--note", note],
  )
  .await?;
  entry(ground, reader, id).await
}

// One locale's text written on the record, marked as a translation's where `machine` says so; the locale cleared where
// no title is given.
async fn write_text(
  ground: &Ground,
  company: i64,
  id: &str,
  locale: &str,
  text: Option<(&str, &str, Option<&str>)>,
  machine: bool,
) -> Result<(), Fault> {
  let company = company.to_string();
  let mut words = vec!["text", "--company", company.as_str(), id, "--locale", locale];

  match text {
    Some((title, description, details)) => {
      words.extend(["--title", title, "--description", description]);

      if let Some(details) = details {
        words.extend(["--details", details]);
      }

      if machine {
        words.push("--machine");
      }
    }
    None => words.push("--clear"),
  }

  kept_json(ground, &words).await.map(|_| ())
}

fn locale_named(locale: &str) -> Result<&'static str, Fault> {
  LOCALES
    .iter()
    .find(|(one, _)| *one == locale)
    .map(|(_, language)| *language)
    .ok_or_else(|| Fault::BadRequest(format!("{locale} is no locale: ko, en, ja or zh-CN")))
}

/// One locale's text set by the plugin's owner, its machine mark taken away; the locale cleared where no title
/// and no description are given.
pub async fn text(
  ground: &Ground,
  reader: &Reader,
  id: &str,
  locale: &str,
  title: Option<&str>,
  description: Option<&str>,
) -> Result<CatalogueApp, Fault> {
  seen_app(ground, reader, id).await?;
  locale_named(locale)?;
  owners::may_edit(ground, reader, id).await?;

  let text = match (title, description) {
    (None, None) => None,
    (title, description) => Some((title.unwrap_or_default(), description.unwrap_or_default(), None)),
  };

  write_text(ground, reader.company(), id, locale, text, false).await?;
  entry(ground, reader, id).await
}

/// What a publisher sets of a plugin's listing written on the record, with no new version.
pub async fn set_listing(
  ground: &Ground,
  reader: &Reader,
  id: &str,
  edit: &CatalogueListingEdit,
) -> Result<CatalogueApp, Fault> {
  seen_app(ground, reader, id).await?;
  owners::may_edit(ground, reader, id).await?;

  let file = publish::Staged::write(ground, "listing", &json!(edit).to_string())?;
  let company = reader.company().to_string();

  kept_json(ground, &["listing", "--company", &company, id, "--listing", &file.path()]).await?;
  entry(ground, reader, id).await
}

/// Each locale of the four the item holds no title in filled by `translate`, from the maker's title, description and
/// long description, and written with the machine mark (docs/person-nodes.md, 「Shared apps」); a locale a
/// translation wrote that lacks the long description is given it, and one whose translation fails is left out.
/// `translate` is handed the language's name and the text, and answers the translation.
pub async fn fill_languages<F, Done>(
  ground: &Ground,
  reader: &Reader,
  id: &str,
  translate: F,
) -> Result<CatalogueApp, Fault>
where
  F: Fn(&'static str, String) -> Done,
  Done: std::future::Future<Output = Result<String, String>>,
{
  let (app, view) = seen_app(ground, reader, id).await?;

  if !view.may.translate {
    return Err(Fault::Forbidden(format!("the languages of {id} are not the person's to fill")));
  }

  let own = app.language.as_deref().unwrap_or(DEFAULT_LANGUAGE);
  let long = app.listing.details.get(own);

  // A locale's text holds a title and a description, so a plugin with no one-line description has nothing to fill.
  if app.description.trim().is_empty() {
    return entry(ground, reader, id).await;
  }

  for (locale, language) in LOCALES {
    let held = app.titles.get(locale);
    let details_missing = long.is_some() && !app.listing.details.contains_key(locale);
    let ours = app.machine.iter().any(|one| one == locale);

    if app.language.as_deref() == Some(locale) || (held.is_some() && !(ours && details_missing)) {
      continue;
    }

    let filled: Result<(String, String, Option<String>), String> = async {
      let (title, description) = match held {
        Some(title) => (title.clone(), app.descriptions.get(locale).cloned().unwrap_or_default()),
        None => (
          translate(language, app.title.clone()).await?,
          translate(language, app.description.clone()).await?,
        ),
      };
      let details = match long.filter(|_| details_missing) {
        Some(long) => Some(translate(language, long.clone()).await?),
        None => None,
      };

      Ok((title, description, details))
    }
    .await;

    match filled {
      Ok((title, description, details)) => {
        let text = (title.trim(), description.trim(), details.as_deref().map(str::trim));

        write_text(ground, reader.company(), id, locale, Some(text), true).await?;
      }
      Err(why) => eprintln!("catalogue: {id} was not translated into {language}: {why}"),
    }
  }

  entry(ground, reader, id).await
}

/// The language a plugin's plain text is written in.
pub(crate) async fn language_of(ground: &Ground, company: i64, id: &str) -> Result<String, Fault> {
  let app = one(ground, company, id).await?;

  Ok(app.language.unwrap_or_else(|| DEFAULT_LANGUAGE.to_owned()))
}

/// The reader's looking at what was shared with them kept as now.
pub async fn seen(ground: &Ground, reader: &Reader) -> Result<i64, Fault> {
  let read = kept_json(
    ground,
    &["seen", "--company", &reader.company().to_string(), "--account", &reader.account()],
  )
  .await?;

  Ok(read["at"].as_i64().unwrap_or_default())
}

/// Every company's requests to make an app a platform app.
pub async fn promotions(ground: &Ground) -> Result<Value, Fault> {
  kept_json(ground, &["promotions"]).await
}

// One keeping of an account's copies at a time: a keeping asked while one runs waits for it, then keeps again.
static KEEPING: LazyLock<std::sync::Mutex<BTreeMap<String, Arc<tokio::sync::Mutex<()>>>>> =
  LazyLock::new(Default::default);

/// The account whose copies are kept again as an agent's brain is born (docs/supervisors.md, 「Adding and removing
/// a supervisor」): its owner's, where the brain was newly made, so a memory pack no holder could stand before the
/// account owned a brain stands in it; none where the brain was kept, is not deployed or failed, or it has no owner.
pub fn kept_on_birth(birth: bmo_agency_client::BrainBirth, owner: Option<i64>) -> Option<String> {
  (birth == bmo_agency_client::BrainBirth::Made)
    .then_some(owner)
    .flatten()
    .map(|owner| owner.to_string())
}

/// The accounts' copies kept in the background, each account's keepings one at a time (「keep」); what fails is
/// logged, since nobody waits on it.
pub fn spawn_keep(ground: &Arc<Ground>, accounts: Vec<String>) {
  for account in accounts {
    let ground = ground.clone();

    tokio::spawn(async move {
      if let Err(why) = keep(&ground, &account).await {
        eprintln!("catalogue: the copies of account {account} were not kept: {why}");
      }
    });
  }
}

/// The person's copies kept to what the chain and the catalogue say (docs/person-nodes.md, 「Keeping the copies」):
/// a copy no longer offered taken away, one on an older version moved where the newest asks for nothing more, and one
/// a unit turned on for them installed where they hold none. Nothing of an app or an MCP server is done where their PC
/// has no runner; their skills stand at home and are kept whatever their PC is.
pub async fn keep(ground: &Ground, account: &str) -> Result<(), String> {
  let held = KEEPING
    .lock()
    .unwrap_or_else(std::sync::PoisonError::into_inner)
    .entry(account.to_owned())
    .or_default()
    .clone();
  let _held = held.lock().await;

  keep_now(ground, account).await
}

async fn keep_now(ground: &Ground, account: &str) -> Result<(), String> {
  let said = |fault: Fault| Refused::from(fault).error;
  let person: i64 = account.parse().map_err(|_| format!("{account} is no person's account"))?;
  let pc = personal_apps::runner(ground, account).await.is_ok();

  let place = place_of(ground, person).await.map_err(said)?;
  let (apps, _) = listed(ground, place.company, None).await.map_err(said)?;
  let mut asked = Asked::default();
  let may_install = asked.flag(ground, person, ORGANISATION.personal_apps.install.key.as_str(), true).await;

  for app in &apps {
    let Some(latest) = app.latest() else { continue };
    let copy = app.installs.get(account);
    let from = copy.and_then(|copy| app.version(&copy.version));
    // A copy is taken away only on the chain's word that the app is no longer offered, never on its silence.
    let Ok(offered) = asked.resolved(ground, person, &app.setting("offered")).await else {
      continue;
    };
    let offered = chain::flag(offered.as_ref(), true);
    // Nothing that stands or would stand on the PC is touched while it is not heard.
    let on_pc = |version: &KeptVersion| app.parts(version).iter().any(Part::on_pc);
    let needs_pc = match copy {
      // A recall waits for the PC only where all the copy holds is there: a skill or a prompt goes whatever it is.
      Some(_) if !offered => from.is_some_and(|from| app.parts(from).iter().all(Part::on_pc)),
      Some(_) => from.is_some_and(on_pc) || on_pc(latest),
      None => on_pc(latest),
    };

    if needs_pc && !pc {
      continue;
    }

    let done = match copy {
      Some(_) if !offered => drop_copy(ground, account, app, place.company).await,
      Some(copy) if copy.version != latest.version && latest.approved() => {
        if from.is_none_or(|from| app.grows(from, latest)) {
          Ok(())
        } else {
          install_version(
            ground,
            account,
            app,
            &latest.version,
            &copy.how,
            place.company,
            Some(&copy.version),
          )
          .await
        }
      }
      Some(_) => Ok(()),
      None => {
        let on = asked.resolved(ground, person, &app.setting("on")).await.ok().flatten();
        let by_unit = on.as_ref().is_some_and(|on| {
          on["value"] == true && on["from"].as_str().is_some_and(|from| from.starts_with("unit:"))
        });

        if by_unit && offered && may_install && app.withdrawn.is_none() && latest.approved() {
          install_version(ground, account, app, &latest.version, "unit", place.company, None).await
        } else {
          Ok(())
        }
      }
    };

    if let Err(fault) = done {
      eprintln!("catalogue: {account}'s copy of {} was not kept: {}", app.id, said(fault));
    }
  }

  // The copies as they now stand decide whose brains hold each item's memory pack.
  let (apps, _) = listed(ground, place.company, None).await.map_err(said)?;
  settle_lessons(ground, account, &apps).await;

  Ok(())
}

/// A version's memory pack as the lessons a holder declares (agency's `docs/person-nodes.md`, 「Shared apps」):
/// each keyed under the item's key, written by the holder, and only a tip or a check that reads whole.
pub fn pack_lessons(app_key: &str, holder: &str, memories: &[Value]) -> Vec<DeclaredMemory> {
  memories
    .iter()
    .filter_map(|lesson| {
      let text =
        |field: &str| lesson.get(field).and_then(Value::as_str).filter(|text| !text.trim().is_empty());
      let kind = text("type").filter(|kind| *kind == "tip" || *kind == "check")?;

      Some(DeclaredMemory {
        key: format!("{app_key}.{}", text("key")?),
        kind: kind.to_owned(),
        text: text("text")?.to_owned(),
        actor_name: Some(holder.to_owned()),
        subjects: vec![],
        importance: lesson.get("importance").and_then(Value::as_i64),
        valid_from: None,
        recall_condition: Some(text("recallCondition")?.to_owned()),
        release_condition: None,
        labels: Default::default(),
      })
    })
    .collect()
}

// A content item's text, without the front matter its kind file opens on: the piece an agent is given.
fn piece_body(text: &str) -> &str {
  let Some(after) = text.strip_prefix("---") else {
    return text.trim();
  };

  // Front matter closes on a line of its own; a body merely opening on three dashes is no marked-up piece, and
  // a piece read whole is better than a body cut at whatever the text happens to quote.
  match after.split_once("\n---") {
    Some((_, body)) if body.starts_with(['\n', '\r', ' ']) => {
      body.trim_start_matches(['\n', '\r', ' ']).trim()
    }
    _ => text.trim(),
  }
}

// The piece an installed content item left stood for the account, over any piece of the same item that stood.
async fn stand_piece(
  ground: &Ground,
  account: &str,
  item: &str,
  kind: &str,
  text: &str,
  version: &str,
) -> Result<(), Fault> {
  run(
    &ground.db,
    r#"INSERT INTO "catalogue_pieces" ("account", "item", "kind", "text", "version", "at")
       VALUES ($1, $2, $3, $4, $5, $6)
       ON CONFLICT ("account", "item")
       DO UPDATE SET "kind" = EXCLUDED."kind", "text" = EXCLUDED."text",
                     "version" = EXCLUDED."version", "at" = EXCLUDED."at" "#,
    vec![
      account.into(),
      item.into(),
      kind.into(),
      piece_body(text).into(),
      version.into(),
      crate::now_ms().into(),
    ],
  )
  .await
  .map_err(|why| Fault::App(AppFault::Refused(format!("the piece could not be stood: {why}"))))?;

  Ok(())
}

// The pieces of a plugin taken away for the account, those named `kept` aside: its one piece stands under the app's
// key, and each of several under a path below it.
async fn forget_pieces(ground: &Ground, account: &str, key: &str, kept: &[String]) {
  let under = format!("{key}/");
  let mut words = r#"DELETE FROM "catalogue_pieces" WHERE "account" = $1
                     AND ("item" = $2 OR starts_with("item", $3))"#
    .to_owned();
  let mut values = vec![account.into(), key.into(), under.into()];

  for item in kept {
    values.push(item.as_str().into());
    words.push_str(&format!(r#" AND "item" <> ${}"#, values.len()));
  }

  if let Err(why) = run(&ground.db, &words, values).await {
    eprintln!("catalogue: the pieces of {key} for {account} were not taken away: {why}");
  }
}

/// The system-prompt pieces an account holds, each item's on its own, in the order of the items' keys: composed
/// into the person's instruction layer while the copies stand (`docs/prompt-layers.md`, 「The installed pieces」).
pub async fn prompt_pieces<C: ConnectionTrait>(db: &C, account: &str) -> Vec<String> {
  all(
    db,
    r#"SELECT "text" FROM "catalogue_pieces" WHERE "account" = $1 AND "kind" = $2 ORDER BY "item""#,
    vec![account.into(), SYSTEM_PROMPT.into()],
  )
  .await
  .unwrap_or_default()
  .iter()
  .filter_map(|row| row.try_get::<String>("", "text").ok())
  .filter(|text| !text.trim().is_empty())
  .collect()
}

// The persona pieces of a plugin that stand for an account, each with the item it stands under.
async fn persona_pieces<C: ConnectionTrait>(db: &C, account: &str, key: &str) -> Vec<(String, String)> {
  all(
    db,
    r#"SELECT "item", "text" FROM "catalogue_pieces" WHERE "account" = $1 AND "kind" = $2
       AND ("item" = $3 OR starts_with("item", $4)) ORDER BY "item""#,
    vec![account.into(), PERSONA.into(), key.into(), format!("{key}/").into()],
  )
  .await
  .unwrap_or_default()
  .iter()
  .filter_map(|row| {
    Some((row.try_get::<String>("", "item").ok()?, row.try_get::<String>("", "text").ok()?))
  })
  .filter(|(_, text)| !text.trim().is_empty())
  .collect()
}

// One item's memory pack settled for an account as its copy now stands, after a change the person asked for.
async fn settle_one(ground: &Ground, account: &str, company: i64, id: &str) {
  if let Ok(app) = one(ground, company, id).await {
    settle_lessons(ground, account, std::slice::from_ref(&app)).await;
  }
}

// The holder an item's memory pack stands under for one account: one key per copy, so a copy's lessons are
// stood and taken away apart from every other account's.
fn lessons_holder(app: &Kept, account: &str) -> String {
  format!("app-{}-{account}", app.key)
}

/// Each item's memory pack stood in the brains of an account's agents while the account holds a copy, the
/// lessons of the copy's version, and taken away where it holds none or the version carries none (agency's
/// `docs/person-nodes.md`, 「Shared apps」). Each lesson is keyed under its item, so no maker's key stands over
/// another holder's, and only tips and checks stand, as the catalogue checked them.
async fn settle_lessons(ground: &Ground, account: &str, apps: &[Kept]) {
  for app in apps {
    let content = app
      .versions
      .iter()
      .any(|version| app.parts(version).iter().any(|part| part.kind == PERSONA));

    if !content && !app.versions.iter().any(|version| !version.memories.is_empty()) {
      continue;
    }

    let holder = lessons_holder(app, account);
    let mut lessons = app
      .installs
      .get(account)
      .and_then(|copy| app.version(&copy.version))
      .map(|version| pack_lessons(&app.key, &holder, &version.memories))
      .unwrap_or_default();

    // Each installed persona stands as one row of the brain's persona, which the holder takes away with the copy.
    for (item, text) in persona_pieces(&ground.db, account, &app.key).await {
      let key = match item.strip_prefix(&format!("{}/{PERSONA}/", app.key)) {
        Some(name) => format!("{}.persona.{name}", app.key),
        None => format!("{}.persona", app.key),
      };

      lessons.push(DeclaredMemory {
        key,
        kind: "persona".to_owned(),
        text,
        actor_name: Some(holder.clone()),
        subjects: vec![],
        importance: None,
        valid_from: None,
        recall_condition: None,
        release_condition: None,
        labels: Default::default(),
      });
    }

    let done = if lessons.is_empty() {
      ground.peers.brain.let_go_holder(&holder).await
    } else {
      ground.peers.brain.hold(&holder, account, &lessons).await
    };

    if let Err(why) = done {
      eprintln!("catalogue: the lessons of {} for {account} were not settled: {why}", app.id);
    }
  }
}

// Which nodes' links were heard at the last pass, so a node heard again is kept once.
static HEARD: LazyLock<std::sync::Mutex<BTreeSet<String>>> = LazyLock::new(Default::default);

/// One pass of the copies' keeping: each account whose PC's link is heard now and was not at the last pass has its
/// copies kept, in the background.
pub async fn pass(ground: &Arc<Ground>) -> Result<(), String> {
  let nodes = crate::person_nodes::every(&ground.db).await.map_err(|why| why.detail)?;
  let mut heard_now = BTreeSet::new();
  let mut fresh = Vec::new();

  for node in nodes {
    if crate::watches::links::link_heard(&ground.roots.data, &node.node) {
      heard_now.insert(node.node.clone());

      if !HEARD.lock().unwrap_or_else(std::sync::PoisonError::into_inner).contains(&node.node) {
        fresh.push(node.owner_account.clone());
      }
    }
  }

  *HEARD.lock().unwrap_or_else(std::sync::PoisonError::into_inner) = heard_now;
  spawn_keep(ground, fresh);
  Ok(())
}
