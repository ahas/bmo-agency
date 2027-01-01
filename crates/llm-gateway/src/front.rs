//! The gateway's front: the one address every run and every gate asks, which checks each request's key
//! and streams the request through to the LiteLLM child it serves from and each answer back as they
//! stand, reading of them only the model a request names and whether an answer is streamed. A
//! streamed answer that sends no byte for the stall span is cut as broken (docs/own-llm.md, 「A streamed
//! answer whose bytes stop is cut」). A new table is a new child: once it answers, new requests go to it,
//! and the old child is stopped only when the requests in hand through it have ended, however long they
//! take, so a saved change never cuts a request. A stop of the launcher is the exception: the requests in
//! hand are given the drain span and what outlasts it is let go of without its answer being written, so a
//! restart is never held open by one request (docs/own-llm.md, 「It drains on its stop, within a bound」).
//! A request on a registration
//! naming a card service whose engine stands nowhere asks the door for its card first, and is sent once
//! the granted card's entry is served. A streamed answer whose request names its program's session has its
//! open block counted as it passes (`streams`).
//!
//! The front takes the gateway's own key, the platform's, a call key the store holds unrevoked, or the key of a
//! unit the account service says holds `editor` on `agency/gateway:*`, which the platform pays for and which
//! reaches what a call key's routes are and the names no one owns, or a permit's key, whose calls are counted
//! against its permit (`permits`); it
//! names the request's payer to the child; a call key reaches the request routes and the model lists alone,
//! a request of its whose model cannot be read is refused, and its request goes on under the gateway's own
//! key. A personal member answers its own person alone, a member or registration a person owns answers its
//! owner's call key alone, what stands filed under a unit answers the call keys of accounts holding an
//! open reservation naming that unit, and every listing or description of models leaves out what a
//! call key does not reach while the gateway's own key lists the whole table; what no one owns, the platform's
//! own, answers the gateway's own key alone (`supply`). What each request cost comes back from the
//! child's costs hook and is written down (`costs`).

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::future::Future;
use std::path::PathBuf;
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use axum::Router;
use axum::body::{Body, Bytes};
use axum::extract::{Request, State};
use axum::http::{HeaderMap, HeaderValue, Method, StatusCode, header};
use axum::response::{IntoResponse, Response};
use futures_util::StreamExt;
use harness_machine::card_master::{CardTerms, POOL_HEADER, RANK_HEADER};
use http_body_util::{BodyDataStream, BodyExt};
use hyper_util::rt::TokioIo;
use percent_encoding::percent_decode_str;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use tokio::net::TcpStream;
use tokio::sync::watch;
use tokio::task::JoinHandle;
use tool_call::Control;

use crate::costs::{Cost, Records};
use crate::door::{Door, Seat};
use crate::lines::{Asker, BACKGROUND_HEADER, Line, Lines, Pass};
use crate::permits::{self, PAID_CALL_HEADER, Permit, Refused};
use crate::seat_waits::SeatWaits;
use crate::shapes::Shapes;
use crate::streams::{SESSION_HEADER, Streams};
use crate::supply::{Payer, Supply};
use crate::table::Owner;
use harness_machine::card_master::Master;
use policy::gateway::{BESIDE_HEADER, OWN_ENGINE_HEADER, WAITED_HEADER, WATCH_HEADER};

/// The header the front names a request's payer to the child in, in place of any the caller sent.
pub const PAYER_HEADER: &str = "x-bmo-payer";

// Who a request is from: its payer, whether it carries the gateway's own key, and the permit whose key it
// carries, with whether that has ended.
struct Caller {
  payer: Payer,
  own_key: bool,
  permit: Option<(Permit, bool)>,
}

pub type BoxFuture<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

/// One LiteLLM process serving one table, ready to be asked.
pub trait Child: Send + Sync {
  fn port(&self) -> u16;
  fn stop(&self) -> BoxFuture<'_, ()>;
}

/// What the console is told of the gateway: which table it serves, whether a new one is starting, and
/// how many old children are still finishing their requests.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Status {
  pub serving: Option<String>,
  pub starting: Option<String>,
  pub draining: usize,
}

struct Serving {
  table: String,
  /// Every model name the table holds an entry under.
  names: BTreeSet<String>,
  child: Box<dyn Child>,
  in_hand: AtomicUsize,
  retired: AtomicBool,
}

#[derive(Default)]
struct Held {
  current: Option<Arc<Serving>>,
  retired: Vec<Arc<Serving>>,
  starting: Option<String>,
}

pub struct Front {
  /// The gateway's own key, which every request carries as its Bearer.
  key: String,
  held: Mutex<Held>,
  /// Told each time a new child takes over, for the requests waiting on an entry to be served.
  taken: watch::Sender<u64>,
  /// Where cards are asked, where the card master is named.
  door: OnceLock<Arc<Door>>,
  /// Each name of a person's own member or registration, with whom it answers, as the last beat read them.
  owners: Mutex<BTreeMap<String, Owner>>,
  /// Each registration naming a card service, with the service, as the registry last read says.
  card_services: Mutex<HashMap<String, String>>,
  /// The data root naming agency's server, where the launcher gave one.
  agency: OnceLock<PathBuf>,
  /// Each registration holding a most runs at once, with the requests on it in hand and waiting.
  lines: Arc<Lines>,
  /// How long a streamed answer may send no byte before it is cut.
  stall: Duration,
  /// How long a request that comes before any table stands waits for one.
  table_wait: Duration,
  /// The block each program session's streamed answer is writing.
  streams: Streams,
  /// What each program session's request waits on in its registration's line.
  seat_waits: SeatWaits,
  /// What each program session's request opens with, so a change of it within the session is logged.
  shapes: Shapes,
  /// The call keys, the personal supply and the reservations, as the store last read.
  supply: Supply,
  /// Where each request's cost is written down.
  records: Records,
  on_status: Box<dyn Fn(&Status) + Send + Sync>,
}

// The paths a chat completion comes on, and what a model name asking an agent opens with.
const CHAT_PATHS: [&str; 2] = ["/v1/chat/completions", "/chat/completions"];
const AGENT_PREFIX: &str = "agent:";

// The paths a model request comes on, whose body names its model: chat completions, the embeddings route, the
// rerank route and the Messages route.
const MODEL_PATHS: [&str; 7] = [
  "/v1/chat/completions",
  "/chat/completions",
  "/v1/embeddings",
  "/embeddings",
  "/v1/rerank",
  "/rerank",
  "/v1/messages",
];

// The path Claude Code counts a request's tokens on, which names its model as a request does and asks no card.
const COUNT_PATH: &str = "/v1/messages/count_tokens";

