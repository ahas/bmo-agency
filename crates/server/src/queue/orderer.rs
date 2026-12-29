//! The orderer of an item (docs/agent-control.md, 「An item's change is told to its orderer」): the supervisor
//! of the room the item is told in — the room its `told-in` label names, else its own room, else that of the
//! item it was raised from, followed up the chain — or the owner's private room where none is found, with the
//! supervisor whose voice a notice of that item takes. Every notice of a change in the queue finds the room it
//! is told in, and who speaks it, here.

use std::collections::{BTreeMap, BTreeSet};

// The job service's own body and answer types, so what agency hands it is shaped by the contract rather than by a
// copy of it kept here.
use bmo_job_client::{ItemChange, ItemsRelabel, ItemsRelabeled};
use credential::Credential;
use policy::job_notices::JOB_NOTICES;
use sea_orm::DatabaseConnection;
use serde_json::Value;
use tool_call::account_service::AccountService;

use crate::outbox::Receiver;
use crate::peers::named::{address, service_credential, token};
use crate::{chain, supervisors};

/// The label naming the supervisor that filed the item, agency's alone: whoever tells of the item has its voice.
pub const ORDERED_BY: &str = "ordered-by";

/// The label naming the item whose job raised an item, by its number.
pub const RAISED_BY: &str = "raised-by";

/// The label recording the room an item was asked in, by its number, where its queue and scope are another
/// room's; the filing route's alone. It does not decide where the item is told.
pub const ASKED_IN: &str = "asked-in";

/// The label naming the room an item is told in over its own room, by its number: the room it was asked in, where
/// who asked cannot see its own; the filing route's alone.
pub const TOLD_IN: &str = "told-in";

/// What the job service is called in what is said of it.
pub const JOB_SERVICE: &str = "job service";

/// The service's list of items, the one road that changes several at once and merges their labels.
const LIST_PATH: &str = "/items";

/// The variable naming the supervisors' own token, and the one naming a file that holds it.
pub const SUPERVISORS_TOKEN: &str = "BMO_JOB_CHAT_TOKEN";
pub const SUPERVISORS_TOKEN_FILE: &str = "BMO_JOB_CHAT_TOKEN_FILE";

/// Whom a change of an item is told to.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Orderer {
  /// The room the orderer answers; none for the owner's private room.
  pub room: Option<i64>,
  /// The requester of the item the room was found on, where it names one: the person the work was asked for,
  /// which is whose own move tells nothing and never who speaks of it.
  pub requester: Option<String>,
  /// The supervisor that ordered the item the room was found on, its `ordered-by` label, where it names one:
  /// the voice a notice of that item takes, the room's own where none is named.
  pub ordered_by: Option<String>,
  /// Whether the room is the one bound to the scope of the item it was found on, that item's `roomId`: such a
  /// notice is told in that room alone, with no copy to a private room.
  pub scope_room: bool,
}

/// The room what becomes of an item is told in: the one its `told-in` label names, else the item's own.
pub fn room_of(item: &Value) -> Option<i64> {
  let label = &item["labels"][TOLD_IN];

  label
    .as_i64()
    .or_else(|| label.as_str().and_then(|room| room.trim().parse().ok()))
    .filter(|room| *room != 0)
    .or_else(|| own_room_of(item))
}

/// The room an item belongs to: its `roomId`, else the room its `scope` names; none for an item that names
/// neither.
pub fn own_room_of(item: &Value) -> Option<i64> {
  item["roomId"]
    .as_i64()
    .or_else(|| item["scope"].as_str().and_then(|scope| scope.trim().parse().ok()))
    .or_else(|| item["scope"].as_i64())
    .filter(|room| *room != 0)
}

// The orderer of a notice about no one item: a room and the supervisor that speaks there.
fn told_in(room: i64, supervisor: String, scope_room: bool) -> Orderer {
  Orderer {
    room: Some(room),
    requester: None,
    ordered_by: Some(supervisor),
    scope_room,
  }
}

impl Orderer {
  /// Whom what concerns an account is told: its private room, spoken by the first supervisor by name the account
  /// owns. None where it keeps no private room or owns no supervisor, so it is told to nobody.
  pub async fn of_account(
    db: &DatabaseConnection,
    receiver: &Receiver,
    account: i64,
  ) -> Result<Option<Self>, String> {
    let Some(room) = receiver.private_room(account).await? else { return Ok(None) };
    let first = supervisors::unbound(db)
      .await
      .map_err(|why| why.to_string())?
      .into_iter()
      .find(|supervisor| supervisor.owner_account == Some(account));

    Ok(first.map(|supervisor| told_in(room, supervisor.name, false)))
  }

