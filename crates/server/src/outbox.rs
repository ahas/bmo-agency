//! Agency's outbox (docs/agent-control.md, 「An item's change is told to its orderer」): every notice owed to an
//! orderer is written as a row of the store's `notices` table before it is told, and sent until the
//! receiver takes it — tried as it is written, then by the sender every few seconds, the wait between tries
//! doubling. A row told is let go, kept with its instruction's id until what it tells of moves on, or kept
//! standing and told again while its condition holds; a kept or standing row let go withdraws the copy told last.
//! A notice that finds no room, or is refused, is told of to the default supervisor in a notice of its own.
//! Which notices stand, and when each condition ends, is the business of the module that owes it.

use std::collections::BTreeMap;
use std::time::Duration;

use credential::Credential;
use percent_encoding::{NON_ALPHANUMERIC, utf8_percent_encode};
use policy::fill_marks;
use policy::job_notices::JOB_NOTICES;
use reqwest::StatusCode;
use sea_orm::{DatabaseConnection, QueryResult};
use serde::Deserialize;
use serde_json::{Value, json};
use store::{Fault, all, one, run};

use crate::peers::named::{address, service_credential};
use crate::queue::orderer::Orderer;

// What the key and the kind of the notice telling of an undelivered one begin with.
const UNDELIVERED: &str = "notice-undelivered:";

#[derive(Deserialize)]
struct AskedRooms {
  rooms: Vec<i64>,
}

/// What the receiver is called in what is said of it.
pub const RECEIVER: &str = "receiver";

/// The receiver as the notices reach it: its address and the credential it is called with, agency's key with the
/// deployment's old token behind it where the key is refused (the `credential` crate).
#[derive(Clone, Debug)]
pub struct Receiver {
  url: String,
  credential: Credential,
}

impl Receiver {
  /// The receiver the deployment names; none where it names none, or the ground is a test's.
  pub fn of(vars: &BTreeMap<String, String>) -> Option<Self> {
    let (Some(url), Some(credential)) = (
      address(vars, "BMO_RECEIVER_URL"),
      service_credential(vars, RECEIVER, "BMO_RECEIVER_TOKEN", "BMO_RECEIVER_TOKEN_FILE"),
    ) else {
      return None;
    };

    Some(Self { url, credential })
  }

  // The client the receiver is reached with, one try bounded by the policy's answer time.
  fn client(&self) -> Result<reqwest::Client, reqwest::Error> {
    bmo_app_transport::apply(
      reqwest::Client::builder().timeout(Duration::from_secs(JOB_NOTICES.answer_seconds)),
      &self.url,
    )
    .build()
  }

  // A read of one of the receiver's routes, with its credential.
  async fn get(&self, path: &str) -> Result<reqwest::Response, String> {
    let client = self.client().map_err(|why| why.to_string())?;

    self
      .credential
      .send(client.get(format!("{}{path}", self.url)))
      .await
      .map_err(|why| why.to_string())
  }

  /// The private room of the account a notice is about, where the receiver names one: none for a notice about no
  /// account, and none where the account keeps none or the receiver could not be asked, which the receiver then
  /// places itself.
  pub async fn room_of(vars: &BTreeMap<String, String>, account: Option<i64>) -> Option<i64> {
    let (Some(account), Some(receiver)) = (account, Self::of(vars)) else { return None };

    match receiver.private_room(account).await {
      Ok(room) => room,
      Err(why) => {
        eprintln!("the private room of account {account} was not read: {why}");
        None
      }
    }
  }

  /// A line the receiver keeps in the agent's owner's private room, in its record alone (the receiver's
  /// `docs/api.md`, 「Kept lines」): one try, and why it was not kept where it was not.
  pub async fn keep_line(&self, agent: &str, line: &Value) -> Result<(), String> {
    let client = self.client().map_err(|why| why.to_string())?;
    let answer = self
      .credential
      .send(client.post(format!("{}/lines/{agent}", self.url)).json(&json!({ "line": line })))
      .await
      .map_err(|why| why.to_string())?;
    let status = answer.status();

    if status.is_success() {
      Ok(())
    } else {
      Err(format!("the receiver answered {} to a kept line", status.as_u16()))
    }
  }

  /// The deployment's owner as the receiver names him on `GET /owner`: every user number his messages
  /// carry, one per messenger account of his. Why the receiver could not be asked, or answered something
  /// else, is the error.
  pub async fn owner(&self) -> Result<Vec<i64>, String> {
    let route = "GET /owner";
    let answer = self.get("/owner").await?;
    let status = answer.status();
    let said: Value = answer.json().await.unwrap_or(Value::Null);

    if !status.is_success() {
      return Err(format!("the receiver answered {} to {route}: {said}", status.as_u16()));
    }

    Vec::<i64>::deserialize(&said["senders"])
      .ok()
      .filter(|senders| !senders.is_empty())
      .ok_or_else(|| format!("the receiver's {route} names no sender"))
  }

  /// The owner's user numbers for a prompt that tells them: none where the deployment names no receiver or
  /// it could not be asked, said, so the prompt is composed without the paragraph (docs/agent-documents.md,
  /// 「The chat's page」).
  pub async fn owner_for_prompt(vars: &BTreeMap<String, String>) -> Option<Vec<i64>> {
    let receiver = Self::of(vars)?;

    match receiver.owner().await {
      Ok(owner) => Some(owner),
      Err(why) => {
        eprintln!(
          "agency: the owner could not be read from the receiver; the prompt is composed without him: {why}"
        );
        None
      }
    }
  }

