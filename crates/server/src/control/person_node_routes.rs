//! The nodes an account owns and a unit holds across the boundary (docs/api.md, 「person-nodes」 and 「unit-nodes」):
//! an account's records, read with whether each node's link is up, set by the callers the node lets set them
//! (docs/person-nodes.md, 「An organisation's nodes」), and taken away; a unit's nodes, given and delegated down by
//! the platform and the units' heads; and who reaches a node.

use axum::http::{Method, StatusCode};
use axum::response::{IntoResponse, Response};
use serde_json::{Value, json};

use super::{Call, Refused, Route, answer, forbidden, query_text, unanswered};
use crate::access::Acting;
use crate::person_nodes::{self, Marks, PersonNode, Setter};
use crate::places::Ground;
use crate::watches::links::link_heard;

fn account_of(call: &Call) -> Result<String, Refused> {
  call
    .param("ownerAccount")
    .map(str::trim)
    .filter(|account| !account.is_empty())
    .map(str::to_owned)
    .ok_or_else(|| Refused::new(StatusCode::BAD_REQUEST, "an account is required"))
}

/// A record as the boundary reads it: with whether its node's link is up now, as a run of the account judges it.
fn read(call: &Call, record: &PersonNode) -> Value {
  let mut read = json!(record);
  read["linked"] = json!(link_heard(&call.ground().roots.data, &record.node));
  read
}

/// `GET /person-nodes`: every account's node, by account.
pub struct ListPersonNodes;

impl Route for ListPersonNodes {
  const METHOD: Method = Method::GET;
  const PATH: &'static str = "/person-nodes";

  async fn answer(&self, call: Call) -> Result<Response, Refused> {
    let items: Vec<Value> = person_nodes::every(call.store())
      .await?
      .iter()
      .map(|record| read(&call, record))
      .collect();

    Ok(answer(StatusCode::OK, json!({ "items": items, "more": false })))
  }
}

crate::moved!(ListPersonNodes {
  id: "listPersonNodes",
  summary: "Every account's node, by account.",
  answers: [200: PersonNodeList],
});

/// Who a call sets a record or gives a unit a node as, read as every caller is (docs/api.md, 「Who a caller acts
/// for」): the person `Owner-Key` names, an administrator where the account service's relations answer them `admin`
/// on the platform and never by `Owner-Role`; else the deployment's own call.
///
/// A service sets or clears a node record only where it holds `editor` on the node, as the relations name it, or on
/// every node where none is named (`agency/node:*`).
fn setter_of(
  call: &Call,
  node: Option<&str>,
) -> impl std::future::Future<Output = Result<Setter, Refused>> + Send + 'static {
  let acting = Acting::of(call);
  let ground = call.shared_ground();
  let object = format!("agency/node:{}", node.unwrap_or("*"));
  let holds = call.service_holds("editor", object.clone());

  async move {
    Ok(match acting.await? {
      Acting::Service => {
        if !holds.await? {
          return Err(forbidden(format!("The calling service holds no editor on {object}")).of_key());
        }

        Setter::Deployment
      }
      Acting::Person(person) => Setter::Person {
        person,
        administrator: crate::relations::is_admin(&ground, person).await?,
      },
    })
  }
}

// Whether the account a path or query names stands `admin` on the platform, as the relations answer.
async fn account_is_admin(ground: &crate::places::Ground, account: &str) -> Result<bool, Refused> {
  match account.parse::<i64>() {
    Ok(user) => Ok(crate::relations::is_admin(ground, user).await?),
    Err(_) => Ok(false),
  }
}