  /// Whom what concerns a project's `place`, `project-<id>`, is told: the room the account service's owner record
  /// of the project names, read for `account`, spoken by that room's voice. None where the service holds no record,
  /// or one deleted, archived or naming no room.
  pub async fn of_project(
    service: &AccountService,
    receiver: &Receiver,
    place: &str,
    account: i64,
  ) -> Result<Option<Self>, String> {
    let project = place.strip_prefix("project-").ok_or_else(|| format!("{place} is no project's place"))?;
    let path = format!("/owners/project:{project}?account={account}");
    let answered = chain::read(service, &path, None).await?;

    if answered.status == 404 {
      return Ok(None);
    }

    if !answered.ok() {
      return Err(format!("the account service answered {} to {path}", answered.status));
    }

    let record = answered.body;

    if record["deleted"] == true || record["archived"] == true {
      return Ok(None);
    }

    let Some(room) = record["room"].as_str().filter(|room| !room.is_empty()) else {
      return Ok(None);
    };
    let room: i64 = room
      .parse()
      .map_err(|_| format!("the account service's {path} names the room {room}"))?;

    Ok(Some(told_in(room, receiver.voice(room).await?, true)))
  }
}

// The orderer found on an item that names `room`.
fn found_on(item: &Value, room: i64) -> Orderer {
  Orderer {
    room: Some(room),
    requester: requester_of(item),
    ordered_by: ordered_by_of(item),
    scope_room: item["roomId"].as_i64() == Some(room),
  }
}

/// The item an item was raised from: its `raisedBy` field where the job service answers one, else the item
/// its `raised-by` label names.
pub fn parent_of(item: &Value) -> Option<i64> {
  let label = &item["labels"][RAISED_BY];

  item["raisedBy"]
    .as_i64()
    .filter(|parent| *parent > 0)
    .or_else(|| label.as_i64())
    .or_else(|| label.as_str().and_then(|number| number.trim().trim_start_matches('#').parse().ok()))
    .filter(|parent| *parent > 0)
}

// A name as a field holds it, none where it is blank.
fn named(value: &Value) -> Option<String> {
  value.as_str().map(str::trim).filter(|name| !name.is_empty()).map(str::to_owned)
}

fn requester_of(item: &Value) -> Option<String> {
  named(&item["requesterName"])
}

/// The supervisor that ordered an item, named by the `ordered-by` label agency files it with and a follow-up
/// raised from its job inherits; none for an item that carries no such label.
pub fn ordered_by_of(item: &Value) -> Option<String> {
  named(&item["labels"][ORDERED_BY])
}

/// The job service as the queue's notices read it: its address and the credential it is called with, agency's key
/// with the deployment's old token behind it where the key is refused (the `credential` crate).
#[derive(Clone, Debug)]
pub struct JobService {
  pub url: String,
  credential: Credential,
}

impl JobService {
  /// The job service the deployment names; none where it names none, or the ground is a test's.
  pub fn of(vars: &BTreeMap<String, String>) -> Option<Self> {
    let (Some(url), Some(credential)) = (
      address(vars, "BMO_JOB_URL"),
      service_credential(vars, JOB_SERVICE, "BMO_JOB_TOKEN", "BMO_JOB_TOKEN_FILE"),
    ) else {
      return None;
    };

    Some(Self { url, credential })
  }

  /// The job service as the supervisors' caller, the one that asks a person, settles a question put to the
  /// supervisor or puts a question the supervisor alone answers (its docs/api.md, 「The addressee」): agency's key,
  /// whose unit the service's relations make a member of its supervisors, with the supervisors' own token behind
  /// it as the old token a refusal of the key is asked again under.
  ///
  /// None where the deployment names no supervisors' token, in `BMO_JOB_CHAT_TOKEN` or the file
  /// `BMO_JOB_CHAT_TOKEN_FILE` names. The deployment's shared token is never put in its place: it names no
  /// caller, so the service answers its ask of a question the supervisor alone answers 403
  /// `not-the-addressee` and opens a question it asked for a person to the supervisor instead — every one of
  /// them a move that silently goes nowhere the caller meant. What needs this caller and does not hold it says
  /// so itself, with what to set.
  pub fn of_supervisor(vars: &BTreeMap<String, String>) -> Option<Self> {
    token(vars, SUPERVISORS_TOKEN, SUPERVISORS_TOKEN_FILE)?;

    let (Some(url), Some(credential)) = (
      address(vars, "BMO_JOB_URL"),
      service_credential(vars, JOB_SERVICE, SUPERVISORS_TOKEN, SUPERVISORS_TOKEN_FILE),
    ) else {
      return None;
    };

    Some(Self { url, credential })
  }