  /// An account's private room, as the receiver's `GET /accounts/{account}/private-room` names it: none where it
  /// answers that the account keeps none (`private-room-missing`). Why the receiver could not be asked, or answered
  /// something else, is the error.
  pub async fn private_room(&self, account: i64) -> Result<Option<i64>, String> {
    let route = "GET /accounts/{account}/private-room";
    let answer = self.get(&format!("/accounts/{account}/private-room")).await?;
    let status = answer.status();
    let said: Value = answer.json().await.unwrap_or(Value::Null);

    if status == StatusCode::NOT_FOUND && said["code"] == "private-room-missing" {
      return Ok(None);
    }

    if !status.is_success() {
      return Err(format!("the receiver answered {} to {route}: {said}", status.as_u16()));
    }

    said["room"]
      .as_i64()
      .map(Some)
      .ok_or_else(|| format!("the receiver's {route} names no room"))
  }

  /// The room whose program a room is linked to, the `programRoom` of the receiver's
  /// `GET /rooms/{roomId}/program-room`: none for a room linked to none. Why the receiver could not be asked, or
  /// answered something else, is the error.
  pub async fn program_room(&self, room: i64) -> Result<Option<i64>, String> {
    let route = "GET /rooms/{roomId}/program-room";
    let answer = self.get(&format!("/rooms/{room}/program-room")).await?;
    let status = answer.status();
    let said: Value = answer.json().await.unwrap_or(Value::Null);

    if !status.is_success() {
      return Err(format!("the receiver answered {} to {route}: {said}", status.as_u16()));
    }

    match said.get("programRoom") {
      Some(Value::Null) => Ok(None),
      linked => linked
        .and_then(Value::as_i64)
        .map(Some)
        .ok_or_else(|| format!("the receiver's {route} names no program room")),
    }
  }

  /// The agent that speaks for a room, the `voice` of the receiver's `GET /rooms/{roomId}/answerers`. Why the
  /// receiver could not be asked, or answered something else, is the error.
  pub async fn voice(&self, room: i64) -> Result<String, String> {
    let route = "GET /rooms/{roomId}/answerers";
    let answer = self.get(&format!("/rooms/{room}/answerers")).await?;
    let status = answer.status();
    let said: Value = answer.json().await.unwrap_or(Value::Null);

    if !status.is_success() {
      return Err(format!("the receiver answered {} to {route}: {said}", status.as_u16()));
    }

    said["voice"]
      .as_str()
      .filter(|voice| !voice.is_empty())
      .map(str::to_owned)
      .ok_or_else(|| format!("the receiver's {route} names no voice"))
  }

  /// The rooms that hold every message of `messages` for `supervisor`, or with no message the room `within` where
  /// it answers it (`GET /supervisors/{supervisorName}/asked-rooms`); `room` and `session` are the asking turn's.
  /// An empty list is the receiver's answer that no room does, so anything but an answered list is the error.
  pub async fn asked_rooms(
    &self,
    supervisor: &str,
    messages: &[i64],
    room: Option<i64>,
    session: Option<&str>,
    within: Option<i64>,
  ) -> Result<Vec<i64>, String> {
    let route = "GET /supervisors/{supervisorName}/asked-rooms";
    // The serializer is not `Send`, so it is done with before the call is awaited.
    let path = {
      let name = utf8_percent_encode(supervisor, NON_ALPHANUMERIC);
      let mut query = url::form_urlencoded::Serializer::new(String::new());
      let numbers = messages.iter().map(i64::to_string).collect::<Vec<_>>().join(",");

      query.append_pair("messages", &numbers);

      if let Some(room) = room {
        query.append_pair("room", &room.to_string());
      }

      if let Some(session) = session {
        query.append_pair("session", session);
      }

      if let Some(within) = within {
        query.append_pair("in", &within.to_string());
      }

      format!("/supervisors/{name}/asked-rooms?{}", query.finish())
    };
    let answer = self.get(&path).await?;
    let status = answer.status();

    if !status.is_success() {
      return Err(format!("the receiver answered {} to {route}", status.as_u16()));
    }

    answer
      .json::<AskedRooms>()
      .await
      .map(|asked| asked.rooms)
      .map_err(|why| why.to_string())
  }

  /// One message of a room, as the receiver keeps it (`GET /rooms/{roomId}/messages/{messageId}`): none where it
  /// answers that the room holds no such message. Why the receiver could not be asked is the caller's to say.
  pub async fn message(&self, room: i64, id: i64) -> Result<Option<Value>, String> {
    let answer = self.get(&format!("/rooms/{room}/messages/{id}")).await?;
    let status = answer.status();

    if status == StatusCode::NOT_FOUND {
      return Ok(None);
    }

    if !status.is_success() {
      return Err(format!("the receiver answered {} to a room's message", status.as_u16()));
    }

    answer.json().await.map(Some).map_err(|why| why.to_string())
  }

