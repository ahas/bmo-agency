//! The ordered take (docs/agent-control.md, 「A free seat asks for the top item of its place」): a free seat of a
//! place asks its supervisor for the top item of that place it could take, in the queue's own order, in one notice
//! that stands while the ask is open and is taken back when the item moves; no seat asks while the machine holds
//! launches, and an answer `start` already given for the machine's room or a checkout still at work is kept and
//! carried out by itself once the block has passed; the answer `start` reads the item itself and takes its lease,
//! its checkout and its run, and a launch that never started leaves neither a lease nor a hold behind; the answer
//! `wait` leaves the item where it stands in the order, with its reason and what it waits for, and it is asked
//! about again once that has come.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

use agency_server::queue::orderer::JobService;
use agency_server::queue::take::{self, Ask, GLOBAL_PLACE, START, WAIT};
use agency_server::role_agents::RoleAgent;
use agency_server::watches::machine::{LaunchHeld, tell_launch_held};
use agency_server::watches::queue_idle::{Open, Standing, WAITING_WHY_LABEL};
use agency_server::{now_ms, outbox};
use axum::extract::{Request, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use sea_orm::DatabaseConnection;
use serde_json::{Value, json};

use crate::support::rows::{repository, supports};
use crate::support::scratch::Scratch;

// ── a seat, an item and a standing, as one look at the queue holds them ─────────────────────────────────────

// One agent of the coder role on a road of Claude Code's, switched on, of `place`, not resting.
fn seat(name: &str, place: Option<&str>) -> RoleAgent {
  RoleAgent {
    account: None,
    name: name.to_owned(),
    label: None,
    role: "coder".to_owned(),
    owner_account: None,
    owner_unit: None,
    home_node: None,
    provider: Some("claude-code".to_owned()),
    model: Some("claude-opus-5".to_owned()),
    effort: None,
    thinking: None,
    answer_tokens: None,
    advisor: None,
    enabled: true,
    keeps_cache: false,
    place: place.map(str::to_owned),
    rest: false,
    declared: false,
    editable: true,
    declared_from: None,
    sessions: Default::default(),
    fold_ratio: None,
    prompt: None,
    bundles: None,
    skills: None,
    added_at: 0,
    follows_asker: None,
    fallbacks: Vec::new(),
  }
}

fn item(id: i64, queue: &str) -> Open {
  Open {
    id,
    title: format!("item {id}"),
    assignee: Some("w1".to_owned()),
    role: Some("coder".to_owned()),
    queue: queue.to_owned(),
    ..Open::default()
  }
}

fn standing(open: Vec<Open>, agents: Vec<RoleAgent>) -> Standing {
  Standing {
    open,
    agents,
    free: ["w1"].map(str::to_owned).to_vec(),
    known: ["w1"].map(str::to_owned).to_vec(),
    roles: vec!["coder".to_owned()],
    host: Some("w1".to_owned()),
    ..Standing::default()
  }
}

fn ask_of(number: i64, agent: &str, state: &str) -> Ask {
  Ask {
    id: number,
    item: number,
    agent: agent.to_owned(),
    place: GLOBAL_PLACE.to_owned(),
    question: number * 10,
    state: state.to_owned(),
    why: (state == "refused").then(|| "the machine's room holds the launch".to_owned()),
    ..Ask::default()
  }
}

// The top item of the seat's own place, in the queue's order, over what nothing holds.
#[test]
fn a_free_seat_asks_for_the_top_item_of_its_place_in_the_queue_s_order() {
  let coder = seat("coder-a", Some(GLOBAL_PLACE));
  let mut highest = item(21, GLOBAL_PLACE);
  highest.priority = 9;
  let mut second = item(23, GLOBAL_PLACE);
  second.priority = 5;
  second.position = 1;
  let mut other_role = item(24, GLOBAL_PLACE);
  other_role.role = Some("reviewer".to_owned());
  let mut in_project = item(25, "project-3");
  in_project.priority = 99;

  let read = standing(
    vec![highest, item(22, GLOBAL_PLACE), second, other_role, in_project],
    vec![coder.clone()],
  );
  let none: BTreeMap<i64, Ask> = BTreeMap::new();

  assert_eq!(
    take::top_item(&read, &coder, &read.open, &none).map(|found| found.id),
    Some(21),
    "the highest priority first, then the earliest place, then the lowest number, over what nothing holds"
  );

  // The item at the top stands asked about by another seat already: one answer spares the same question every
  // seat, so the seat goes down the order instead.
  let mut asked = BTreeMap::new();
  asked.insert(21, ask_of(21, "coder-b", "open"));
  assert_eq!(
    take::top_item(&read, &coder, &read.open, &asked).map(|found| found.id),
    Some(23),
    "past the item another seat is asking about, and past the one of another role it could never take"
  );

  // A project's seat sees only its project's items, however high a global one stands; a seat of no place sees
  // none of either, and takes only the runs that name it.
  let project = seat("coder-p", Some("project-3"));
  assert_eq!(
    take::top_item(&read, &project, &read.open, &none).map(|found| (found.id, found.queue.clone())),
    Some((25, "project-3".to_owned()))
  );
  assert_eq!(take::top_item(&read, &seat("coder-h", None), &read.open, &none), None);

  // An item whose `wait` answer has not come is held from every seat, and what it waits for is said with it.
  let mut waiting = item(27, GLOBAL_PLACE);
  waiting.priority = 99;
  waiting.waiting_why = Some("its repository is mid-release".to_owned());
  waiting.waiting_for = vec![take::Wait::ItemEnd(9)];
  let waited = standing(vec![waiting.clone()], vec![coder.clone()]);

  assert_eq!(take::top_item(&waited, &coder, &waited.open, &none).map(|found| found.id), None);
  let (code, said) = take::held_by(&waited, &waiting, None).expect("the wait holds it");
  assert_eq!(code, take::CODE_WAIT);
  assert!(
    said.contains("its repository is mid-release") && said.contains("item #9 to end"),
    "{said}"
  );
}

// Only a seat that is switched on, free here, of a place, not resting, and whose engine has room asks for work of
// its own (docs/role-agents.md, 「A seat at rest」, 「The place a seat belongs to」).
#[test]
fn a_resting_seat_a_seat_of_no_place_and_a_seat_whose_engine_is_full_ask_nothing() {
  let here = seat("coder-a", Some(GLOBAL_PLACE));
  let read = standing(vec![], vec![]);
  assert!(take::may_ask(&read, &here), "a free seat of a place asks");
  assert!(
    take::may_ask(&read, &seat("coder-p", Some("project-3"))),
    "as does a project's own seat"
  );

  let mut resting = here.clone();
  resting.rest = true;
  assert!(
    !take::may_ask(&read, &resting),
    "a seat at rest asks for nothing, and is still handed a run named for it"
  );

  let mut off = here.clone();
  off.enabled = false;
  assert!(!take::may_ask(&read, &off), "a switched-off seat asks for nothing");

  assert!(
    !take::may_ask(&read, &seat("coder-h", None)),
    "a seat of no place takes only the runs that name it"
  );

  let mut full = standing(vec![], vec![]);
  full.limited = [here.name.clone()].into_iter().collect();
  assert!(
    !take::may_ask(&full, &here),
    "a seat whose engine serves all of its runs at once asks for nothing"
  );

  let mut carrying = standing(vec![], vec![]);
  carrying.carrying = [here.name.clone()].into_iter().collect();
  assert!(!take::may_ask(&carrying, &here), "a seat carrying a run is not free to ask");

  // The same room a launch is refused by stops the asking, so a supervisor is not asked to spend an answer the
  // machine cannot take (docs/agent-control.md, 「A launch waits for room」).
  let mut roomless = standing(vec![], vec![]);
  roomless.machine_held = vec!["jobs 8 >= 8".to_owned()];
  assert!(
    !take::may_ask(&roomless, &here),
    "a seat asks for nothing while the machine holds launches, with its figure said on the item"
  );
}

// What an item held by a kept answer says: the machine's own figure while its room is short, the checkout that
// has not freed yet once it has, and never a sentence that asks the supervisor again.
#[test]
fn a_kept_answer_says_which_block_holds_it() {
  let held_start = ask_of(31, "coder-a", take::PENDING);
  let mut item = item(31, GLOBAL_PLACE);
  let mut read = standing(vec![item.clone()], vec![]);

  read.machine_held = vec!["available memory 1.5GB < 4GB".to_owned()];
  let (code, said) = take::held_by(&read, &item, Some(&held_start)).expect("the kept answer holds it");
  assert_eq!(code, take::CODE_ROOM);
  assert!(said.contains("available memory 1.5GB < 4GB") && !said.contains("asked"), "{said}");

  read.machine_held = vec![];
  read.free = vec![];
  let (code, said) = take::held_by(&read, &item, Some(&held_start)).expect("still held");
  assert_eq!(code, take::CODE_CHECKOUT, "{said}");
  assert!(said.contains("w1"), "the repository it waits for a checkout of: {said}");

  read.free = ["w1".to_owned()].to_vec();
  let (code, _) = take::held_by(&read, &item, Some(&held_start)).expect("still held");
  assert_eq!(code, take::CODE_KEPT);

  item.waiting_why = None;
  assert!(take::held_by(&read, &item, None).is_none(), "an item nothing holds is asked about");
}

// What a `wait` answer names is kept as parts and read back as the same things: an item's end, an item going live,
// a seat freeing and a moment.
#[test]
fn a_wait_keeps_every_thing_it_names_and_reads_it_back() {
  let named = vec![
    take::Wait::ItemEnd(9),
    take::Wait::ItemDeploy(10),
    take::Wait::Seat("coder-a".to_owned()),
    take::Wait::At(1_700_000_000_000),
  ];
  let kept = take::kept(&named).expect("something is named");

  assert_eq!(kept, "#9,#10:deploy,@coder-a,1700000000000");
  assert_eq!(take::waits_of(&kept), named, "kept and read back are the same waits");
  assert_eq!(take::kept(&take::waits_of(" #9 , #10:deploy ,")), Some("#9,#10:deploy".to_owned()));
  assert_eq!(
    take::waits_of(" #0, @, #7:never, x, 1700000000000:x "),
    Vec::new(),
    "a part that names no thing is no wait"
  );
  assert_eq!(take::waits_of("a reason written by hand, naming nothing"), Vec::new());
  assert_eq!(take::kept(&[]), None, "a wait naming nothing is kept as no label at all");
  assert!(
    take::waits_said(&named[..2]).contains("item #9 to end")
      && take::waits_said(&named[..2]).contains("#10 to go live"),
    "{}",
    take::waits_said(&named[..2])
  );
}

// An open ask holds its item for every seat; an answer that could not be carried out holds it too, with the
// sentence that says why, so a launch that keeps failing does not put a fresh question every look.
#[test]
fn one_open_ask_holds_its_item_and_a_refused_answer_holds_it_with_its_sentence() {
  let waiting = item(30, GLOBAL_PLACE);
  let read = standing(vec![waiting.clone()], vec![]);

  let (code, said) =
    take::held_by(&read, &waiting, Some(&ask_of(30, "coder-a", "open"))).expect("the ask holds it");
  assert_eq!(code, take::CODE_ANSWER);
  assert!(said.contains("coder-a") && said.contains("supervisor's answer"), "{said}");

  let (code, said) =
    take::held_by(&read, &waiting, Some(&ask_of(30, "coder-a", "refused"))).expect("the answer holds it");
  assert_eq!(code, take::CODE_LAUNCH);
  assert!(said.contains("could not be taken") && said.contains("machine's room"), "{said}");

  assert_eq!(take::held_by(&read, &waiting, Some(&ask_of(30, "coder-a", "launched"))), None);
  assert_eq!(take::held_by(&read, &waiting, None), None, "an item nothing holds is asked about");
}

// ── the stand-in: the job service and the receiver in one ───────────────────────────────────────────────────

#[derive(Clone, Default)]
struct Peers {
  calls: Arc<Mutex<Vec<(String, Value)>>>,
  items: Arc<Mutex<BTreeMap<i64, Value>>>,
  notes: Arc<Mutex<BTreeMap<i64, Vec<Value>>>>,
  orders: Arc<Mutex<BTreeMap<i64, Value>>>,
  questions: Arc<Mutex<i64>>,
}

impl Peers {
  fn set(&self, number: i64, item: Value) {
    self.items.lock().unwrap().insert(number, item);
  }

  fn put(&self, id: i64, notes: &[Value], order: Value) {
    self.notes.lock().unwrap().insert(id, notes.to_vec());
    self.orders.lock().unwrap().insert(id, order);
  }

  fn saw(&self, called: &str) -> bool {
    !self.bodies(called).is_empty()
  }

  /// Every call whose `METHOD /path` begins as `called` says.
  fn bodies(&self, called: &str) -> Vec<Value> {
    self
      .calls
      .lock()
      .unwrap()
      .iter()
      .filter(|(line, _)| line.starts_with(called))
      .map(|(_, body)| body.clone())
      .collect()
  }

  fn last(&self, called: &str) -> Option<Value> {
    self.bodies(called).pop()
  }

  /// The instructions handed to the receiver whose kind begins as `key` says.
  fn told(&self, key: &str) -> Vec<Value> {
    self
      .calls
      .lock()
      .unwrap()
      .iter()
      .filter(|(line, body)| {
        line == "POST /instructions" && body["kind"].as_str().is_some_and(|kind| kind.starts_with(key))
      })
      .map(|(_, body)| body.clone())
      .collect()
  }

  /// The calls whose summary says `said`.
  fn summaries(&self, said: &str) -> usize {
    self
      .calls
      .lock()
      .unwrap()
      .iter()
      .filter(|(line, body)| {
        line == "POST /instructions" && body["summary"].as_str().is_some_and(|line| line.contains(said))
      })
      .count()
  }
}

// The number a path names under its prefix: `/items/12`, `/items/12/notes`, `/leases/77`.
fn numbered(path: &str, prefix: &str) -> Option<i64> {
  path.strip_prefix(prefix)?.split('/').next()?.parse().ok()
}

async fn served(State(peers): State<Peers>, request: Request) -> Response {
  let method = request.method().clone();
  let path = request.uri().path().to_owned();
  let read = axum::body::to_bytes(request.into_body(), 4_194_304).await.unwrap_or_default();
  let body: Value = serde_json::from_slice(&read).unwrap_or(Value::Null);

  peers
    .calls
    .lock()
    .unwrap()
    .push((format!("{method} {path}"), if body.is_null() { json!({}) } else { body.clone() }));

  match (method, path.as_str()) {
    (axum::http::Method::POST, "/questions") => {
      let mut next = peers.questions.lock().unwrap();
      *next += 1;

      (StatusCode::CREATED, axum::Json(json!({ "id": *next }))).into_response()
    }
    (axum::http::Method::POST, "/leases") => {
      (StatusCode::CREATED, axum::Json(json!({ "id": 77 }))).into_response()
    }
    (axum::http::Method::POST, "/instructions") => axum::Json(json!({ "id": 1 })).into_response(),
    (axum::http::Method::GET, _) if path.ends_with("/notes") => {
      let held = numbered(&path, "/items/")
        .and_then(|id| peers.notes.lock().unwrap().get(&id).cloned())
        .unwrap_or_default();

      axum::Json(json!({ "items": held })).into_response()
    }
    (axum::http::Method::GET, _) if path.ends_with("/work-order") => {
      let held = path
        .strip_prefix("/items/")
        .and_then(|rest| rest.strip_suffix("/work-order"))
        .and_then(|id| id.parse::<i64>().ok())
        .and_then(|id| peers.orders.lock().unwrap().get(&id).cloned());

      match held {
        Some(order) => axum::Json(order).into_response(),
        None => (StatusCode::NOT_FOUND, axum::Json(json!({ "code": "not-found" }))).into_response(),
      }
    }
    (axum::http::Method::GET, _) if path.starts_with("/items/") => {
      let held = numbered(&path, "/items/").and_then(|id| peers.items.lock().unwrap().get(&id).cloned());

      match held {
        Some(item) => axum::Json(item).into_response(),
        None => (StatusCode::NOT_FOUND, axum::Json(json!({ "code": "not-found" }))).into_response(),
      }
    }
    (axum::http::Method::PATCH, _) if path.starts_with("/items/") => {
      if let Some(id) = numbered(&path, "/items/") {
        let mut held = peers.items.lock().unwrap();
        let one = held.entry(id).or_insert_with(|| json!({ "id": id }));

        if let Some(given) = body["labels"].as_object() {
          let kept = one.as_object_mut().and_then(|one| {
            let labels = one.entry("labels").or_insert_with(|| json!({}));

            labels.as_object_mut()
          });

          if let Some(kept) = kept {
            for (key, value) in given {
              match value.is_null() {
                true => {
                  kept.remove(key);
                }
                false => {
                  kept.insert(key.clone(), value.clone());
                }
              }
            }
          }
        }
      }

      axum::Json(json!({ "id": 0 })).into_response()
    }
    (axum::http::Method::DELETE, _) if path.starts_with("/leases/") => {
      axum::Json(json!({})).into_response()
    }
    _ => axum::Json(json!({ "id": 1 })).into_response(),
  }
}

async fn stand(peers: &Peers) -> BTreeMap<String, String> {
  let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
  let address = format!("http://{}", listener.local_addr().unwrap());
  let app = axum::Router::new().fallback(served).with_state(peers.clone());

  tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });

  [
    ("BMO_JOB_URL".to_owned(), address.clone()),
    ("BMO_JOB_TOKEN".to_owned(), "job-token".to_owned()),
    ("BMO_RECEIVER_URL".to_owned(), address),
    ("BMO_RECEIVER_TOKEN".to_owned(), "receiver-token".to_owned()),
  ]
  .into()
}