  /// A request to the service at `path`, with no credential on it yet: it is sent through `send`.
  pub fn request(&self, method: reqwest::Method, path: &str) -> reqwest::RequestBuilder {
    crate::transport_road::client(&self.url).request(method, format!("{}{path}", self.url))
  }

  /// A request of `request` sent under the service's credential: under agency's key, and once more under the old
  /// token where the service refuses the key 401 or 403. Every call to the service goes through here.
  pub async fn send(&self, request: reqwest::RequestBuilder) -> Result<reqwest::Response, reqwest::Error> {
    self.credential.send(request).await
  }

  /// One read of the service at `path` with `query`, its answer's body.
  pub async fn read(&self, path: &str, query: &[(&str, &str)]) -> Result<Value, String> {
    let answer = self
      .send(self.request(reqwest::Method::GET, path).query(query))
      .await
      .map_err(|why| why.to_string())?;

    if !answer.status().is_success() {
      return Err(format!("the job service answered {} to {path}", answer.status().as_u16()));
    }

    answer.json().await.map_err(|why| why.to_string())
  }

  /// One call of the service at `path`, its answer's body: null where it holds nothing there, and its own words
  /// where it refuses.
  pub async fn call(
    &self,
    method: reqwest::Method,
    path: &str,
    body: Option<&Value>,
  ) -> Result<Value, String> {
    let mut request = self.request(method, path);

    if let Some(body) = body {
      request = request.json(body);
    }

    let answer = self.send(request).await.map_err(|why| why.to_string())?;
    let status = answer.status();

    if status == reqwest::StatusCode::NOT_FOUND {
      return Ok(Value::Null);
    }

    if !status.is_success() {
      let said = answer.text().await.unwrap_or_default();

      return Err(format!("the job service answered {} to {path}: {said}", status.as_u16()));
    }

    Ok(answer.json().await.unwrap_or(Value::Null))
  }

  /// One call of the service at `path`, answered with its status and its body whatever they came to: a caller
  /// that answers the service's own refusal, keeping its status, its code and its sentence for the one it answers,
  /// reads the plan's refusals here (`docs/api.md`, 「assignments and jobs」).
  pub async fn asked(
    &self,
    method: reqwest::Method,
    path: &str,
    body: Option<&Value>,
  ) -> Result<(u16, Value), String> {
    let mut request = self.request(method, path);

    if let Some(body) = body {
      request = request.json(body);
    }

    let answer = self.send(request).await.map_err(|why| why.to_string())?;
    let status = answer.status().as_u16();

    Ok((status, answer.json().await.unwrap_or(Value::Null)))
  }

  /// These items' labels merged at once: a key given `Some` value set to it, one given `None` taken off, every
  /// other key standing. The merge is the list route's alone, and its body is the job service's own
  /// `ItemsRelabel` type, so a merge cannot be shaped for the member route by mistake: `PATCH /items/{itemId}`
  /// takes `labels` as the whole set of them and their values as text (the job service's docs/api.md, `PATCH
  /// /items`). The answer's 200 carries each item it would not change under `refused`, which is read beside the
  /// status, as the list route changes what it can and leaves the rest standing.
  pub async fn merge_labels(&self, ids: &[i64], labels: &[(&str, Option<&str>)]) -> Result<(), String> {
    let asked = ItemsRelabel {
      ids: ids.to_vec(),
      labels: labels.iter().map(|(key, value)| (key.to_string(), value.map(str::to_owned))).collect(),
    };
    let answer: ItemsRelabeled = self
      .patched(LIST_PATH, &serde_json::to_value(&asked).map_err(|why| why.to_string())?)
      .await?;

    match answer.refused.first() {
      Some(one) => {
        Err(format!("the job service refused item #{}: {} {}", one.item_id, one.code, one.error))
      }
      None => Ok(()),
    }
  }

  /// One item changed as a merge patch, in the job service's own `ItemChange` type (its docs/api.md, `PATCH
  /// /items/{itemId}`). Its `labels` are the whole set of labels, not a merge: labels are merged with
  /// `merge_labels` alone, which is why the type takes their values as text.
  pub async fn change_item(&self, id: i64, change: &ItemChange) -> Result<(), String> {
    // The item as the service answers it is not read: the caller asked for the change, and its failure is the
    // whole of what it acts on.
    let _: Value = self
      .patched(&format!("/items/{id}"), &serde_json::to_value(change).map_err(|why| why.to_string())?)
      .await?;

    Ok(())
  }

