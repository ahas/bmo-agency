//! The skills and MCP servers an account attaches to its agents, across the boundary (docs/api.md,
//! 「attachments」): listed and set one holder at a time, through `crate::attachments`, with the built-ins each holder
//! is handed beside them. A caller naming a person acts on that person's account alone, and changes what its agents
//! are handed only where the delegation chain lets the person (`agency.agent-extensions`).

use axum::http::{Method, StatusCode};
use axum::response::Response;
use bmo_agency_client::{AttachmentMay, AttachmentSet};

use super::personal_skill_routes::{OWN_ACCOUNT, account_of, json};
use super::{Call, Refused, Route, answer};
use crate::attachments;
use crate::organisation::own_agents::{self, Permission};
use crate::places::Ground;

/// The person an account is, where it is one the delegation chain answers for.
fn person_of(account: &str) -> Option<i64> {
  account.parse().ok()
}

/// Whether the account's person may change what its agents are handed; allowed for an account that is no person.
async fn may(ground: &Ground, account: &str) -> Result<Permission, Refused> {
  match person_of(account) {
    Some(person) => own_agents::may_change_extensions(ground, person).await,
    None => Ok(Permission {
      allowed: true,
      from: None,
    }),
  }
}

/// `GET /attachments/{ownerAccount}`: the account's holders and what is attached to each.
pub struct ListAttachments;

impl Route for ListAttachments {
  const METHOD: Method = Method::GET;
  const PATH: &'static str = "/attachments/{ownerAccount}";

  async fn answer(&self, call: Call) -> Result<Response, Refused> {
    let account = account_of(&call, OWN_ACCOUNT).await?;
    let ground = call.shared_ground();

    let mut listing = attachments::listing(&ground, &account).await?;

    listing.may = may(&ground, &account).await.ok().map(|permission| AttachmentMay {
      allowed: permission.allowed,
      from: permission.from,
    });

    Ok(answer(StatusCode::OK, json(&listing)))
  }
}

crate::moved!(ListAttachments {
  id: "listAttachments",
  summary: "The account's holders, what each line takes, the built-ins each is handed and what is attached to each, the skills and MCP servers that may be, and whether the person may change them.",
  params: [OWNER_ACCOUNT_IN_PATH],
  answers: [200: AttachmentList],
  codes: ["bad-request", "forbidden", "app-refused"],
});

/// `PUT /attachments/{ownerAccount}/{holderKind}/{holder}`: one holder's attached skills and MCP servers set whole.
pub struct SetAttachments;

impl Route for SetAttachments {
  const METHOD: Method = Method::PUT;
  const PATH: &'static str = "/attachments/{ownerAccount}/{holderKind}/{holder}";

  async fn answer(&self, mut call: Call) -> Result<Response, Refused> {
    let account = account_of(&call, OWN_ACCOUNT).await?;
    let kind = call.param("holderKind").unwrap_or_default().trim().to_owned();
    let holder = call.param("holder").unwrap_or_default().trim().to_owned();
    let ground = call.shared_ground();
    let asked: AttachmentSet = serde_json::from_value(call.body().await?)
      .map_err(|why| Refused::new(StatusCode::BAD_REQUEST, format!("the body does not read: {why}")))?;

    may(&ground, &account)
      .await?
      .required("agent-extensions-withheld", "change the skills and MCP servers their agents are handed")?;

    if let Some(built_in) = &asked.built_in {
      attachments::set_built_in(&ground, &account, (&kind, &holder), built_in).await?;
    }

    let set = attachments::set(&ground, &account, (&kind, &holder), &asked.skills, &asked.mcp).await?;

    Ok(answer(StatusCode::OK, json(&set)))
  }
}

crate::moved!(SetAttachments {
  id: "setAttachments",
  summary: "Set one holder's attached skills and MCP servers whole, and the built-ins it uses where the body names them.",
  params: [
    OWNER_ACCOUNT_IN_PATH,
    Param {
      name: "holderKind",
      place: "path",
      required: true,
      kind: "string",
      description: "supervisor or agent",
    },
    Param {
      name: "holder",
      place: "path",
      required: true,
      kind: "string",
      description: "the holder's name",
    },
  ],
  body: AttachmentSet,
  answers: [200: AttachmentHolder],
  codes: [
    "bad-request",
    "forbidden",
    "not-found",
    "line-takes-none",
    "app-refused",
    "agent-extensions-withheld",
    "declared-fixed",
    "access-unchecked",
  ],
});