// One ask standing open for `number` on `agent`, as the take would have written it.
async fn stand_an_ask(scratch: &Scratch, number: i64, agent: &str, question: i64) -> Ask {
  scratch
    .run(
      r#"INSERT INTO "queue_asks" ("item_id", "agent", "place", "question_id", "state", "asked_at", "told_at")
         VALUES ($1, $2, 'todo', $3, 'open', 0, 0)"#,
      vec![number.into(), agent.into(), question.into()],
    )
    .await;

  take::by_question(scratch.db(), question).await.expect("read").expect("the ask")
}

// A seat of the global place on a road, or with none where `road` is false.
async fn seat_row(scratch: &Scratch, name: &str, road: bool) {
  scratch
    .run(
      r#"INSERT INTO "role_agents" ("name", "role", "provider", "model", "enabled", "place", "rest")
         VALUES ($1, 'coder', $2, $3, 1, 'todo', 0)"#,
      vec![
        name.into(),
        road.then_some("claude-code").into(),
        road.then_some("claude-opus-5").into(),
      ],
    )
    .await;
}

async fn counted(db: &DatabaseConnection, statement: &str) -> i64 {
  store::one(db, statement, vec![])
    .await
    .expect("read")
    .and_then(|row| row.try_get::<i64>("", "count").ok())
    .unwrap_or_default()
}

