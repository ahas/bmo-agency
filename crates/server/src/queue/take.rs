//! The ordered take (docs/agent-control.md, 「A free seat asks for the top item of its place」): a free seat of a
//! place asks its supervisor for the top item of that place it could take, and takes it only on the answer
//! `start`. The queue's order — `priority` from highest, then `position` from lowest, then the number — is the
//! order the seats ask in, so the top of the queue is worked first without anybody launching it by hand. One seat
//! holds one ask and one item stands one ask, so an item is asked about once however many seats could take it.
//!
//! The ask is a question of the job service, put in the seat's name and answered by the supervisor alone; it
//! never passes to a person. Its notice stands in the orderer's room, one notice while the ask is open, replaced
//! and never added to when the supervisor is told of it again. `start` is carried out here, in the three steps a
//! launch of the item has always taken: the item's lease, its checkout, its job. `wait` leaves the item where it
//! stands in the order, with its reason and what it waits for, and asks again once that has come.
//!
//! What may run alongside what is never settled here: the seat asks, the supervisor answers, and the judgement is
//! in the answer.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use policy::fill_marks;
use policy::queue_idle::QUEUE_IDLE;
use sea_orm::{ConnectionTrait, DatabaseConnection, QueryResult};
use serde_json::{Value, json};
use store::{all, one, run};

use crate::control::Front;
use crate::job_notices;
use crate::outbox::{self, Keep, Notice, Receiver};
use crate::queue::orderer::JobService;
use crate::role_agents::RoleAgent;
use crate::watches::queue_idle::{Open, Standing, WAITING_WHY_LABEL};

/// The place the supervisor's own chat works out of.
pub const GLOBAL_PLACE: &str = "todo";
/// The label an item carries what a `wait` answer named it waits for, beside its `waiting-why` reason.
pub const WAITING_FOR_LABEL: &str = "waiting-for";
/// The answer that lets the seat take the item.
pub const START: &str = "start";
/// The answer that leaves the item waiting.
pub const WAIT: &str = "wait";
/// The kind prefix an ask's notice is owed under, `<item>@<seat>` after it.
pub const ASK_OWED: &str = "queue-ask:";
/// How long the lease a take holds its item for, in milliseconds.
const LEASE_TTL_MS: i64 = 3_600_000;

/// The item waits for the supervisor's answer.
pub const CODE_ANSWER: &str = "supervisor-answer";
/// The item waits for the thing a `wait` answer named.
pub const CODE_WAIT: &str = "seat-wait";
/// The seat's engine serves all of its runs at once already (docs/agent-control.md, 「A seat whose engine is full
/// asks for nothing」).
pub const CODE_LIMIT: &str = "server-concurrency";
/// The item's place holds no seat of its role and model (docs/repositories.md, 「An agent an item names」).
pub const CODE_NO_SEAT: &str = "no-seat-of-place";
/// An answer `start` could not be carried out, so the launch never started; the item keeps its place in the order.
pub const CODE_LAUNCH: &str = "launch-refused";

/// What a `wait` answer names the item waits for. An item's `waiting-for` label keeps each one as a part of a
/// comma-separated list: `#<number>` for that item's end, `#<number>:deploy` for its going live, `@<seat>` for
/// that seat freeing, and epoch milliseconds for a moment.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Wait {
  /// That item comes to an end: it is `done`, `dropped` or `merged`, or its job has ended.
  ItemEnd(i64),
  /// That item's commits are live.
  ItemDeploy(i64),
  /// That seat frees.
  Seat(String),
  /// That moment passes.
  At(i64),
}

impl Wait {
  /// The part of the label this wait is kept as.
  pub fn part(&self) -> String {
    match self {
      Wait::ItemEnd(id) => format!("#{id}"),
      Wait::ItemDeploy(id) => format!("#{id}:deploy"),
      Wait::Seat(seat) => format!("@{seat}"),
      Wait::At(at) => at.to_string(),
    }
  }

  /// What is said of it.
  pub fn said(&self) -> String {
    match self {
      Wait::ItemEnd(id) => format!("item #{id} to end"),
      Wait::ItemDeploy(id) => format!("item #{id} to go live"),
      Wait::Seat(seat) => format!("the seat {seat} to free"),
      Wait::At(at) => format!("the moment {}", clock(*at)),
    }
  }
}

/// The moment as it is said in a sentence.
fn clock(at: i64) -> String {
  chrono::DateTime::from_timestamp_millis(at)
    .map(|moment| moment.with_timezone(&chrono::Local).format("%Y-%m-%d %H:%M").to_string())
    .unwrap_or_else(|| at.to_string())
}

/// The parts of a `waiting-for` label. A part naming nothing of these is left out, so a label written by hand
/// still reads as far as it goes, and a label with no part at all is a wait that names nothing.
pub fn waits_of(held: &str) -> Vec<Wait> {
  held
    .split(',')
    .map(str::trim)
    .filter(|part| !part.is_empty())
    .filter_map(|part| {
      if let Some(id) = part.strip_prefix('#') {
        let (id, deploy) = match id.split_once(':') {
          Some((id, "deploy")) => (id, true),
          Some(_) => return None,
          None => (id, false),
        };

        return id
          .trim()
          .parse::<i64>()
          .ok()
          .filter(|id| *id > 0)
          .map(|id| if deploy { Wait::ItemDeploy(id) } else { Wait::ItemEnd(id) });
      }

      if let Some(seat) = part.strip_prefix('@') {
        let seat = seat.trim();

        return (!seat.is_empty()).then(|| Wait::Seat(seat.to_owned()));
      }

      part.parse::<i64>().ok().filter(|at| *at > 0).map(Wait::At)
    })
    .collect()
}

