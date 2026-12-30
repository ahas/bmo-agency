//! The platform's own services as items a person switches on and off.

use bmo_agency_client::{
  CatalogueApp, CatalogueApproval, CatalogueIcon, CatalogueLinks, CatalogueListing, CatalogueMay,
  CataloguePart, CatalogueReview, PersonalAppPermissions,
};
use serde::Deserialize;
use serde_json::Value;
use std::collections::BTreeMap;

use super::{
  APP, Asked, Fault, MCP, MEMORY_PACK, PERSONA, Reader, SKILL, SYSTEM_PROMPT, VOICE, headed_links, link_of,
  write_link,
};
use crate::personal_apps;
use crate::places::Ground;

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
      picture: None,
    });

    CatalogueListing {
      pictures: Vec::new(),
      category: self.category.clone(),
      details: self.details.clone(),
      icon,
      links: self.links.clone(),
      developer: self.developer.clone(),
    }
  }
}

// The point a kind is listed under, and what a service names there.
const BUILT_POINTS: [(&str, &str); 8] = [
  ("apps", APP),
  ("tools", APP),
  ("skills", SKILL),
  ("mcp_servers", MCP),
  ("personas", PERSONA),
  ("system_prompts", SYSTEM_PROMPT),
  ("memory_packs", MEMORY_PACK),
  ("voices", VOICE),
];

// The platform's own services as the store lists them: what the tool host holds of each built-in, with the switch
// standing where the chain says it does for the reader (docs/person-nodes.md, 「Built-in extensions」).
pub(super) async fn builtins(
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
        adult: false,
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
