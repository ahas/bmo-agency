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
use crate::relations::{PLATFORM, Relation};
use crate::repositories;
use crate::run_acting::{self, Needs};

/// The object the platform owns in agency's namespace, which a run of no account's agent stands on.
const PLATFORM_OWNED: &str = "agency/platform:root";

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
    let token = crate::minted_token::fresh();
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
    "Removing a repository is the platform's operator's alone: a platform administrator's account or one of its supervisors.",
  )
  .with_code("removal-withheld")
  .with_recourse(
    Some("a platform administrator's account in the console, or one of its supervisors".to_owned()),
    Some("Ask the platform's operator to remove it from the console's repository tab, or ask the operator's supervisor.".to_owned()),
  )
}

/// Who asks, as a token is bound to it, where the caller may remove a repository at all: a run whose holder holds
/// the capability, by its holder, its record's or what a record issued for it now would hold (「operates_now」); the
/// control token's or a unit key's call carrying no `Owner-Key`, as the deployment's own, or naming a person the
/// relations answer `admin` on the platform, by their account, whose standing on the repository itself the managed
/// routes' judgement (`crate::access::judge`) read before; a call naming any other account is refused, whatever its
/// `Owner-Role`
/// (docs/api.md, 「Who a caller acts for」).
fn remover(call: &Call) -> impl std::future::Future<Output = Result<String, Refused>> + Send + 'static {
  let run = match call.bearer() {
    Bearer::Run {
      holder,
      capabilities,
    } => Some((holder.clone(), capabilities.contains(CAPABILITY))),
    Bearer::Control | Bearer::Caller { .. } => None,
  };
  let (acting, ground) = (Acting::of(call), call.shared_ground());

  async move {
    match run {
      Some((holder, held)) => {
        if !held && !crate::lines::token::operates_now(&ground, &holder, CAPABILITY).await? {
          return Err(withheld());
        }

        // The run's program removes only while one of its agent's runs is open and stands for an owner who is a
        // platform administrator, or for the platform where the agent is no account's.
        let runs = run_acting::open_of_agent(&ground, &holder).await?;

        run_acting::judge(
          &ground,
          &runs,
          &Needs {
            relation: Relation::Admin,
            object: PLATFORM,
            platform: PLATFORM_OWNED,
          },
        )
        .await?;

        Ok(format!("run:{holder}"))
      }
      None => match acting.await? {
        Acting::Service => Ok("control:".to_owned()),
        person @ Acting::Person(account) => {
          if person.with_platform(&ground).await? {
            Ok(format!("control:{account}"))
          } else {
            Err(withheld())
          }
        }
      },
    }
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
    let caller = remover(&call).await?;
    let name = call.param("repositoryName").unwrap_or_default().to_owned();
    let ground = call.ground();
    let repository = repositories::named(call.store(), &name).await?.ok_or_else(|| not_found(&name))?;
    // The name the row holds now, where the call named one it stood under before a rename.
    let name = repository.name.clone();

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

crate::moved!(RepositoryDelete {
  id: "deleteRepository",
  summary: "Remove a repository no job holds a checkout of, in two calls: what goes and a token, then the removal naming it.",
  params: [
    REPOSITORY_NAME_IN_PATH,
    Param {
      name: "confirmation",
      place: "query",
      required: false,
      kind: "string",
      description: "the token the first call answered; without it the call removes nothing",
    },
  ],
  answers: [204, 428: RepositoryRemoval],
  codes: ["not-found", "conflict", "removal-withheld", "confirmation-mismatch"],
});
