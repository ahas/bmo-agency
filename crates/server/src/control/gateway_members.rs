//! The gateway's members as the platform sets their owners and their owners read them (docs/api.md,
//! 「providers, models and model files」; docs/own-llm.md, 「The gateway's members」): each member of the members
//! file with its road, label, provider and owner — the account it belongs to or the unit it is filed under —
//! and that owner set or taken away in the file, every other field and member left as it stands. The list
//! answers what the caller reaches: every member to the administrator and the deployment's own, a member their
//! own members and those of the units they head. The change is the administrator's and the deployment's own.

use std::fs::Permissions;
use std::path::Path;
use std::sync::Mutex;

use axum::http::{Method, StatusCode};
use axum::response::Response;
use harness_machine::members::{self, Member};
use policy::control_words::CONTROL_WORDS;
use policy::fill_marks;
use serde_json::{Map, Value, json};

use super::fault::Fault;
use super::registry::{checked_account, checked_unit};
use super::{Call, Refused, Route, answer};
use crate::access::Acting;

// One owner's change of the members file at a time, so two never write over each other's.
static WRITING: Mutex<()> = Mutex::new(());

// The refusal of a caller without the platform: who owns a member is said by the platform's own call and a person
// the relations answer `admin` on the platform.
fn owner_only(call: &Call) -> impl std::future::Future<Output = Result<(), Refused>> + Send + 'static {
  let acting = Acting::of(call);
  let ground = call.shared_ground();

  async move {
    match acting.await?.with_platform(&ground).await? {
      true => Ok(()),
      false => Err(
        Refused::new(StatusCode::FORBIDDEN, CONTROL_WORDS.registry.owner_only.as_str())
          .with_code("forbidden"),
      ),
    }
  }
}

fn unread(why: impl std::fmt::Display) -> Refused {
  Refused::new(
    StatusCode::SERVICE_UNAVAILABLE,
    fill_marks(&CONTROL_WORDS.registry.members_unread, &[("why", &why.to_string())]),
  )
  .with_code("members-unread")
}

fn unwritten(path: &Path, why: std::io::Error) -> Refused {
  Refused::new(StatusCode::INTERNAL_SERVER_ERROR, format!("{}: {why}", path.display()))
    .with_code("members-unwritten")
}

// An owner the change names that does not read: the refusal naming the field it asked for.
fn faulted(fault: Fault) -> Refused {
  match fault {
    Fault::Field(field, error) => {
      Refused::new(StatusCode::BAD_REQUEST, format!("{field}: {error}")).with_field(field)
    }
    Fault::Failed(refused) => refused,
  }
}

fn unknown(name: &str) -> Refused {
  Refused::new(
    StatusCode::NOT_FOUND,
    fill_marks(&CONTROL_WORDS.registry.unknown_member, &[("name", name)]),
  )
  .with_code("unknown-member")
}

// One member as the routes answer it; its key file is never named.
fn item(member: &Member) -> Value {
  json!({
    "name": member.name,
    "road": member.road,
    "label": member.label,
    "provider": member.provider,
    "account": member.account,
    "unit": member.unit,
  })
}

fn read(path: &Path) -> Result<Vec<Member>, Refused> {
  members::read(path).map_err(unread)
}

/// Whose the change makes the member: the account named, or the unit named — one at most, each or none for
/// none; the other owner is given back to the platform by the same write, which never leaves a member with
/// two (docs/own-llm.md, 「The gateway's members」).
enum Owned {
  Account(Option<i64>),
  Unit(Option<i64>),
}

// The file with one member's owner written into it, every other field and member as it stands, published
// whole by a rename at the mode the file held; whether the file held the member. A file that does not read as
// members is refused before anything is written.
fn rewritten(path: &Path, name: &str, owned: Owned) -> Result<bool, Refused> {
  let _writing = WRITING.lock().unwrap_or_else(|poisoned| poisoned.into_inner());

  if !read(path)?.iter().any(|member| member.name == name) {
    return Ok(false);
  }

  let text = std::fs::read_to_string(path).map_err(unread)?;
  let mode = std::fs::metadata(path).map_err(unread)?.permissions();
  let mut held: Value = serde_json::from_str(&text).map_err(unread)?;
  let Some(member) = held
    .as_array_mut()
    .and_then(|all| all.iter_mut().find(|member| member.get("name").and_then(Value::as_str) == Some(name)))
    .and_then(Value::as_object_mut)
  else {
    return Ok(false);
  };

  match owned {
    Owned::Account(account) => {
      member.remove("unit");

      match account {
        Some(account) => member.insert("account".to_owned(), account.into()),
        None => member.remove("account"),
      }
    }
    Owned::Unit(unit) => {
      member.remove("account");

      match unit {
        Some(unit) => member.insert("unit".to_owned(), unit.into()),
        None => member.remove("unit"),
      }
    }
  };

  written_whole(path, &held, mode)?;

  Ok(true)
}