  /// What was said in the voice messages among `lines`, each a message's number and when it was sent, looked for
  /// in `room` first (`POST /spoken-lines`); the receiver hears and mends what it has not yet before it answers.
  pub async fn spoken_lines(&self, room: Option<i64>, lines: &[(i64, i64)]) -> Result<Vec<Value>, String> {
    let lines: Vec<Value> = lines
      .iter()
      .map(|&(id, sent_at)| json!({ "messageId": id, "sentAt": sent_at }))
      .collect();
    let mut body = json!({ "wait": true, "lines": lines });

    if let Some(room) = room {
      body["room"] = json!(room);
    }

    let client = self.client().map_err(|why| why.to_string())?;
    let answer = self
      .credential
      .send(client.post(format!("{}/spoken-lines", self.url)).json(&body))
      .await
      .map_err(|why| why.to_string())?;
    let status = answer.status();

    if !status.is_success() {
      return Err(format!("the receiver answered {} to the spoken lines", status.as_u16()));
    }

    let mut read: Value = answer.json().await.map_err(|why| why.to_string())?;

    match read["lines"].take() {
      Value::Array(lines) => Ok(lines),
      _ => Err("the receiver answered the spoken lines without their list".to_owned()),
    }
  }

  // Where the receiver's instruction of `id` stands: `pending`, `handed` or `delivered`, none where it let the
  // instruction go, and why where the receiver could not be asked.
  async fn instruction_state(&self, id: i64) -> Result<Option<String>, String> {
    let answer = self.get(&format!("/instructions/{id}")).await?;
    let status = answer.status();

    if status == StatusCode::NOT_FOUND {
      return Ok(None);
    }

    if !status.is_success() {
      return Err(format!("the receiver answered {} to an instruction's state", status.as_u16()));
    }

    let read: Value = answer.json().await.map_err(|why| why.to_string())?;

    Ok(Some(read["state"].as_str().unwrap_or_default().to_owned()))
  }

  // One try at handing the receiver a notice by its route.
  async fn hand(&self, route: Route, body: &Value) -> Answer {
    let client = match self.client() {
      Ok(client) => client,
      Err(why) => return Answer::Failed(why.to_string()),
    };
    let asked = match route {
      Route::Instruction => client.post(format!("{}/instructions", self.url)).json(body),
      Route::Withdrawal => client.delete(format!("{}/instructions/{}", self.url, body["id"])),
    };
    let answer = match self.credential.send(asked).await {
      Ok(answer) => answer,
      Err(why) => return Answer::Failed(why.to_string()),
    };
    let status = answer.status();

    // An instruction already gone needs no withdrawing.
    if route == Route::Withdrawal && status == StatusCode::NOT_FOUND {
      return Answer::Taken(None);
    }

    if status.is_success() {
      let id = answer.json::<Value>().await.ok().and_then(|taken| taken["id"].as_i64());

      return match (route, id) {
        (Route::Instruction, None) => {
          Answer::Failed("the receiver took an instruction and answered no id for it".to_owned())
        }
        _ => Answer::Taken(id),
      };
    }

    let why = format!("the receiver answered {} to {}", status.as_u16(), route.word());

    if route == Route::Instruction && status == StatusCode::NOT_FOUND {
      let said: Value = answer.json().await.unwrap_or(Value::Null);

      return if said["code"] == "private-room-missing" {
        Answer::Unplaced(format!("{why}: private-room-missing"))
      } else {
        Answer::Refused(why)
      };
    }

    if status.is_server_error()
      || matches!(
        status,
        StatusCode::UNAUTHORIZED
          | StatusCode::FORBIDDEN
          | StatusCode::REQUEST_TIMEOUT
          | StatusCode::TOO_MANY_REQUESTS
      )
    {
      Answer::Failed(why)
    } else {
      Answer::Refused(why)
    }
  }
}

// What one try came to: taken, with the instruction's id where the route answers one; refused for good; unplaced,
// the receiver having no room for it yet; or failed, to be tried again.
enum Answer {
  Taken(Option<i64>),
  Refused(String),
  Unplaced(String),
  Failed(String),
}

/// The receiver's route a notice goes by.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Route {
  /// `POST /instructions`, answered with the instruction's id.
  Instruction,
  /// `DELETE /instructions/{id}`, the id standing in the body's `id`.
  Withdrawal,
}

impl Route {
  fn word(self) -> &'static str {
    match self {
      Self::Instruction => "instruction",
      Self::Withdrawal => "withdrawal",
    }
  }

  fn read(word: &str) -> Self {
    match word {
      "withdrawal" => Self::Withdrawal,
      _ => Self::Instruction,
    }
  }
}

/// How a row is kept once the receiver took it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Keep {
  /// Let go: told at least once, and done.
  Once,
  /// Told until a send carried it, then kept with the instruction's id until it is let go, then withdrawn.
  Kept,
  /// Told again every `retell_seconds` and at every start while it is owed, then let go and withdrawn.
  Standing,
}

impl Keep {
  fn word(self) -> &'static str {
    match self {
      Self::Once => "once",
      Self::Kept => "kept",
      Self::Standing => "standing",
    }
  }

  fn read(word: &str) -> Self {
    match word {
      "kept" => Self::Kept,
      "standing" => Self::Standing,
      _ => Self::Once,
    }
  }
}

/// One notice owed: its key, the route it goes by, the body it is told with, how it is kept once told, and the
/// mark it was owed for, which its owner reads to tell whether the same notice is owed already.
#[derive(Clone, Debug, PartialEq)]
pub struct Notice {
  pub key: String,
  pub route: Route,
  pub body: Value,
  pub keep: Keep,
  pub mark: String,
  /// How long after it is owed it first goes out, in milliseconds.
  pub after_ms: i64,
}