// The paths that list or describe models, whose answer a key reads without the models it does not reach: the
// model list and LiteLLM's model information routes.
const LIST_PATHS: [&str; 6] = [
  "/v1/models",
  "/models",
  "/model/info",
  "/v1/model/info",
  "/v2/model/info",
  "/model_group/info",
];

// The paths that describe one model, the name after them, which a key it does not reach is refused.
const ONE_MODEL_PATHS: [&str; 2] = ["/v1/models/", "/models/"];

// The fields a listed model is named by, as the list and the information routes write it.
const LISTED_NAMES: [&str; 3] = ["id", "model_name", "model_group"];

// Whether a call key may ask the route: the request routes and the model lists alone; every other route of
// LiteLLM's, its writes and its spend and health reads, is the gateway's own key's.
fn call_key_route(method: &Method, path: &str) -> bool {
  match *method {
    Method::POST => MODEL_PATHS.contains(&path) || path == COUNT_PATH,
    Method::GET => {
      LIST_PATHS.contains(&path) || ONE_MODEL_PATHS.iter().any(|prefix| path.starts_with(prefix))
    }
    _ => false,
  }
}

// What the front reads of a model request: the model it names.
#[derive(Deserialize)]
struct Named {
  model: Option<String>,
}

// The hop-by-hop headers, which belong to one connection and are not handed on, and the ones a hop
// settles for itself.
const UNPASSED: [&str; 6] =
  ["host", "connection", "keep-alive", "transfer-encoding", "upgrade", "content-length"];

// A task taken down when its holder goes: the connection to a child, closed with the request it carries.
struct Owned(JoinHandle<()>);

impl Drop for Owned {
  fn drop(&mut self) {
    self.0.abort();
  }
}

// What a streamed answer is told by: its content type.
const EVENT_STREAM: &str = "text/event-stream";

// Whether an answer's headers say it is streamed.
fn streamed(headers: &header::HeaderMap) -> bool {
  headers
    .get(header::CONTENT_TYPE)
    .and_then(|kind| kind.to_str().ok())
    .and_then(|kind| kind.split(';').next())
    .is_some_and(|essence| essence.trim().eq_ignore_ascii_case(EVENT_STREAM))
}

// The head of a request sent on, made again for each time a request its engine answered busy is sent once more.
fn head_of(parts: &axum::http::request::Parts) -> axum::http::request::Parts {
  let mut head = Request::new(()).into_parts().0;

  head.method = parts.method.clone();
  head.uri = parts.uri.clone();
  head.version = parts.version;
  head.headers = parts.headers.clone();
  head
}

// How long a request its engine answered busy waits at most before it stands in its line again: the seconds the
// engine's `retry-after` names, held to the policy's most, else the policy's own span.
fn busy_wait(headers: &header::HeaderMap) -> Duration {
  let policy = &policy::gateway::GATEWAY;
  let named = headers
    .get(header::RETRY_AFTER)
    .and_then(|said| said.to_str().ok())
    .and_then(|said| said.trim().parse::<u64>().ok());

  Duration::from_secs(named.unwrap_or(policy.busy_again_seconds).min(policy.busy_most_seconds))
}

type BoxError = Box<dyn std::error::Error + Send + Sync>;

// A request in hand through one child, let go when the answer ends however it ends.
struct InHand {
  front: Arc<Front>,
  serving: Arc<Serving>,
}

impl Drop for InHand {
  fn drop(&mut self) {
    self.serving.in_hand.fetch_sub(1, Ordering::SeqCst);
    let (front, serving) = (Arc::clone(&self.front), Arc::clone(&self.serving));
    // Outside a runtime — the process ending — nothing is left to stop it for.
    if let Ok(runtime) = tokio::runtime::Handle::try_current() {
      runtime.spawn(async move { front.stop_if_idle(&serving).await });
    }
  }
}

fn text(status: StatusCode, said: String) -> Response {
  (status, [(header::CONTENT_TYPE, "text/plain;charset=utf-8")], said).into_response()
}

// Two secrets compared in a time that depends on neither: each is hashed to the same length first, and
// every byte of the two hashes is looked at.
fn same_secret(given: &[u8], key: &[u8]) -> bool {
  let (given, key) = (Sha256::digest(given), Sha256::digest(key));
  let differ = given.iter().zip(key.iter()).fold(0u8, |differ, (a, b)| differ | (a ^ b));
  std::hint::black_box(differ) == 0
}

/// Whether a request carries the key as its Bearer: the scheme in any case, the key as it stands. An empty key is
/// no key, and nothing carries it.
pub fn carries_key(headers: &header::HeaderMap, key: &str) -> bool {
  !key.is_empty() && bearer(headers).is_some_and(|given| same_secret(given, key.as_bytes()))
}

// The key a request carries as its Bearer, the scheme in any case, trimmed.
fn bearer(headers: &header::HeaderMap) -> Option<&[u8]> {
  let said = headers.get(header::AUTHORIZATION).map(HeaderValue::as_bytes)?;
  let (scheme, given) = said.split_at_checked(7)?;
  scheme.eq_ignore_ascii_case(b"bearer ").then(|| given.trim_ascii())
}

// An error in the OpenAI shape, as LiteLLM's callers read one.
pub(crate) fn openai_error(status: StatusCode, message: &str, kind: &str, code: &str) -> Response {
  let body = serde_json::json!({
    "error": { "message": message, "type": kind, "code": code }
  });
  (status, [(header::CONTENT_TYPE, "application/json")], body.to_string()).into_response()
}

// A request naming a person's own member or registration under a key it does not answer. The sentence stands in the
// policy, since the job pipeline reads the same words to tell a lost supply choice from a refused credential
// (docs/supply.md, 「Running out mid-send」).
fn not_yours() -> Response {
  openai_error(
    StatusCode::FORBIDDEN,
    &policy::gateway::GATEWAY.own_key_only,
    "permission_error",
    "not-your-member",
  )
}

// A call key's request to a route that is the gateway's own key's.
fn gateway_key_only() -> Response {
  openai_error(
    StatusCode::FORBIDDEN,
    "This route answers the gateway's own key alone; a call key reaches the request routes and the model lists.",
    "permission_error",
    "gateway-key-only",
  )
}

// A call key's request on a route that names a model whose model cannot be read, so neither its owner nor its
// supply can be judged.
fn model_unread() -> Response {
  openai_error(
    StatusCode::BAD_REQUEST,
    "The request's model could not be read, so it was not sent.",
    "invalid_request_error",
    "model-unread",
  )
}

