//! `GET /credentials`: every credential a row's owner may name on a road, the platform's, a unit's or a person's,
//! in one read (docs/supply.md, 「A road naming a credential」): the Claude accounts and the gateway roads' keys, each
//! with its owner and its state, and, for a person, whether their supply order holds its source.

use std::path::Path;

use axum::http::{Method, StatusCode};
use axum::response::Response;
use policy::fill_marks;
use policy::supply::SUPPLY;
use serde_json::{Value, json};

use super::claude_accounts::{self, Account};
use super::{Call, Refused, Route, answer};
use crate::access::Acting;
use crate::credentials::{self, Holder, Key, Owner};
use crate::places::Ground;
use crate::supply::{self, CLAUDE_CODE, PERSONAL, sources};

/// The sources a person's runs may take, as their supply order holds them now, and their path's units.
struct Order {
  sources: Vec<String>,
  units: Vec<i64>,
  path: Vec<i64>,
}

impl Order {
  // The source a person's run on a credential of `owner` would take and their order does not hold, none where it
  // holds it: the supply's own judgement.
  fn missing(&self, owner: Owner, person: i64) -> Option<&'static str> {
    credentials::sources_for(credentials::wanted(owner, person, &self.path), &self.sources, &self.units)
      .err()
  }
}

async fn order_of(ground: &Ground, person: i64) -> Order {
  let ask = supply::hook::OrderAsk {
    run: format!("credentials-{person}-{}", crate::now_ms()),
    account: person,
    provider: String::new(),
    model: String::new(),
    kind: supply::Kind::Send,
    job: None,
    supervisor: None,
    room: None,
  };
  let sources = supply::hook::order(&ground.hooks, ask)
    .await
    .unwrap_or_else(|| vec![PERSONAL.to_owned()]);
  let units = sources::units_for(ground, person, &sources).await;
  let path = sources::path_for(ground, person).await;

  Order {
    sources,
    units,
    path,
  }
}

fn owner_view(owner: Owner) -> Value {
  match owner {
    Owner::Nobody => json!({ "owner": "none", "ownerAccount": null, "ownerUnit": null }),
    Owner::Person(account) => json!({ "owner": "person", "ownerAccount": account, "ownerUnit": null }),
    Owner::Unit(unit) => json!({ "owner": "unit", "ownerAccount": null, "ownerUnit": unit }),
  }
}

// One credential as the read answers it, `closed` the sentence a run on it would be closed with for the person's
// order, null where it is not.
fn item(base: Value, owner: Owner, order: Option<&Order>, person: Option<i64>) -> Value {
  let mut item = base;
  let closed = match (order, person) {
    (Some(order), Some(person)) => order.missing(owner, person).map(|source| {
      let reference = item["reference"].as_str().unwrap_or_default().to_owned();

      fill_marks(&SUPPLY.words.credential_closed, &[("credential", &reference), ("source", source)])
    }),
    _ => None,
  };

  if let (Some(item), Some(owned)) = (item.as_object_mut(), owner_view(owner).as_object()) {
    item.extend(owned.clone());
    item.insert("closed".to_owned(), json!(closed));
  }

  item
}

fn account_view(account: &Account, data_root: &Path) -> Value {
  let state = if !account.enabled {
    "off"
  } else if account.needs_login_at.is_some() && !account.backed_by_token(data_root) {
    "needs-login"
  } else {
    "open"
  };

  json!({
    "reference": account.id,
    "provider": CLAUDE_CODE,
    "kind": account.credential.kind().word(),
    "name": account.name,
    "place": account.place,
    "state": state,
  })
}

fn key_view(key: &Key) -> Value {
  let state = if !key.enabled {
    "off"
  } else if key.refused_at.is_some() {
    "refused"
  } else {
    "open"
  };

  json!({
    "reference": credentials::key_reference(key.id),
    "provider": key.road,
    "kind": "key",
    "name": null,
    "place": key.place,
    "state": state,
  })
}

fn id_param(call: &Call, field: &'static str, sentence: &'static str) -> Result<Option<i64>, Refused> {
  call
    .query(field)
    .map(|id| {
      id.trim()
        .parse::<i64>()
        .ok()
        .filter(|id| *id > 0)
        .ok_or_else(|| Refused::new(StatusCode::UNPROCESSABLE_ENTITY, sentence).with_field(field))
    })
    .transpose()
}

/// `GET /credentials`: the credentials the caller's rows may name, a person's rows' with `account` for the platform's
/// or the administrator's call, or a unit's declarations' with `unit`.
pub struct CredentialList;

impl Route for CredentialList {
  const METHOD: Method = Method::GET;
  const PATH: &'static str = "/credentials";

  async fn answer(&self, call: Call) -> Result<Response, Refused> {
    let unit = id_param(&call, "unit", "unit: an organisation unit's id.")?;
    let account = id_param(&call, "account", "account: a person's account id.")?;
    let (ground, acting) = (call.shared_ground(), Acting::of(&call).await?);

    if let Some(unit) = unit {
      super::organisation_supply::head_of(&ground, acting, unit).await?;
    }

    let person = match (unit, account, acting) {
      (Some(_), Some(_), _) => {
        return Err(
          Refused::new(StatusCode::UNPROCESSABLE_ENTITY, "Name a unit or an account, not both.")
            .with_field("account"),
        );
      }
      (None, Some(account), Acting::Person(person)) if account != person => {
        return Err(Refused::new(
          StatusCode::FORBIDDEN,
          "A person reads the credentials of their own rows alone.",
        ));
      }
      (None, Some(account), _) => Some(account),
      (None, None, Acting::Person(person)) => Some(person),
      _ => None,
    };
    let holder = credentials::holder(&ground, person, unit).await;
    let order = match person {
      Some(person) => Some(order_of(&ground, person).await),
      None => None,
    };
    let mut items = Vec::new();

    for account in claude_accounts::accounts(&ground.db).await? {
      let owner = Owner::of_account(&account);

      if holder.may_name(owner) {
        items.push(item(account_view(&account, &ground.roots.data), owner, order.as_ref(), person));
      }
    }

    for key in credentials::keys(&ground.db).await? {
      let owner = Owner::of_key(&key);

      if holder.may_name(owner) {
        items.push(item(key_view(&key), owner, order.as_ref(), person));
      }
    }

    let (kind, units) = match &holder {
      Holder::Nobody => ("none", Vec::new()),
      Holder::Person { units, .. } => ("person", units.clone()),
      Holder::Unit { units } => ("unit", units.clone()),
    };

    Ok(answer(
      StatusCode::OK,
      json!({
        "holder": kind,
        "account": person,
        "unit": unit,
        "units": units,
        "order": order.as_ref().map(|order| &order.sources),
        "items": items,
      }),
    ))
  }
}

crate::moved!(CredentialList {
  id: "credentials",
  tag: "accounts",
  summary: "Every credential the caller's rows, or a unit's declarations, may name on a road.",
  params: [
    Param {
      name: "unit",
      place: "query",
      required: false,
      kind: "integer",
      description: "the unit whose declarations' credentials are read; its head's or the platform's call",
    },
    Param {
      name: "account",
      place: "query",
      required: false,
      kind: "integer",
      description: "the person whose rows' credentials are read; the platform's or the administrator's call",
    },
  ],
  answers: [200: Credentials],
  codes: ["forbidden", "unprocessable-entity", "access-unchecked"],
});
