//! The installed items across the boundary (docs/api.md, 「installed items」): checked, placed, removed, adopted and
//! settled for one account, the account's own items read, and one input reviewed. The service that keeps the
//! catalogue calls them under its own key; a call naming a person is refused, so no screen places a file of its own
//! choosing.

use axum::http::{Method, StatusCode};
use axum::response::Response;
use bmo_agency_client::{
  CatalogueReviewRoad, InstalledItemCheck, InstalledItemHeld, InstalledItemPlace, InstalledItemSettle,
  OwnItem, ReviewRun, ReviewRunAsk,
};
use serde::de::DeserializeOwned;
use serde_json::json;
use std::sync::Arc;

use super::personal_skill_routes::json;
use super::supervisor_routes::road_of;
use super::{Call, Refused, Route, answer, forbidden};
use crate::access::Acting;
use crate::installed_items::{self, Placing, Plugin};
use crate::order::Entry;
use crate::places::Ground;

/// The road a review is named to be asked on, as the order's entry.
pub(super) async fn review_entry(ground: &Ground, named: &CatalogueReviewRoad) -> Result<Entry, Refused> {
  let bad = || {
    Refused::new(StatusCode::BAD_REQUEST, "A review's road names its provider and its model.")
      .with_code("bad-request")
  };

  road_of(ground, &json(named), None).await.and_then(|road| road.ok_or_else(bad))
}

// Refused where the call names a person, and else the ground, so no reference to the call is held across an await.
fn service_only(
  call: &Call,
) -> impl std::future::Future<Output = Result<Arc<Ground>, Refused>> + Send + 'static {
  let acting = Acting::of(call);
  let ground = call.shared_ground();

  async move {
    match acting.await?.person() {
      Some(_) => Err(forbidden("The installed items are asked for by a service, never for a person")),
      None => Ok(ground),
    }
  }
}

// The account the path names: a person's, since it names folders.
fn account_of(call: &Call) -> Result<String, Refused> {
  let account = call.param("ownerAccount").unwrap_or_default();

  account.parse::<i64>().map(|account| account.to_string()).map_err(|_| {
    Refused::new(StatusCode::BAD_REQUEST, "the account is a person's number").with_code("bad-request")
  })
}

async fn body_of<T: DeserializeOwned>(call: &mut Call) -> Result<T, Refused> {
  let body = call.body().await?;

  serde_json::from_value(body).map_err(|why| {
    Refused::new(StatusCode::BAD_REQUEST, format!("the body does not read: {why}")).with_code("bad-request")
  })
}

// One asking of an account's copy of a plugin: the ground, the account, the plugin's id and the body.
async fn asked<T: DeserializeOwned>(call: &mut Call) -> Result<(Arc<Ground>, String, String, T), Refused> {
  let ground = service_only(call).await?;
  let account = account_of(call)?;
  let id = call.param("appId").unwrap_or_default().to_owned();
  let body = body_of(call).await?;

  Ok((ground, account, id, body))
}

fn done() -> Response {
  answer(StatusCode::OK, json!({}))
}

/// `POST /installed-items/{ownerAccount}/{appId}/check`: whether the items could be placed, nothing written.
pub struct CheckInstalledItems;

impl Route for CheckInstalledItems {
  const METHOD: Method = Method::POST;
  const PATH: &'static str = "/installed-items/{ownerAccount}/{appId}/check";

  async fn answer(&self, mut call: Call) -> Result<Response, Refused> {
    let (ground, account, id, asked) = asked::<InstalledItemCheck>(&mut call).await?;
    let plugin = Plugin {
      id: &id,
      key: &asked.key,
    };

    installed_items::check(&ground, &account, plugin, &asked.parts).await?;
    Ok(done())
  }
}

crate::moved!(CheckInstalledItems {
  id: "checkInstalledItems",
  summary: "Whether these items could be placed for the account, nothing written.",
  params: [OWNER_ACCOUNT_IN_PATH, APP_ID_IN_PATH],
  body: InstalledItemCheck,
  answers: [200: Value],
  codes: [
    "bad-request",
    "forbidden",
    "not-found",
    "name-taken",
    "no-runner",
    "runner-unreached",
    "app-refused",
    "permission-withheld",
    "access-unchecked",
    "secret-missing",
  ],
});