impl Notice {
  /// An instruction, keyed by its kind.
  pub fn instruction(body: Value, keep: Keep) -> Self {
    Self {
      key: body["kind"].as_str().unwrap_or_default().to_owned(),
      route: Route::Instruction,
      body,
      keep,
      mark: String::new(),
      after_ms: 0,
    }
  }

  /// The same notice told as one that rides with the next round instead of opening one.
  pub fn riding(mut self) -> Self {
    self.body["ridesForGood"] = Value::Bool(true);
    self
  }

  /// The same notice, first sent `ms` milliseconds after it is owed.
  pub fn after(self, ms: i64) -> Self {
    Self {
      after_ms: ms.max(0),
      ..self
    }
  }

  /// The same notice, owed for `mark`.
  pub fn marked(self, mark: impl Into<String>) -> Self {
    Self {
      mark: mark.into(),
      ..self
    }
  }

  /// The same notice under a key of its own, where one kind is told to two rooms.
  pub fn keyed(self, key: impl Into<String>) -> Self {
    Self {
      key: key.into(),
      ..self
    }
  }
}

/// A row owed, as its owner reads it back.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Owed {
  pub mark: String,
  /// When it was first owed, in epoch milliseconds.
  pub owed_at: i64,
  /// When the receiver last took it, where it did.
  pub told_at: Option<i64>,
  /// The row as it was read: a let-go naming it lets nothing go that was owed again since.
  pub version: i64,
}

fn fault(why: Fault) -> String {
  why.detail
}

/// The notice owed: written over any row of its key and due after its own wait, none by default, then tried once
/// where it is due at once. Nothing is owed where the deployment names no receiver. Fails only where the store
/// would not take the row; a try that fails leaves the row to the sender.
pub async fn owe(
  db: &DatabaseConnection,
  vars: &BTreeMap<String, String>,
  notice: Notice,
) -> Result<(), String> {
  let Some(receiver) = Receiver::of(vars) else { return Ok(()) };
  let now = crate::now_ms();

  write(db, &notice, now, Some(now + notice.after_ms), None).await?;

  if notice.after_ms == 0 {
    tried(db, &receiver, &notice.key, now).await;
  }

  Ok(())
}

/// The notice written as told already, by another line: it is sent to no one and no withdrawal of it is ever
/// sent, and a row of its key owed before is replaced.
pub async fn owe_told(
  db: &DatabaseConnection,
  vars: &BTreeMap<String, String>,
  notice: Notice,
) -> Result<(), String> {
  if Receiver::of(vars).is_none() {
    return Ok(());
  }

  let now = crate::now_ms();

  write(db, &notice, now, None, Some(now)).await
}

async fn write(
  db: &DatabaseConnection,
  notice: &Notice,
  now: i64,
  due_at: Option<i64>,
  told_at: Option<i64>,
) -> Result<(), String> {
  run(
    db,
    r#"INSERT INTO "notices" ("key", "route", "body", "keep", "mark", "owed_at", "due_at", "told_at")
       VALUES ($1, $2, $3, $4, $5, $6, $7, $8)
       ON CONFLICT ("key") DO UPDATE SET "route" = excluded."route", "body" = excluded."body",
         "keep" = excluded."keep", "mark" = excluded."mark", "version" = nextval('notice_versions'),
         "due_at" = excluded."due_at", "told_at" = excluded."told_at", "tries" = 0, "failure" = NULL,
         "confirming" = false, "taken_at" = NULL, "resends" = 0,
         "owed_at" = CASE WHEN "notices"."route" = 'withdrawal' THEN excluded."owed_at" ELSE "notices"."owed_at" END,
         "instruction_id" = CASE WHEN "notices"."route" = 'withdrawal' OR excluded."told_at" IS NOT NULL
           THEN NULL ELSE "notices"."instruction_id" END"#,
    vec![
      notice.key.clone().into(),
      notice.route.word().into(),
      notice.body.to_string().into(),
      notice.keep.word().into(),
      notice.mark.clone().into(),
      now.into(),
      due_at.into(),
      told_at.into(),
    ],
  )
  .await
  .map(|_| ())
  .map_err(fault)
}

/// The rows owed under a prefix of their key, by what follows the prefix; a withdrawal is no notice owed.
pub async fn owed(db: &DatabaseConnection, prefix: &str) -> Result<BTreeMap<String, Owed>, String> {
  let rows = all(
    db,
    r#"SELECT "key", "mark", "owed_at", "told_at", "version" FROM "notices"
        WHERE "key" LIKE $1 ESCAPE '\' AND "route" <> 'withdrawal'"#,
    vec![format!("{}%", prefix.replace('\\', "\\\\").replace('%', "\\%").replace('_', "\\_")).into()],
  )
  .await
  .map_err(fault)?;
  let mut owed = BTreeMap::new();

  for row in rows {
    let key: String = row.try_get("", "key").map_err(|why| why.to_string())?;

    owed.insert(
      key.strip_prefix(prefix).unwrap_or(&key).to_owned(),
      Owed {
        mark: row.try_get("", "mark").map_err(|why| why.to_string())?,
        owed_at: row.try_get("", "owed_at").map_err(|why| why.to_string())?,
        told_at: row.try_get("", "told_at").map_err(|why| why.to_string())?,
        version: row.try_get("", "version").map_err(|why| why.to_string())?,
      },
    );
  }

  Ok(owed)
}