  /// One change sent to the service at `path`, its answer read as `Answer`: an answer that is no success is the
  /// failure, named by the path it was given to, and a body that is not what the route answers is the same.
  async fn patched<Answer>(&self, path: &str, change: &Value) -> Result<Answer, String>
  where
    Answer: serde::de::DeserializeOwned,
  {
    let answer = self
      .send(self.request(reqwest::Method::PATCH, path).json(change))
      .await
      .map_err(|why| why.to_string())?;

    if !answer.status().is_success() {
      return Err(format!("the job service answered {} to {path}", answer.status().as_u16()));
    }

    answer.json().await.map_err(|why| why.to_string())
  }

  /// Every page of a list of the service's at `path` with `query`, past `after` while it says more stand.
  pub async fn every_page(&self, path: &str, query: &[(&str, &str)]) -> Result<Vec<Value>, String> {
    let mut held = Vec::new();
    let mut after: Option<String> = None;

    loop {
      let mut asked = query.to_vec();

      asked.push(("limit", "500"));

      if let Some(after) = &after {
        asked.push(("after", after));
      }

      let page = self.read(path, &asked).await?;
      let more = page["more"] == true;
      let mut page = page;
      let members = match page["items"].take() {
        Value::Array(members) => members,
        _ => Vec::new(),
      };
      let last = members.last().and_then(|last| last["id"].as_i64());

      held.extend(members);

      match last {
        Some(last) if more => after = Some(last.to_string()),
        _ => return Ok(held),
      }
    }
  }

  // One member at `path`; none where the service answers that it holds no such member.
  async fn member(&self, path: &str) -> Result<Option<Value>, String> {
    let answer = self
      .send(self.request(reqwest::Method::GET, path))
      .await
      .map_err(|why| why.to_string())?;

    if answer.status() == reqwest::StatusCode::NOT_FOUND {
      return Ok(None);
    }

    if !answer.status().is_success() {
      return Err(format!("the job service answered {} to {path}", answer.status().as_u16()));
    }

    answer.json().await.map(Some).map_err(|why| why.to_string())
  }

  /// One item by its number; none where the service answers that it holds no such item.
  pub async fn item(&self, id: i64) -> Result<Option<Value>, String> {
    self.member(&format!("/items/{id}")).await
  }

  /// One question by its number; none where the service answers that it holds no such question.
  pub async fn question(&self, id: i64) -> Result<Option<Value>, String> {
    self.member(&format!("/questions/{id}")).await
  }

  /// The answer a question has been given, read from its replies: the choice and the words of the last reply that
  /// settles it, none where the question holds no settling reply. A question the service settled on its own
  /// recommendation at its due time is read the same way, since that reply carries the recommendation's choice.
  pub async fn settled_answer(&self, question: i64) -> Result<Option<(String, Option<String>)>, String> {
    let page = self.read(&format!("/questions/{question}/replies"), &[("limit", "500")]).await?;

    Ok(
      page["items"]
        .as_array()
        .into_iter()
        .flatten()
        .rfind(|reply| reply["settles"] == true)
        .map(|reply| {
          (
            reply["choice"].as_str().unwrap_or_default().to_owned(),
            reply["text"].as_str().map(str::to_owned),
          )
        }),
    )
  }

  /// A question put to the job service (its docs/api.md, `POST /questions`): the number it was given.
  pub async fn ask(&self, question: &Value) -> Result<i64, String> {
    let answer = self
      .send(self.request(reqwest::Method::POST, "/questions").json(question))
      .await
      .map_err(|why| why.to_string())?;
    let status = answer.status().as_u16();
    let read: Value = answer.json().await.unwrap_or(Value::Null);

    read["id"]
      .as_i64()
      .filter(|_| status == 201)
      .ok_or_else(|| format!("the job service answered {status} to /questions: {read}"))
  }

  /// A question taken back by its asker (the job service's docs/api.md, `PATCH /questions/{questionId}` with
  /// `state` `withdrawn`); a question already answered or gone is left as it stands.
  pub async fn withdraw(&self, question: i64) {
    self.change_question(question, &serde_json::json!({ "state": "withdrawn" })).await;
  }