// A request of a person's on a name no one owns, the platform's own, which the deployment's own runs alone reach.
fn no_supply() -> Response {
  openai_error(
    StatusCode::PAYMENT_REQUIRED,
    "This model is the platform's own, which no account's supply reaches, so the request was not sent.",
    "insufficient_quota",
    "no-supply",
  )
}

// A request without the key, refused in the OpenAI error shape before anything of it is handed on.
fn refused() -> Response {
  let body = serde_json::json!({
    "error": {
      "message": "The gateway's key is missing or wrong: send it as `Authorization: Bearer <key>`.",
      "type": "authentication_error",
      "code": "401",
    }
  });
  (
    StatusCode::UNAUTHORIZED,
    [(header::CONTENT_TYPE, "application/json"), (header::WWW_AUTHENTICATE, "Bearer")],
    body.to_string(),
  )
    .into_response()
}

// What a request names of its demand, for a card asked at the door.
// The child's answer with what is held until it has been carried.
struct Answered {
  answer: hyper::Response<hyper::body::Incoming>,
  connection: Owned,
  in_hand: InHand,
}

// Whose a request is and the permit it goes on under.
struct Admitted {
  payer: Payer,
  own_key: bool,
  permit: Option<Permit>,
}

// A request's body as it goes on, with the model it names and the places it holds.
struct Outbound {
  body: Option<Body>,
  model: Option<String>,
  seat: Option<Seat>,
  pass: Option<Pass>,
  // The bytes a request holding a place is written out from, again where its engine answers busy.
  resend: Option<Bytes>,
  waited: Duration,
  asker: Asker,
}

fn asker_of(headers: &HeaderMap, session: Option<&str>) -> Asker {
  if headers.contains_key(WATCH_HEADER) {
    Asker::Watch
  } else if headers.get(BACKGROUND_HEADER).is_some_and(|value| value == "1") {
    Asker::Background
  } else if session.is_some_and(|session| !session.is_empty()) {
    Asker::Session
  } else {
    Asker::Alone
  }
}

// No wait of the front's own: a slow card may write nothing for minutes, and the request's own wait is the
// child's to keep.
async fn send_once(
  port: u16,
  upstream: hyper::Request<Body>,
) -> Result<(hyper::Response<hyper::body::Incoming>, Owned), (bool, String)> {
  let unsent = |fault: String| (false, fault);
  let stream = TcpStream::connect(("127.0.0.1", port))
    .await
    .map_err(|fault| unsent(fault.to_string()))?;
  let (mut sender, connection) = hyper::client::conn::http1::handshake(TokioIo::new(stream))
    .await
    .map_err(|fault| unsent(fault.to_string()))?;
  let connection = Owned(tokio::spawn(async move {
    let _ = connection.await;
  }));
  let answer = sender.send_request(upstream).await.map_err(|fault| (true, fault.to_string()))?;

  Ok((answer, connection))
}

fn terms_of(headers: &HeaderMap) -> CardTerms {
  let named = |name: &str| headers.get(name).and_then(|value| value.to_str().ok());
  CardTerms::of_headers(named(RANK_HEADER), named(POOL_HEADER))
}

impl Front {
  /// The door opened on the master, where none is open yet: a demand a launcher that ended left under its
  /// reference is given back first.
  pub fn open_door(&self, master: &Master) {
    self.door.get_or_init(|| Door::new(master.clone()));
  }

  /// A front checking every request against the gateway's own key, which is never empty, and the call
  /// keys `supply` holds, asking its cards at the door where one is given, cutting a streamed answer silent
  /// for `stall`, and writing each request's cost into `records`.
  pub fn new(
    key: String,
    door: Option<Arc<Door>>,
    stall: Duration,
    table_wait: Duration,
    supply: Supply,
    records: Records,
    on_status: impl Fn(&Status) + Send + Sync + 'static,
  ) -> Arc<Front> {
    assert!(!key.is_empty(), "the gateway's key is never empty");
    Arc::new(Front {
      key,
      held: Mutex::new(Held::default()),
      taken: watch::channel(0).0,
      door: door.map(OnceLock::from).unwrap_or_default(),
      owners: Mutex::new(BTreeMap::new()),
      card_services: Mutex::new(HashMap::new()),
      agency: OnceLock::new(),
      lines: Arc::new(Lines::default()),
      stall,
      table_wait,
      streams: Streams::default(),
      seat_waits: SeatWaits::default(),
      shapes: Shapes::default(),
      supply,
      records,
      on_status: Box::new(on_status),
    })
  }

  /// The block each program session's streamed answer is writing.
  pub fn streams(&self) -> &Streams {
    &self.streams
  }

  /// The call keys, the personal supply and the reservations, as the store last read.
  pub fn supply(&self) -> &Supply {
    &self.supply
  }

  /// The registrations naming a card service, each with its service, as the registry now reads.
  pub fn know(&self, card_services: HashMap<String, String>) {
    *self.card_services.lock().unwrap() = card_services;
  }

  /// Every registration's line by its name as the registry now reads: its requests stand in it, and those beyond
  /// its most or a seat's wait at the front until one in hand ends.
  pub fn know_lines(&self, registrations: HashMap<String, Line>) {
    self.lines.know(registrations);
  }

  fn status_of(held: &Held) -> Status {
    Status {
      serving: held.current.as_ref().map(|serving| serving.table.clone()),
      starting: held.starting.clone(),
      draining: held.retired.len(),
    }
  }

  pub fn status(&self) -> Status {
    Front::status_of(&self.held.lock().unwrap())
  }

  fn report(&self) {
    let status = self.status();
    (self.on_status)(&status);
  }

  /// The names of the people's own members and registrations with whom each answers, which hold from now
  /// whatever table is served.
  pub fn own(&self, owners: BTreeMap<String, Owner>) {
    *self.owners.lock().unwrap() = owners;
  }

  /// The table the front is to serve, with the names it holds entries under. A table already served, or a
  /// start already under way, starts nothing; a new one starts its child, waits for it, and takes over from
  /// the old one, which drains.
  pub async fn take(
    &self,
    table: &str,
    names: BTreeSet<String>,
    start: impl Future<Output = Result<Box<dyn Child>, String>>,
  ) -> Result<(), String> {
    {
      let mut held = self.held.lock().unwrap();
      if held.current.as_ref().is_some_and(|serving| serving.table == table) || held.starting.is_some() {
        return Ok(());
      }
      held.starting = Some(table.to_owned());
    }
    self.report();

    let started = start.await;
    self.held.lock().unwrap().starting = None;
    self.report();
    let child = started?;
    let served = names.clone();

    let old = {
      let mut held = self.held.lock().unwrap();
      let old = held.current.replace(Arc::new(Serving {
        table: table.to_owned(),
        names,
        child,
        in_hand: AtomicUsize::new(0),
        retired: AtomicBool::new(false),
      }));
      if let Some(old) = &old {
        old.retired.store(true, Ordering::SeqCst);
        held.retired.push(Arc::clone(old));
      }
      old
    };
    self.lines.serve(served);
    self.taken.send_modify(|taken| *taken += 1);
    if let Some(old) = old {
      self.stop_if_idle(&old).await;
    }
    self.report();
    Ok(())
  }