/// The parts `waits` are kept as, in one label value; none where nothing is named.
pub fn kept(waits: &[Wait]) -> Option<String> {
  (!waits.is_empty()).then(|| waits.iter().map(Wait::part).collect::<Vec<_>>().join(","))
}

/// What is said of what an item waits for; nothing where it names nothing.
pub fn waits_said(waits: &[Wait]) -> String {
  waits.iter().map(Wait::said).collect::<Vec<_>>().join(", ")
}

/// The answers an ask offers: the two, and nothing beside them.
pub fn choices() -> Vec<String> {
  QUEUE_IDLE.ask_choices.to_vec()
}

/// What an ask came to.
pub mod outcome {
  pub const LAUNCHED: &str = "launched";
  pub const WAITING: &str = "waiting";
  pub const REFUSED: &str = "refused";
  pub const WITHDRAWN: &str = "withdrawn";
}

/// One ask, as the store keeps it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Ask {
  pub id: i64,
  pub item: i64,
  pub agent: String,
  pub place: String,
  pub question: i64,
  /// `open` while the supervisor holds it; then `launched`, `waiting`, `refused` or `withdrawn`.
  pub state: String,
  pub decision: Option<String>,
  pub why: Option<String>,
  pub asked_at: i64,
  pub told_at: i64,
  pub answered_at: Option<i64>,
  pub outcome: Option<String>,
}

impl Ask {
  /// The key its notice is owed under.
  pub fn owed(&self) -> String {
    format!("{ASK_OWED}{}@{}", self.item, self.agent)
  }
}

fn shown(row: &QueryResult) -> Result<Ask, crate::Refusal> {
  Ok(Ask {
    id: row.try_get::<i64>("", "id")?,
    item: row.try_get::<i64>("", "item_id")?,
    agent: row.try_get::<String>("", "agent")?,
    place: row.try_get::<String>("", "place")?,
    question: row.try_get::<i64>("", "question_id")?,
    state: row.try_get::<String>("", "state")?,
    decision: row.try_get::<Option<String>>("", "decision")?,
    why: row.try_get::<Option<String>>("", "why")?,
    asked_at: row.try_get::<i64>("", "asked_at")?,
    told_at: row.try_get::<i64>("", "told_at")?,
    answered_at: row.try_get::<Option<i64>>("", "answered_at")?,
    outcome: row.try_get::<Option<String>>("", "outcome")?,
  })
}

/// Every ask standing open now.
pub async fn open(db: &impl ConnectionTrait) -> Result<Vec<Ask>, crate::Refusal> {
  let held = all(
    db,
    r#"SELECT * FROM "queue_asks" WHERE "state" = 'open' ORDER BY "item_id", "id"#,
    vec![],
  )
  .await?;

  held.iter().map(shown).collect()
}

/// The asks that hold an item from being asked about again at `now`, by the item each asks about: the one a seat
/// has open, and the answer that could not be taken — which holds its item for the same span an unanswered ask is
/// told of again, so a launch that keeps failing does not put a fresh question to the supervisor every look.
pub async fn holding(db: &impl ConnectionTrait, now: i64) -> Result<BTreeMap<i64, Ask>, crate::Refusal> {
  let held = all(
    db,
    r#"SELECT DISTINCT ON ("item_id") * FROM "queue_asks" ORDER BY "item_id", "id" DESC"#,
    vec![],
  )
  .await?;
  let again = QUEUE_IDLE.ask_again_seconds.saturating_mul(1000);

  held
    .iter()
    .filter(|row| holds_item(row, now, again))
    .map(|row| shown(row).map(|ask| (ask.item, ask)))
    .collect()
}

/// Whether the ask last written for an item holds it: it stands open, or its answer could not be taken and the
/// moment has not passed since.
fn holds_item(row: &QueryResult, now: i64, again: i64) -> bool {
  let Ok(state) = row.try_get::<String>("", "state") else { return false };

  match state.as_str() {
    "open" => true,
    "refused" => row
      .try_get::<Option<i64>>("", "answered_at")
      .ok()
      .flatten()
      .is_some_and(|answered| now - answered < again),
    _ => false,
  }
}

/// The ask written for `item` on `agent`'s name, put to the job service as `question`.
async fn put(
  db: &impl ConnectionTrait,
  item: i64,
  agent: &str,
  place: &str,
  question: i64,
  now: i64,
) -> Result<Ask, crate::Refusal> {
  let row = one(
    db,
    r#"INSERT INTO "queue_asks" ("item_id", "agent", "place", "question_id", "state", "asked_at", "told_at")
       VALUES ($1, $2, $3, $4, 'open', $5, $5) RETURNING *"#,
    vec![item.into(), agent.into(), place.into(), question.into(), now.into()],
  )
  .await?
  .ok_or_else(|| crate::Refusal::failed("the ask was written but not answered"))?;

  shown(&row)
}