/// `POST /installed-items/{ownerAccount}/{appId}/place`: the account's copy moved onto a version.
pub struct PlaceInstalledItems;

impl Route for PlaceInstalledItems {
  const METHOD: Method = Method::POST;
  const PATH: &'static str = "/installed-items/{ownerAccount}/{appId}/place";

  async fn answer(&self, mut call: Call) -> Result<Response, Refused> {
    let (ground, account, id, asked) = asked::<InstalledItemPlace>(&mut call).await?;
    let plugin = Plugin {
      id: &id,
      key: &asked.key,
    };
    let placing = Placing {
      version: &asked.version,
      hash: &asked.hash,
      files: &asked.files,
      parts: &asked.parts,
      every: &asked.every,
      first: asked.first,
    };
    let _held = installed_items::hold(&account, &id).await;
    let recorded = std::future::ready(Ok::<(), installed_items::Fault>(()));

    installed_items::install(&ground, &account, plugin, placing, recorded).await?;
    Ok(done())
  }
}

crate::moved!(PlaceInstalledItems {
  id: "placeInstalledItems",
  summary: "Move the account's copy onto a version, a first copy that fails taken back.",
  params: [OWNER_ACCOUNT_IN_PATH, APP_ID_IN_PATH],
  body: InstalledItemPlace,
  answers: [200: Value],
  codes: [
    "bad-request",
    "forbidden",
    "not-found",
    "name-taken",
    "no-runner",
    "runner-unreached",
    "app-refused",
    "permission-withheld",
    "access-unchecked",
    "secret-missing",
  ],
});

/// `POST /installed-items/{ownerAccount}/{appId}/remove`: the account's copy taken away.
pub struct RemoveInstalledItems;

impl Route for RemoveInstalledItems {
  const METHOD: Method = Method::POST;
  const PATH: &'static str = "/installed-items/{ownerAccount}/{appId}/remove";

  async fn answer(&self, mut call: Call) -> Result<Response, Refused> {
    let (ground, account, id, asked) = asked::<InstalledItemHeld>(&mut call).await?;
    let plugin = Plugin {
      id: &id,
      key: &asked.key,
    };
    let _held = installed_items::hold(&account, &id).await;

    installed_items::remove(&ground, &account, plugin, &asked.every).await?;
    Ok(done())
  }
}

crate::moved!(RemoveInstalledItems {
  id: "removeInstalledItems",
  summary: "Take the account's copy away.",
  params: [OWNER_ACCOUNT_IN_PATH, APP_ID_IN_PATH],
  body: InstalledItemHeld,
  answers: [200: Value],
  codes: [
    "bad-request",
    "forbidden",
    "not-found",
    "name-taken",
    "no-runner",
    "runner-unreached",
    "app-refused",
    "permission-withheld",
    "access-unchecked",
    "secret-missing",
  ],
});

/// `POST /installed-items/{ownerAccount}/{appId}/adopt`: the copy's items made the account's own.
pub struct AdoptInstalledItems;

impl Route for AdoptInstalledItems {
  const METHOD: Method = Method::POST;
  const PATH: &'static str = "/installed-items/{ownerAccount}/{appId}/adopt";

  async fn answer(&self, mut call: Call) -> Result<Response, Refused> {
    let (ground, account, id, asked) = asked::<InstalledItemHeld>(&mut call).await?;
    let plugin = Plugin {
      id: &id,
      key: &asked.key,
    };
    let _held = installed_items::hold(&account, &id).await;

    installed_items::adopt(&ground, &account, plugin, &asked.every).await?;
    Ok(done())
  }
}

crate::moved!(AdoptInstalledItems {
  id: "adoptInstalledItems",
  summary: "Make the items of the account's copy the account's own.",
  params: [OWNER_ACCOUNT_IN_PATH, APP_ID_IN_PATH],
  body: InstalledItemHeld,
  answers: [200: Value],
  codes: [
    "bad-request",
    "forbidden",
    "not-found",
    "name-taken",
    "no-runner",
    "runner-unreached",
    "app-refused",
    "permission-withheld",
    "access-unchecked",
    "secret-missing",
  ],
});

/// `POST /installed-items/{ownerAccount}/{appId}/settle`: the lessons and voices held for the account set to the
/// installed copy.
pub struct SettleInstalledItems;