/// Whether `setter` may take `account`'s record on `node` away, or all of its records where no node is named, judged
/// by `person_nodes::may_clear` over the units holding the node, its records and whether the setter heads one.
async fn may_clear(
  ground: &Ground,
  setter: Setter,
  account: &str,
  node: Option<&str>,
) -> Result<(), Refused> {
  let refused = |why: person_nodes::SetRefused| forbidden(why.to_string());
  let Some(node) = node else {
    return person_nodes::may_clear(setter, account, None, false).map_err(refused);
  };
  let units = person_nodes::units_of(&ground.db, node).await?;
  let heads = match setter.person() {
    Some(person) if !units.is_empty() => heads_any(ground, person, &units).await?,
    _ => false,
  };
  let records = person_nodes::records_on(&ground.db, node).await?;
  let held = person_nodes::Held {
    node,
    units: &units,
    records: &records,
  };

  person_nodes::may_clear(setter, account, Some(&held), heads).map_err(refused)
}

/// Whether the person heads any of `units`, as the chain answers each unit's link.
async fn heads_any(ground: &Ground, person: i64, units: &[i64]) -> Result<bool, Refused> {
  for unit in units {
    if crate::organisation::resources::heads(ground, Acting::Person(person), *unit).await? {
      return Ok(true);
    }
  }

  Ok(false)
}

/// The units on an account's path, as the chain names them for the organisation's resources.
async fn units_of_account(ground: &Ground, account: &str) -> Result<Vec<i64>, Refused> {
  let Ok(person) = account.parse::<i64>() else {
    return Ok(Vec::new());
  };
  let answer = crate::chain::resolve(
    &crate::apps::service(ground),
    crate::organisation::resources::key(),
    crate::chain::Subject::Person(person),
  )
  .await
  .map_err(|_| crate::organisation::unchecked())?;

  let path = answer.as_ref().map(crate::chain::path_of).unwrap_or_default();

  Ok(path.iter().filter_map(|link| link.strip_prefix("unit:")?.parse().ok()).collect())
}

/// Whether `setter` may set `account`'s record on `node`, judged by `person_nodes::may_set` over what the store and
/// the chain answer: the units holding the node, the account's units and whether the setter heads a holding unit,
/// both asked only for a unit's node.
async fn may_set(ground: &Ground, setter: Setter, account: &str, node: &str) -> Result<(), Refused> {
  let units = person_nodes::units_of(&ground.db, node).await?;
  let (standing, heads) = if units.is_empty() {
    (Vec::new(), false)
  } else {
    let heads = match setter.person() {
      Some(person) => heads_any(ground, person, &units).await?,
      None => false,
    };

    (units_of_account(ground, account).await?, heads)
  };
  let records = person_nodes::records_on(&ground.db, node).await?;
  let held = person_nodes::Held {
    node,
    units: &units,
    records: &records,
  };

  person_nodes::may_set(setter, account, &held, &standing, heads).map_err(|refused| {
    let code = match refused {
      person_nodes::SetRefused::NotInUnit { .. } => "not-in-unit",
      _ => "forbidden",
    };

    Refused::new(StatusCode::FORBIDDEN, refused.to_string()).with_code(code)
  })
}

fn flag(body: &Value, field: &str) -> Result<Option<bool>, Refused> {
  match body.get(field) {
    None | Some(Value::Null) => Ok(None),
    Some(given) => given.as_bool().map(Some).ok_or_else(|| {
      Refused::new(StatusCode::BAD_REQUEST, format!("{field} is a boolean")).with_field(field)
    }),
  }
}

fn node_in(body: &Value) -> Result<String, Refused> {
  body
    .get("node")
    .and_then(Value::as_str)
    .map(str::trim)
    .filter(|node| !node.is_empty())
    .map(str::to_owned)
    .ok_or_else(|| Refused::new(StatusCode::BAD_REQUEST, "node (string) is required"))
}

/// The record's marks a body names: `coOwned`, else `shared`, its older name; `own`; `default`.
fn marks_in(body: &Value) -> Result<Marks, Refused> {
  let co_owned = match (flag(body, "coOwned")?, flag(body, "shared")?) {
    (Some(named), Some(older)) if named != older => {
      return Err(
        Refused::new(StatusCode::BAD_REQUEST, "coOwned and shared name one mark: give one of them")
          .with_field("coOwned"),
      );
    }
    (named, older) => named.or(older).unwrap_or(false),
  };

  Ok(Marks {
    co_owned,
    own: flag(body, "own")?.unwrap_or(false),
    default: flag(body, "default")?.unwrap_or(false),
  })
}

