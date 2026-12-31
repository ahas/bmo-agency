//! What is asked of the installed items (docs/api.md, 「installed items」).

use std::collections::BTreeMap;

use super::*;

/// InstalledItemCheck: whether these items could be placed for the account, nothing written.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct InstalledItemCheck {
  /// The app key the plugin stands on the chain under.
  pub key: String,
  pub parts: Vec<CataloguePart>,
}

/// InstalledItemPlace: the account's copy moved onto a version: that version's items in `parts`, the items of every
/// version in `every`, which tells what of an older copy to drop, the bundle's files and source hash, the version's
/// memory pack and `first` where the account holds no copy, so what a failure placed is taken back.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct InstalledItemPlace {
  pub key: String,
  pub version: String,
  pub hash: String,
  pub files: BTreeMap<String, String>,
  pub parts: Vec<CataloguePart>,
  pub every: Vec<CataloguePart>,
  #[serde(default)]
  pub lessons: Vec<Value>,
  pub first: bool,
}

/// InstalledItemHeld: the account's copy to take away, or to make the account's own.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct InstalledItemHeld {
  pub key: String,
  pub every: Vec<CataloguePart>,
}

/// InstalledItemSettle: the lessons of the installed copy, none where the account holds none or its version carries
/// none.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct InstalledItemSettle {
  pub key: String,
  pub lessons: Vec<Value>,
}

/// OwnItem: an item of the account's own as a share files it, each file of its folder by its path.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct OwnItem {
  pub files: BTreeMap<String, String>,
}

/// ReviewRunAsk: one input reviewed for the maker's account, on the road named where one is.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ReviewRunAsk {
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub account: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub road: Option<CatalogueReviewRoad>,
  pub input: String,
}

/// ReviewRun: the report of a review.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ReviewRun {
  pub report: String,
}