// ── the ask put, told once, and taken back ──────────────────────────────────────────────────────────────────

#[tokio::test]
async fn an_ask_is_put_for_the_top_item_in_one_notice_and_taken_back_when_the_item_moves() {
  let peers = Peers::default();
  let vars = stand(&peers).await;
  let scratch = Scratch::new().await;
  let db = scratch.db();

  seat_row(&scratch, "coder-a", true).await;
  seat_row(&scratch, "coder-b", true).await;
  peers.set(
    40,
    json!({ "id": 40, "state": "open", "queueName": GLOBAL_PLACE, "assigneeName": "w1", "roomId": 5 }),
  );

  let room = Open {
    room: Some(5),
    ..item(40, GLOBAL_PLACE)
  };
  let one = standing(vec![room], vec![seat("coder-a", Some(GLOBAL_PLACE))]);

  let house = tempfile::TempDir::new().unwrap();
  let own = crate::support::grounds::front_on(db, house.path());
  take::pass(db, &vars, &own, &one, now_ms()).await.expect("the take looked");

  let asked = peers.bodies("POST /questions");
  assert_eq!(asked.len(), 1, "one question for the top item");
  assert_eq!(
    (
      asked[0]["askerName"].as_str(),
      asked[0]["itemId"].as_i64(),
      asked[0]["addressee"].as_str(),
      asked[0]["supervisorOnly"].as_bool(),
      asked[0]["choices"].as_array().map(Vec::len),
      asked[0].get("recommendation").is_none(),
    ),
    (Some("coder-a"), Some(40), Some("supervisor"), Some(true), Some(2), true),
    "the seat's own ask, answered by the supervisor alone, offering the two answers and recommending neither"
  );
  assert!(
    asked[0]["text"].as_str().unwrap_or_default().contains("item #40"),
    "the ask says which item"
  );

  // One notice stands for the open ask; another look inside its span adds none.
  assert_eq!(peers.told("queue-ask:40@coder-a").len(), 1);
  assert_eq!(
    peers.told("queue-ask:40@coder-a")[0]["room"].as_i64(),
    Some(5),
    "to the item's own room"
  );

  let house = tempfile::TempDir::new().unwrap();
  let own = crate::support::grounds::front_on(db, house.path());
  take::pass(db, &vars, &own, &one, now_ms()).await.expect("the take looked again");
  assert_eq!(peers.told("queue-ask:40@coder-a").len(), 1, "told once while it stands");
  assert_eq!(take::open(db).await.expect("the asks").len(), 1, "one ask stands for one item");
  let told = outbox::owed(db, "queue-ask:").await.expect("owed");

  assert!(
    told.contains_key("40@coder-a"),
    "the ask's notice stands owed: {:?}",
    told.keys().collect::<Vec<_>>()
  );

  // A second seat of the same place never asks about the item another seat is asking about.
  let two = standing(
    vec![item(40, GLOBAL_PLACE)],
    vec![seat("coder-a", Some(GLOBAL_PLACE)), seat("coder-b", Some(GLOBAL_PLACE))],
  );

  let house = tempfile::TempDir::new().unwrap();
  let own = crate::support::grounds::front_on(db, house.path());
  take::pass(db, &vars, &own, &two, now_ms()).await.expect("the take looked");
  assert_eq!(peers.bodies("POST /questions").len(), 1, "one item stands one ask");

  // The item leaves the open state: its ask is taken back and its notice let go with it.
  peers.set(
    40,
    json!({ "id": 40, "state": "merged", "queueName": GLOBAL_PLACE, "assigneeName": "w1" }),
  );
  let gone = standing(vec![], vec![seat("coder-a", Some(GLOBAL_PLACE))]);

  let house = tempfile::TempDir::new().unwrap();
  let own = crate::support::grounds::front_on(db, house.path());
  take::pass(db, &vars, &own, &gone, now_ms()).await.expect("the take looked");

  assert_eq!(peers.bodies("PATCH /questions/").len(), 1, "the question is taken back");
  assert!(
    peers.saw("DELETE /instructions/"),
    "its notice is let go with it, by the id the receiver answered for it"
  );
  assert!(take::open(db).await.expect("the asks").is_empty(), "no ask stands");
  assert!(!outbox::owed(db, "queue-ask:").await.expect("owed").contains_key("40@coder-a"));
  assert_eq!(
    store::one(db, r#"SELECT "route" FROM "notices" WHERE "key" = 'queue-ask:40@coder-a'"#, vec![])
      .await
      .expect("read")
      .and_then(|row| row.try_get::<String>("", "route").ok())
      .as_deref(),
    Some("withdrawal"),
    "the told notice stands as its own withdrawal, held until the receiver says it reached nobody"
  );
}

// The item a launch is handed over with, read from the job service itself: its brief, its notes, its saved work
// order and its labels, with the seat the answer named written into `agent` so the run goes out on that one alone.
#[tokio::test]
async fn the_run_a_start_answer_launches_carries_the_item_whole() {
  let peers = Peers::default();
  let vars = stand(&peers).await;
  let service = JobService::of(&vars).expect("the job service");

  peers.set(
    41,
    json!({
      "id": 41, "title": "Mend the road", "brief": "The road reads nothing.", "state": "open",
      "queueName": GLOBAL_PLACE, "assigneeName": "w1", "scope": "-9000000000003",
      "labels": { "lane": "fix", "agent": "someone-else", "model": "claude-haiku-5" },
    }),
  );
  peers.put(
    41,
    &[json!({ "body": "The owner added this." })],
    json!({ "steps": [{ "text": "read" }, { "text": "mend" }] }),
  );

  let read = service.item(41).await.expect("read").expect("the item");
  let carried = take::job_item(&service, &read, "coder-a").await.expect("the launch body");

  assert_eq!(carried["title"], "Mend the road");
  assert_eq!(carried["brief"], "The road reads nothing.");
  assert_eq!(carried["labels"]["agent"], "coder-a", "the run goes out on the seat the answer named");
  assert_eq!(carried["labels"]["lane"], "fix", "the item's own labels stand");
  assert!(carried["labels"].get("model").is_none(), "no model is fixed over the seat's own road");
  assert_eq!(carried["workOrder"]["steps"].as_array().map(Vec::len), Some(2), "its saved work order");
  assert_eq!(carried["notes"].as_array().map(Vec::len), Some(1), "its notes");
  assert_eq!(carried["assigneeName"], "w1");
  assert_eq!(carried["scope"], "-9000000000003");
}

// ── the answer `start`, and a launch that never started ─────────────────────────────────────────────────────

// The repository's room holds every checkout and none is grown while the machine's room is held, so the launch
// stops there. The lease is given back, no checkout is held, and the answer is kept: the supervisor is told
// nothing of it and asked nothing again (docs/agent-control.md, 「A kept answer is carried out when the block has
// passed」).
#[tokio::test]
async fn a_launch_the_machine_holds_keeps_the_answer_and_holds_nothing() {
  let peers = Peers::default();
  let vars = stand(&peers).await;
  let scratch = Scratch::new().await;
  let db = scratch.db();
  let home = tempfile::TempDir::new().unwrap();
  let front = crate::support::grounds::front_seeded(db, home.path()).await;
  let service = JobService::of(&vars).expect("the job service");

  seat_row(&scratch, "coder-a", true).await;
  repository(db, "w1", "/checkouts/w1", &[]).await;
  supports(db, "w1", 1).await;
  // The base is taken up already, so the launch would have to grow a support checkout — which the held room stops.
  scratch
    .run(
      r#"INSERT INTO "assignments" ("id", "item_id", "holder_name", "worker_name", "state", "created_at", "changed_at")
         VALUES (1, 70, 'harness', 'w1', 'held', 0, 0)"#,
      vec![],
    )
    .await;
  tell_launch_held(
    db,
    &LaunchHeld {
      at: 1,
      held: vec!["available memory 2GB < 4GB".to_owned()],
    },
  )
  .await
  .unwrap();

  peers.set(
    42,
    json!({ "id": 42, "title": "Mend", "state": "open", "queueName": GLOBAL_PLACE, "assigneeName": "w1" }),
  );
  let ask = stand_an_ask(&scratch, 42, "coder-a", 901).await;

  take::answered(db, &vars, &front, &service, ask.question, START, None)
    .await
    .expect("the answer was read");

  let kept = take::by_question(db, ask.question).await.expect("read").expect("the ask");
  assert_eq!((kept.state.as_str(), kept.outcome.as_deref()), (take::PENDING, None), "{kept:?}");
  assert!(
    kept.why.as_deref().is_some_and(|why| why.contains("machine-room-held")),
    "the sentence names which rule is holding the launch: {:?}",
    kept.why
  );
  assert_eq!(peers.bodies("DELETE /leases/77").len(), 1, "the item's lease is given back");
  assert_eq!(
    counted(db, r#"SELECT count(*) AS "count" FROM "assignments" WHERE "item_id" = 42"#).await,
    0,
    "a kept answer holds no checkout while it waits"
  );
  assert_eq!(peers.summaries("could not be taken"), 0, "the supervisor is told nothing of the block");
  assert_eq!(peers.bodies("POST /questions").len(), 0, "no question is put again");
  assert!(
    take::holding(db, now_ms()).await.expect("read").contains_key(&42),
    "the kept answer holds its item from being asked about again"
  );
}

// The machine has room again. The take carries the kept answer out on its own next look, with no question put
// again: here the launch is then stopped by a rule no block explains — this server stands no places to carry a
// session on — which is refused, said once, as any other answer that cannot be taken.
#[tokio::test]
async fn a_kept_answer_is_carried_out_on_the_take_s_own_next_look() {
  let peers = Peers::default();
  let vars = stand(&peers).await;
  let scratch = Scratch::new().await;
  let db = scratch.db();
  let home = tempfile::TempDir::new().unwrap();
  let front = crate::support::grounds::front_seeded(db, home.path()).await;
  let service = JobService::of(&vars).expect("the job service");
  let coder = seat("coder-a", Some(GLOBAL_PLACE));

  seat_row(&scratch, "coder-a", true).await;
  repository(db, "w1", "/checkouts/w1", &[]).await;
  supports(db, "w1", 1).await;
  scratch
    .run(
      r#"INSERT INTO "assignments" ("id", "item_id", "holder_name", "worker_name", "state", "created_at", "changed_at")
         VALUES (1, 70, 'harness', 'w1', 'held', 0, 0)"#,
      vec![],
    )
    .await;
  tell_launch_held(
    db,
    &LaunchHeld {
      at: 1,
      held: vec!["available memory 2GB < 4GB".to_owned()],
    },
  )
  .await
  .unwrap();
  peers.set(
    46,
    json!({ "id": 46, "title": "Mend", "state": "open", "queueName": GLOBAL_PLACE, "assigneeName": "w1" }),
  );

  let ask = stand_an_ask(&scratch, 46, "coder-a", 906).await;

  take::answered(db, &vars, &front, &service, ask.question, START, None)
    .await
    .expect("the answer was read");
  assert_eq!(
    take::by_question(db, ask.question).await.expect("read").expect("the ask").state,
    take::PENDING,
    "the answer is kept for the room"
  );

  // The room returns, and the take looks again.
  tell_launch_held(
    db,
    &LaunchHeld {
      at: 2,
      held: vec![],
    },
  )
  .await
  .unwrap();

  take::pass(db, &vars, &front, &standing(vec![item(46, GLOBAL_PLACE)], vec![coder]), now_ms())
    .await
    .expect("the take ran");

  let settled = take::by_question(db, ask.question).await.expect("read").expect("the ask");
  assert_eq!(settled.outcome.as_deref(), Some("refused"), "{settled:?}");
  assert!(
    settled.why.as_deref().is_some_and(|why| why.contains("was not launched on coder-a")),
    "the answer's own sentence says what stopped it: {:?}",
    settled.why
  );
  assert_eq!(peers.bodies("POST /leases").len(), 2, "the launch is taken up again by itself");
  assert_eq!(peers.bodies("POST /questions").len(), 0, "the supervisor is not asked a second time");
  assert_eq!(
    peers.summaries("could not be taken"),
    1,
    "the refusal is told once, when no block explains it"
  );
}

// No seat asks while the machine holds launches — the same reading a launch is refused by — so no answer is spent
// on a launch that could not start (docs/agent-control.md, 「A launch waits for room」).
#[tokio::test]
async fn no_seat_asks_while_the_machine_holds_launches() {
  let peers = Peers::default();
  let vars = stand(&peers).await;
  let scratch = Scratch::new().await;
  let db = scratch.db();
  let home = tempfile::TempDir::new().unwrap();
  let front = crate::support::grounds::front_seeded(db, home.path()).await;

  seat_row(&scratch, "coder-a", true).await;
  peers.set(
    47,
    json!({ "id": 47, "state": "open", "queueName": GLOBAL_PLACE, "assigneeName": "w1" }),
  );

  let mut roomless = standing(vec![item(47, GLOBAL_PLACE)], vec![seat("coder-a", Some(GLOBAL_PLACE))]);
  roomless.machine_held = vec!["jobs 8 >= 8".to_owned()];

  take::pass(db, &vars, &front, &roomless, now_ms()).await.expect("the take ran");

  assert!(
    take::open(db).await.expect("the asks").is_empty(),
    "no seat asks while the room is held"
  );
  assert_eq!(peers.bodies("POST /questions").len(), 0, "no question reaches the job service");

  // The room returns: the seat asks, in its place in the order.
  let read = standing(vec![item(47, GLOBAL_PLACE)], vec![seat("coder-a", Some(GLOBAL_PLACE))]);

  take::pass(db, &vars, &front, &read, now_ms()).await.expect("the take ran");

  assert_eq!(
    take::open(db).await.expect("the asks").len(),
    1,
    "the seat asks once the machine has room"
  );
}

// A kept answer lapses, and the item is asked about again, where the item moved or the seat can no longer wait:
// the item changed, the seat rests or is switched off or has moved, or the item is no longer there to be taken.
#[tokio::test]
async fn a_kept_answer_lapses_where_the_item_or_the_seat_moves() {
  let peers = Peers::default();
  let vars = stand(&peers).await;
  let scratch = Scratch::new().await;
  let db = scratch.db();
  let home = tempfile::TempDir::new().unwrap();
  let front = crate::support::grounds::front_seeded(db, home.path()).await;

  // One seat per item, and each item names the seat that could take it alone, so no seat asks about another's.
  let mut resting = seat("coder-rest", Some(GLOBAL_PLACE));
  resting.rest = true;
  let mut off = seat("coder-off", Some(GLOBAL_PLACE));
  off.enabled = false;
  let seats = vec![
    seat("coder-move", Some(GLOBAL_PLACE)),
    resting,
    off,
    seat("coder-left", None),
    seat("coder-gone", Some(GLOBAL_PLACE)),
  ];
  let names = ["coder-move", "coder-rest", "coder-off", "coder-left", "coder-gone"];

  for (slot, name) in names.iter().enumerate() {
    let number = 51 + slot as i64;

    peers.set(number, json!({ "id": number, "state": "open", "queueName": GLOBAL_PLACE }));
    stand_kept(&scratch, number, name, 950 + number, 0).await;
  }

  // Item #51 changed since its answer was kept; item #55 is no longer open to be taken at all.
  let mut moved = named(51, "coder-move");
  moved.changed_at = 900;
  let read = standing(
    vec![moved, named(52, "coder-rest"), named(53, "coder-off"), named(54, "coder-left")],
    seats,
  );
  take::pass(db, &vars, &front, &read, now_ms()).await.expect("the take ran");

  for number in 51..56 {
    assert_eq!(ask_state(db, number).await, "none", "item #{number}'s kept answer is off its ask");
  }
  assert_eq!(
    counted(db, r#"SELECT count(*) AS "count" FROM "queue_asks" WHERE "state" = 'withdrawn'"#).await,
    5,
    "every kept answer came off, its own seat's lapse among them"
  );
  assert_eq!(peers.bodies("PATCH /questions").len(), 0, "an answered question is never withdrawn");
  assert_eq!(
    peers.bodies("POST /questions").len(),
    0,
    "the seat that let one go on this look asks on its next, not twice in one"
  );

  // Its next look: the seat whose kept answer lapsed asks for its item again, and the seats that rest, are
  // switched off, have no place or have nothing left to take ask nothing.
  take::pass(db, &vars, &front, &read, now_ms()).await.expect("the take ran again");

  assert_eq!(
    ask_state(db, 51).await,
    "open",
    "item #51 is asked about again, in its place in the order"
  );
  for number in 52..56 {
    assert_eq!(ask_state(db, number).await, "none", "item #{number} waits on a seat that asks nothing");
  }
  assert_eq!(peers.bodies("POST /questions").len(), 1, "asked once, by the seat whose answer lapsed");
}

/// What stands on `number` now: the state of the ask the take has open or kept for it, or `none` where it holds
/// nothing — an ask taken back is no longer standing, and what it held is free to be asked about.
async fn ask_state(db: &DatabaseConnection, number: i64) -> String {
  take::standing_asks(db)
    .await
    .expect("the asks")
    .into_iter()
    .find(|ask| ask.item == number)
    .map_or("none".to_owned(), |ask| ask.state)
}

/// The item of the global place that only `agent` could take.
fn named(number: i64, agent: &str) -> Open {
  Open {
    agent: Some(agent.to_owned()),
    ..item(number, GLOBAL_PLACE)
  }
}

/// One ask standing kept for its block to pass, as the take would have left it.
async fn stand_kept(scratch: &Scratch, number: i64, agent: &str, question: i64, changed: i64) {
  scratch
    .run(
      r#"INSERT INTO "queue_asks" ("item_id", "agent", "place", "question_id", "state", "decision",
                                   "asked_at", "told_at", "answered_at", "item_changed")
         VALUES ($1, $2, 'todo', $3, 'pending', 'start', 0, 0, 1, $4)"#,
      vec![number.into(), agent.into(), question.into(), changed.into()],
    )
    .await;
}

// The checkout is lent, the run is refused: the answer is kept, the lease given back and the checkout the launch
// took up lent no longer, so its slot stands free for the next launch.
#[tokio::test]
async fn a_run_that_is_refused_lets_its_lease_and_the_checkout_it_took_up_go() {
  let peers = Peers::default();
  let vars = stand(&peers).await;
  let scratch = Scratch::new().await;
  let db = scratch.db();
  let home = tempfile::TempDir::new().unwrap();
  let front = crate::support::grounds::front_seeded(db, home.path()).await;
  let service = JobService::of(&vars).expect("the job service");

  // A seat of no road at all: the run it was asked for is refused for that, after its checkout was lent.
  seat_row(&scratch, "coder-a", false).await;
  repository(db, "w1", "/checkouts/w1", &[]).await;
  peers.set(
    43,
    json!({ "id": 43, "title": "Mend", "state": "open", "queueName": GLOBAL_PLACE, "assigneeName": "w1" }),
  );
  let ask = stand_an_ask(&scratch, 43, "coder-a", 903).await;

  take::answered(db, &vars, &front, &service, ask.question, START, None)
    .await
    .expect("the answer was read");

  let settled = take::by_question(db, ask.question).await.expect("read").expect("the ask");
  assert_eq!(settled.outcome.as_deref(), Some("refused"));
  assert!(
    settled.why.as_deref().is_some_and(|why| why.contains("was not launched on coder-a")),
    "the answer's sentence says what failed: {:?}",
    settled.why
  );
  assert_eq!(peers.bodies("DELETE /leases/77").len(), 1, "the item's lease is given back");
  assert_eq!(
    counted(
      db,
      r#"SELECT count(*) AS "count" FROM "assignments" WHERE "item_id" = 43 AND "state" = 'released'"#
    )
    .await,
    1,
    "the checkout the launch took up is lent no longer"
  );
  assert_eq!(
    counted(
      db,
      r#"SELECT count(*) AS "count" FROM "assignments" WHERE "item_id" = 43 AND "state" = 'held'"#
    )
    .await,
    0,
    "nothing is left holding the slot"
  );
}

// ── the answer `wait` ───────────────────────────────────────────────────────────────────────────────────────

#[tokio::test]
async fn a_wait_answer_writes_its_reason_and_what_it_waits_for() {
  let peers = Peers::default();
  let vars = stand(&peers).await;
  let scratch = Scratch::new().await;
  let db = scratch.db();
  let home = tempfile::TempDir::new().unwrap();
  let front = crate::support::grounds::front_seeded(db, home.path()).await;
  let service = JobService::of(&vars).expect("the job service");

  seat_row(&scratch, "coder-a", true).await;
  peers.set(
    45,
    json!({ "id": 45, "state": "open", "queueName": GLOBAL_PLACE, "assigneeName": "w1" }),
  );
  peers.set(9, json!({ "id": 9, "state": "open", "queueName": GLOBAL_PLACE }));
  let ask = stand_an_ask(&scratch, 45, "coder-a", 905).await;

  let said = "its repository is mid-release\n#9,4000000000000";
  take::answered(db, &vars, &front, &service, ask.question, WAIT, Some(said))
    .await
    .expect("the answer was read");

  let written = peers.last("PATCH /items/45").expect("the item was changed");
  assert_eq!(written["labels"][WAITING_WHY_LABEL], "its repository is mid-release");
  assert_eq!(written["labels"][take::WAITING_FOR_LABEL], "#9,4000000000000");
  let settled = take::by_question(db, ask.question).await.expect("read").expect("the ask");
  assert_eq!((settled.state.as_str(), settled.outcome.as_deref()), ("waiting", Some("waiting")));
  assert_eq!(settled.why.as_deref(), Some("its repository is mid-release"));

  // An answer that gives neither start nor wait is refused with the sentence that says so, and writes nothing.
  let neither = stand_an_ask(&scratch, 46, "coder-a", 906).await;
  peers.set(
    46,
    json!({ "id": 46, "state": "open", "queueName": GLOBAL_PLACE, "assigneeName": "w1" }),
  );
  take::answered(db, &vars, &front, &service, neither.question, "later", None)
    .await
    .expect("the answer was read");

  let settled = take::by_question(db, neither.question).await.expect("read").expect("the ask");
  assert_eq!(settled.outcome.as_deref(), Some("refused"));
  assert!(settled.why.unwrap_or_default().contains("neither start nor wait"));
  assert!(!peers.saw("PATCH /items/46"), "a refused answer writes nothing on the item");

  // A `wait` with no reason at all is refused the same way.
  let bare = stand_an_ask(&scratch, 47, "coder-a", 907).await;
  peers.set(
    47,
    json!({ "id": 47, "state": "open", "queueName": GLOBAL_PLACE, "assigneeName": "w1" }),
  );
  take::answered(db, &vars, &front, &service, bare.question, WAIT, Some("   "))
    .await
    .expect("the answer was read");

  let settled = take::by_question(db, bare.question).await.expect("read").expect("the ask");
  assert_eq!(settled.outcome.as_deref(), Some("refused"));
  assert!(settled.why.unwrap_or_default().contains("names why"));
}

// An answer naming a thing that has already come, or a thing that is nowhere, is refused at once, so an answer
// never loops on a wait that cannot wait.
#[tokio::test]
async fn a_wait_naming_a_thing_already_come_or_nowhere_is_refused_with_the_sentence() {
  let peers = Peers::default();
  let vars = stand(&peers).await;
  let scratch = Scratch::new().await;
  let db = scratch.db();
  let home = tempfile::TempDir::new().unwrap();
  let front = crate::support::grounds::front_seeded(db, home.path()).await;
  let service = JobService::of(&vars).expect("the job service");

  seat_row(&scratch, "coder-a", true).await;
  peers.set(
    50,
    json!({ "id": 50, "state": "open", "queueName": GLOBAL_PLACE, "assigneeName": "w1" }),
  );
  peers.set(60, json!({ "id": 60, "state": "done", "queueName": GLOBAL_PLACE }));

  for (number, said, expects) in [
    (51_i64, "the release\n#60", "already come"),
    (52, "the release\n#999", "does not hold"),
    (53, "the release\n#999:deploy", "does not hold"),
  ] {
    peers.set(
      number,
      json!({ "id": number, "state": "open", "queueName": GLOBAL_PLACE, "assigneeName": "w1" }),
    );
    let ask = stand_an_ask(&scratch, number, "coder-a", 950 + number).await;

    take::answered(db, &vars, &front, &service, ask.question, WAIT, Some(said))
      .await
      .expect("the answer was read");

    let settled = take::by_question(db, ask.question).await.expect("read").expect("the ask");
    assert_eq!(settled.outcome.as_deref(), Some("refused"), "{said}");
    assert!(settled.why.unwrap_or_default().contains(expects), "{said}");
    assert!(!peers.saw(&format!("PATCH /items/{number}")), "{said} writes nothing on the item");
  }
}

// A wait ends by itself: the thing it named having come, or being never going to come, its labels are taken off
// and the item keeps its place in the order to be asked about again. Until then no seat asks about it.
#[tokio::test]
async fn a_wait_ends_by_itself_when_what_it_named_has_come() {
  let peers = Peers::default();
  let vars = stand(&peers).await;
  let scratch = Scratch::new().await;
  let db = scratch.db();

  seat_row(&scratch, "coder-a", true).await;
  scratch
    .run(
      r#"INSERT INTO "role_agents" ("name", "role", "provider", "model", "enabled", "place", "rest")
         VALUES ('stopped-a', 'coder', 'claude-code', 'claude-opus-5', 0, 'todo', 0)"#,
      vec![],
    )
    .await;
  // The repository a job's work is in is its checkout's, read off the store's checkouts.
  repository(db, "w1", "/checkouts/w1", &[]).await;
  supports(db, "w1", 1).await;
  // A job of the item's repository ended after the item last changed: what a wait naming nothing waits for.
  scratch
    .run(
      r#"INSERT INTO "jobs" ("id", "item_id", "lease_id", "holder_name", "assignment_id", "worker_name",
                             "state", "started_at", "ended_at", "prompt")
         VALUES (1, 20, 7, 'harness', 1, 'w1-w2', 'ended', 0, 20, 'work')"#,
      vec![],
    )
    .await;

  peers.set(60, json!({ "id": 60, "state": "done" }));
  peers.set(61, json!({ "id": 61, "state": "merged", "labels": { "close-phase": "waiting-batch" } }));
  peers.set(62, json!({ "id": 62, "state": "merged" }));
  peers.set(63, json!({ "id": 63, "state": "open" }));

  let waiting = |number: i64, parts: &str| Open {
    waiting_why: Some("waits".to_owned()),
    waiting_for: take::waits_of(parts),
    changed_at: 10,
    ..item(number, GLOBAL_PLACE)
  };
  let reads: Vec<(i64, &str, bool, &str)> = vec![
    (100, "#60", true, "the item it named came to its end"),
    (101, "#61:deploy", false, "merged, still waiting for its batch deployment"),
    (102, "#62:deploy", true, "merged and live"),
    (103, "#63", false, "the item it named still stands open"),
    (104, "#64", true, "the item it named is nowhere, so it can never come"),
    (105, "@stopped-a", true, "the seat it named is switched off"),
    (106, "@gone-a", true, "the seat it named is gone"),
    (107, "20", true, "the moment it named has passed"),
    (108, "9000", false, "the moment it named is still to come"),
    (109, "#60,#63", false, "all of what one answer named must come"),
    (110, "", true, "a wait naming nothing ends when a job of its repository has ended"),
    (111, "#60,#64", true, "every thing it named has come"),
  ];

  for (number, parts, over, why) in reads {
    peers.set(
      number,
      json!({ "id": number, "state": "open", "queueName": GLOBAL_PLACE, "assigneeName": "w1" }),
    );
    let read = standing(vec![waiting(number, parts)], vec![seat("coder-a", Some(GLOBAL_PLACE))]);

    let house = tempfile::TempDir::new().unwrap();
    let own = crate::support::grounds::front_on(db, house.path());
    take::pass(db, &vars, &own, &read, 30).await.expect("the take looked");

    let cleared = peers.last(&format!("PATCH /items/{number}"));

    assert_eq!(
      cleared.is_some_and(|body| body["labels"][WAITING_WHY_LABEL].is_null()
        && body["labels"][take::WAITING_FOR_LABEL].is_null()),
      over,
      "{why}"
    );
  }
}

// A seat whose engine serves all of its runs at once asks for nothing, and the standing says so under the code a
// screen has fixed words for.
#[tokio::test]
async fn a_seat_whose_engine_is_full_asks_nothing_and_the_reason_names_the_server() {
  use agency_server::watches::queue_idle;

  let mut read = standing(vec![item(80, GLOBAL_PLACE)], vec![seat("coder-a", Some(GLOBAL_PLACE))]);
  read.limited = ["coder-a".to_owned()].into_iter().collect();

  let idle: Vec<&RoleAgent> = vec![];
  let why = queue_idle::why_waiting(&read, &read.open[0], &idle);

  assert_eq!(why.kind, take::CODE_LIMIT, "the item waits on the server its model runs on");

  // And it is the seat's own reason beside it, so a screen can say the one sentence for both.
  let standing = queue_idle::reasons(&read);
  assert!(
    standing
      .iter()
      .any(|one| one.code == take::CODE_LIMIT && one.subject == "agent:coder-a"),
    "{standing:?}"
  );
}
