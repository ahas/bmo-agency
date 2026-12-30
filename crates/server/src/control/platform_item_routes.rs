//! The platform's apps, tools and skills across the boundary (docs/api.md, 「platform items」), through
//! `crate::platform_items`: every item to any caller, its users and the personal items narrowed to what the caller
//! reaches.

use axum::http::{Method, StatusCode};
use axum::response::Response;

use super::personal_skill_routes::json;
use super::{Call, Refused, Route, answer};
use crate::access::Acting;
use crate::organisation::resources::{Reach, chain};
use crate::platform_items;

/// `GET /platform-items`: every app, tool and skill, with who uses each.
pub struct ListPlatformItems;

impl Route for ListPlatformItems {
  const METHOD: Method = Method::GET;
  const PATH: &'static str = "/platform-items";

  async fn answer(&self, call: Call) -> Result<Response, Refused> {
    let acting = Acting::of(&call).await?;
    let ground = call.shared_ground();
    let chain = chain(&ground);
    let asked = call.query("ownerAccount");
    let narrowed = call.query("unit").is_some() || call.query("platform").is_some();
    let mut reach = Reach::of_call(acting, &call, &chain).await?;
    // The account whose own items are listed: the one asked for, else the signed-in person's where the call is not
    // narrowed to a unit or the platform.
    let account = match (asked.and_then(|asked| asked.trim().parse().ok()), acting) {
      (Some(asked), _) => Some(asked),
      (None, Acting::Person(person)) if !narrowed => Some(person),
      _ => None,
    };
    let account = match account {
      Some(account) if reach.reaches_row(Some(account), None).await? => Some(account),
      _ => None,
    };
    let listed = platform_items::listing(&ground, &mut reach, account).await?;

    Ok(answer(StatusCode::OK, json(&listed)))
  }
}

crate::moved!(ListPlatformItems {
  id: "listPlatformItems",
  tag: "platform items",
  summary: "Every app, tool and skill, with the roles, supervisors and agents the caller reaches that use each, and an account's own skills and MCP servers.",
  params: [OWNER_ACCOUNT_IN_QUERY, UNIT_IN_QUERY, UNIT_SUBTREE_IN_QUERY, PLATFORM_IN_QUERY],
  answers: [200: PlatformItems],
  codes: ["tool-host-unread", "apps-unread"],
});
