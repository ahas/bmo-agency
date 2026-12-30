//! A company's catalogue of shared personal apps across the boundary (docs/api.md, 「catalogue」): read, shared,
//! installed, moved, dropped, adopted, turned on, recalled, withdrawn, approved and put forward, each through
//! `crate::catalogue`. A caller naming a person acts for that person's account alone.

use axum::http::{Method, StatusCode, header};
use axum::response::{IntoResponse, Response};
use bmo_agency_client::{
  CatalogueApprove, CatalogueBuiltin, CatalogueGithub, CatalogueListingEdit, CataloguePromote,
  CataloguePromotions, CatalogueRecall, CatalogueRegistryPick, CatalogueReviewRoad, CatalogueSeen,
  CatalogueShare, CatalogueText, CatalogueUnitSwitch,
};
use serde::de::DeserializeOwned;
use serde_json::Value;

use super::personal_skill_routes::{account_of, json};
use super::supervisor_routes::road_of;
use super::{Call, Refused, Route, answer};
use crate::access::Acting;
use crate::catalogue;
use crate::catalogue_github;
use crate::catalogue_index::{self, Search};
use crate::catalogue_pictures;
use crate::catalogue_registry::{self, Registry};
use crate::order::Entry;
use crate::places::Ground;

const OWN_CATALOGUE: &str = "The signed-in person acts on their own account's catalogue alone";

// What the call names before anything is awaited: the account, the company the administrator asks for, and the
// ground, so no reference to the call is held across an await.
fn asked_of(
  call: &Call,
) -> impl std::future::Future<
  Output = Result<(String, Option<i64>, std::sync::Arc<crate::places::Ground>), Refused>,
> + Send
+ 'static {
  let account = account_of(call, OWN_CATALOGUE);
  let company = match call.query("company") {
    Some(company) => company
      .trim()
      .parse()
      .map(Some)
      .map_err(|_| Refused::new(StatusCode::BAD_REQUEST, "company is a unit's id").with_field("company")),
    None => Ok(None),
  };
  let ground = call.shared_ground();

  async move { Ok((account.await?, company?, ground)) }
}

fn app_of(call: &Call) -> String {
  call.param("appId").unwrap_or_default().trim().to_owned()
}

fn registry_of(call: &Call) -> Result<Registry, Refused> {
  let id = call.param("registry").unwrap_or_default().trim();

  Registry::of(id).ok_or_else(|| {
    Refused::new(StatusCode::NOT_FOUND, format!("{id:?} is no registry of the store"))
      .with_code("not-found")
      .with_field("registry")
  })
}

// The body read as the type the route takes, refused where it does not read.
async fn body_of<T: DeserializeOwned>(call: &mut Call) -> Result<T, Refused> {
  let body = call.body().await.unwrap_or(Value::Object(Default::default()));

  serde_json::from_value(body)
    .map_err(|why| Refused::new(StatusCode::BAD_REQUEST, format!("the body does not read: {why}")))
}

/// `GET /catalogue/{ownerAccount}`: the company's catalogue as the account sees it.
pub struct ListCatalogue;

impl Route for ListCatalogue {
  const METHOD: Method = Method::GET;
  const PATH: &'static str = "/catalogue/{ownerAccount}";

  async fn answer(&self, call: Call) -> Result<Response, Refused> {
    let (account, company, ground) = asked_of(&call).await?;
    let reader = catalogue::reader(&ground, &account, company).await?;

    Ok(answer(StatusCode::OK, json(&catalogue::list(&ground, &reader).await?)))
  }
}

crate::moved!(ListCatalogue);

// The picture's hash the path names, checked before it becomes part of a path.
fn sha256_of(call: &Call) -> Result<String, Refused> {
  let sha256 = call.param("sha256").unwrap_or_default();

  if !catalogue_pictures::is_hash(sha256) {
    return Err(
      Refused::new(StatusCode::BAD_REQUEST, "sha256 is 64 lower-case hex digits").with_field("sha256"),
    );
  }

  Ok(sha256.to_owned())
}