  // Who a request is from: the platform on the gateway's own key or on a unit's key that holds the gateway, the
  // account a call key is, or the account of a permit's key; or none, which is refused.
  async fn caller_of(&self, headers: &HeaderMap) -> Option<Caller> {
    let caller = |payer, own_key, permit| {
      Some(Caller {
        payer,
        own_key,
        permit,
      })
    };

    if carries_key(headers, &self.key) {
      return caller(Payer::Platform, true, None);
    }
    let given = std::str::from_utf8(bearer(headers)?).ok().filter(|given| !given.is_empty())?;
    if let Some(account) = self.supply.account_of(given).await {
      return caller(Payer::Account(account), false, None);
    }
    // Before the units, so a permit's key is never handed to the account service.
    match permits::of_key(self.supply.address(), given).await {
      Ok(Some((permit, ended))) => {
        return caller(Payer::Account(permit.account), false, Some((permit, ended)));
      }
      Ok(None) => {}
      Err(fault) => eprintln!("llm-gateway: a permit's key could not be looked up: {fault}"),
    }
    if self.supply.unit_holds(given).await {
      return caller(Payer::Platform, false, None);
    }

    None
  }

  // Why a request naming `model` is not sent, where it is not: a person's own member or registration under
  // a key it does not answer, or a name no one owns, the platform's own, under any call key (docs/own-llm.md,
  // 「The gateway」).
  async fn withheld(&self, payer: Payer, model: &str) -> Option<Response> {
    let owner = self.owner_of(model);
    if let Some(Owner::Organisation(unit)) = owner {
      return match payer {
        Payer::Account(account) if self.supply.supplied_by_unit(account, unit).await => None,
        _ => Some(not_yours()),
      };
    }
    if owner.is_some_and(|owner| !owner.admits(payer)) {
      return Some(not_yours());
    }
    match payer {
      Payer::Account(_) if owner.is_none() => Some(no_supply()),
      _ => None,
    }
  }

  // Whether any table stands.
  fn stands(&self) -> bool {
    self.held.lock().unwrap().current.is_some()
  }

  // Whether the child serving now holds an entry under `name`; none where no table stands.
  fn serves(&self, name: &str) -> Option<bool> {
    let held = self.held.lock().unwrap();
    held.current.as_ref().map(|serving| serving.names.contains(name))
  }

  // Until a table stands, or the front's wait for one has passed: a gateway just started serves no table until
  // its first child answers, and a request that comes meanwhile is held for it rather than refused.
  async fn until_standing(&self) {
    let mut taken = self.taken.subscribe();
    let standing = async {
      while !self.stands() {
        if taken.changed().await.is_err() {
          return;
        }
      }
    };

    let _ = tokio::time::timeout(self.table_wait, standing).await;
  }

  // Until the child serving holds an entry under `name`: the launcher lays a standing instance into a new
  // table on its beat, and a new child takes over once it answers.
  async fn until_served(&self, name: &str) {
    let mut taken = self.taken.subscribe();
    while self.serves(name) != Some(true) {
      if taken.changed().await.is_err() {
        return;
      }
    }
  }

  // The registration naming a card service a model name stands for, with the node it pins, if any.
  fn card_registration(&self, model: &str) -> Option<(String, String, Option<String>)> {
    let card_services = self.card_services.lock().unwrap();
    if let Some(service) = card_services.get(model) {
      return Some((model.to_owned(), service.clone(), None));
    }
    let (name, node) = model.rsplit_once('@')?;
    let service = card_services.get(name)?;
    Some((name.to_owned(), service.clone(), Some(node.to_owned())))
  }

  // A model request whose model names a registration naming a card service under a name the table serving
  // now holds no entry for, its card asked at the door and waited for until the granted card's entry is
  // served. Answered with the body to send, the model renamed where a pinned node is not the one granted,
  // and the seat the request holds the card by; or with the status and line to answer where the master
  // refuses the card.
  async fn carded(
    &self,
    door: &Arc<Door>,
    bytes: Bytes,
    model: &str,
    terms: &CardTerms,
  ) -> Result<(Bytes, Option<Seat>), (StatusCode, String)> {
    if self.serves(model) != Some(false) {
      return Ok((bytes, None));
    }
    let Some((registration, service, pinned)) = self.card_registration(model) else {
      return Ok((bytes, None));
    };

    let (seat, node) = door
      .card(&service, terms)
      .await
      .map_err(|refused| (StatusCode::SERVICE_UNAVAILABLE, refused))?;
    self.until_served(&format!("{registration}@{node}")).await;

    if pinned.is_none_or(|pinned| pinned == node) {
      return Ok((bytes, Some(seat)));
    }
    let mut named: Value = serde_json::from_slice(&bytes).expect("a body that named its model reads");
    named["model"] = Value::String(registration);
    Ok((Bytes::from(serde_json::to_vec(&named).expect("a body read is written")), Some(seat)))
  }

  // The body a model request is sent with: as it came, or, where its line chose the node of a registration of
  // several addresses, its model renamed `<name>@<node>` of that node, if the table serving holds that entry; a
  // table not yet serving a node the registry newly holds is sent the registration's name, as it came.
  fn sent_body(bytes: &Bytes, pass: Option<&Pass>, names: &BTreeSet<String>) -> Bytes {
    let Some(sent_as) = pass.and_then(Pass::sent_as).filter(|name| names.contains(*name)) else {
      return bytes.clone();
    };
    let Ok(mut named) = serde_json::from_slice::<Value>(bytes) else {
      return bytes.clone();
    };
    let Some(fields) = named.as_object_mut() else {
      return bytes.clone();
    };

    fields.insert("model".to_owned(), Value::String(sent_as.to_owned()));
    Bytes::from(serde_json::to_vec(&named).expect("a body read is written"))
  }

  /// The data root whose `env/agency.env` names agency's server, where questions for an agent are sent.
  pub fn reach_agency(&self, data_root: PathBuf) {
    let _ = self.agency.set(data_root);
  }

