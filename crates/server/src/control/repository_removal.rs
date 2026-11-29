//! A repository removed in a confirmed step of two calls, by the owner alone (docs/repositories.md, 「Removing a
//! repository」; docs/api.md, 「repositories, prefix-checks and room-holdings」): the first call answers what the
//! removal would take and a token, the second names the token and removes it. A token stands for one repository,
//! one caller and the checkouts the first call listed, is used once and lapses after the policy's seconds.

use std::collections::HashMap;
use std::sync::Mutex;

use axum::http::{Method, StatusCode};
use axum::response::{IntoResponse, Response};
use policy::workers::WORKERS;
use serde_json::{Value, json};

use super::repository_routes::{held_checkout, not_found, take_away, view};
use super::{Bearer, Call, Refused, Route, answer};
use crate::access::Acting;
use crate::now_ms;
use crate::repositories;

/// The capability a run's session record holds where the run may remove a repository, one of the capabilities that
/// operate the platform (`policy/person-nodes.toml`).
pub const CAPABILITY: &str = "repositories.remove";

/// One first call's token, as its second call is judged against it.
struct Pending {
  repository: String,
  caller: String,
  checkouts: Value,
  expires_at: i64,
}

/// The tokens first calls answered and no second call has used yet, by token. They stand in this process alone: a
/// restart drops them, and the caller asks for another.
#[derive(Default)]
pub struct Confirmations {
  pending: Mutex<HashMap<String, Pending>>,
}

impl Confirmations {
  /// A new token for the removal of `repository` by `caller`, the checkouts it would take bound to it, and when
  /// it lapses; the lapsed tokens are dropped as it is made.
  fn issue(&self, repository: &str, caller: &str, checkouts: &Value, now: i64) -> (String, i64) {
    let token = uuid::Uuid::new_v4().simple().to_string();
    let expires_at = now + WORKERS.removal_confirmation_seconds * 1000;
    let mut pending = self.pending.lock().unwrap_or_else(std::sync::PoisonError::into_inner);

    pending.retain(|_, held| held.expires_at > now);
    pending.insert(
      token.clone(),
      Pending {
        repository: repository.to_owned(),
        caller: caller.to_owned(),
        checkouts: checkouts.clone(),
        expires_at,
      },
    );

    (token, expires_at)
  }

  /// Whether `token` stands for this removal by this caller of these checkouts now; the token is used up either
  /// way.
  fn redeem(&self, token: &str, repository: &str, caller: &str, checkouts: &Value, now: i64) -> bool {
    let mut pending = self.pending.lock().unwrap_or_else(std::sync::PoisonError::into_inner);

    pending.remove(token).is_some_and(|held| {
      held.expires_at > now
        && held.repository == repository
        && held.caller == caller
        && held.checkouts == *checkouts
    })
  }
}

fn withheld() -> Refused {
  Refused::new(
    StatusCode::FORBIDDEN,
    "Removing a repository is the owner's alone: the administrator's account or the owner's supervisors.",
  )
  .with_code("removal-withheld")
  .with_recourse(
    Some("the administrator's account in the console, or a supervisor of the owner's".to_owned()),
    Some("Ask the owner to remove it from the console's repository tab, or ask his supervisor.".to_owned()),
  )
}

/// Who asks, as a token is bound to it, where the caller may remove a repository at all: a run whose record holds
/// the capability, by its holder; the control token's call as the platform, by the key it carries.
fn remover(call: &Call) -> Result<String, Refused> {
  match call.bearer() {
    Bearer::Run {
      holder,
      capabilities,
    } if capabilities.contains(CAPABILITY) => Ok(format!("run:{holder}")),
    Bearer::Run { .. } => Err(withheld()),
    Bearer::Control => match Acting::of(call)? {
      Acting::Platform => Ok(format!("control:{}", call.header("owner-key").unwrap_or_default().trim())),
      Acting::Person(_) => Err(withheld()),
    },
  }
}

/// `DELETE /repositories/{repositoryName}`: a repository no job holds a checkout of, removed by the owner in two
/// calls.
pub struct RepositoryDelete;

impl Route for RepositoryDelete {
  const METHOD: Method = Method::DELETE;
  const PATH: &'static str = "/repositories/{repositoryName}";
  const TAKES_RUN_TOKEN: bool = true;

  async fn answer(&self, call: Call) -> Result<Response, Refused> {
    let caller = remover(&call)?;
    let name = call.param("repositoryName").unwrap_or_default().to_owned();
    let ground = call.ground();
    let repository = repositories::named(call.store(), &name).await?.ok_or_else(|| not_found(&name))?;

    if let Some(checkout) = held_checkout(ground, &name).await? {
      return Err(
        Refused::new(StatusCode::CONFLICT, format!("A job holds {checkout}, a checkout of {name}."))
          .with_code("conflict"),
      );
    }

    let checkouts = view(ground, &repository).await?["checkouts"].take();
    let now = now_ms();
    let removals = ground.removals();

    let Some(token) = call.query("confirmation").map(|token| token.trim().to_owned()) else {
      let (token, expires_at) = removals.issue(&name, &caller, &checkouts, now);

      return Ok(answer(
        StatusCode::PRECONDITION_REQUIRED,
        json!({
          "code": "confirmation-required",
          "error": format!("Removing {name} takes away its registration and every checkout listed; nothing is removed yet."),
          "next": format!("Call again naming confirmation={token} before it lapses to remove {name}."),
          "repositoryName": name,
          "checkouts": checkouts,
          "confirmation": token,
          "expiresAt": expires_at,
        }),
      ));
    };

    if !removals.redeem(&token, &name, &caller, &checkouts, now) {
      return Err(
        Refused::new(
          StatusCode::CONFLICT,
        format!(
          "The confirmation does not stand for removing {name}: it is unknown, used, lapsed, another's, or its \
           checkouts have changed since."
        ),
      )
        .with_code("confirmation-mismatch")
        .with_recourse(None, Some(format!("Call again naming no confirmation to see what removing {name} takes now."))),
      );
    }

    take_away(ground, &name).await?;

    Ok(StatusCode::NO_CONTENT.into_response())
  }
}

crate::moved!(RepositoryDelete);