// A picture's bytes under its recorded type. An SVG opened by its own address runs nothing under these headers.
pub(super) fn picture_answer(kind: &str, bytes: Vec<u8>) -> Result<Response, Refused> {
  let kind = catalogue_pictures::TYPES
    .into_iter()
    .find(|one| *one == kind)
    .ok_or_else(|| Refused::failed(format!("{kind:?} is no picture's type")))?;
  let headers = [
    (header::CONTENT_TYPE, kind),
    (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
    (
      header::CONTENT_SECURITY_POLICY,
      "default-src 'none'; style-src 'unsafe-inline'; sandbox",
    ),
    (header::CACHE_CONTROL, "private, max-age=31536000, immutable"),
  ];

  Ok((headers, bytes).into_response())
}

/// `GET /catalogue/{ownerAccount}/apps/{appId}/pictures/{sha256}`: one picture of the app's listing, for a reader
/// who sees the app.
pub struct CatalogueAppPicture;

impl Route for CatalogueAppPicture {
  const METHOD: Method = Method::GET;
  const PATH: &'static str = "/catalogue/{ownerAccount}/apps/{appId}/pictures/{sha256}";

  async fn answer(&self, call: Call) -> Result<Response, Refused> {
    let (account, company, ground) = asked_of(&call).await?;
    let (id, sha256) = (app_of(&call), sha256_of(&call)?);
    let reader = catalogue::reader(&ground, &account, company).await?;
    let (kind, bytes) = catalogue::picture(&ground, &reader, &id, &sha256).await?;

    picture_answer(&kind, bytes)
  }
}

crate::moved!(CatalogueAppPicture);

/// `GET /catalogue/{ownerAccount}/public/pictures/{sha256}`: a picture kept of what was read off a repository, or a
/// public list's icon.
pub struct CataloguePublicPicture;

impl Route for CataloguePublicPicture {
  const METHOD: Method = Method::GET;
  const PATH: &'static str = "/catalogue/{ownerAccount}/public/pictures/{sha256}";

  async fn answer(&self, call: Call) -> Result<Response, Refused> {
    let (account, company, ground) = asked_of(&call).await?;
    let sha256 = sha256_of(&call)?;
    let _reader = catalogue::reader(&ground, &account, company).await?;
    let found = catalogue_index::picture(&ground, &sha256).await.map_err(Refused::failed)?;
    let (kind, bytes) = found.ok_or_else(|| {
      Refused::new(StatusCode::NOT_FOUND, "no picture of this hash is kept").with_code("not-found")
    })?;

    picture_answer(&kind, bytes)
  }
}

crate::moved!(CataloguePublicPicture);

/// `GET /catalogue/{ownerAccount}/apps/{appId}/source`: a version's source, for a reader who sees the app.
pub struct CatalogueAppSource;

impl Route for CatalogueAppSource {
  const METHOD: Method = Method::GET;
  const PATH: &'static str = "/catalogue/{ownerAccount}/apps/{appId}/source";

  async fn answer(&self, call: Call) -> Result<Response, Refused> {
    let (account, company, ground) = asked_of(&call).await?;
    let (version, id) = (call.query("version"), app_of(&call));
    let reader = catalogue::reader(&ground, &account, company).await?;
    let source = catalogue::source(&ground, &reader, &id, version.as_deref()).await?;

    Ok(answer(StatusCode::OK, json(&source)))
  }
}

crate::moved!(CatalogueAppSource);

/// `POST /catalogue/{ownerAccount}/apps`: one of the account's personal apps shared.
pub struct ShareCatalogueApp;

impl Route for ShareCatalogueApp {
  const METHOD: Method = Method::POST;
  const PATH: &'static str = "/catalogue/{ownerAccount}/apps";

  async fn answer(&self, mut call: Call) -> Result<Response, Refused> {
    let (account, company, ground) = asked_of(&call).await?;
    let asked: CatalogueShare = body_of(&mut call).await?;
    let reader = catalogue::reader(&ground, &account, company).await?;
    let shared = catalogue::share(&ground, &reader, &asked).await?;

    Ok(answer(StatusCode::OK, json(&shared)))
  }
}

crate::moved!(ShareCatalogueApp);

/// `POST /catalogue/{ownerAccount}/github/preview`: an item read off a GitHub repository, nothing kept.
pub struct PreviewCatalogueGithub;

impl Route for PreviewCatalogueGithub {
  const METHOD: Method = Method::POST;
  const PATH: &'static str = "/catalogue/{ownerAccount}/github/preview";

  async fn answer(&self, mut call: Call) -> Result<Response, Refused> {
    let (account, company, ground) = asked_of(&call).await?;
    let asked: CatalogueGithub = body_of(&mut call).await?;
    // The reader is judged though the preview reads none of them: what is shown of a repository is asked only in the
    // name the caller may act in, of a company they belong to.
    let _reader = catalogue::reader(&ground, &account, company).await?;
    let shown = catalogue_github::preview(&ground, &asked.url).await?;

    Ok(answer(StatusCode::OK, json(&shown)))
  }
}

crate::moved!(PreviewCatalogueGithub);

// The road an install names for its review, the platform's alone to name, so no member picks a lax reviewer.
async fn review_road(
  ground: &Ground,
  acting: Acting,
  named: &CatalogueReviewRoad,
) -> Result<Entry, Refused> {
  if !acting.with_platform(ground).await? {
    return Err(
      Refused::new(StatusCode::FORBIDDEN, "Only a platform administrator names the road of a review.")
        .with_code("forbidden"),
    );
  }

  let bad = |why: &str| Refused::new(StatusCode::BAD_REQUEST, why).with_code("bad-request");

  road_of(ground, &json(named), None)
    .await
    .and_then(|road| road.ok_or_else(|| bad("A review's road names its provider and its model.")))
    .map_err(|refused| refused.with_field("reviewRoad"))
}

/// `POST /catalogue/{ownerAccount}/github/install`: an item of a GitHub repository installed for the account.
pub struct InstallCatalogueGithub;

impl Route for InstallCatalogueGithub {
  const METHOD: Method = Method::POST;
  const PATH: &'static str = "/catalogue/{ownerAccount}/github/install";

  async fn answer(&self, mut call: Call) -> Result<Response, Refused> {
    let (account, company, ground) = asked_of(&call).await?;
    let asked: CatalogueGithub = body_of(&mut call).await?;
    let acting = Acting::of(&call);
    let road = match &asked.review_road {
      Some(named) => Some(review_road(&ground, acting.await?, named).await?),
      None => None,
    };
    let reader = catalogue::reader(&ground, &account, company).await?;
    let (language, shown) = (asked.language.as_deref(), asked.commit.as_deref());
    let installed = catalogue_github::install(&ground, &reader, &asked.url, language, shown, road).await?;

    Ok(answer(StatusCode::OK, json(&installed)))
  }
}

crate::moved!(InstallCatalogueGithub);

/// `GET /catalogue/{ownerAccount}/public`: the plugins the public lists name, searched, sorted and paged.
pub struct SearchCataloguePublic;

impl Route for SearchCataloguePublic {
  const METHOD: Method = Method::GET;
  const PATH: &'static str = "/catalogue/{ownerAccount}/public";

  async fn answer(&self, call: Call) -> Result<Response, Refused> {
    let (account, company, ground) = asked_of(&call).await?;
    let asked = Search::read(|name| call.query(name))
      .map_err(|(field, why)| Refused::new(StatusCode::BAD_REQUEST, why).with_field(field))?;
    let _reader = catalogue::reader(&ground, &account, company).await?;
    let found = catalogue_index::search(&ground, &asked).await.map_err(Refused::failed)?;

    Ok(answer(StatusCode::OK, json(&found)))
  }
}

crate::moved!(SearchCataloguePublic);

/// `GET /catalogue/{ownerAccount}/registries`: the outside skill registries attached for the account.
pub struct ListCatalogueRegistries;

impl Route for ListCatalogueRegistries {
  const METHOD: Method = Method::GET;
  const PATH: &'static str = "/catalogue/{ownerAccount}/registries";

  async fn answer(&self, call: Call) -> Result<Response, Refused> {
    let (account, company, ground) = asked_of(&call).await?;
    let reader = catalogue::reader(&ground, &account, company).await?;

    Ok(answer(StatusCode::OK, json(&catalogue_registry::list(&ground, &reader).await)))
  }
}

crate::moved!(ListCatalogueRegistries);

/// `GET /catalogue/{ownerAccount}/registries/{registry}/search`: a registry's skills for a query, or its most
/// downloaded ones for none.
pub struct SearchCatalogueRegistry;

impl Route for SearchCatalogueRegistry {
  const METHOD: Method = Method::GET;
  const PATH: &'static str = "/catalogue/{ownerAccount}/registries/{registry}/search";

  async fn answer(&self, call: Call) -> Result<Response, Refused> {
    let (account, company, ground) = asked_of(&call).await?;
    let registry = registry_of(&call)?;
    let (query, cursor) = (call.query("q").unwrap_or_default(), call.query("cursor"));
    let reader = catalogue::reader(&ground, &account, company).await?;
    let hits = catalogue_registry::search(&ground, &reader, registry, &query, cursor.as_deref()).await?;

    Ok(answer(StatusCode::OK, json(&hits)))
  }
}

crate::moved!(SearchCatalogueRegistry);

/// `POST /catalogue/{ownerAccount}/registries/{registry}/preview`: a registry's skill read and shown, nothing kept.
pub struct PreviewCatalogueRegistry;

impl Route for PreviewCatalogueRegistry {
  const METHOD: Method = Method::POST;
  const PATH: &'static str = "/catalogue/{ownerAccount}/registries/{registry}/preview";

  async fn answer(&self, mut call: Call) -> Result<Response, Refused> {
    let (account, company, ground) = asked_of(&call).await?;
    let registry = registry_of(&call)?;
    let asked: CatalogueRegistryPick = body_of(&mut call).await?;
    let reader = catalogue::reader(&ground, &account, company).await?;
    let shown = catalogue_registry::preview(&ground, &reader, registry, &asked).await?;

    Ok(answer(StatusCode::OK, json(&shown)))
  }
}

crate::moved!(PreviewCatalogueRegistry);

/// `POST /catalogue/{ownerAccount}/registries/{registry}/install`: a registry's skill installed for the account.
pub struct InstallCatalogueRegistry;

impl Route for InstallCatalogueRegistry {
  const METHOD: Method = Method::POST;
  const PATH: &'static str = "/catalogue/{ownerAccount}/registries/{registry}/install";

  async fn answer(&self, mut call: Call) -> Result<Response, Refused> {
    let (account, company, ground) = asked_of(&call).await?;
    let registry = registry_of(&call)?;
    let asked: CatalogueRegistryPick = body_of(&mut call).await?;
    let reader = catalogue::reader(&ground, &account, company).await?;
    let installed = catalogue_registry::install(&ground, &reader, registry, &asked).await?;

    Ok(answer(StatusCode::OK, json(&installed)))
  }
}

crate::moved!(InstallCatalogueRegistry);

/// `POST /catalogue/{ownerAccount}/builtins/{name}`: a built-in extension switched off or on, for the account or a
/// unit they head.
pub struct SwitchCatalogueBuiltin;

impl Route for SwitchCatalogueBuiltin {
  const METHOD: Method = Method::POST;
  const PATH: &'static str = "/catalogue/{ownerAccount}/builtins/{name}";

  async fn answer(&self, mut call: Call) -> Result<Response, Refused> {
    let (account, company, ground) = asked_of(&call).await?;
    let asked: CatalogueBuiltin = body_of(&mut call).await?;
    let name = call.param("name").unwrap_or_default().trim().to_owned();
    let reader = catalogue::reader(&ground, &account, company).await?;
    let switched = catalogue::switch_builtin(&ground, &reader, &name, asked.unit, asked.on).await?;

    Ok(answer(StatusCode::OK, json(&switched)))
  }
}

crate::moved!(SwitchCatalogueBuiltin);

// One change of an app named by the path, answered with the app as it then stands.
macro_rules! app_route {
  ($name:ident, $method:expr, $path:literal, $doc:literal, |$call:ident, $ground:ident, $reader:ident, $id:ident, $a:ident| $asked:block => $body:expr) => {
    #[doc = $doc]
    pub struct $name;

    impl Route for $name {
      const METHOD: Method = $method;
      const PATH: &'static str = $path;

      #[allow(unused_mut)]
      async fn answer(&self, mut $call: Call) -> Result<Response, Refused> {
        let (account, company, $ground) = asked_of(&$call).await?;
        let $id = app_of(&$call);
        #[allow(clippy::let_unit_value, unused_variables)]
        let $a = $asked;
        let $reader = catalogue::reader(&$ground, &account, company).await?;
        let done = $body;

        Ok(answer(StatusCode::OK, json(&done)))
      }
    }

    crate::moved!($name);
  };
}

app_route!(
  InstallCatalogueApp,
  Method::POST,
  "/catalogue/{ownerAccount}/apps/{appId}/install",
  "`POST /catalogue/{ownerAccount}/apps/{appId}/install`: the app's newest version installed for the account.",
  |call, ground, reader, id, asked| {} => catalogue::install(&ground, &reader, &id).await?
);

app_route!(
  UpdateCatalogueApp,
  Method::POST,
  "/catalogue/{ownerAccount}/apps/{appId}/update",
  "`POST /catalogue/{ownerAccount}/apps/{appId}/update`: the account's copy moved onto the newest version.",
  |call, ground, reader, id, asked| {} => catalogue::update(&ground, &reader, &id).await?
);

app_route!(
  UninstallCatalogueApp,
  Method::DELETE,
  "/catalogue/{ownerAccount}/apps/{appId}/install",
  "`DELETE /catalogue/{ownerAccount}/apps/{appId}/install`: the account's copy dropped.",
  |call, ground, reader, id, asked| {} => catalogue::uninstall(&ground, &reader, &id).await?
);

app_route!(
  CloneCatalogueApp,
  Method::POST,
  "/catalogue/{ownerAccount}/apps/{appId}/clone",
  "`POST /catalogue/{ownerAccount}/apps/{appId}/clone`: the account's copy adopted as its own personal app.",
  |call, ground, reader, id, asked| {} => catalogue::adopt(&ground, &reader, &id).await?
);

app_route!(
  SwitchCatalogueAppUnit,
  Method::POST,
  "/catalogue/{ownerAccount}/apps/{appId}/units/{unit}",
  "`POST /catalogue/{ownerAccount}/apps/{appId}/units/{unit}`: the app turned on or off for a unit the account heads.",
  |call, ground, reader, id, asked| {
    let unit: i64 = call
      .param("unit")
      .unwrap_or_default()
      .trim()
      .parse()
      .map_err(|_| Refused::new(StatusCode::BAD_REQUEST, "unit is a unit's id").with_field("unit"))?;
    let switch: CatalogueUnitSwitch = body_of(&mut call).await?;

    (unit, switch)
  } => catalogue::switch_unit(&ground, &reader, &id, asked.0, asked.1.on, asked.1.lock).await?
);

app_route!(
  RecallCatalogueApp,
  Method::POST,
  "/catalogue/{ownerAccount}/apps/{appId}/recall",
  "`POST /catalogue/{ownerAccount}/apps/{appId}/recall`: the app recalled at a unit the account heads, or at the platform.",
  |call, ground, reader, id, asked| {
    let recall: CatalogueRecall = body_of(&mut call).await?;

    recall
  } => catalogue::recall(&ground, &reader, &id, asked.unit).await?
);

app_route!(
  WithdrawCatalogueApp,
  Method::POST,
  "/catalogue/{ownerAccount}/apps/{appId}/withdraw",
  "`POST /catalogue/{ownerAccount}/apps/{appId}/withdraw`: the app withdrawn by its owner or maker.",
  |call, ground, reader, id, asked| {} => catalogue::withdraw(&ground, &reader, &id).await?
);

app_route!(
  ApproveCatalogueApp,
  Method::POST,
  "/catalogue/{ownerAccount}/apps/{appId}/approve",
  "`POST /catalogue/{ownerAccount}/apps/{appId}/approve`: a version approved by a head of the maker's home unit.",
  |call, ground, reader, id, asked| {
    let approve: CatalogueApprove = body_of(&mut call).await?;

    approve
  } => catalogue::approve(&ground, &reader, &id, asked.version.trim()).await?
);

app_route!(
  PromoteCatalogueApp,
  Method::POST,
  "/catalogue/{ownerAccount}/apps/{appId}/promote",
  "`POST /catalogue/{ownerAccount}/apps/{appId}/promote`: the request to make the app a platform app.",
  |call, ground, reader, id, asked| {
    let promote: CataloguePromote = body_of(&mut call).await?;

    promote
  } => catalogue::promote(&ground, &reader, &id, asked.note.trim()).await?
);

app_route!(
  TextCatalogueApp,
  Method::POST,
  "/catalogue/{ownerAccount}/apps/{appId}/text",
  "`POST /catalogue/{ownerAccount}/apps/{appId}/text`: one locale's text set or cleared by the owner.",
  |call, ground, reader, id, asked| {
    let text: CatalogueText = body_of(&mut call).await?;

    text
  } => catalogue::text(
    &ground,
    &reader,
    &id,
    asked.locale.trim(),
    asked.title.as_deref(),
    asked.description.as_deref(),
  )
  .await?
);

app_route!(
  ListingCatalogueApp,
  Method::POST,
  "/catalogue/{ownerAccount}/apps/{appId}/listing",
  "`POST /catalogue/{ownerAccount}/apps/{appId}/listing`: the plugin's listing set, with no new version.",
  |call, ground, reader, id, asked| {
    let edit: CatalogueListingEdit = body_of(&mut call).await?;

    edit
  } => catalogue::set_listing(&ground, &reader, &id, &asked).await?
);

app_route!(
  TranslateCatalogueApp,
  Method::POST,
  "/catalogue/{ownerAccount}/apps/{appId}/translate",
  "`POST /catalogue/{ownerAccount}/apps/{appId}/translate`: every locale holding no text filled by the translator role.",
  |call, ground, reader, id, asked| {} => catalogue::fill_languages(&ground, &reader, &id, |language, text| {
    let ground = ground.clone();
    let user = crate::control::claude_accounts::Carrying::of_account(Some(&reader.account()));

    async move {
      crate::translate::translate(&ground, user, "document", language, (None, &[]), &text)
        .await
        .map(|done| done.text)
        .map_err(|refused| format!("{refused:?}"))
    }
  })
  .await?
);

/// `POST /catalogue/{ownerAccount}/seen`: the account's looking at what was shared with it kept.
pub struct SeenCatalogue;

impl Route for SeenCatalogue {
  const METHOD: Method = Method::POST;
  const PATH: &'static str = "/catalogue/{ownerAccount}/seen";

  async fn answer(&self, call: Call) -> Result<Response, Refused> {
    let (account, company, ground) = asked_of(&call).await?;
    let reader = catalogue::reader(&ground, &account, company).await?;
    let at = catalogue::seen(&ground, &reader).await?;

    Ok(answer(StatusCode::OK, json(&CatalogueSeen { at })))
  }
}

crate::moved!(SeenCatalogue);

/// `GET /catalogue-promotions`: every company's requests to make an app a platform app, for a platform administrator.
pub struct ListCataloguePromotions;

impl Route for ListCataloguePromotions {
  const METHOD: Method = Method::GET;
  const PATH: &'static str = "/catalogue-promotions";

  async fn answer(&self, call: Call) -> Result<Response, Refused> {
    let acting = Acting::of(&call).await?;
    let ground = call.shared_ground();

    if !acting.with_platform(&ground).await? {
      return Err(
        Refused::new(
          StatusCode::FORBIDDEN,
          "The requests to make an app a platform app are a platform administrator's",
        )
        .with_code("forbidden"),
      );
    }

    let items = catalogue::promotions(&ground).await?;
    let items = serde_json::from_value(items).unwrap_or_default();

    Ok(answer(StatusCode::OK, json(&CataloguePromotions { items })))
  }
}

crate::moved!(ListCataloguePromotions);