  // One question for an agent sent on to agency's server, its answer and its refusals handed back as they came in
  // the OpenAI shape, a streamed answer as it comes. A caller that goes drops this, and the request to agency with
  // it.
  async fn ask_agency(&self, question: Bytes, asked: &HeaderMap) -> Response {
    let marks = marks(asked);
    let answered = self
      .call_agency(|http, base| {
        let request = http
          .post(format!("{base}/agent-answers"))
          .header(header::CONTENT_TYPE, "application/json")
          .body(question);

        marked(request, marks)
      })
      .await;

    match answered {
      Ok(answered) => relayed(answered).await,
      Err(why) => unanswered(&why),
    }
  }

  // What agency says of the agent a model name asks: the provider and model that would answer now, or why none
  // would.
  async fn describe_agent(&self, name: &str, asked: &HeaderMap) -> Response {
    let segment = percent_encoding::utf8_percent_encode(name, percent_encoding::NON_ALPHANUMERIC);
    let marks = marks(asked);
    let answered = self
      .call_agency(|http, base| marked(http.get(format!("{base}/agent-answers/{segment}")), marks))
      .await;

    match answered {
      Ok(answered) => relayed(answered).await,
      Err(why) => unanswered(&why),
    }
  }

  // One call of agency's server under the credential its own settings name.
  async fn call_agency(
    &self,
    request: impl FnOnce(reqwest::Client, &str) -> reqwest::RequestBuilder,
  ) -> Result<reqwest::Response, String> {
    let data_root = self.agency.get().ok_or("the gateway reaches no agency server")?;
    let control = Control::read(data_root, |name| std::env::var(name).ok())?;

    control
      .send(request(reqwest::Client::new(), &control.base()))
      .await
      .map_err(|why| format!("agency could not be asked: {why}"))
  }

  /// One request, refused without the key, else carried to the child serving now and its answer
  /// carried back as it comes.
  pub async fn handle(self: &Arc<Self>, request: Request) -> Response {
    self.carried(request).await.unwrap_or_else(|answered| *answered)
  }

  // A request's answer: the child's, or, as the error, one the front gives of its own.
  async fn carried(self: &Arc<Self>, request: Request) -> Result<Response, Box<Response>> {
    let caller = self.admitted(request.headers()).await?;
    // A request that comes before the first table stands waits for it, so a restart of the gateway refuses
    // nothing that comes while its first child starts (docs/own-llm.md, 「The gateway」).
    if !self.stands() {
      self.until_standing().await;
    }
    let (mut parts, body) = request.into_parts();
    // The call's number is the front's to name, on any key.
    parts.headers.remove(PAID_CALL_HEADER);
    if caller.permit.is_some() {
      if parts.method != Method::POST || !MODEL_PATHS.contains(&parts.uri.path()) {
        return Err(Box::new(Refused::Route.response()));
      }
      permits::strip(&mut parts);
    }
    let session = parts
      .headers
      .get(SESSION_HEADER)
      .and_then(|named| named.to_str().ok())
      .map(str::to_owned);
    let asker = asker_of(&parts.headers, session.as_deref());
    if !caller.own_key && !call_key_route(&parts.method, parts.uri.path()) {
      return Err(Box::new(gateway_key_only()));
    }
    let listing = parts.method == Method::GET && LIST_PATHS.contains(&parts.uri.path());
    self.answered_of_a_model(&caller, &parts).await?;
    let mut outbound = self.outbound(&caller, &parts, body, session.as_deref(), asker).await?;
    let in_hand = self.take_in_hand()?;
    let port = in_hand.serving.child.port();
    self.addressed(&mut parts, &caller, port);
    // Counted last, so a request refused for anything else uses no call of its permit.
    let call = match &caller.permit {
      Some(permit) => match permits::admit(&self.records, permit.id).await {
        Ok(call) => {
          parts.headers.insert(PAID_CALL_HEADER, HeaderValue::from(call));
          Some(call)
        }
        Err(refused) => return Err(Box::new(refused.response())),
      },
      None => None,
    };

    let (answer, connection) = match self.sent_until_taken(&parts, &mut outbound, &in_hand).await {
      Ok(asked) => asked,
      Err((written, fault)) => {
        drop(in_hand);
        if let Some(call) = call.filter(|_| !written) {
          permits::answered(self.records.db(), call, StatusCode::BAD_GATEWAY).await;
        }
        let said = format!("the gateway could not reach its table: {fault}");
        return Err(Box::new(text(StatusCode::BAD_GATEWAY, said)));
      }
    };

    if let Some(call) = call {
      permits::answered(self.records.db(), call, answer.status()).await;
    }

    let answered = Answered {
      answer,
      connection,
      in_hand,
    };

    self.carried_back(answered, outbound, &caller, listing, session).await
  }

  // The child's answer carried to the caller as it comes, its places and its connection held until then.
  async fn carried_back(
    self: &Arc<Self>,
    Answered {
      answer,
      connection,
      in_hand,
    }: Answered,
    outbound: Outbound,
    caller: &Admitted,
    listing: bool,
    session: Option<String>,
  ) -> Result<Response, Box<Response>> {
    let (mut parts, body) = answer.into_parts();
    for name in UNPASSED.iter().chain(&["content-encoding"]) {
      parts.headers.remove(*name);
    }
    let Outbound {
      model,
      seat,
      pass,
      waited,
      ..
    } = outbound;
    if let Some(pass) = &pass {
      parts.headers.insert(WAITED_HEADER, HeaderValue::from(waited.as_millis() as u64));
      if let Some(beside) = pass.beside() {
        parts.headers.insert(BESIDE_HEADER, HeaderValue::from(beside));
      }
    }
    if listing && caller.payer != Payer::Platform {
      let listed = self.listed(caller.payer, body).await;
      drop((in_hand, connection, seat, pass));
      return match listed {
        Ok(listed) => Ok(Response::from_parts(parts, listed)),
        Err(fault) => Err(Box::new(text(
          StatusCode::BAD_GATEWAY,
          format!("the model list could not be read: {fault}"),
        ))),
      };
    }
    // The request stays in hand, and its connection to the child open, until its answer has been
    // carried whole or its caller has gone, or, streamed, has gone silent for the stall span.
    let serving = Arc::clone(&in_hand.serving);
    let kept = (in_hand, connection, seat, pass);
    if !streamed(&parts.headers) {
      let carried = BodyDataStream::new(body).map(move |chunk| {
        let _ = &kept;
        chunk
      });
      return Ok(Response::from_parts(parts, Body::from_stream(carried)));
    }
    let watched = Watched {
      body: BodyDataStream::new(body),
      kept: Some(Box::new(kept)),
      counter: session
        .filter(|session| !session.is_empty())
        .map(|session| self.streams.counter(session)),
      stall: self.stall,
      model: model.unwrap_or_else(|| "(none named)".to_owned()),
      table: serving.table.clone(),
      port: serving.child.port(),
    };
    Ok(Response::from_parts(parts, Body::from_stream(watched.relay())))
  }