/// `PUT /person-nodes/{ownerAccount}`: one node of an account set, a node the node service keeps that it
/// reserves for no service, its marks placed within what the node can hold, on a call the node lets set it.
pub struct SetPersonNode;

impl Route for SetPersonNode {
  const METHOD: Method = Method::PUT;
  const PATH: &'static str = "/person-nodes/{ownerAccount}";

  async fn answer(&self, mut call: Call) -> Result<Response, Refused> {
    let account = account_of(&call)?;
    let body = call.body().await?;
    let node = node_in(&body)?;
    let setter = setter_of(&call, Some(&node)).await?;
    let marks = marks_in(&body)?;
    let administrators = account_is_admin(call.ground(), &account).await?;

    if let Some(why) =
      person_nodes::refusal(call.ground().peers.machines.as_ref(), &node, marks, administrators)
        .await
        .map_err(unanswered)?
    {
      return Err(Refused::new(StatusCode::UNPROCESSABLE_ENTITY, why).with_code("not-a-hub-node"));
    }

    may_set(call.ground(), setter, &account, &node).await?;

    match person_nodes::set(call.store(), &account, &node, marks).await? {
      Ok(set) => Ok(answer(StatusCode::OK, read(&call, &set))),
      Err(taken) => Err(Refused::new(StatusCode::CONFLICT, taken.to_string()).with_code("node-taken")),
    }
  }
}

crate::moved!(SetPersonNode {
  id: "putPersonNode",
  summary: "Set one node an account owns, beside its others: co-owned, its own machine, its default.",
  params: [OWNER_ACCOUNT_IN_PATH],
  body: PersonNodeAsk,
  answers: [200: PersonNode],
  codes: [
    "not-a-hub-node",
    "node-taken",
    "not-in-unit",
    "forbidden",
    "access-unchecked",
    "upstream-failed",
  ],
});

/// `DELETE /person-nodes/{ownerAccount}`: an account's node taken away.
pub struct ClearPersonNode;

impl Route for ClearPersonNode {
  const METHOD: Method = Method::DELETE;
  const PATH: &'static str = "/person-nodes/{ownerAccount}";

  async fn answer(&self, call: Call) -> Result<Response, Refused> {
    let account = account_of(&call)?;
    let node = query_text(&call, "node");
    let setter = setter_of(&call, node.as_deref()).await?;

    may_clear(call.ground(), setter, &account, node.as_deref()).await?;

    let cleared = match node {
      Some(node) => person_nodes::clear_one(call.store(), &account, &node).await?,
      None => person_nodes::clear(call.store(), &account).await?,
    };

    if !cleared {
      return Err(
        Refused::new(StatusCode::NOT_FOUND, format!("account {account} has no node"))
          .with_code("not-found"),
      );
    }

    Ok(StatusCode::NO_CONTENT.into_response())
  }
}

crate::moved!(ClearPersonNode {
  id: "deletePersonNode",
  summary: "Take an account's nodes away, or one of them.",
  params: [
    OWNER_ACCOUNT_IN_PATH,
    Param {
      name: "node",
      place: "query",
      required: false,
      kind: "string",
      description: "the one node taken away, the rest standing",
    },
  ],
  answers: [204],
  codes: ["not-found", "forbidden", "access-unchecked"],
});

/// `GET /nodes/{nodeName}/access`: whose node it is, and whether a caller named as `agent` reaches it. The
/// `agent` may stand out: the node service's owners' read wants the owners alone and names no tool session.
pub struct NodeAccess;

impl Route for NodeAccess {
  const METHOD: Method = Method::GET;
  const PATH: &'static str = "/nodes/{nodeName}/access";