/// The ask the question belongs to, open or not.
pub async fn by_question(db: &impl ConnectionTrait, question: i64) -> Result<Option<Ask>, crate::Refusal> {
  one(db, r#"SELECT * FROM "queue_asks" WHERE "question_id" = $1"#, vec![question.into()])
    .await?
    .as_ref()
    .map(shown)
    .transpose()
}

/// The answer an open ask got, written with the choice it gave.
async fn settled(
  db: &impl ConnectionTrait,
  question: i64,
  decision: &str,
  why: Option<&str>,
  now: i64,
) -> Result<(), crate::Refusal> {
  run(
    db,
    r#"UPDATE "queue_asks" SET "decision" = $2, "why" = $3, "answered_at" = $4
       WHERE "question_id" = $1 AND "state" = 'open'"#,
    vec![question.into(), decision.into(), why.into(), now.into()],
  )
  .await?;

  Ok(())
}

/// The open ask taken back: its item moved, its seat went, or its notice never reached anybody.
async fn let_go(
  db: &impl ConnectionTrait,
  ask: i64,
  why: Option<&str>,
  now: i64,
) -> Result<(), crate::Refusal> {
  run(
    db,
    r#"UPDATE "queue_asks" SET "state" = 'withdrawn', "outcome" = 'withdrawn',
         "why" = COALESCE($2, "why"), "answered_at" = $3
       WHERE "id" = $1 AND "state" = 'open'"#,
    vec![ask.into(), why.into(), now.into()],
  )
  .await?;

  Ok(())
}

/// The answered ask recorded as carried out, or as answered in words that could not be taken, with the sentence
/// that says why.
async fn carried(
  db: &impl ConnectionTrait,
  ask: i64,
  into: &str,
  why: Option<&str>,
  now: i64,
) -> Result<(), crate::Refusal> {
  run(
    db,
    r#"UPDATE "queue_asks" SET "state" = $2, "outcome" = $2, "why" = COALESCE($3, "why"),
         "answered_at" = COALESCE("answered_at", $4)
       WHERE "id" = $1"#,
    vec![ask.into(), into.into(), why.into(), now.into()],
  )
  .await?;

  Ok(())
}

/// The moment the ask was told at last.
async fn retold(db: &impl ConnectionTrait, ask: i64, now: i64) -> Result<(), crate::Refusal> {
  run(
    db,
    r#"UPDATE "queue_asks" SET "told_at" = $1 WHERE "id" = $2"#,
    vec![now.into(), ask.into()],
  )
  .await?;

  Ok(())
}

/// Whether a seat may ask for work of its own: switched on, free here, able to be used now, of a place, not at
/// rest, and not held back by its engine serving all of its runs at once (docs/role-agents.md, 「A seat at
/// rest」, and docs/agent-control.md, 「A seat whose engine is full asks for nothing」).
pub fn may_ask(standing: &Standing, agent: &RoleAgent) -> bool {
  standing.free_agent(agent)
    && agent.place.is_some()
    && !agent.rest
    && !standing.limited.contains(&agent.name)
}

/// What holds an item from being asked about now, where it is held at all: another seat's open ask, or the
/// `wait` answer its orderer or the supervisor gave it. One answer spares the same question from every seat.
pub fn held_by(item: &Open, ask: Option<&Ask>) -> Option<(&'static str, String)> {
  if let Some(ask) = ask {
    return Some(match ask.state.as_str() {
      "refused" => (
        CODE_LAUNCH,
        format!(
          "the seat {} asked for it and the answer could not be taken: {}",
          ask.agent,
          ask.why.as_deref().unwrap_or_default()
        ),
      ),
      _ => (
        CODE_ANSWER,
        format!("the seat {} asks for it, waiting on the supervisor's answer", ask.agent),
      ),
    });
  }

  let why = item.waiting_why.as_deref()?;
  let waits = item.waiting_for.clone();

  Some((
    CODE_WAIT,
    match waits.is_empty() {
      true => why.to_owned(),
      false => format!("{why}; waits for {}", waits_said(&waits)),
    },
  ))
}

/// The item `agent` would ask about now: the top of its place, in the queue's order, that it could take and that
/// nothing holds (docs/agent-control.md, 「A free seat asks for the top item of its place」).
pub fn top_item<'a>(
  standing: &Standing,
  agent: &RoleAgent,
  items: &'a [Open],
  held: &BTreeMap<i64, Ask>,
) -> Option<&'a Open> {
  let place = agent.place.as_deref()?;

  let mut askable: Vec<&Open> = items
    .iter()
    .filter(|item| item.queue == place && standing.could_take(agent, item))
    .collect();

  askable.sort_by_key(|item| item.ordered());
  askable.into_iter().find(|item| held_by(item, held.get(&item.id)).is_none())
}