  // Whose the request is, by its key; a key the front does not take and a permit that has ended are refused.
  async fn admitted(&self, headers: &HeaderMap) -> Result<Admitted, Box<Response>> {
    let Some(Caller {
      payer,
      own_key,
      permit,
    }) = self.caller_of(headers).await
    else {
      return Err(Box::new(refused()));
    };
    let permit = match permit {
      Some((_, true)) => return Err(Box::new(Refused::Ended.response())),
      Some((permit, false)) => Some(permit),
      None => None,
    };

    Ok(Admitted {
      payer,
      own_key,
      permit,
    })
  }

  // The description of one model is the front's to answer where its caller does not reach the model or it
  // names an agent.
  async fn answered_of_a_model(
    &self,
    caller: &Admitted,
    parts: &axum::http::request::Parts,
  ) -> Result<(), Box<Response>> {
    let described = (parts.method == Method::GET)
      .then(|| ONE_MODEL_PATHS.iter().find_map(|path| parts.uri.path().strip_prefix(path)))
      .flatten()
      .map(|named| percent_decode_str(named).decode_utf8_lossy().into_owned());
    if caller.payer != Payer::Platform
      && let Some(model) = described.as_ref()
      && !self.reaches(caller.payer, model).await
    {
      return Err(Box::new(not_yours()));
    }
    if let Some(name) = described.as_ref().and_then(|model| model.strip_prefix(AGENT_PREFIX)) {
      return Err(Box::new(self.describe_agent(name, &parts.headers).await));
    }

    Ok(())
  }

  // The request's body as it goes on. A model request's is read whole for the model it names, which a card is
  // asked by and a cut stream is told by.
  async fn outbound(
    &self,
    caller: &Admitted,
    parts: &axum::http::request::Parts,
    body: Body,
    session: Option<&str>,
    asker: Asker,
  ) -> Result<Outbound, Box<Response>> {
    let carding = parts.method == Method::POST && MODEL_PATHS.contains(&parts.uri.path());
    let naming = carding || parts.method == Method::POST && parts.uri.path() == COUNT_PATH;
    let mut outbound = Outbound {
      body: None,
      model: None,
      seat: None,
      pass: None,
      resend: None,
      waited: Duration::ZERO,
      asker,
    };
    if !naming {
      outbound.body = Some(body);
      return Ok(outbound);
    }
    let bytes = match axum::body::to_bytes(body, usize::MAX).await {
      Ok(bytes) => bytes,
      Err(fault) => {
        let said = format!("the request's body could not be read: {fault}");
        return Err(Box::new(text(StatusCode::BAD_REQUEST, said)));
      }
    };
    let model = serde_json::from_slice::<Named>(&bytes).ok().and_then(|named| named.model);
    if carding && parts.uri.path() == "/v1/messages" {
      self.tell_changed_opening(session, model.as_deref(), &bytes);
    }
    self.answered_by_name(caller, parts, model.as_deref(), &bytes).await?;
    if carding && let Some(named) = model.as_deref() {
      (outbound.pass, outbound.waited) = self.wait_turn(named, asker, session).await;
    }
    let door = self.door.get().filter(|_| carding && self.stands());
    let (bytes, seat) = match (door, model.as_deref()) {
      (Some(door), Some(named)) => match self.carded(door, bytes, named, &terms_of(&parts.headers)).await {
        Ok(carded) => carded,
        Err((status, said)) => return Err(Box::new(text(status, said))),
      },
      _ => (bytes, None),
    };
    // A request holding a place is written out once the child it goes to is known, named for the node its
    // seat is at where that child serves the node's entry.
    outbound.resend = outbound.pass.is_some().then(|| bytes.clone());
    outbound.body = outbound.resend.is_none().then(|| Body::from(bytes));
    outbound.model = model;
    outbound.seat = seat;

    Ok(outbound)
  }

  // A session whose opening changed is computed again whole by an engine that reuses its prefix; the log says
  // what changed, so it can be found (docs/own-llm.md, 「A session's opening」).
  fn tell_changed_opening(&self, session: Option<&str>, model: Option<&str>, bytes: &Bytes) {
    if let Some(session) = session.filter(|session| !session.is_empty())
      && let Some(change) = self.shapes.changed(session, bytes)
    {
      eprintln!("llm-gateway: session {session} on {}: {change}", model.unwrap_or("an unnamed model"));
    }
  }

  // The answers given for the model a request names before it stands in any line: its refusal, and a question
  // for an agent, which is agency's to answer on the agent's own road.
  async fn answered_by_name(
    &self,
    caller: &Admitted,
    parts: &axum::http::request::Parts,
    model: Option<&str>,
    bytes: &Bytes,
  ) -> Result<(), Box<Response>> {
    let withheld = match model {
      Some(named) => self.withheld(caller.payer, named).await,
      None if caller.payer != Payer::Platform => Some(model_unread()),
      None => None,
    };
    if let Some(refusal) = withheld {
      return Err(Box::new(refusal));
    }
    if let Some(refused) = caller.permit.as_ref().and_then(|permit| permit.refuses(model, bytes)) {
      return Err(Box::new(refused.response()));
    }
    if CHAT_PATHS.contains(&parts.uri.path()) && model.is_some_and(|named| named.starts_with(AGENT_PREFIX))
    {
      return Err(Box::new(self.ask_agency(bytes.clone(), &parts.headers).await));
    }

    Ok(())
  }

  // A model request waits its turn in its registration's line and for a seat at one of its addresses, and
  // holds both places until its answer ends.
  async fn wait_turn(&self, named: &str, asker: Asker, session: Option<&str>) -> (Option<Pass>, Duration) {
    let standing = Instant::now();
    let entered = self.lines.enter_as(named, asker);

    tokio::pin!(entered);

    // A request that does not get its place at once is marked waiting under its session while it waits, so
    // the send behind it can say it waits on the server's concurrency.
    let pass = match futures_util::FutureExt::now_or_never(&mut entered) {
      Some(pass) => pass,
      None => {
        let since = std::time::SystemTime::now()
          .duration_since(std::time::UNIX_EPOCH)
          .map_or(0, |since| since.as_millis() as i64);
        let _mark = session
          .filter(|session| !session.is_empty())
          .map(|session| self.seat_waits.mark(session, named, since));

        entered.await
      }
    };

    (pass, standing.elapsed())
  }

