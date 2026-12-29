//! The public plugin lists read by default (docs/api.md, 「settings」).

use serde::Deserialize;

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CatalogueRules {
  pub lists: Vec<IndexList>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct IndexList {
  pub address: String,
  pub on: bool,
}

crate::part!(pub CATALOGUE: CatalogueRules = "catalogue.toml");