/// The whole of one look at the take: every open ask whose item or seat moved is taken back, every one still
/// standing is kept told, every wait whose named thing has come is taken off its item, and every seat that may ask
/// is given the top item of its place.
pub async fn pass(
  db: &DatabaseConnection,
  vars: &BTreeMap<String, String>,
  standing: &Standing,
  now: i64,
) -> Result<(), String> {
  let Some(service) = JobService::of(vars) else { return Ok(()) };

  let asks = open(db).await.map_err(|why| why.detail)?;
  let mut held = holding(db, now).await.map_err(|why| why.detail)?;
  let items: BTreeMap<i64, &Open> = standing.open.iter().map(|item| (item.id, item)).collect();
  let seats: BTreeMap<&str, &RoleAgent> =
    standing.agents.iter().map(|agent| (agent.name.as_str(), agent)).collect();
  let asking: BTreeSet<&str> = asks.iter().map(|ask| ask.agent.as_str()).collect();

  for ask in &asks {
    let item = items.get(&ask.item).copied();
    let seat = seats.get(ask.agent.as_str()).copied();
    let moved = item.is_none_or(|item| item.queue != ask.place);
    let gone = seat.is_none_or(|seat| seat.place.as_deref() != Some(ask.place.as_str()));

    if !moved && !gone {
      if now - ask.told_at >= QUEUE_IDLE.ask_again_seconds.saturating_mul(1000) {
        tell(db, vars, &service, ask, seat, item).await?;
      }

      continue;
    }

    withdraw(
      db,
      vars,
      &service,
      ask,
      "the item was taken, changed state or was put on hold, or the seat moved",
    )
    .await?;
    held.remove(&ask.item);
  }

  for id in ends_over(db, &service, standing, now).await? {
    println!("queue: item #{id} has waited for what its answer named, and is asked about again");
  }

  if Receiver::of(vars).is_none() {
    return Ok(());
  }

  for agent in standing.agents.iter().filter(|agent| may_ask(standing, agent)) {
    if asking.contains(agent.name.as_str()) {
      continue;
    }

    let Some(item) = top_item(standing, agent, &standing.open, &held) else { continue };

    match asked(db, vars, &service, agent, item, now).await {
      Ok(ask) => {
        held.insert(ask.item, ask);
      }
      Err(why) => eprintln!("queue: the seat {} did not ask for item #{}: {why}", agent.name, item.id),
    }
  }

  Ok(())
}

/// The ask put in `agent`'s name over `item`: the job service's question the supervisor answers alone, and the
/// notice of it owed to the item's orderer. A question whose notice reached nobody is closed `unsent` and its ask
/// taken back, so no item stands asked about that nobody was told of.
async fn asked(
  db: &DatabaseConnection,
  vars: &BTreeMap<String, String>,
  service: &JobService,
  agent: &RoleAgent,
  item: &Open,
  now: i64,
) -> Result<Ask, String> {
  let orderer = service.orderer_of(&item.as_item()).await?;
  let said =
    order(db, service, agent, item, orderer.ordered_by.as_deref().unwrap_or_default(), None).await?;
  let question = service
    .ask(&json!({
      "askerName": agent.name,
      "itemId": item.id,
      "addressee": "supervisor",
      "supervisorOnly": true,
      "toldByAsker": true,
      "text": said,
      "choices": choices(),
    }))
    .await?;
  let ask = put(db, item.id, &agent.name, &item.queue, question, now)
    .await
    .map_err(|why| why.detail)?;

  if let Err(why) = tell(db, vars, service, &ask, Some(agent), Some(item)).await {
    service.close_unsent(question).await;
    let_go(db, ask.id, Some("the notice reached nobody"), now)
      .await
      .map_err(|why| why.detail)?;

    return Err(why);
  }

  println!("queue: the seat {} asks for item #{} (question {question})", agent.name, item.id);

  Ok(ask)
}

/// The notice of an ask: one while it stands open, replaced and never added to.
async fn tell(
  db: &DatabaseConnection,
  vars: &BTreeMap<String, String>,
  service: &JobService,
  ask: &Ask,
  agent: Option<&RoleAgent>,
  item: Option<&Open>,
) -> Result<(), String> {
  let (Some(agent), Some(item)) = (agent, item) else { return Ok(()) };
  let orderer = service.orderer_of(&item.as_item()).await?;
  let said = order(
    db,
    service,
    agent,
    item,
    orderer.ordered_by.as_deref().unwrap_or_default(),
    Some(ask.question),
  )
  .await?;
  let notice = Notice::instruction(
    json!({
      "room": orderer.room,
      "said": { "order": job_notices::told("queue-ask", said) },
      "agentName": orderer.ordered_by,
      "sort": "job",
      "kind": ask.owed(),
      "summary": format!("The seat {} asks for item #{}", agent.name, item.id),
      "run": Value::Null,
    }),
    Keep::Kept,
  )
  .marked(ask.question.to_string());

  outbox::owe(db, vars, notice).await?;
  retold(db, ask.id, crate::now_ms()).await.map_err(|why| why.detail)?;

  Ok(())
}