  // Counted in hand under the lock the child is taken under, so a take that retires that child in between
  // never finds it idle and stops it under the request.
  fn take_in_hand(self: &Arc<Self>) -> Result<InHand, Box<Response>> {
    let serving = {
      let held = self.held.lock().unwrap();
      let Some(serving) = held.current.clone() else {
        let said = "the gateway has no table to serve yet".to_owned();
        return Err(Box::new(text(StatusCode::SERVICE_UNAVAILABLE, said)));
      };
      serving.in_hand.fetch_add(1, Ordering::SeqCst);
      serving
    };

    Ok(InHand {
      front: Arc::clone(self),
      serving,
    })
  }

  // The request's head as the child is sent it.
  fn addressed(&self, parts: &mut axum::http::request::Parts, caller: &Admitted, port: u16) {
    for name in UNPASSED.iter().chain(&[WATCH_HEADER, OWN_ENGINE_HEADER]) {
      parts.headers.remove(*name);
    }
    // The payer is the front's to name, in place of any the caller sent, and a request on any other key goes on
    // under the gateway's own key, which LiteLLM's own check holds.
    parts.headers.insert(
      PAYER_HEADER,
      HeaderValue::from_str(&caller.payer.named()).expect("a payer is a plain word"),
    );
    if !caller.own_key {
      parts.headers.insert(
        header::AUTHORIZATION,
        HeaderValue::from_str(&format!("Bearer {}", self.key))
          .expect("the gateway's key is a header's value"),
      );
    }
    // The answer goes back byte for byte, so it is asked for as it is written.
    parts.headers.insert(header::ACCEPT_ENCODING, HeaderValue::from_static("identity"));
    parts
      .headers
      .insert(header::HOST, HeaderValue::from_str(&format!("127.0.0.1:{port}")).expect("an address"));
    let target = parts.uri.path_and_query().map_or("/", |at| at.as_str()).to_owned();
    parts.uri = target.parse().expect("a path and query read off a request");
  }

  // The request sent to the child, and sent again while its engine answers busy. A fault says whether the
  // request had been written: one that was may have reached the provider.
  //
  // A request on a registration its engine answers busy is not handed back: it gives its places back, waits
  // for a request in hand to end or for the engine's own word on when to ask again, stands at the end of its
  // line again, under the name it came with, so it may be given another node's seat, and is sent once more,
  // named for that node, for as long as its caller waits.
  async fn sent_until_taken(
    &self,
    head: &axum::http::request::Parts,
    outbound: &mut Outbound,
    in_hand: &InHand,
  ) -> Result<(hyper::Response<hyper::body::Incoming>, Owned), (bool, String)> {
    let port = in_hand.serving.child.port();

    loop {
      let sent = match outbound.body.take() {
        Some(body) => body,
        None => Body::from(
          outbound
            .resend
            .as_ref()
            .map(|bytes| Self::sent_body(bytes, outbound.pass.as_ref(), &in_hand.serving.names))
            .unwrap_or_default(),
        ),
      };
      let (answer, connection) = send_once(port, hyper::Request::from_parts(head_of(head), sent)).await?;

      if answer.status() != StatusCode::TOO_MANY_REQUESTS
        || outbound.pass.is_none()
        || outbound.resend.is_none()
      {
        return Ok((answer, connection));
      }

      let wait = busy_wait(answer.headers());

      drop((answer, connection, outbound.pass.take()));
      let standing = Instant::now();
      self.lines.after_busy(wait).await;
      outbound.pass = match outbound.model.as_deref() {
        Some(named) => self.lines.enter_as(named, outbound.asker).await,
        None => None,
      };
      outbound.waited += standing.elapsed();
    }
  }

  /// Every child stopped, the one serving and the ones draining.
  pub async fn close(&self) {
    let all: Vec<Arc<Serving>> = {
      let mut held = self.held.lock().unwrap();
      let mut all: Vec<Arc<Serving>> = std::mem::take(&mut held.retired);
      all.extend(held.current.take());
      all
    };
    futures_util::future::join_all(all.iter().map(|serving| serving.child.stop())).await;
    self.report();
  }

  async fn stop_if_idle(&self, serving: &Arc<Serving>) {
    {
      let mut held = self.held.lock().unwrap();
      if !serving.retired.load(Ordering::SeqCst) || serving.in_hand.load(Ordering::SeqCst) > 0 {
        return;
      }
      let Some(at) = held.retired.iter().position(|one| Arc::ptr_eq(one, serving)) else {
        return;
      };
      held.retired.remove(at);
    }
    serving.child.stop().await;
    self.report();
  }
}

impl Front {
  // Whom a model name answers where it is a person's own: the name's own entry, else, for `<name>@<node>`
  // not served yet, its registration's.
  fn owner_of(&self, model: &str) -> Option<Owner> {
    let owners = self.owners.lock().unwrap();
    owners.get(model).or_else(|| owners.get(model.rsplit_once('@')?.0)).copied()
  }

  // Whether a request its payer sends reaches the model name: one no one owns under the gateway's own key alone,
  // and one filed under a unit under the key of an account holding an open reservation naming that unit alone
  // (docs/own-llm.md, 「The gateway's members」).
  async fn reaches(&self, payer: Payer, model: &str) -> bool {
    match self.owner_of(model) {
      None => payer == Payer::Platform,
      Some(Owner::Organisation(unit)) => {
        matches!(payer, Payer::Account(account) if self.supply.supplied_by_unit(account, unit).await)
      }
      Some(owner) => owner.admits(payer),
    }
  }

  // A listing or description of models as the child answered it, read whole, without the models the payer
  // does not reach; an answer that holds no list goes back as it came.
  async fn listed(&self, payer: Payer, body: hyper::body::Incoming) -> Result<Body, hyper::Error> {
    let bytes = body.collect().await?.to_bytes();
    let Ok(mut listed) = serde_json::from_slice::<Value>(&bytes) else {
      return Ok(Body::from(bytes));
    };
    let Some(models) = listed.get_mut("data").and_then(Value::as_array_mut) else {
      return Ok(Body::from(bytes));
    };
    let mut reached: HashMap<String, bool> = HashMap::new();

    for model in models.iter() {
      if let Some(name) = LISTED_NAMES.iter().find_map(|field| model.get(*field).and_then(Value::as_str))
        && !reached.contains_key(name)
      {
        let reaches = self.reaches(payer, name).await;

        reached.insert(name.to_owned(), reaches);
      }
    }

    models.retain(|model| {
      LISTED_NAMES
        .iter()
        .find_map(|field| model.get(*field).and_then(Value::as_str))
        .is_none_or(|name| reached.get(name).is_none_or(|reached| *reached))
    });
    Ok(Body::from(serde_json::to_vec(&listed).expect("a list read is written")))
  }
}

