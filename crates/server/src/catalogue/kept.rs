//! An item as the home catalogue keeps it, and who reads it from where in the chain.

use bmo_agency_client::{CatalogueLeftOut, CatalogueListing, PersonalAppPermissions};
use policy::organisation::ORGANISATION;
use serde::Deserialize;
use serde_json::Value;
use std::collections::BTreeMap;
use tool_call::account_service::AccountService;

use super::{APP, DEFAULT_LANGUAGE, DEFAULT_TARGETS, Fault, Part};
use crate::access::Acting;
use crate::chain::Subject;
use crate::personal_apps::Fault as AppFault;
use crate::places::Ground;
use crate::{chain, personal_apps};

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

  pub(super) fn wire(&self) -> PersonalAppPermissions {
    PersonalAppPermissions {
      network: self.network.clone(),
      secrets: self.secrets.clone(),
    }
  }
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct KeptApproval {
  pub(super) required: bool,
  #[serde(default)]
  pub(super) by: Option<String>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct KeptVersion {
  pub(super) version: String,
  pub(super) source_hash: String,
  pub(super) permissions: Asks,
  #[serde(default)]
  pub(super) parts: Vec<Part>,
  #[serde(default)]
  pub(super) memories: Vec<Value>,
  #[serde(default)]
  pub(super) extension: Option<bmo_agency_client::CatalogueExtension>,
  pub(super) shared_at: i64,
  pub(super) review: Value,
  pub(super) approval: KeptApproval,
  #[serde(default)]
  pub(super) left_out: Vec<CatalogueLeftOut>,
}

impl KeptVersion {
  // The memory pack as a screen shows it, each lesson the tool host kept; one out of shape is left out, as the
  // brain would take none of it.
  pub(super) fn lessons(&self) -> Vec<bmo_agency_client::CatalogueLesson> {
    self
      .memories
      .iter()
      .filter_map(|lesson| serde_json::from_value(lesson.clone()).ok())
      .collect()
  }

  pub(super) fn approved(&self) -> bool {
    !self.approval.required || self.approval.by.is_some()
  }
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct KeptCopy {
  pub(super) version: String,
  pub(super) how: String,
}

/// An app's record as the catalogue keeps it (the tool host's `docs/catalogue.md`, 「An app's record」).
#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Kept {
  pub(super) id: String,
  #[serde(default = "app_kind")]
  pub(super) kind: String,
  pub(super) key: String,
  pub(super) name: String,
  pub(super) title: String,
  pub(super) description: String,
  #[serde(default)]
  pub(super) language: Option<String>,
  #[serde(default)]
  pub(super) titles: BTreeMap<String, String>,
  #[serde(default)]
  pub(super) descriptions: BTreeMap<String, String>,
  #[serde(default)]
  pub(super) machine: Vec<String>,
  pub(super) maker: String,
  pub(super) owner: String,
  unit: String,
  targets: Value,
  pub(super) versions: Vec<KeptVersion>,
  #[serde(default)]
  pub(super) withdrawn: Option<i64>,
  #[serde(default)]
  pub(super) installs: BTreeMap<String, KeptCopy>,
  #[serde(default)]
  pub(super) promotion: Option<Value>,
  #[serde(default)]
  pub(super) listing: CatalogueListing,
  /// When it was first shared.
  #[serde(default)]
  pub(super) shared_at: i64,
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
  pub(super) fn latest(&self) -> Option<&KeptVersion> {
    self.versions.last()
  }

  pub(super) fn version(&self, name: &str) -> Option<&KeptVersion> {
    self.versions.iter().find(|one| one.version == name)
  }

  pub(super) fn unit(&self) -> Option<i64> {
    self.unit.parse().ok()
  }

  pub(super) fn setting(&self, setting: &str) -> String {
    format!("app.{}.{setting}", self.key)
  }

  pub(super) fn targets(&self) -> Vec<Value> {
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

pub(super) fn key_of_scope() -> &'static str {
  ORGANISATION.personal_apps.share_scope.key.as_str()
}

/// Where the person stands, as their chain's path for the share scope names it, and the scope it resolves.
pub async fn place_of(ground: &Ground, person: i64) -> Result<Place, Fault> {
  place_from(&crate::apps::service(ground), person).await
}

/// 「place_of」 for a process that holds the account service and no ground, as a shell verb does.
pub async fn place_from(service: &AccountService, person: i64) -> Result<Place, Fault> {
  let answer = chain::resolve(service, key_of_scope(), Subject::Person(person))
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
pub(super) async fn unit_path(ground: &Ground, unit: i64) -> Result<Vec<i64>, Fault> {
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
pub(super) async fn kept_json(ground: &Ground, words: &[&str]) -> Result<Value, Fault> {
  let mut all = vec!["catalogue"];

  all.extend_from_slice(words);

  let said = personal_apps::pocket(ground, &all).await?;

  serde_json::from_str(said.trim())
    .map_err(|why| Fault::App(AppFault::Refused(format!("the catalogue's answer does not read: {why}"))))
}

pub(super) async fn listed(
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

pub(super) async fn one(ground: &Ground, company: i64, id: &str) -> Result<Kept, Fault> {
  let company = company.to_string();
  let read = kept_json(ground, &["show", "--company", &company, id])
    .await
    .map_err(|_| Fault::NotFound(format!("the catalogue holds no app {id}")))?;

  serde_json::from_value(read)
    .map_err(|why| Fault::App(AppFault::Refused(format!("the app {id}'s record does not read: {why}"))))
}

// What a reader's judgement asks of the chain more than once in one reading, kept for that reading alone.
#[derive(Default)]
pub(super) struct Asked {
  heads: BTreeMap<i64, bool>,
  groups: BTreeMap<String, bool>,
  flags: BTreeMap<String, Result<Option<Value>, ()>>,
}

impl Asked {
  // Whether the person heads the unit, as the chain answers a unit's link to its writers alone.
  pub(super) async fn heads(&mut self, ground: &Ground, person: i64, unit: i64) -> bool {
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
  pub(super) async fn in_group(&mut self, ground: &Ground, person: i64, group: &str) -> bool {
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
  pub(super) async fn resolved(
    &mut self,
    ground: &Ground,
    person: i64,
    key: &str,
  ) -> Result<Option<Value>, ()> {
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
  pub(super) async fn flag(&mut self, ground: &Ground, person: i64, key: &str, fallback: bool) -> bool {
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