/// The sentence an ask is put with: what the seat is, what the item is, what else of its repository runs, what its
/// engine serves at once, and what the item already waits for (docs/agent-control.md, 「What an ask carries」).
async fn order(
  db: &DatabaseConnection,
  service: &JobService,
  agent: &RoleAgent,
  item: &Open,
  ordered_by: &str,
  question: Option<i64>,
) -> Result<String, String> {
  let repository = item.assignee.clone().unwrap_or_else(|| "none named".to_owned());
  let limit = match crate::watches::availability::road_limit(db, agent).await {
    Ok(Some((model, most, runs))) => format!("{model}: {runs} of {most} runs at once"),
    _ => "no limit of its own".to_owned(),
  };
  let work_order = match service.work_order(item.id).await? {
    Some(order) => format!("saved, {} steps", order["steps"].as_array().map_or(0, Vec::len)),
    None => "none saved: the job runs on its brief alone".to_owned(),
  };

  Ok(fill_marks(
    &QUEUE_IDLE.ask_order,
    &[
      ("agent", &agent.name),
      ("role", &agent.role),
      ("provider", agent.provider.as_deref().unwrap_or_default()),
      ("model", agent.model.as_deref().unwrap_or_default()),
      ("place", &item.queue),
      ("item", &item.id.to_string()),
      ("title", &item.title),
      ("priority", &item.priority.to_string()),
      ("position", &item.position.to_string()),
      ("orderer", ordered_by),
      ("repository", &repository),
      ("work_order", &work_order),
      ("running", &running_jobs(db, &repository, item.id).await?),
      ("limit", &limit),
      ("waiting", &waiting_said(item)),
      (
        "asked",
        &question.map_or_else(|| "being put now".to_owned(), |asked| format!("#{asked}")),
      ),
    ],
  ))
}

fn waiting_said(item: &Open) -> String {
  match item.waiting_why.as_deref() {
    Some(why) if item.waiting_for.is_empty() => why.to_owned(),
    Some(why) => format!("{why}; waits for {}", waits_said(&item.waiting_for)),
    None => "nothing".to_owned(),
  }
}

/// The jobs of `repository` that run now, the item's own left out.
async fn running_jobs(db: &DatabaseConnection, repository: &str, item: i64) -> Result<String, String> {
  let rows = all(
    db,
    r#"SELECT "id", "item_agent", "state" FROM "jobs"
       WHERE "state" IN ('starting', 'running', 'reviewing') AND "repository_name" = $1 AND "item_id" <> $2
       ORDER BY "id""#,
    vec![repository.into(), item.into()],
  )
  .await
  .map_err(|why| why.detail)?;
  let lines: Vec<String> = rows
    .iter()
    .filter_map(|row| {
      Some(fill_marks(
        &QUEUE_IDLE.ask_running_job,
        &[
          ("job", &row.try_get::<i64>("", "id").ok()?.to_string()),
          ("agent", &row.try_get::<Option<String>>("", "item_agent").ok()?.unwrap_or_default()),
          ("state", &row.try_get::<String>("", "state").ok()?),
        ],
      ))
    })
    .collect();

  Ok(if lines.is_empty() { "nothing".to_owned() } else { lines.join("\n") })
}

/// An ask taken back, with its question and its notice.
async fn withdraw(
  db: &DatabaseConnection,
  vars: &BTreeMap<String, String>,
  service: &JobService,
  ask: &Ask,
  why: &str,
) -> Result<(), String> {
  service.withdraw(ask.question).await;
  outbox::let_go(db, vars, &ask.owed()).await?;
  let_go(db, ask.id, Some(why), crate::now_ms()).await.map_err(|why| why.detail)?;
  println!("queue: the seat {}'s ask for item #{} is taken back: {why}", ask.agent, ask.item);

  Ok(())
}

/// The answer an ask got. `start` runs the item on the seat at once; `wait` leaves it where it stands in the order,
/// with its reason and what it waits for; an answer that cannot be taken is refused with the sentence that says
/// why, and the item stays in the order to be asked about again once the span an unanswered ask is told of over has
/// passed. Called as the job service tells that its question was settled.
pub async fn answered(
  db: &DatabaseConnection,
  vars: &BTreeMap<String, String>,
  front: &Arc<Front>,
  service: &JobService,
  question: i64,
  choice: &str,
  said: Option<&str>,
) -> Result<bool, String> {
  let now = crate::now_ms();
  let Some(ask) = by_question(db, question).await.map_err(|why| why.detail)? else {
    return Ok(false);
  };

  if ask.state != "open" {
    return Ok(false);
  }

  outbox::let_go(db, vars, &ask.owed()).await?;
  settled(db, question, choice, said, now).await.map_err(|why| why.detail)?;
  let seat = crate::role_agents::named(db, &ask.agent).await.map_err(|why| why.detail)?;

  match choice {
    START => started(db, vars, front, service, &ask, seat.as_ref(), now).await,
    WAIT => waited(db, vars, service, &ask, seat.as_ref(), said.unwrap_or_default(), now).await,
    _ => refused(db, vars, service, &ask, "the answer gives neither start nor wait", now).await,
  }
}

/// The `start` answer carried out on the seat the ask named and no other.
async fn started(
  db: &DatabaseConnection,
  vars: &BTreeMap<String, String>,
  front: &Arc<Front>,
  service: &JobService,
  ask: &Ask,
  seat: Option<&RoleAgent>,
  now: i64,
) -> Result<bool, String> {
  let Some(seat) = seat.filter(|seat| seat.place.as_deref() == Some(ask.place.as_str())) else {
    return refused(db, vars, service, ask, "the seat no longer belongs to this place", now).await;
  };

  if !seat.enabled {
    return refused(db, vars, service, ask, "the seat is switched off", now).await;
  }

  let Some(item) = service.item(ask.item).await? else {
    return refused(db, vars, service, ask, "the item is gone", now).await;
  };

  if item["state"] != "open" {
    return refused(db, vars, service, ask, "the item is no longer open to be taken", now).await;
  }

  match launched(service, front, seat, &item).await {
    Ok(()) => {
      carried(db, ask.id, outcome::LAUNCHED, None, now).await.map_err(|why| why.detail)?;
      println!("queue: item #{} launched on {}: the supervisor answered start", ask.item, seat.name);

      Ok(true)
    }
    Err(why) => refused(db, vars, service, ask, &why, now).await,
  }
}

