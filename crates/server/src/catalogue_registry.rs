//! The store's road to outside skill registries: one adapter per registry, each answering its own name, switch and
//! reads, so the store asks every attached registry the same way.

use bmo_agency_client::{CatalogueRegistryHits, CatalogueRegistryVerdict};

use crate::catalogue::Fault;
use crate::places::Ground;

pub mod clawhub;

/// A registry this build carries an adapter for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Registry {
  ClawHub,
}

/// One file a version lists, as the registry states it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Listed {
  pub path: String,
  pub size: u64,
  pub sha256: String,
}

/// One version of a skill as its registry describes it.
#[derive(Clone, Debug)]
pub struct Described {
  pub publisher: String,
  pub slug: String,
  pub version: String,
  pub page: String,
  pub verdict: CatalogueRegistryVerdict,
  pub files: Vec<Listed>,
}

impl Registry {
  pub const ALL: [Self; 1] = [Self::ClawHub];

  pub fn id(self) -> &'static str {
    match self {
      Self::ClawHub => clawhub::ID,
    }
  }

  pub fn of(id: &str) -> Option<Self> {
    Self::ALL.into_iter().find(|one| one.id() == id)
  }

  pub fn title(self) -> &'static str {
    match self {
      Self::ClawHub => clawhub::TITLE,
    }
  }

  pub fn site(self) -> &'static str {
    match self {
      Self::ClawHub => clawhub::SITE,
    }
  }

  pub fn attached_by_default(self) -> bool {
    match self {
      Self::ClawHub => clawhub::ATTACHED_BY_DEFAULT,
    }
  }

  /// The delegation chain's kind saying whether the registry is attached under a link.
  pub fn attached_key(self) -> String {
    format!("catalogue.registry.{}.attached", self.id())
  }

  /// The registry's skills for a query, or its most taken ones for an empty one.
  pub async fn search(
    self,
    ground: &Ground,
    query: &str,
    cursor: Option<&str>,
  ) -> Result<CatalogueRegistryHits, Fault> {
    match self {
      Self::ClawHub => clawhub::search(ground, query, cursor).await,
    }
  }

  /// One version of a publisher's skill, the newest where none is named.
  pub async fn describe(
    self,
    ground: &Ground,
    publisher: &str,
    slug: &str,
    version: Option<&str>,
  ) -> Result<Described, Fault> {
    match self {
      Self::ClawHub => clawhub::describe(ground, publisher, slug, version).await,
    }
  }

  /// The exact bytes of one file of a version, unchecked against its listing.
  pub async fn file(
    self,
    ground: &Ground,
    publisher: &str,
    slug: &str,
    version: &str,
    path: &str,
  ) -> Result<Vec<u8>, Fault> {
    match self {
      Self::ClawHub => clawhub::file(ground, publisher, slug, version, path).await,
    }
  }
}