  async fn answer(&self, call: Call) -> Result<Response, Refused> {
    let node = call
      .param("nodeName")
      .map(str::trim)
      .filter(|node| !node.is_empty())
      .ok_or_else(|| Refused::new(StatusCode::BAD_REQUEST, "a node is required"))?
      .to_owned();
    let agent = query_text(&call, "agent");
    let role = query_text(&call, "role");
    let checkout = query_text(&call, "checkout");
    let caller = person_nodes::Caller {
      agent: agent.as_deref().unwrap_or_default(),
      role: role.as_deref(),
      checkout: checkout.as_deref(),
    };
    let access = person_nodes::access(
      call.store(),
      &call.ground().roots.data,
      &node,
      caller,
      &crate::relations::of(call.ground()),
    )
    .await?;

    Ok(answer(StatusCode::OK, json!(access)))
  }
}

crate::moved!(NodeAccess {
  id: "getNodeAccess",
  tag: "person-nodes",
  summary: "Whether a caller reaches a node: its owners, whether it is shared, its units, the caller's account and the administrator's grant.",
  params: [
    Param {
      name: "nodeName",
      place: "path",
      required: true,
      kind: "string",
      description: "the node",
    },
    Param {
      name: "agent",
      place: "query",
      required: true,
      kind: "string",
      description: "the caller's tool session's holder",
    },
    Param {
      name: "role",
      place: "query",
      required: false,
      kind: "string",
      description: "the role its record's labels name",
    },
    Param {
      name: "checkout",
      place: "query",
      required: false,
      kind: "string",
      description: "the folder its record's labels name",
    },
  ],
  answers: [200: NodeAccess],
});

/// `GET /nodes/reach?account=`: the nodes one account reaches, the whole rule of `docs/person-nodes.md`,
/// 「Who reaches a node」 in one read for a service above that lists machines for a person: the nodes its
/// records name, and the platform's shared nodes besides where the account is the administrator's, in the
/// node service's own order.
pub struct NodeReach;

impl Route for NodeReach {
  const METHOD: Method = Method::GET;
  const PATH: &'static str = "/nodes/reach";

  async fn answer(&self, call: Call) -> Result<Response, Refused> {
    let no_account = || {
      Refused::new(StatusCode::BAD_REQUEST, "account must be a positive decimal account id")
        .with_code("bad-request")
    };
    let account = query_text(&call, "account").ok_or_else(no_account)?;

    if account.parse::<i64>().ok().filter(|id| *id > 0).is_none() {
      return Err(no_account());
    }

    let administrator = account_is_admin(call.ground(), &account).await?;
    let nodes =
      person_nodes::reached(call.store(), call.ground().peers.machines.as_ref(), &account, administrator)
        .await?;

    Ok(answer(StatusCode::OK, json!({ "account": account, "nodes": nodes })))
  }
}

crate::moved!(NodeReach {
  id: "getNodeReach",
  tag: "person-nodes",
  summary: "The nodes an account reaches: its records' nodes, and the platform's shared nodes besides for a platform administrator's account.",
  params: [
    Param {
      name: "account",
      place: "query",
      required: true,
      kind: "string",
      description: "the account's id, written out as a decimal number",
    },
  ],
  answers: [200: NodeReach],
  codes: ["bad-request", "upstream-failed"],
});

fn unit_of(call: &Call) -> Result<i64, Refused> {
  call
    .param("unit")
    .map(str::trim)
    .and_then(|unit| unit.parse::<i64>().ok())
    .filter(|unit| *unit > 0)
    .ok_or_else(|| {
      Refused::new(StatusCode::BAD_REQUEST, "the unit is a positive whole number").with_field("unit")
    })
}

/// Whether `setter` may give `unit` a node or take one from it: the platform's call, or a person heading the unit
/// and, for a node another unit holds already, heading one of those, so a head delegates a node down.
async fn may_give(ground: &Ground, setter: Setter, unit: i64, node: &str) -> Result<(), Refused> {
  if setter.platform() {
    return Ok(());
  }

  let Some(person) = setter.person() else { return Ok(()) };
  let holders: Vec<i64> = person_nodes::units_of(&ground.db, node)
    .await?
    .into_iter()
    .filter(|holder| *holder != unit)
    .collect();

  if heads_any(ground, person, &[unit]).await? && heads_any(ground, person, &holders).await? {
    return Ok(());
  }

  Err(forbidden(format!(
    "person {person} may not give unit {unit} the node {node}: the administrator gives a unit a node, and a head \
     delegates one down from a unit they head to a unit they head"
  )))
}