/// The `wait` answer taken: its reason and what it names go on the item, and no seat asks about it until that has
/// come. An answer naming a thing that has already come, an item that is not there, or a wait naming nothing while
/// nothing of the item's repository or of its seat runs is refused with the sentence that says so, so an answer
/// never loops.
async fn waited(
  db: &DatabaseConnection,
  vars: &BTreeMap<String, String>,
  service: &JobService,
  ask: &Ask,
  seat: Option<&RoleAgent>,
  said: &str,
  now: i64,
) -> Result<bool, String> {
  let (why, named) = match said.split_once('\n') {
    Some((why, parts)) => (why.trim().to_owned(), waits_of(parts)),
    None => (said.trim().to_owned(), Vec::new()),
  };

  if why.is_empty() {
    return refused(db, vars, service, ask, "a wait names why the item waits", now).await;
  }

  for part in &named {
    if let Wait::ItemEnd(id) | Wait::ItemDeploy(id) = part
      && service.item(*id).await?.is_none()
    {
      let said = format!("the answer named item #{id}, which the job service does not hold");

      return refused(db, vars, service, ask, &said, now).await;
    }

    if wait_come(db, service, part, now).await? {
      let said = format!("the answer named {}, which has already come", part.said());

      return refused(db, vars, service, ask, &said, now).await;
    }
  }

  let repository = service
    .item(ask.item)
    .await?
    .and_then(|item| item["assigneeName"].as_str().filter(|name| !name.is_empty()).map(str::to_owned));

  if named.is_empty()
    && !running(db, repository.as_deref(), seat.map(|seat| seat.name.as_str()), None).await?
  {
    return refused(
      db,
      vars,
      service,
      ask,
      "a wait naming nothing waits for a job of the item's repository or of its seat to end, and none runs: name \
       what it waits for, or when it is asked about again",
      now,
    )
    .await;
  }

  service
    .merge_labels(ask.item, &json!({ WAITING_WHY_LABEL: why, WAITING_FOR_LABEL: kept(&named) }))
    .await?;
  carried(db, ask.id, outcome::WAITING, Some(&why), now).await.map_err(|why| why.detail)?;
  println!("queue: item #{} waits, on the supervisor's answer: {why}", ask.item);

  Ok(true)
}

/// The answer could not be taken: the ask records the sentence, the supervisor is told it, and the item stays in
/// the order to be asked about again.
async fn refused(
  db: &DatabaseConnection,
  vars: &BTreeMap<String, String>,
  service: &JobService,
  ask: &Ask,
  said: &str,
  now: i64,
) -> Result<bool, String> {
  carried(db, ask.id, outcome::REFUSED, Some(said), now).await.map_err(|why| why.detail)?;

  if let Ok(orderer) = service.orderer_of(&json!({ "id": ask.item })).await {
    let notice = Notice::instruction(
      json!({
        "room": orderer.room,
        "said": {
          "order": job_notices::told(
            "queue-ask-refused",
            format!(
              "The seat {} asked for item #{} and the answer could not be taken: {said}. The item keeps its place \
               in the order and is asked about again.",
              ask.agent, ask.item
            ),
          ),
        },
        "agentName": orderer.ordered_by,
        "sort": "job",
        "kind": format!("{ASK_OWED}{}@{}", ask.item, ask.agent),
        "summary": format!("The answer for item #{} could not be taken", ask.item),
        "run": Value::Null,
      }),
      Keep::Once,
    );

    outbox::owe(db, vars, notice).await?;
  }

  println!("queue: item #{}: the answer could not be taken: {said}", ask.item);

  Ok(true)
}

/// Whether one named thing has come — or can never come any more, which ends the wait the same way, so no item
/// waits for a thing that will not happen.
async fn wait_come(
  db: &DatabaseConnection,
  service: &JobService,
  part: &Wait,
  now: i64,
) -> Result<bool, String> {
  match part {
    Wait::At(at) => Ok(*at <= now),
    Wait::Seat(seat) => {
      let Some(held) = crate::role_agents::named(db, seat).await.map_err(|why| why.detail)? else {
        return Ok(true);
      };

      Ok(
        !held.enabled
          || crate::agent_capacity::carried(db, Some(seat))
            .await
            .map(|carries| carries.takes_more(seat))
            .unwrap_or(true),
      )
    }
    Wait::ItemEnd(id) => Ok(match service.item(*id).await?.as_ref() {
      None => true,
      Some(item) if ended(item) => true,
      Some(_) => job_ended(db, *id).await?,
    }),
    Wait::ItemDeploy(id) => {
      let Some(item) = service.item(*id).await? else { return Ok(true) };

      // Dropped, it can never go live: the wait ends the same way. Merged and still waiting for its batch
      // deployment, it has not gone live yet. Any other state, it has not come to its close at all.
      Ok(item["state"] == "dropped" || (item["state"] == "merged" && !awaiting_deploy(&item)))
    }
  }
}