/// A row let go: gone where it was never told or told once, and turned into the withdrawal of the copy told last
/// where it is kept or standing and the receiver answered an id for it.
pub async fn let_go(
  db: &DatabaseConnection,
  vars: &BTreeMap<String, String>,
  key: &str,
) -> Result<(), String> {
  let taken = one(
    db,
    r#"DELETE FROM "notices" WHERE "key" = $1 AND "route" <> 'withdrawal'
       RETURNING "route", "keep", "instruction_id""#,
    vec![key.into()],
  )
  .await
  .map_err(fault)?;

  withdrawn(db, vars, key, taken).await
}

/// The same, only where the row still stands as `owed` read it: a row owed again since stays.
pub async fn let_go_as_read(
  db: &DatabaseConnection,
  vars: &BTreeMap<String, String>,
  key: &str,
  owed: &Owed,
) -> Result<(), String> {
  let taken = one(
    db,
    r#"DELETE FROM "notices" WHERE "key" = $1 AND "route" <> 'withdrawal' AND "version" = $2
       RETURNING "route", "keep", "instruction_id""#,
    vec![key.into(), owed.version.into()],
  )
  .await
  .map_err(fault)?;

  withdrawn(db, vars, key, taken).await
}

// The copy a row let go was told with withdrawn, where it is an instruction kept past its telling.
async fn withdrawn(
  db: &DatabaseConnection,
  vars: &BTreeMap<String, String>,
  key: &str,
  taken: Option<QueryResult>,
) -> Result<(), String> {
  let Some(row) = taken else { return Ok(()) };

  forget_undelivered(db, key).await?;

  let route = Route::read(&row.try_get::<String>("", "route").map_err(|why| why.to_string())?);
  let keep = Keep::read(&row.try_get::<String>("", "keep").map_err(|why| why.to_string())?);
  let id: Option<i64> = row.try_get("", "instruction_id").map_err(|why| why.to_string())?;

  match (route, keep, id) {
    (Route::Instruction, Keep::Kept | Keep::Standing, Some(id)) => {
      owe(
        db,
        vars,
        Notice {
          key: key.to_owned(),
          route: Route::Withdrawal,
          body: json!({ "id": id }),
          keep: Keep::Once,
          mark: String::new(),
          after_ms: 0,
        },
      )
      .await
    }
    _ => Ok(()),
  }
}