// The headers of a question's marks, sent on to agency with it.
fn marks(asked: &HeaderMap) -> Vec<(&'static str, HeaderValue)> {
  [BACKGROUND_HEADER, WATCH_HEADER, OWN_ENGINE_HEADER]
    .into_iter()
    .filter_map(|name| Some((name, asked.get(name)?.clone())))
    .collect()
}

fn marked(
  request: reqwest::RequestBuilder,
  marks: Vec<(&'static str, HeaderValue)>,
) -> reqwest::RequestBuilder {
  marks.into_iter().fold(request, |request, (name, value)| request.header(name, value))
}

fn unanswered(why: &str) -> Response {
  openai_error(StatusCode::BAD_GATEWAY, why, "api_error", "no-answer")
}

// Agency's answer as the caller reads it. Agency refusing the gateway's own credential is no refusal of the
// caller's.
async fn relayed(answered: reqwest::Response) -> Response {
  let status = answered.status();
  let carried: Vec<_> = [header::CONTENT_TYPE.as_str(), WAITED_HEADER, BESIDE_HEADER]
    .into_iter()
    .filter_map(|name| Some((name, answered.headers().get(name)?.clone())))
    .collect();
  let streams = streamed(answered.headers());
  let with = |mut response: Response| {
    for (name, value) in carried {
      response.headers_mut().insert(name, value);
    }
    response
  };

  if status.is_success() && streams {
    return with((status, Body::from_stream(answered.bytes_stream())).into_response());
  }
  let body = match answered.bytes().await {
    Ok(body) => body,
    Err(why) => return unanswered(&format!("agency's answer could not be read: {why}")),
  };
  let said: Value = serde_json::from_slice(&body).unwrap_or_default();

  if status.is_success() || said["error"].is_object() {
    return with((status, body).into_response());
  }
  if status == StatusCode::UNAUTHORIZED || status == StatusCode::FORBIDDEN {
    return unanswered("agency refused the gateway's own call");
  }

  openai_error(
    status,
    said["error"].as_str().unwrap_or("agency gave no answer"),
    "api_error",
    said["code"].as_str().unwrap_or("no-answer"),
  )
}

// A streamed answer carried back while its bytes are watched: from its headers on, a wait of the stall
// span with no byte ends it with an error the caller reads as a broken connection, and lets go of what the
// request held, its connection to the child first.
struct Watched {
  body: BodyDataStream<hyper::body::Incoming>,
  kept: Option<Box<dyn Send>>,
  /// Where its bytes are handed to be counted for its session's open block, where its request named one.
  counter: Option<tokio::sync::mpsc::UnboundedSender<Bytes>>,
  stall: Duration,
  model: String,
  table: String,
  port: u16,
}

impl Watched {
  fn relay(self) -> impl futures_util::Stream<Item = Result<Bytes, BoxError>> + Send {
    futures_util::stream::unfold((self, Instant::now()), |(mut watched, last)| async move {
      watched.kept.as_ref()?;
      match tokio::time::timeout(watched.stall, watched.body.next()).await {
        Ok(Some(chunk)) => {
          if let (Ok(bytes), Some(counter)) = (&chunk, &watched.counter) {
            let _ = counter.send(bytes.clone());
          }

          Some((chunk.map_err(BoxError::from), (watched, Instant::now())))
        }
        Ok(None) => None,
        Err(_) => {
          let silent = last.elapsed();
          watched.kept = None;
          watched.counter = None;
          eprintln!(
            "llm-gateway: model {} from table {} (port {}) sent no byte for {:.1}s; its stream was cut",
            watched.model,
            watched.table,
            watched.port,
            silent.as_secs_f64()
          );
          let cut = std::io::Error::new(
            std::io::ErrorKind::TimedOut,
            format!("the answer sent no byte for {:.1}s", silent.as_secs_f64()),
          );
          Some((Err(BoxError::from(cut)), (watched, last)))
        }
      }
    })
  }
}

/// The block a program session's streamed answer is writing, behind the key; 404 where none is open.
async fn open_block(
  State(front): State<Arc<Front>>,
  axum::extract::Path(session): axum::extract::Path<String>,
  headers: HeaderMap,
) -> Response {
  if !carries_key(&headers, &front.key) {
    return refused();
  }

  match front.streams.open(&session) {
    Some(block) => axum::Json(block).into_response(),
    None => StatusCode::NOT_FOUND.into_response(),
  }
}

/// What a program session's request waits on in its registration's line, behind the key; 404 where none waits.
async fn waiting(
  State(front): State<Arc<Front>>,
  axum::extract::Path(session): axum::extract::Path<String>,
  headers: HeaderMap,
) -> Response {
  if !carries_key(&headers, &front.key) {
    return refused();
  }

  match front.seat_waits.waiting(&session) {
    Some(waiting) => axum::Json(waiting).into_response(),
    None => StatusCode::NOT_FOUND.into_response(),
  }
}

/// One request's cost, as the child's costs hook hands it, written down; only the gateway's own key is taken,
/// so no caller writes a record.
async fn cost(State(front): State<Arc<Front>>, headers: HeaderMap, body: Bytes) -> Response {
  if !carries_key(&headers, &front.key) {
    return refused();
  }
  let cost: Cost = match serde_json::from_slice(&body) {
    Ok(cost) => cost,
    Err(fault) => return text(StatusCode::BAD_REQUEST, format!("the cost does not read: {fault}")),
  };

  front.records.write(&cost).await;
  StatusCode::NO_CONTENT.into_response()
}

/// Every path and method comes through the front, and through its check of the key; the gateway's own
/// routes, the reading of an open block and the costs the child hands back, stand under `/gateway/`, which no
/// route of the child's takes, and take the gateway's own key alone.
pub fn router(front: Arc<Front>) -> Router {
  Router::new()
    .route("/gateway/streams/{session}", axum::routing::get(open_block))
    .route("/gateway/waits/{session}", axum::routing::get(waiting))
    .route("/gateway/costs", axum::routing::post(cost))
    .fallback(
      |State(front): State<Arc<Front>>, request: Request| async move { front.handle(request).await },
    )
    .with_state(front)
}