/// Whether the item stands at an end: `done`, `dropped` or `merged`.
fn ended(item: &Value) -> bool {
  matches!(item["state"].as_str(), Some("done") | Some("dropped") | Some("merged"))
}

/// Whether a job of the item has ended: the other way its `end` comes, whichever of the two comes first.
async fn job_ended(db: &DatabaseConnection, item: i64) -> Result<bool, String> {
  Ok(
    one(
      db,
      r#"SELECT count(*) AS "count" FROM "jobs" WHERE "item_id" = $1 AND "state" IN ('ended', 'stopped')"#,
      vec![item.into()],
    )
    .await
    .map_err(|why| why.detail)?
    .and_then(|row| row.try_get::<i64>("", "count").ok())
    .unwrap_or_default()
      > 0,
  )
}

/// Whether a merged item's commit still waits for its repository's batch deployment.
fn awaiting_deploy(item: &Value) -> bool {
  crate::watches::queue_idle::merged_awaiting_deploy(item)
}

/// The waits that have come to an end, their two labels taken off their items: an item every named thing has come
/// for, or one whose wait named nothing and has seen a job of its repository or of the seat its `agent` label
/// names end since the item last changed. A `waiting-why` written by hand with nothing named reads the same way.
async fn ends_over(
  db: &DatabaseConnection,
  service: &JobService,
  standing: &Standing,
  now: i64,
) -> Result<Vec<i64>, String> {
  let mut ended = Vec::new();

  for item in standing.open.iter().filter(|item| item.waiting_why.is_some()) {
    let over = match item.waiting_for.is_empty() {
      true => running(db, item.assignee.as_deref(), item.agent.as_deref(), Some(item.changed_at)).await?,
      false => {
        let mut left = false;

        for part in &item.waiting_for {
          if !wait_come(db, service, part, now).await? {
            left = true;
            break;
          }
        }

        !left
      }
    };

    if !over {
      continue;
    }

    service
      .merge_labels(item.id, &json!({ WAITING_WHY_LABEL: Value::Null, WAITING_FOR_LABEL: Value::Null }))
      .await?;
    ended.push(item.id);
  }

  Ok(ended)
}

/// Whether a job of the item's repository, or of `seat`, runs now — or, where `since` names a moment, ended at or
/// after it: the whole of what a wait that names nothing waits for.
async fn running(
  db: &DatabaseConnection,
  repository: Option<&str>,
  seat: Option<&str>,
  since: Option<i64>,
) -> Result<bool, String> {
  // Where a moment is named the question is what has ended since it; where none is, what runs now.
  let lived = match since {
    Some(_) => r#""ended_at" >= $1"#,
    None => r#""state" IN ('starting', 'running', 'reviewing')"#,
  };
  let held = one(
    db,
    &format!(
      r#"SELECT count(*) AS "count" FROM "jobs"
         WHERE {lived}
           AND (COALESCE($2, '') = '' OR "repository_name" = $2)
           AND (COALESCE($3, '') = '' OR "item_agent" = $3)"#
    ),
    vec![
      since.unwrap_or_default().into(),
      repository.unwrap_or_default().to_owned().into(),
      seat.unwrap_or_default().to_owned().into(),
    ],
  )
  .await
  .map_err(|why| why.detail)?;

  Ok(held.and_then(|held| held.try_get::<i64>("", "count").ok()).unwrap_or_default() > 0)
}

/// The lease, the checkout and the job of `item`, on `seat` alone, in the order a launch handed over by hand takes
/// them, with the item read from the job service itself (docs/agent-control.md, 「The answer `start` is carried
/// out by the agency」).
async fn launched(
  service: &JobService,
  front: &Arc<Front>,
  seat: &RoleAgent,
  item: &Value,
) -> Result<(), String> {
  let id = item["id"].as_i64().ok_or("the item carries no number")?;
  let assignee = item["assigneeName"].as_str().filter(|name| !name.is_empty());
  let holder = assignee.unwrap_or(seat.name.as_str()).to_owned();
  let queue = item["queueName"].as_str().unwrap_or_default().to_owned();
  let lease = service
    .lease(
      &json!({ "queueName": queue, "itemId": id, "holderName": holder, "ttlMs": LEASE_TTL_MS }),
      &format!("item #{id}"),
    )
    .await?
    .ok_or_else(|| format!("item #{id} was taken by another hand first"))?;
  let lease_id = lease["id"].as_i64().ok_or("the lease came back with no number")?;

  if let Err(why) = taken_up(service, front, seat, item, lease_id, &holder).await {
    // The item is held no longer, whatever stopped the launch: an answer that was not carried out never leaves a
    // lease behind, and the item is asked about again once the span has passed.
    service.give_back(lease_id).await;

    return Err(why);
  }

  Ok(())
}