// The members written back whole: staged beside the file at its mode, then renamed over it.
fn written_whole(path: &Path, held: &Value, mode: Permissions) -> Result<(), Refused> {
  let text = serde_json::to_string_pretty(held).expect("a file read is written") + "\n";
  let mut staged = path.as_os_str().to_owned();

  staged.push(format!(".{}.new", agent_host::disk::staged_suffix()));

  let staged = Path::new(&staged);

  std::fs::write(staged, text)
    .and_then(|()| std::fs::set_permissions(staged, mode))
    .and_then(|()| std::fs::rename(staged, path))
    .map_err(|why| unwritten(path, why))
}

/// Every member of a road given a header naming `value`, or that header taken away where `value` is none, the file
/// rewritten whole in one step under the writer's lock (docs/provider-presence.md, 「A provider's workspace」).
/// Answers how many members it wrote.
pub fn road_header_written(
  path: &Path,
  road: &str,
  header: &str,
  value: Option<&str>,
) -> Result<usize, Refused> {
  let _writing = WRITING.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
  let text = match std::fs::read_to_string(path) {
    Ok(text) => text,
    Err(why) if why.kind() == std::io::ErrorKind::NotFound => return Ok(0),
    Err(why) => return Err(unread(why)),
  };
  let mode = std::fs::metadata(path).map_err(unread)?.permissions();
  let mut held: Value = serde_json::from_str(&text).map_err(unread)?;
  let mut written = 0;

  for member in held.as_array_mut().into_iter().flatten().filter_map(Value::as_object_mut) {
    if member.get("road").and_then(Value::as_str) != Some(road) {
      continue;
    }

    let headers = member.entry("headers").or_insert_with(|| Value::Object(Map::new()));

    if let Some(headers) = headers.as_object_mut() {
      match value {
        Some(value) => headers.insert(header.to_owned(), value.into()),
        None => headers.remove(header),
      };

      if headers.is_empty() {
        member.remove("headers");
      }
    }

    written += 1;
  }

  written_whole(path, &held, mode)?;

  Ok(written)
}

/// The value of a header the members of a road carry, the first member's that names one.
pub fn road_header(path: &Path, road: &str, header: &str) -> Option<String> {
  read(path)
    .ok()?
    .into_iter()
    .filter(|member| member.road.as_deref() == Some(road))
    .find_map(|member| member.headers.get(header).cloned())
}

/// `GET /gateway-members`: the members of the members file the caller reaches, each with its road, label,
/// provider and owner: a person standing `admin` on the platform and the deployment's own read every one, a member their own members
/// and those filed under the units they head, the units below included as the chain answers them.
pub struct ListGatewayMembers;

impl Route for ListGatewayMembers {
  const METHOD: Method = Method::GET;
  const PATH: &'static str = "/gateway-members";

  async fn answer(&self, call: Call) -> Result<Response, Refused> {
    let acting = Acting::of(&call).await?;
    let chain = crate::organisation::resources::chain(call.ground());
    let mut reach = crate::organisation::resources::Reach::new(call.ground(), &chain, acting);
    let mut items: Vec<Value> = Vec::new();

    for member in read(&members::path(&call.data_root()))? {
      if reach.reaches_row(member.account, member.unit).await? {
        items.push(item(&member));
      }
    }

    Ok(answer(StatusCode::OK, json!({ "items": items })))
  }
}

crate::moved!(ListGatewayMembers {
  id: "listGatewayMembers",
  tag: "providers",
  summary: "The gateway's members, each with its road, label and owner.",
  answers: [200: GatewayMemberPage],
  codes: ["forbidden", "members-unread"],
});

/// `PATCH /gateway-members/{memberName}`: a member's owner set to a user's id or to an organisation unit —
/// one, never both — or taken away with the owner named null. The administrator's and the deployment's own.
pub struct ChangeGatewayMember;

impl Route for ChangeGatewayMember {
  const METHOD: Method = Method::PATCH;
  const PATH: &'static str = "/gateway-members/{memberName}";

  async fn answer(&self, mut call: Call) -> Result<Response, Refused> {
    owner_only(&call).await?;

    let name = call.param("memberName").unwrap_or_default().to_owned();
    let body = call.body().await?;
    let owned = match (body.get("account"), body.get("unit")) {
      (Some(account), None) => Owned::Account(checked_account(account).map_err(faulted)?),
      (None, Some(unit)) => Owned::Unit(checked_unit(unit).map_err(faulted)?),
      (Some(_), Some(_)) => {
        return Err(
          Refused::failed("A member names one owner: account, or unit, never both.").with_field("account"),
        );
      }
      (None, None) => {
        return Err(Refused::failed(&CONTROL_WORDS.registry.account).with_field("account"));
      }
    };
    let path = members::path(&call.data_root());

    if !rewritten(&path, &name, owned)? {
      return Err(unknown(&name));
    }

    let member = read(&path)?
      .into_iter()
      .find(|member| member.name == name)
      .ok_or_else(|| unknown(&name))?;

    Ok(answer(StatusCode::OK, item(&member)))
  }
}

crate::moved!(ChangeGatewayMember {
  id: "changeGatewayMember",
  tag: "providers",
  summary: "Set or take away a member's owner.",
  params: [Param { name: "memberName", place: "path", required: true, kind: "string", description: "" }],
  body: GatewayMemberChange,
  answers: [200: GatewayMember],
  codes: ["bad-request", "forbidden", "unknown-member", "members-unread", "members-unwritten"],
});