/// `GET /unit-nodes`: every unit's nodes.
pub struct ListUnitNodes;

impl Route for ListUnitNodes {
  const METHOD: Method = Method::GET;
  const PATH: &'static str = "/unit-nodes";

  async fn answer(&self, call: Call) -> Result<Response, Refused> {
    let items = person_nodes::unit_nodes(call.store()).await?;

    Ok(answer(StatusCode::OK, json!({ "items": items, "more": false })))
  }
}

crate::moved!(ListUnitNodes {
  id: "listUnitNodes",
  summary: "Every unit's nodes, by unit and node.",
  answers: [200: UnitNodeList],
});

/// `PUT /unit-nodes/{unit}`: a node given to a unit.
pub struct SetUnitNode;

impl Route for SetUnitNode {
  const METHOD: Method = Method::PUT;
  const PATH: &'static str = "/unit-nodes/{unit}";

  async fn answer(&self, mut call: Call) -> Result<Response, Refused> {
    let unit = unit_of(&call)?;
    let body = call.body().await?;
    let node = node_in(&body)?;
    let setter = setter_of(&call, Some(&node)).await?;

    if let Some(why) = person_nodes::refusal(
      call.ground().peers.machines.as_ref(),
      &node,
      person_nodes::Marks::default(),
      true,
    )
    .await
    .map_err(unanswered)?
    {
      return Err(Refused::new(StatusCode::UNPROCESSABLE_ENTITY, why).with_code("not-a-hub-node"));
    }

    may_give(call.ground(), setter, unit, &node).await?;

    match person_nodes::give_unit(call.store(), unit, &node).await? {
      Ok(given) => Ok(answer(StatusCode::OK, json!(given))),
      Err(taken) => Err(
        Refused::new(
          StatusCode::CONFLICT,
          format!("{} is account {}'s own machine, which no unit holds", taken.node, taken.by),
        )
        .with_code("node-taken"),
      ),
    }
  }
}

crate::moved!(SetUnitNode {
  id: "putUnitNode",
  summary: "Give a unit a node, beside the ones it holds.",
  params: [UNIT_IN_PATH_TEXT],
  body: UnitNodeAsk,
  answers: [200: UnitNode],
  codes: ["not-a-hub-node", "node-taken", "forbidden", "access-unchecked", "upstream-failed"],
});

/// `DELETE /unit-nodes/{unit}?node=`: a node taken from a unit, the designations onto it standing.
pub struct ClearUnitNode;

impl Route for ClearUnitNode {
  const METHOD: Method = Method::DELETE;
  const PATH: &'static str = "/unit-nodes/{unit}";

  async fn answer(&self, call: Call) -> Result<Response, Refused> {
    let unit = unit_of(&call)?;
    let node = query_text(&call, "node")
      .ok_or_else(|| Refused::new(StatusCode::BAD_REQUEST, "node is required").with_field("node"))?;
    let setter = setter_of(&call, Some(&node)).await?;

    may_give(call.ground(), setter, unit, &node).await?;

    if !person_nodes::take_unit(call.store(), unit, &node).await? {
      return Err(
        Refused::new(StatusCode::NOT_FOUND, format!("unit {unit} holds no node {node}"))
          .with_code("not-found"),
      );
    }

    Ok(StatusCode::NO_CONTENT.into_response())
  }
}

crate::moved!(ClearUnitNode {
  id: "deleteUnitNode",
  summary: "Take a node from a unit.",
  params: [
    UNIT_IN_PATH_TEXT,
    Param {
      name: "node",
      place: "query",
      required: true,
      kind: "string",
      description: "the node taken away",
    },
  ],
  answers: [204],
  codes: ["not-found", "forbidden", "access-unchecked"],
});