/// The checkout and the run of an item whose lease the take holds. Where either is refused — the machine's room
/// held (`machine-room-held`), the repository's base or a slot gone (`checkout-held`), a road or a login missing,
/// or an answer that was not read at all — the checkout is lent no longer before the sentence is given back, so a
/// launch that never started leaves neither a lease nor a slot behind.
async fn taken_up(
  service: &JobService,
  front: &Arc<Front>,
  seat: &RoleAgent,
  item: &Value,
  lease_id: i64,
  holder: &str,
) -> Result<(), String> {
  let id = item["id"].as_i64().ok_or("the item carries no number")?;
  let held = job_item(service, item, &seat.name).await?;
  let assignment = match front
    .posted("/assignments", &json!({ "item": id, "holder": holder, "role": seat.role }))
    .await
  {
    Ok(assignment) => assignment,
    Err(why) => return Err(refused_to_launch(id, seat, why)),
  };
  let assignment_id = assignment["id"].as_i64().ok_or("the assignment came back with no number")?;

  match front
    .posted(
      "/jobs",
      &json!({
        "assignmentId": assignment_id,
        "itemId": id,
        "leaseId": lease_id,
        "holderName": holder,
        "item": held,
      }),
    )
    .await
  {
    Ok(_) => Ok(()),
    Err(why) => {
      released(front, assignment_id).await;

      Err(refused_to_launch(id, seat, why))
    }
  }
}

/// A route of this server's own boundary refused the launch: its sentence, with the code it answered by where it
/// carries one, so the supervisor is told which rule stopped it.
fn refused_to_launch(item: i64, seat: &RoleAgent, why: crate::control::Refused) -> String {
  let said = match why.code {
    Some(code) => format!("{} ({code})", why.error),
    None => why.error,
  };

  format!("item #{item} was not launched on {}: {said}", seat.name)
}

/// The checkout a launch took up is lent no longer, so its slot and its path stand free for the next launch. Where
/// even that is refused, the fact is said on its own: the lease beneath it is still given back.
async fn released(front: &Arc<Front>, assignment: i64) {
  if let Err(why) = front
    .patched(&format!("/assignments/{assignment}"), &json!({ "state": "released" }))
    .await
  {
    eprintln!(
      "queue: the assignment {assignment} of a launch that never started was not released: {}",
      why.error
    );
  }
}

/// The item as a launch hands it over: its title, its brief, its saved work order, its notes, its labels with its
/// `agent` label set to the seat the answer named so the run goes out on that one alone, its scope and its
/// repository — read from the job service itself, so a job the queue took starts on the same thing a job handed
/// over by hand starts on.
pub async fn job_item(service: &JobService, item: &Value, seat: &str) -> Result<Value, String> {
  let id = item["id"].as_i64().ok_or("the item carries no number")?;
  let mut labels: BTreeMap<String, String> = item["labels"]
    .as_object()
    .into_iter()
    .flat_map(|held| held.iter())
    .filter_map(|(key, value)| Some((key.clone(), value.as_str()?.to_owned())))
    .collect();

  labels.insert("agent".to_owned(), seat.to_owned());
  labels.remove("model");

  Ok(json!({
    "title": item["title"].as_str().unwrap_or_default(),
    "brief": item["brief"].as_str().unwrap_or_default(),
    "workOrder": service.work_order(id).await?,
    "notes": service.notes(id).await?,
    "labels": labels,
    "scope": item["scope"],
    "assigneeName": item["assigneeName"],
  }))
}

/// The ask the supervisor has let stand is put to the same supervisor again, in the one notice the room already
/// holds: the question's due time is the job service's clock, and the notice is replaced on the take's own span,
/// so a supervisor inside one long turn is told once and not every minute. True where the question was an ask, so
/// the caller owes no notice of its own (docs/agent-control.md, 「The ask is put again」).
pub async fn retold_now(
  db: &DatabaseConnection,
  vars: &BTreeMap<String, String>,
  service: &JobService,
  question: i64,
) -> Result<bool, String> {
  let Some(ask) = by_question(db, question).await.map_err(|why| why.detail)? else {
    return Ok(false);
  };

  if ask.state != "open" {
    return Ok(true);
  }

  if crate::now_ms() - ask.told_at < QUEUE_IDLE.ask_again_seconds.saturating_mul(1000) {
    return Ok(true);
  }

  let seat = crate::role_agents::named(db, &ask.agent).await.map_err(|why| why.detail)?;
  let item = service
    .item(ask.item)
    .await?
    .as_ref()
    .and_then(|item| crate::watches::queue_idle::open_of(item, false));

  tell(db, vars, service, &ask, seat.as_ref(), item.as_ref()).await?;

  Ok(true)
}

/// One look at the take on its own clock: the queue read afresh and every seat given its turn at asking. Answers
/// and the queue's own changes move the take at once, through the job service's events; this is what catches what
/// none of them reached, a seat that freed when its last job ended above all.
pub async fn look(ground: &Arc<crate::places::Ground>) -> Result<(), String> {
  let vars = ground.vars();
  let Some(service) = JobService::of(vars) else { return Ok(()) };

  let open = crate::watches::queue_idle::open_items(&service).await?;
  let mut standing = crate::watches::queue_idle::held(&ground.db, open).await.map_err(|why| why.detail)?;
  let reading = crate::watches::availability::read(
    &ground.db,
    &ground.roots.data,
    &standing.agents,
    &standing.carrying,
  )
  .await;

  standing.unusable = reading.unusable.clone();
  standing.limited = reading.limited.clone();
  standing.asks = holding(&ground.db, crate::now_ms()).await.map_err(|why| why.detail)?;

  pass(&ground.db, vars, &standing, crate::now_ms()).await
}
