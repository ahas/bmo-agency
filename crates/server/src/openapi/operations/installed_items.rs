//! The installed items, the account's own items and a review run.

use super::*;

const fn placing(
  path: &'static str,
  id: &'static str,
  summary: &'static str,
  body: &'static str,
) -> Operation {
  Operation {
    method: "POST",
    path,
    id,
    tag: "installed-items",
    summary,
    params: &[OWNER_ACCOUNT_IN_PATH, APP_ID_IN_PATH],
    body: Some(body),
    answers: &[(200, Some("Value"), false)],
    codes: &[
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
  }
}

pub(in crate::openapi) const INSTALLED_ITEMS: &[Operation] = &[
  placing(
    "/installed-items/{ownerAccount}/{appId}/check",
    "checkInstalledItems",
    "Whether these items could be placed for the account, nothing written.",
    "InstalledItemCheck",
  ),
  placing(
    "/installed-items/{ownerAccount}/{appId}/place",
    "placeInstalledItems",
    "Move the account's copy onto a version, a first copy that fails taken back.",
    "InstalledItemPlace",
  ),
  placing(
    "/installed-items/{ownerAccount}/{appId}/remove",
    "removeInstalledItems",
    "Take the account's copy away.",
    "InstalledItemHeld",
  ),
  placing(
    "/installed-items/{ownerAccount}/{appId}/adopt",
    "adoptInstalledItems",
    "Make the items of the account's copy the account's own.",
    "InstalledItemHeld",
  ),
  placing(
    "/installed-items/{ownerAccount}/{appId}/settle",
    "settleInstalledItems",
    "Set the lessons and voices held for the account to the installed copy.",
    "InstalledItemSettle",
  ),
  Operation {
    method: "GET",
    path: "/own-items/{ownerAccount}/{kind}/{name}",
    id: "getOwnItem",
    tag: "installed-items",
    summary: "The files of an app, MCP server, skill or voice of the account's own.",
    params: &[
      OWNER_ACCOUNT_IN_PATH,
      OWN_KIND_IN_PATH,
      OWN_NAME_IN_PATH,
      TITLE_IN_QUERY,
      DESCRIPTION_IN_QUERY,
    ],
    body: None,
    answers: &[(200, Some("OwnItem"), false)],
    codes: &[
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
  },
  Operation {
    method: "POST",
    path: "/review-runs",
    id: "createReviewRuns",
    tag: "reviews",
    summary: "One input reviewed by the maker's reviewer, on the road named where neither stands.",
    params: &[],
    body: Some("ReviewRunAsk"),
    answers: &[(200, Some("ReviewRun"), false)],
    codes: &["bad-request", "forbidden", "review-unavailable"],
  },
];