impl Route for SettleInstalledItems {
  const METHOD: Method = Method::POST;
  const PATH: &'static str = "/installed-items/{ownerAccount}/{appId}/settle";

  async fn answer(&self, mut call: Call) -> Result<Response, Refused> {
    let (ground, account, _, asked) = asked::<InstalledItemSettle>(&mut call).await?;

    installed_items::settle_lessons(&ground, &account, &asked.key, &asked.lessons).await;
    installed_items::settle_voices(&ground, &account).await;
    Ok(done())
  }
}

crate::moved!(SettleInstalledItems {
  id: "settleInstalledItems",
  summary: "Set the lessons and voices held for the account to the installed copy.",
  params: [OWNER_ACCOUNT_IN_PATH, APP_ID_IN_PATH],
  body: InstalledItemSettle,
  answers: [200: Value],
  codes: [
    "bad-request",
    "forbidden",
    "not-found",
    "name-taken",
    "no-runner",
    "runner-unreached",
    "app-refused",
    "permission-withheld",
    "access-unchecked",
    "secret-missing",
  ],
});

/// `GET /own-items/{ownerAccount}/{kind}/{name}`: the files of an item of the account's own.
pub struct GetOwnItem;

impl Route for GetOwnItem {
  const METHOD: Method = Method::GET;
  const PATH: &'static str = "/own-items/{ownerAccount}/{kind}/{name}";

  async fn answer(&self, call: Call) -> Result<Response, Refused> {
    let ground = service_only(&call).await?;
    let account = account_of(&call)?;
    let kind = call.param("kind").unwrap_or_default().to_owned();
    let name = call.param("name").unwrap_or_default().to_owned();
    let (title, description) = (call.query("title"), call.query("description"));
    let (title, description) = (title.as_deref(), description.as_deref());
    let files = installed_items::own_item(&ground, &account, &kind, &name, title, description).await?;

    Ok(answer(StatusCode::OK, json(&OwnItem { files })))
  }
}

crate::moved!(GetOwnItem {
  id: "getOwnItem",
  tag: "installed-items",
  summary: "The files of an app, MCP server, skill or voice of the account's own.",
  params: [OWNER_ACCOUNT_IN_PATH, OWN_KIND_IN_PATH, OWN_NAME_IN_PATH, TITLE_IN_QUERY, DESCRIPTION_IN_QUERY],
  answers: [200: OwnItem],
  codes: [
    "bad-request",
    "forbidden",
    "not-found",
    "no-runner",
    "runner-unreached",
    "app-refused",
    "no-speech",
    "voice-not-ready",
    "upstream-failed",
  ],
});

/// `POST /review-runs`: one input reviewed by the maker's reviewer.
pub struct CreateReviewRun;

impl Route for CreateReviewRun {
  const METHOD: Method = Method::POST;
  const PATH: &'static str = "/review-runs";

  async fn answer(&self, mut call: Call) -> Result<Response, Refused> {
    let ground = service_only(&call).await?;
    let asked: ReviewRunAsk = body_of(&mut call).await?;
    let maker = asked.account.as_deref().map(str::parse::<i64>).transpose().map_err(|_| {
      Refused::new(StatusCode::BAD_REQUEST, "the account is a person's number").with_code("bad-request")
    })?;
    let road = match &asked.road {
      Some(named) => Some(review_entry(&ground, named).await.map_err(|why| why.with_field("road"))?),
      None => None,
    };
    let unreviewed =
      |why: String| Refused::new(StatusCode::BAD_GATEWAY, why).with_code("review-unavailable");
    let reviewer = crate::translate::reviewer(&ground, maker, road.as_ref()).await.map_err(unreviewed)?;
    let report = crate::translate::review_app(&ground, &reviewer, &asked.input)
      .await
      .map_err(unreviewed)?;

    Ok(answer(StatusCode::OK, json(&ReviewRun { report })))
  }
}

crate::moved!(CreateReviewRun {
  id: "createReviewRuns",
  tag: "reviews",
  summary: "One input reviewed by the maker's reviewer, on the road named where neither stands.",
  body: ReviewRunAsk,
  answers: [200: ReviewRun],
  codes: ["bad-request", "forbidden", "review-unavailable"],
});