/// The notices owed to a room moved to another, the key and the kind with the room where they name it; how many
/// were. One whose new key is taken stays under its own, told in the new room. What it says is left as written.
pub async fn move_room(
  db: &impl sea_orm::ConnectionTrait,
  from: i64,
  to: i64,
) -> Result<u64, crate::Refusal> {
  let rows = all(
    db,
    r#"SELECT "key", "body" FROM "notices" WHERE ("body"::jsonb -> 'room') = to_jsonb($1::bigint)"#,
    vec![from.into()],
  )
  .await?;
  let mut moved = 0;

  for row in rows {
    let (key, text): (String, String) = (row.try_get("", "key")?, row.try_get("", "body")?);
    let Ok(mut body) = serde_json::from_str::<Value>(&text) else { continue };
    let free = match key_moved(&key, from, to) {
      Some(new) => {
        one(db, r#"SELECT 1 AS "one" FROM "notices" WHERE "key" = $1"#, vec![new.clone().into()])
          .await?
          .is_none()
          .then_some(new)
      }
      None => None,
    };

    if free.is_some()
      && let Some(kind) = body["kind"].as_str().and_then(|kind| key_moved(kind, from, to))
    {
      body["kind"] = json!(kind);
    }

    body["room"] = json!(to);
    moved += run(
      db,
      r#"UPDATE "notices" SET "key" = $2, "body" = $3 WHERE "key" = $1"#,
      vec![key.clone().into(), free.unwrap_or(key).into(), body.to_string().into()],
    )
    .await?;
  }

  Ok(moved)
}

/// A notice's key or kind with the room it names moved, none where it names no such room: the room stands after an
/// `@`, alone and last, or after the agent told and a colon, last or before what else tells the notice apart.
pub fn key_moved(key: &str, from: i64, to: i64) -> Option<String> {
  let from = from.to_string();

  key.match_indices('@').find_map(|(at, _)| {
    let (head, named) = key.split_at(at + 1);

    if named == from {
      return Some(format!("{head}{to}"));
    }

    let (agent, rest) = named.split_once(':')?;
    let after = rest.strip_prefix(from.as_str())?;

    (after.is_empty() || after.starts_with(':')).then(|| format!("{head}{agent}:{to}{after}"))
  })
}

/// Every standing row due at once, and every row still owed tried at once: what agency's start does, so each
/// standing notice is told again and none waits out a wait the process before set. Answers how many are due.
pub async fn restarted(db: &DatabaseConnection) -> Result<u64, String> {
  run(
    db,
    r#"UPDATE "notices" SET "due_at" = $1 WHERE "keep" = 'standing' OR "due_at" IS NOT NULL"#,
    vec![crate::now_ms().into()],
  )
  .await
  .map_err(fault)
}

/// One pass of the sender: every row due tried, the longest due first. Answers how many the receiver took.
pub async fn send_due(db: &DatabaseConnection, vars: &BTreeMap<String, String>) -> Result<usize, String> {
  let Some(receiver) = Receiver::of(vars) else { return Ok(0) };
  let now = crate::now_ms();
  let due = all(
    db,
    r#"SELECT "key" FROM "notices" WHERE "due_at" <= $1 ORDER BY "due_at", "key" LIMIT 200"#,
    vec![now.into()],
  )
  .await
  .map_err(fault)?;
  let mut taken = 0;

  for row in due {
    let key: String = row.try_get("", "key").map_err(|why| why.to_string())?;

    if tried(db, &receiver, &key, now).await {
      taken += 1;
    }
  }

  Ok(taken)
}

// The wait after the `tries`-th failed try, in milliseconds.
fn backoff(tries: i64) -> i64 {
  let doubled = JOB_NOTICES
    .retry_first_seconds
    .saturating_mul(1u64 << tries.clamp(0, 20))
    .min(JOB_NOTICES.retry_most_seconds);

  i64::try_from(doubled).unwrap_or(i64::MAX / 1000) * 1000
}

// One try at the row of `key`, where it is due at `now`: held to this sender while it goes, then written told —
// held for its delivery, kept or due again by its keep — or due again after its wait; a row held for its delivery
// has its instruction's state asked instead. Answers whether the receiver took it. A row owed again while the try
// went is left as it was owed.
async fn tried(db: &DatabaseConnection, receiver: &Receiver, key: &str, now: i64) -> bool {
  let held_until = now + i64::try_from(JOB_NOTICES.answer_seconds * 2000).unwrap_or(i64::MAX / 2);
  let claimed = one(
    db,
    r#"UPDATE "notices" SET "due_at" = $2 WHERE "key" = $1 AND "due_at" IS NOT NULL AND "due_at" <= $3
       RETURNING "route", "body", "keep", "version", "tries", "confirming", "instruction_id", "taken_at",
         "resends""#,
    vec![key.into(), held_until.into(), now.into()],
  )
  .await;
  let row = match claimed {
    Ok(Some(row)) => row,
    Ok(None) => return false,
    Err(why) => {
      eprintln!("outbox: {key} was not taken up to be sent: {}", why.detail);
      return false;
    }
  };
  let read = |column: &str| row.try_get::<String>("", column).unwrap_or_default();
  let route = Route::read(&read("route"));
  let keep = Keep::read(&read("keep"));
  let body: Value = serde_json::from_str(&read("body")).unwrap_or(Value::Null);
  let version: i64 = row.try_get("", "version").unwrap_or_default();
  let tries: i64 = row.try_get("", "tries").unwrap_or_default();

  if row.try_get::<bool>("", "confirming").unwrap_or(false) {
    let held = Held {
      id: row.try_get::<Option<i64>>("", "instruction_id").ok().flatten().unwrap_or_default(),
      taken_at: row.try_get::<Option<i64>>("", "taken_at").ok().flatten().unwrap_or(now),
      resends: row.try_get("", "resends").unwrap_or_default(),
    };

    if let Err(why) = confirmed(db, receiver, key, version, keep, tries, &held, now).await {
      eprintln!("outbox: what became of {key}'s delivery was not written: {why}");
    }

    return false;
  }

  let (taken, written) = match receiver.hand(route, &body).await {
    Answer::Taken(id) => {
      let written = match told(db, key, version, keep, id).await {
        Ok(_) => forget_undelivered(db, key).await,
        Err(why) => Err(why),
      };

      (true, written)
    }
    Answer::Refused(why) => {
      eprintln!("outbox: {key} was refused and is not sent again: {why}");

      // A standing row is refused again at every retelling, so what tells of it stays until the row is let go.
      let kept = if keep == Keep::Standing { Keep::Kept } else { Keep::Once };
      let written = match told(db, key, version, keep, None).await {
        Ok(true) if route == Route::Instruction => announce(db, key, &body, &why, kept).await,
        written => written.map(|_| ()),
      };

      (false, written)
    }
    Answer::Unplaced(why) => {
      eprintln!("outbox: {key} has no room to go to, try {}: {why}", tries + 1);

      let written = match failed(db, key, version, tries, &why).await {
        Ok(true) if tries + 1 >= JOB_NOTICES.unplaced_tries => {
          announce(db, key, &body, &why, Keep::Kept).await
        }
        written => written.map(|_| ()),
      };

      (false, written)
    }
    Answer::Failed(why) => {
      eprintln!("outbox: {key} was not told, try {}: {why}", tries + 1);
      (false, failed(db, key, version, tries, &why).await.map(|_| ()))
    }
  };

  if let Err(why) = written {
    eprintln!("outbox: what became of {key} was not written: {why}");
  }

  taken
}

// A row told and held until a send carried it: its instruction's id, when the receiver first took it and how
// often it was told again.
struct Held {
  id: i64,
  taken_at: i64,
  resends: i64,
}

// A row held for its delivery, its instruction's state asked. One told once is let go once delivered, once held
// past the most or once the receiver let it go more often than it is told again; a kept one stands through each of
// those, only no longer followed, and is told again for as long as the receiver lets it go. A row whose due time was
// taken from it while the receiver was asked is left so.
#[allow(clippy::too_many_arguments)]
async fn confirmed(
  db: &DatabaseConnection,
  receiver: &Receiver,
  key: &str,
  version: i64,
  keep: Keep,
  tries: i64,
  held: &Held,
  now: i64,
) -> Result<(), String> {
  let aged = now - held.taken_at > JOB_NOTICES.confirm_most_seconds.saturating_mul(1000);
  let done = || {
    let statement = match keep {
      Keep::Kept => {
        r#"UPDATE "notices" SET "confirming" = false, "due_at" = NULL WHERE "key" = $1 AND "version" = $2"#
      }
      _ => r#"DELETE FROM "notices" WHERE "key" = $1 AND "version" = $2"#,
    };

    run(db, statement, vec![key.into(), version.into()])
  };
  // Due again as one not taken yet, after the wait given.
  let again = async |wait: i64| {
    println!("outbox: {key} was let go with no send carrying it, so it is told again");
    run(
      db,
      r#"UPDATE "notices" SET "confirming" = false, "instruction_id" = NULL, "resends" = "resends" + 1,
           "due_at" = $3, "tries" = 0
         WHERE "key" = $1 AND "version" = $2 AND "due_at" IS NOT NULL"#,
      vec![key.into(), version.into(), (now + wait).into()],
    )
    .await
    .map(|_| ())
    .map_err(fault)
  };

  match receiver.instruction_state(held.id).await {
    Ok(Some(state)) if state == "delivered" => done().await.map(|_| ()).map_err(fault),
    Ok(Some(_)) if aged => {
      eprintln!("outbox: {key} was never carried to a send, and its delivery is followed no longer");
      done().await.map(|_| ()).map_err(fault)
    }
    Ok(Some(_)) => run(
      db,
      r#"UPDATE "notices" SET "due_at" = $3, "tries" = 0
         WHERE "key" = $1 AND "version" = $2 AND "due_at" IS NOT NULL"#,
      vec![key.into(), version.into(), (now + confirm_wait()).into()],
    )
    .await
    .map(|_| ())
    .map_err(fault),
    Ok(None) if keep == Keep::Kept && !aged => {
      again(crate::notice_settings::NOTICE_RETELL_SECONDS.millis(db).await).await
    }
    Ok(None) if keep == Keep::Kept || held.resends >= JOB_NOTICES.resend_most => {
      eprintln!(
        "outbox: {key} was let go with no send carrying it {} times, and is told no more",
        held.resends + 1
      );
      done().await.map(|_| ()).map_err(fault)
    }
    Ok(None) => again(0).await,
    Err(why) if aged => {
      eprintln!("outbox: {key}'s delivery could not be read for its whole hold: {why}");
      done().await.map(|_| ()).map_err(fault)
    }
    Err(why) => failed(db, key, version, tries, &why).await.map(|_| ()),
  }
}

// The wait between two asks of a held row's instruction state, in milliseconds.
fn confirm_wait() -> i64 {
  i64::try_from(JOB_NOTICES.confirm_seconds.saturating_mul(1000)).unwrap_or(i64::MAX / 2)
}

// A row the receiver took, or refused for good: held for its delivery, let go, kept with the instruction's id, or
// due again after the retelling's wait. Answers whether the row still stood as it was tried.
async fn told(
  db: &DatabaseConnection,
  key: &str,
  version: i64,
  keep: Keep,
  id: Option<i64>,
) -> Result<bool, String> {
  let now = crate::now_ms();
  let next = match keep {
    Keep::Once | Keep::Kept if id.is_some() => {
      replaced(db, key).await?;

      return run(
        db,
        r#"UPDATE "notices" SET "told_at" = $3, "instruction_id" = $4, "due_at" = $5, "tries" = 0,
             "failure" = NULL, "confirming" = true, "taken_at" = COALESCE("taken_at", $3)
           WHERE "key" = $1 AND "version" = $2"#,
        vec![key.into(), version.into(), now.into(), id.into(), (now + confirm_wait()).into()],
      )
      .await
      .map(|rows| rows > 0)
      .map_err(fault);
    }
    Keep::Once => {
      return run(
        db,
        r#"DELETE FROM "notices" WHERE "key" = $1 AND "version" = $2"#,
        vec![key.into(), version.into()],
      )
      .await
      .map(|rows| rows > 0)
      .map_err(fault);
    }
    Keep::Kept => None,
    Keep::Standing => Some(now + crate::notice_settings::NOTICE_RETELL_SECONDS.millis(db).await),
  };

  run(
    db,
    r#"UPDATE "notices" SET "told_at" = $3, "instruction_id" = COALESCE($4, "instruction_id"), "due_at" = $5,
         "tries" = 0, "failure" = NULL
       WHERE "key" = $1 AND "version" = $2"#,
    vec![key.into(), version.into(), now.into(), id.into(), next.into()],
  )
  .await
  .map(|rows| rows > 0)
  .map_err(fault)
}

// The receiver replaces a pending instruction of the same kind in the same room, so a copy of another row followed
// for its delivery or waiting to be told again under that kind there is no longer this outbox's to tell: one told
// once is let go, a kept one stands and is followed no longer.
async fn replaced(db: &DatabaseConnection, key: &str) -> Result<(), String> {
  const SAME: &str = r#""key" <> $1
    AND ("body"::jsonb ->> 'kind') = (SELECT "body"::jsonb ->> 'kind' FROM "notices" WHERE "key" = $1)
    AND ("body"::jsonb -> 'room') IS NOT DISTINCT FROM
      (SELECT "body"::jsonb -> 'room' FROM "notices" WHERE "key" = $1)"#;

  for statement in [
    format!(
      r#"UPDATE "notices" SET "confirming" = false, "due_at" = NULL
         WHERE "keep" = 'kept' AND "told_at" IS NOT NULL AND "due_at" IS NOT NULL AND {SAME}"#
    ),
    format!(r#"DELETE FROM "notices" WHERE "keep" <> 'kept' AND "confirming" AND {SAME}"#),
  ] {
    run(db, &statement, vec![key.into()]).await.map_err(fault)?;
  }

  Ok(())
}

// A try that failed, the `tries`-th before it having failed too: the row due again after a wait that doubles with
// each failed try. Answers whether the row still stood as it was tried.
async fn failed(
  db: &DatabaseConnection,
  key: &str,
  version: i64,
  tries: i64,
  why: &str,
) -> Result<bool, String> {
  run(
    db,
    r#"UPDATE "notices" SET "tries" = "tries" + 1, "failure" = $3, "due_at" = $4
       WHERE "key" = $1 AND "version" = $2 AND "due_at" IS NOT NULL"#,
    vec![key.into(), version.into(), why.into(), (crate::now_ms() + backoff(tries)).into()],
  )
  .await
  .map(|rows| rows > 0)
  .map_err(fault)
}

// The default supervisor told that the notice of `key` reached no one: an instruction naming no room and no agent,
// due at once, unless one telling of it stands already. A telling that itself finds no room is told of by no other.
async fn announce(
  db: &DatabaseConnection,
  key: &str,
  body: &Value,
  why: &str,
  keep: Keep,
) -> Result<(), String> {
  if key.starts_with(UNDELIVERED) {
    return Ok(());
  }

  let kind = format!("{UNDELIVERED}{key}");
  let agent = body["agentName"].as_str().unwrap_or(&JOB_NOTICES.none_named);
  let order = one_line(fill_marks(
    &JOB_NOTICES.undelivered_order,
    &[("notice", key), ("agent", agent), ("why", why)],
  ));
  let told = tagged(json!({
    "room": Value::Null,
    "said": { "order": order },
    "agentName": Value::Null,
    "sort": "job",
    "kind": kind,
    "summary": order,
    "events": ["notice-undelivered"],
    "run": Value::Null,
  }));
  let now = crate::now_ms();

  run(
    db,
    r#"INSERT INTO "notices" ("key", "route", "body", "keep", "mark", "owed_at", "due_at")
       VALUES ($1, $2, $3, $4, '', $5, $5)
       ON CONFLICT ("key") DO NOTHING"#,
    vec![
      kind.into(),
      Route::Instruction.word().into(),
      told.to_string().into(),
      keep.word().into(),
      now.into(),
    ],
  )
  .await
  .map(|_| ())
  .map_err(fault)
}

// The telling of an undelivered notice let go, its own having been taken or let go since.
async fn forget_undelivered(db: &DatabaseConnection, key: &str) -> Result<(), String> {
  run(
    db,
    r#"DELETE FROM "notices" WHERE "key" = $1"#,
    vec![format!("{UNDELIVERED}{key}").into()],
  )
  .await
  .map(|_| ())
  .map_err(fault)
}

/// An instruction for an orderer: an order under the sort `job` in its room, the owner's private room where it
/// names none, of the row `event` about `number`, so a newer one of the same kind replaces one still pending.
pub fn instruction(event: &str, number: i64, orderer: &Orderer, summary: String, order: String) -> Value {
  // The supervisor that ordered the item the room was found on, as a job's end names it: the receiver keeps it
  // where it answers the room and gives the room's voice otherwise.
  tagged(json!({
    "room": orderer.room,
    "said": { "order": one_line(order) },
    "agentName": orderer.ordered_by,
    "sort": "job",
    "kind": format!("{event}:{number}"),
    "summary": summary,
    "events": [format!("{event}:#{number}")],
    "run": Value::Null,
  }))
}

/// The event a notice's kind names: what stands before its first colon, a number the event ends in left off.
fn event_of(kind: &str) -> &str {
  let event = kind.split(':').next().unwrap_or_default();

  match event.rsplit_once('-') {
    Some((head, tail)) if !tail.is_empty() && tail.chars().all(|digit| digit.is_ascii_digit()) => head,
    _ => event,
  }
}

/// The notice's body with the tag its kind is told under where it is not the kind's first word
/// (`policy/job-notices.toml`, `[tags.publisher]`). The receiver puts it on the line it shows.
pub fn tagged(mut body: Value) -> Value {
  let event = event_of(body["kind"].as_str().unwrap_or_default()).to_owned();

  if let Some(tag) = JOB_NOTICES.tags.publisher.get(&event) {
    body["publisher"] = Value::String(tag.clone());
  }

  body
}

/// An order as it goes to the receiver: one line, any line it holds after the first joined to it with a semicolon.
pub fn one_line(order: String) -> String {
  let lines: Vec<&str> = order
    .lines()
    .map(|line| line.trim().trim_start_matches("- "))
    .filter(|line| !line.is_empty())
    .collect();

  lines.join("; ")
}