  /// A question closed `unsent`, told as the asker itself and reaching nobody.
  pub async fn close_unsent(&self, question: i64) {
    self.change_question(question, &serde_json::json!({ "state": "unsent" })).await;
  }

  // One question changed as a merge patch, its failure told and nothing made of it.
  async fn change_question(&self, question: i64, change: &Value) {
    let path = format!("/questions/{question}");
    let asked = self.send(self.request(reqwest::Method::PATCH, &path).json(change)).await;

    match asked {
      Ok(answer) if !answer.status().is_success() => {
        eprintln!("queue: the job service answered {} to {path}", answer.status().as_u16());
      }
      Err(why) => eprintln!("queue: {path} was not answered: {why}"),
      _ => {}
    }
  }

  /// The item `item` leased to `holder` for `ttl_ms` (the job service's docs/api.md, `POST /leases`): the lease
  /// as the service answers it, none where the item is in no state to be leased.
  pub async fn lease(&self, ask: &Value, said: &str) -> Result<Option<Value>, String> {
    let answer = self
      .send(self.request(reqwest::Method::POST, "/leases").json(ask))
      .await
      .map_err(|why| why.to_string())?;
    let status = answer.status().as_u16();

    if status == 409 || status == 404 || status == 204 {
      return Ok(None);
    }

    if status != 201 {
      return Err(format!("the job service answered {status} to /leases for {said}"));
    }

    answer.json().await.map(Some).map_err(|why| why.to_string())
  }

  /// A lease given back, its item open again; its failure told and nothing made of it.
  pub async fn give_back(&self, lease: i64) {
    let path = format!("/leases/{lease}");
    let asked = self.send(self.request(reqwest::Method::DELETE, &path)).await;

    match asked {
      Ok(answer) if !answer.status().is_success() => {
        eprintln!("queue: the job service answered {} to {path}", answer.status().as_u16());
      }
      Err(why) => eprintln!("queue: {path} was not answered: {why}"),
      _ => {}
    }
  }

  /// The orderer of an item as the job service answers it: its own room, else its parent's up the chain,
  /// each parent read by its number; the owner's private room where the chain reaches no room, an item the
  /// service no longer holds, an item already passed, or the policy's depth.
  pub async fn orderer_of(&self, item: &Value) -> Result<Orderer, String> {
    if let Some(room) = room_of(item) {
      return Ok(found_on(item, room));
    }

    let mut passed: BTreeSet<i64> = item["id"].as_i64().into_iter().collect();
    let mut next = parent_of(item);
    let mut read = 0;

    while let Some(id) = next.filter(|id| passed.insert(*id)) {
      if read == JOB_NOTICES.orderer_depth {
        break;
      }

      read += 1;

      let Some(parent) = self.item(id).await? else { break };

      if let Some(room) = room_of(&parent) {
        return Ok(found_on(&parent, room));
      }

      next = parent_of(&parent);
    }

    Ok(Orderer {
      room: None,
      requester: requester_of(item),
      ordered_by: ordered_by_of(item),
      scope_room: false,
    })
  }

  /// The orderer of the item by its number; the owner's private room where the service holds no such item.
  pub async fn orderer_of_id(&self, id: i64) -> Result<(Option<Value>, Orderer), String> {
    match self.item(id).await? {
      Some(item) => {
        let orderer = self.orderer_of(&item).await?;

        Ok((Some(item), orderer))
      }
      None => Ok((None, Orderer::default())),
    }
  }
}

/// The orderer a job's end is told to: the item's, up the chain it was raised from, read from the job
/// service, with the supervisor that ordered the item it was found on as its voice; where the chain finds
/// no room, the room the job was launched for. Where the service cannot be read or holds no such item, the voice
/// is the job's `orderedBy`, the supervisor the job keeps as having ordered it.
pub async fn orderer_of_job(vars: &BTreeMap<String, String>, member: &Value) -> Orderer {
  let launched = member["roomId"].as_i64().filter(|room| *room != 0);
  let found = match (JobService::of(vars), member["itemId"].as_i64()) {
    (Some(service), Some(item)) if item > 0 => match service.orderer_of_id(item).await {
      Ok((item, orderer)) => item.map(|_| orderer),
      Err(why) => {
        eprintln!(
          "job {}: its item's orderer was not read: {why}",
          member["id"].as_i64().unwrap_or_default()
        );
        None
      }
    },
    _ => None,
  };
  let found = found.unwrap_or_else(|| Orderer {
    ordered_by: named(&member["orderedBy"]),
    ..Orderer::default()
  });

  Orderer {
    room: found.room.or(launched),
    ..found
  }
}
