//! What an item's orderer is told of a change in the queue (docs/agent-control.md, 「An item's change is told to
//! its orderer」): each an order under the sort `job` in the orderer's room, with a kind and an event of its row
//! and the item's or the question's number, owed in agency's outbox (`crate::outbox`), which tells the receiver.

use std::collections::{BTreeMap, BTreeSet};

use policy::fill_marks;
use policy::job_notices::JOB_NOTICES;
use serde_json::{Value, json};

use crate::outbox::{self, Keep, Notice};
use crate::queue::orderer::{JobService, Orderer};
use crate::watches::closes::Close;

/// An instruction for an orderer: an order under the sort `job` in its room, the owner's private room where it
/// names none, of the row `event` about `number`, so a newer one of the same kind replaces one still pending.
pub fn instruction(event: &str, number: i64, orderer: &Orderer, summary: String, order: String) -> Value {
  let order = told(event, order, orderer.room);

  // The supervisor that ordered the item the room was found on, as a job's end names it: the receiver keeps it
  // where it answers the room and gives the room's voice otherwise.
  json!({
    "room": orderer.room,
    "said": { "order": order },
    "agentName": orderer.ordered_by,
    "sort": "job",
    "kind": format!("{event}:{number}"),
    "summary": summary,
    "events": [format!("{event}:#{number}")],
    "run": Value::Null,
  })
}

/// The minute the standing was read, as its heading says it.
pub fn minute(at: i64) -> String {
  chrono::DateTime::from_timestamp_millis(at)
    .map(|moment| moment.with_timezone(&chrono::Local).format("%H:%M").to_string())
    .unwrap_or_default()
}

/// The queue's standing as a minute pass read it (docs/agent-control.md, 「The queue's standing, and which notices
/// carry it」): its lines above the waiting items, their heading last, the line of each waiting item an orderer
/// could move in the queue's order, the line counting the items their own orderer let wait, and the held items.
#[derive(Clone, Debug, Default)]
pub struct Catalogue {
  pub lines: Vec<String>,
  pub waiting: Vec<String>,
  pub counted: Vec<String>,
  /// The held items' lines, their heading first; empty where none is held.
  pub held: Vec<String>,
}

impl Catalogue {
  /// The standing as a notice carries it whole: every listable waiting item where `most` is none, else the first
  /// `most` and a line counting the rest of them where some are left out.
  pub fn text(&self, most: Option<usize>) -> String {
    self.render(most).join("\n")
  }

  /// The standing's lines, its heading first: the idle agents, the agents that cannot be used now, the heading over
  /// the waiting items, those items, the count of what `most` left out, the count of the items their own
  /// orderer let wait, and every held item under its heading.
  fn render(&self, most: Option<usize>) -> Vec<String> {
    let words = &JOB_NOTICES.catalogue;
    let shown = most.unwrap_or(usize::MAX).min(self.waiting.len());
    let mut lines = self.lines.clone();

    if self.waiting.is_empty() {
      lines.push(words.waiting_none.clone());
    }

    lines.extend(self.waiting[..shown].iter().cloned());

    if shown < self.waiting.len() {
      let left = self.waiting.len() - shown;

      lines.push(fill_marks(&words.left_out, &[("n", &left.to_string())]));
    }

    lines.extend(self.counted.iter().cloned());
    lines.extend(self.held.iter().cloned());
    lines
  }
}

/// What one room has been read of the standing under one kind of notice, and when: the room's run of that kind, so
/// a later notice of it says only what has moved since (docs/agent-control.md, 「The queue's standing, and which
/// notices carry it」).
struct Carried {
  at: i64,
  lines: BTreeSet<String>,
}

/// How long one room's run of one kind of notice holds, in milliseconds.
fn run_ms() -> i64 {
  i64::try_from(JOB_NOTICES.catalogue.run_seconds.saturating_mul(1000)).unwrap_or(i64::MAX / 2)
}

/// Whether a notice of `event` carries the queue's standing at all: the policy names the kinds that do, and a kind
/// it names nothing carries none.
fn carries(event: &str) -> bool {
  JOB_NOTICES.catalogue.carries.iter().any(|kind| kind == event)
}

/// The settings a carried standing is cut by: how long it is carried, in milliseconds, and the most waiting items
/// it lists, none for every one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CatalogueSettings {
  pub fresh_ms: i64,
  pub most: Option<usize>,
}

impl CatalogueSettings {
  /// The settings in force, read from the store (crate::notice_settings).
  pub async fn read(db: &impl sea_orm::ConnectionTrait) -> Self {
    use crate::notice_settings::{STANDING_FRESH_SECONDS, STANDING_MOST_ITEMS};

    Self {
      fresh_ms: STANDING_FRESH_SECONDS.millis(db).await,
      most: STANDING_MOST_ITEMS
        .in_force(db)
        .await
        .map(|most| usize::try_from(most).unwrap_or(usize::MAX)),
    }
  }
}

impl Default for CatalogueSettings {
  fn default() -> Self {
    Self {
      fresh_ms: i64::try_from(JOB_NOTICES.catalogue.fresh_seconds.saturating_mul(1000)).unwrap_or(i64::MAX),
      most: None,
    }
  }
}

// The queue's standing as the minute pass last read it, and when, which the notices that carry one set under their
// order while it is fresh; the settings it is cut by, as the store last answered them; and what each room has
// already been read of it under each kind of notice, which lets a later notice say the change alone.
static CATALOGUE: std::sync::Mutex<Option<(i64, Catalogue)>> = std::sync::Mutex::new(None);
static CATALOGUE_SETTINGS: std::sync::Mutex<Option<CatalogueSettings>> = std::sync::Mutex::new(None);
static CATALOGUE_RUNS: std::sync::Mutex<BTreeMap<(Option<i64>, String), Carried>> =
  std::sync::Mutex::new(BTreeMap::new());

/// The queue's standing the minute pass read at `at`, in epoch milliseconds, kept for the notices that follow.
pub fn hold_catalogue(at: i64, catalogue: Catalogue) {
  *CATALOGUE.lock().unwrap_or_else(std::sync::PoisonError::into_inner) = Some((at, catalogue));
}

/// The settings the standing is cut by read from the store and kept for the notices that follow: by every minute
/// pass, and by `PATCH /settings` as it changes one, so a change holds from the next notice.
pub async fn read_catalogue_settings(db: &impl sea_orm::ConnectionTrait) {
  let read = CatalogueSettings::read(db).await;

  *CATALOGUE_SETTINGS.lock().unwrap_or_else(std::sync::PoisonError::into_inner) = Some(read);
}

/// A queue notice's order as it goes to the orderer in `room`: its next step under it, by its event's kind, and the
/// queue's standing under that where its kind carries one (docs/agent-control.md, 「Every queue notice says its
/// next step」 and 「The queue's standing, and which notices carry it」).
pub fn told(event: &str, order: String, room: Option<i64>) -> String {
  let order = match JOB_NOTICES.next.get(event) {
    Some(next) => format!("{order}\n{next}"),
    None => order,
  };

  match standing(event, room, crate::now_ms()) {
    Some(held) => format!("{order}\n\n{held}"),
    None => order,
  }
}

/// The standing to set under a notice of `event` owed to `room`, where the standing held is no older than its
/// freshness at `now` and the kind carries one at all; none otherwise.
pub fn standing(event: &str, room: Option<i64>, now: i64) -> Option<String> {
  if !carries(event) {
    return None;
  }
  let held = CATALOGUE.lock().unwrap_or_else(std::sync::PoisonError::into_inner).clone();
  let settings = CATALOGUE_SETTINGS
    .lock()
    .unwrap_or_else(std::sync::PoisonError::into_inner)
    .unwrap_or_default();

  match held {
    Some((at, catalogue)) if now.saturating_sub(at) <= settings.fresh_ms => {
      Some(carried_in(room, event, catalogue.render(settings.most), at, now))
    }
    _ => None,
  }
}

/// The standing to read to `room` under `event`, against what was read there last under that kind: the standing
/// whole where the room has no run of it, else only the lines the room has not been read there before, or the one
/// line saying nothing moved. Either way what the room has now been read stands as its own.
pub fn carried_in(room: Option<i64>, event: &str, lines: Vec<String>, read_at: i64, now: i64) -> String {
  let words = &JOB_NOTICES.catalogue;
  let key = (room, event.to_owned());
  // The heading says when the standing was read, so it stands apart from the lines compared: every other line of
  // what the room has been read before is what this notice does not read to it again.
  let body: Vec<String> = lines.split_first().map_or(Vec::new(), |(_, body)| body.to_vec());
  let known = CATALOGUE_RUNS
    .lock()
    .unwrap_or_else(std::sync::PoisonError::into_inner)
    .get(&key)
    .filter(|run| now.saturating_sub(run.at) <= run_ms())
    .map(|run| run.lines.clone());
  let text = match known {
    None => lines.join("\n"),
    Some(known) => {
      let heading = fill_marks(&words.changed_heading, &[("at", &minute(read_at))]);
      let moved: Vec<String> = body.iter().filter(|line| !known.contains(*line)).cloned().collect();

      match moved.is_empty() {
        true => format!("{heading}\n{}", words.changed_none),
        false => std::iter::once(heading).chain(moved).collect::<Vec<_>>().join("\n"),
      }
    }
  };
  let mut runs = CATALOGUE_RUNS.lock().unwrap_or_else(std::sync::PoisonError::into_inner);

  runs.retain(|_, run| now.saturating_sub(run.at) <= run_ms());
  runs.insert(
    key,
    Carried {
      at: now,
      lines: body.into_iter().collect(),
    },
  );
  text
}

fn title_of(item: &Value) -> &str {
  item["title"].as_str().unwrap_or_default()
}

fn id_of(item: &Value) -> i64 {
  item["id"].as_i64().unwrap_or_default()
}

/// An open item in a queue that gives no lease.
pub fn paused(item: i64, title: &str, queue: &str, orderer: &Orderer) -> Value {
  let number = item.to_string();
  let order =
    fill_marks(&JOB_NOTICES.paused_order, &[("item", &number), ("title", title), ("queue", queue)]);

  instruction(
    "item-queue-paused",
    item,
    orderer,
    format!("Item #{item} waits on its paused queue"),
    order,
  )
}

/// An open item whose assignee no checkout agency holds is of.
pub fn unlaunchable(item: i64, title: &str, assignee: &str, orderer: &Orderer) -> Value {
  let number = item.to_string();
  let order = fill_marks(
    &JOB_NOTICES.unlaunchable_order,
    &[("item", &number), ("title", title), ("assignee", assignee)],
  );

  instruction("item-unlaunchable", item, orderer, format!("Item #{item} names no repository"), order)
}

/// An item whose `agent` label no launch takes: none named, one the agency does not register, one switched off,
/// or one no job can run on.
pub fn agent_refused(item: i64, title: &str, label: &str, why: &str, orderer: &Orderer) -> Value {
  let number = item.to_string();
  let order = fill_marks(
    &JOB_NOTICES.agent_order,
    &[("item", &number), ("title", title), ("label", label), ("why", why)],
  );

  instruction(
    "item-agent-refused",
    item,
    orderer,
    format!("Item #{item} names no agent a job can run on"),
    order,
  )
}

/// An open item whose `role` label names no role agency holds, with the roles it holds.
pub fn role_unknown(item: i64, title: &str, label: &str, roles: &[String], orderer: &Orderer) -> Value {
  let number = item.to_string();
  let roles = roles.join(", ");
  let order = fill_marks(
    &JOB_NOTICES.role_order,
    &[("item", &number), ("title", title), ("label", label), ("roles", &roles)],
  );

  instruction(
    "item-role-unknown",
    item,
    orderer,
    format!("Item #{item} names no role agency holds"),
    order,
  )
}

/// An open item no launch takes for its model (docs/repositories.md, 「An agent an item names」): its role, its
/// model and the role's agents with their roads, and `untaken`, the agents of the role on that model that its
/// launch may not take, a line each with why, empty where no agent of the role runs the model at all.
pub fn no_candidate(
  item: i64,
  title: &str,
  role: &str,
  model: &str,
  agents: &str,
  untaken: &str,
  orderer: &Orderer,
) -> Value {
  let number = item.to_string();
  let (wording, heading) = if untaken.is_empty() {
    (
      &JOB_NOTICES.no_candidate_order,
      format!("Item #{item} names a model no {role} agent runs"),
    )
  } else {
    (
      &JOB_NOTICES.no_candidate_untaken_order,
      format!("Item #{item} names a model whose {role} agents its launch may not take"),
    )
  };
  let order = fill_marks(
    wording,
    &[
      ("item", &number),
      ("title", title),
      ("model", model),
      ("role", role),
      ("agents", agents),
      ("untaken", untaken),
    ],
  );

  instruction("item-no-candidate", item, orderer, heading, order)
}

/// An item moved while a job of agency's still runs on it: held, dropped, merged or leased by another holder.
pub fn moved(item: &Value, job: i64, worker: &str, orderer: &Orderer) -> Value {
  let id = id_of(item);
  let number = id.to_string();
  let job = job.to_string();
  let state = moved_state(item);
  let merged = item["mergedInto"]
    .as_i64()
    .map(|into| format!(" into item #{into}"))
    .unwrap_or_default();
  let order = fill_marks(
    &JOB_NOTICES.moved_order,
    &[
      ("item", &number),
      ("title", title_of(item)),
      ("state", &state),
      ("merged", &merged),
      ("job", &job),
      ("worker", worker),
    ],
  );

  instruction(
    "item-moved-under-job",
    id,
    orderer,
    format!("Item #{id} moved under its running job"),
    order,
  )
}

/// The state a moved item is told in: its own, or leased by another holder where a lease of another stands.
pub fn moved_state(item: &Value) -> String {
  match item["state"].as_str().unwrap_or("gone") {
    "leased" | "open" => "leased by another holder".to_owned(),
    state => state.to_owned(),
  }
}

/// An item moved to done by a caller other than its orderer.
pub fn closed(item: &Value, by: &str, orderer: &Orderer) -> Value {
  let id = id_of(item);
  let number = id.to_string();
  let order =
    fill_marks(&JOB_NOTICES.closed_order, &[("item", &number), ("title", title_of(item)), ("by", by)]);

  instruction("item-closed", id, orderer, format!("Item #{id} was closed by {by}"), order)
}

/// An item opened, or its lease moved, by somebody other than its orderer (docs/agent-control.md, 「An item opened,
/// or its lease moved, by somebody else is told to its orderer」): `event` the kind, `was` the state it left and `by`
/// who moved it.
pub fn item_moved(item: &Value, event: &str, was: &str, by: &str, orderer: &Orderer) -> Value {
  let id = id_of(item);
  let words = match (event, item["state"].as_str()) {
    ("item-opened", _) => &JOB_NOTICES.opened_order,
    ("item-lease-expired", _) => &JOB_NOTICES.lease_expired_order,
    (_, Some("leased")) => &JOB_NOTICES.lease_taken_order,
    _ => &JOB_NOTICES.lease_given_order,
  };
  let order =
    fill_marks(words, &[("item", &id.to_string()), ("title", title_of(item)), ("by", by), ("was", was)]);

  instruction(event, id, orderer, format!("Item #{id} moved from {was}"), order)
}

/// The moments a held item's hold waits for, each as `waited_moment` gives it, joined by a semicolon; empty where
/// its hold names none (the job service's `docs/api.md`, Items, 「What a hold waits for」).
pub fn waited_moments(item: &Value) -> String {
  item["hold"]["waitsFor"]
    .as_array()
    .into_iter()
    .flatten()
    .map(|wait| {
      let until = wait["until"].as_str().unwrap_or_default();
      let outcome = wait["outcome"].as_str().unwrap_or("waiting");

      fill_marks(
        &JOB_NOTICES.waited_moment,
        &[
          ("item", &wait["item"].as_i64().unwrap_or_default().to_string()),
          ("until", JOB_NOTICES.wait_until.get(until).map_or(until, String::as_str)),
          ("outcome", JOB_NOTICES.wait_outcome.get(outcome).map_or(outcome, String::as_str)),
        ],
      )
    })
    .collect::<Vec<_>>()
    .join("; ")
}

/// A held item every moment its hold waits for has ended for, as the job service's `item.wait-ended` event carries
/// it (docs/agent-control.md, 「An item's change is told to its orderer」).
pub fn wait_ended(item: &Value, orderer: &Orderer) -> Value {
  let id = id_of(item);
  let order = fill_marks(
    &JOB_NOTICES.wait_ended_order,
    &[
      ("item", &id.to_string()),
      ("title", title_of(item)),
      ("reason", item["hold"]["reason"].as_str().unwrap_or_default()),
      ("waited", &waited_moments(item)),
    ],
  );

  instruction("item-wait-ended", id, orderer, format!("Item #{id} waits on nothing more"), order)
}

/// The commits an item's closes merged, each waiting for its repository's batch deployment, `waiting` the closes
/// that wait (docs/agent-control.md, 「An item's change is told to its orderer」). A close that names no repository
/// is of the item's own.
pub fn awaits_deploy(item: &Value, waiting: &[Close], orderer: &Orderer) -> Value {
  let id = id_of(item);
  let number = id.to_string();
  let commits: Vec<&str> = waiting.iter().filter_map(Close::waiting).collect();
  let merged = waiting
    .iter()
    .filter_map(|close| {
      let repository = close
        .repository
        .as_deref()
        .or_else(|| item["assigneeName"].as_str())
        .unwrap_or("the host");

      Some(fill_marks(
        &JOB_NOTICES.merged_commit,
        &[("commit", close.waiting()?), ("repository", repository)],
      ))
    })
    .collect::<Vec<_>>()
    .join("; ");
  let order = fill_marks(
    &JOB_NOTICES.deploy_order,
    &[("item", &number), ("title", title_of(item)), ("merged", &merged)],
  );

  instruction(
    "item-awaits-deploy",
    id,
    orderer,
    format!("Item #{id} waits to go live: {}", commits.join(", ")),
    order,
  )
}

/// A deployment that ended without going live (docs/agent-control.md, 「A deployment that did not go live is
/// told」), for the orderer of the waiting `items` it carries, with the last lines of its unit's `journal`: an order
/// under the sort `job` of its own kind for the run's unit, an event for each item it carries, or one naming none.
pub fn deploy_failed(
  failure: &crate::watches::deploy_failures::Failure,
  items: &[Value],
  journal: &[String],
  orderer: &Orderer,
) -> Value {
  let event = crate::watches::deploy_failures::FAILED_EVENT;
  let listed = match items.is_empty() {
    true => JOB_NOTICES.deploy_failed_no_items.clone(),
    false => items
      .iter()
      .map(|item| {
        fill_marks(
          &JOB_NOTICES.deploy_failed_item,
          &[("item", &id_of(item).to_string()), ("title", title_of(item))],
        )
      })
      .collect::<Vec<_>>()
      .join("; "),
  };
  let commit = failure.commit.get(..12).unwrap_or(&failure.commit);
  let order = fill_marks(
    &JOB_NOTICES.deploy_failed_order,
    &[
      ("repository", &failure.repository),
      ("commit", commit),
      ("unit", &failure.unit),
      ("outcome", &failure.outcome),
      ("stage", failure.stage.as_deref().unwrap_or(&JOB_NOTICES.deploy_no_stage)),
      ("reason", failure.reason.as_deref().unwrap_or(&JOB_NOTICES.deploy_no_reason)),
      ("items", &listed),
      ("journal", &journal.join("\n")),
    ],
  );
  let events: Vec<String> = match items.is_empty() {
    true => vec![event.to_owned()],
    false => items.iter().map(|item| format!("{event}:#{}", id_of(item))).collect(),
  };

  json!({
    "room": orderer.room,
    "said": { "order": told(event, order, orderer.room) },
    "agentName": Value::Null,
    "sort": "job",
    "kind": format!("{event}:{}", failure.unit),
    "summary": format!("The deployment of {} at {commit} did not go live", failure.repository),
    "events": events,
    "run": Value::Null,
  })
}

/// How a deployment told by `deploy_moved` stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Moved<'a> {
  /// It was first seen running.
  Started,
  /// It put its commit live.
  Live,
  /// It laid nothing down, since the commit live, named here, already contains its own.
  Unchanged(&'a str),
}

/// A deployment that started, went live or laid nothing down (docs/agent-control.md, 「A deployment's start and its
/// end are told」), for the orderer of the waiting `items` it carries, none for the owner's private room: an order
/// under the sort `job` of its own kind for the run's unit, an event for each item it carries, or one of its kind
/// where it carries none. One that laid nothing down is told under the event of one that went live, its commit
/// being served, in words of its own. `flushed` says the deploy queue's flush started it.
pub fn deploy_moved(
  repository: &str,
  commit: &str,
  unit: &str,
  flushed: bool,
  moved: Moved<'_>,
  items: &[Value],
  orderer: &Orderer,
) -> Value {
  let (event, words) = match moved {
    Moved::Live => ("deploy-live", &JOB_NOTICES.deploy_live_order),
    Moved::Unchanged(_) => ("deploy-live", &JOB_NOTICES.deploy_unchanged_order),
    Moved::Started => ("deploy-started", &JOB_NOTICES.deploy_started_order),
  };
  let listed = match items.is_empty() {
    true => JOB_NOTICES.deploy_failed_no_items.clone(),
    false => items
      .iter()
      .map(|item| {
        fill_marks(
          &JOB_NOTICES.deploy_failed_item,
          &[("item", &id_of(item).to_string()), ("title", title_of(item))],
        )
      })
      .collect::<Vec<_>>()
      .join("; "),
  };
  let commit = commit.get(..12).unwrap_or(commit);
  let live = match moved {
    Moved::Unchanged(live) => live.get(..12).unwrap_or(live),
    Moved::Live | Moved::Started => "",
  };
  let by = if flushed { JOB_NOTICES.deploy_by_flush.as_str() } else { "" };
  let order = fill_marks(
    words,
    &[
      ("repository", repository),
      ("commit", commit),
      ("live", live),
      ("unit", unit),
      ("by", by),
      ("items", &listed),
    ],
  );
  let events: Vec<String> = match items.is_empty() {
    true => vec![event.to_owned()],
    false => items.iter().map(|item| format!("{event}:#{}", id_of(item))).collect(),
  };
  let summary = match moved {
    Moved::Live => format!("{repository} went live at {commit}"),
    Moved::Unchanged(_) => {
      format!("{repository} unchanged: {live}, the commit live, already contains {commit}")
    }
    Moved::Started => format!("A deployment of {repository} at {commit} started"),
  };

  json!({
    "room": orderer.room,
    "said": { "order": told(event, order, orderer.room) },
    "agentName": Value::Null,
    "sort": "job",
    "kind": format!("{event}:{unit}"),
    "summary": summary,
    "events": events,
    "run": Value::Null,
  })
}

/// Commits waiting for `repository`'s batch deployment that are not going live (docs/agent-control.md, 「The deploy
/// queue is flushed every hour」), for the orderer in `room` of the waiting `items`: an order under the sort `job` of
/// the kind `event` for the repository, an event for each item, its summary `summary`.
pub fn deploy_stalled(
  event: &str,
  repository: &str,
  summary: &str,
  order: &str,
  items: &[i64],
  room: Option<i64>,
) -> Value {
  json!({
    "room": room,
    "said": { "order": told(event, order.to_owned(), room) },
    "agentName": Value::Null,
    "sort": "job",
    "kind": format!("{event}:{repository}"),
    "summary": summary,
    "events": items.iter().map(|item| format!("{event}:#{item}")).collect::<Vec<_>>(),
    "run": Value::Null,
  })
}

/// A run's question, for the orderer to put to the owner.
pub fn question(question: &Value, orderer: &Orderer) -> Value {
  question_told(question, orderer, &JOB_NOTICES.question_order)
}

fn question_told(question: &Value, orderer: &Orderer, words: &str) -> Value {
  let id = id_of(question);
  let number = id.to_string();
  let item = question["itemId"]
    .as_i64()
    .map(|item| item.to_string())
    .unwrap_or_else(|| "none".to_owned());
  let choices = choices_of(question);
  let order = fill_marks(
    words,
    &[
      ("question", &number),
      ("item", &item),
      ("text", question["text"].as_str().unwrap_or_default()),
      ("choices", if choices.is_empty() { "an open answer" } else { &choices }),
    ],
  );

  instruction("question-awaits-answer", id, orderer, format!("Question #{id} awaits the owner"), order)
}

fn choices_of(question: &Value) -> String {
  question["choices"]
    .as_array()
    .into_iter()
    .flatten()
    .filter_map(|choice| {
      choice
        .as_str()
        .map(str::to_owned)
        .or_else(|| choice["label"].as_str().map(str::to_owned))
    })
    .collect::<Vec<_>>()
    .join(" / ")
}

/// A job waiting for a road or a slot, with why.
pub fn waiting(item: i64, worker: &str, why: &str, orderer: &Orderer) -> Value {
  let number = item.to_string();
  let order =
    fill_marks(&JOB_NOTICES.waiting_order, &[("item", &number), ("worker", worker), ("why", why)]);

  instruction("job-waiting", item, orderer, format!("The job of item #{item} waits"), order)
}

/// An ended job's item still leased, not closed.
pub fn awaits_close(item: i64, lease: i64, orderer: &Orderer) -> Value {
  let number = item.to_string();
  let lease = lease.to_string();
  let order = fill_marks(&JOB_NOTICES.close_order, &[("item", &number), ("lease", &lease)]);

  instruction("job-awaits-close", item, orderer, format!("Item #{item} awaits its close"), order)
}

/// A person's question still open past its due time, told to the orderer of the item it was asked on.
pub fn question_due(question: &Value, orderer: &Orderer) -> Value {
  let id = id_of(question);
  let number = id.to_string();
  let item = question["itemId"].as_i64().map_or_else(|| "none".to_owned(), |item| item.to_string());
  let choices = choices_of(question);
  // The supervisor's own wait passed once: it is told to settle it or put it to the owner; a person's question is
  // put to him again.
  let held = question["addressee"] == "supervisor";
  let order = fill_marks(
    if held {
      &JOB_NOTICES.question_due_supervisor_order
    } else {
      &JOB_NOTICES.question_due_order
    },
    &[
      ("question", &number),
      ("item", &item),
      ("asker", question["askerName"].as_str().unwrap_or("a run")),
      ("text", question["text"].as_str().unwrap_or_default()),
      ("choices", if choices.is_empty() { "an open answer" } else { &choices }),
    ],
  );

  let kind = if held { "job-question-due-supervisor" } else { "job-question-due" };

  instruction(kind, id, orderer, format!("Question #{id} is past its due time"), order)
}

/// A question its due time passed on with no answer, settled on its recommendation, told to the orderer of the
/// item it was asked on: the settling reply's answer, its `choice` where it named one of the choices and its
/// `text` otherwise, and the recommendation's reason; the item as the question names it, none where the service
/// no longer holds it.
pub fn question_settled(reply: &Value, question: Option<&Value>, orderer: &Orderer) -> Value {
  let id = reply["questionId"].as_i64().unwrap_or_default();
  let number = id.to_string();
  let answer = match reply["choice"].as_str() {
    Some(choice) if !choice.is_empty() => choice.to_owned(),
    _ => reply["text"].as_str().unwrap_or_default().to_owned(),
  };
  let item = question
    .and_then(|question| question["itemId"].as_i64())
    .map(|item| fill_marks(&JOB_NOTICES.question_settled_item, &[("item", &item.to_string())]))
    .unwrap_or_default();
  let order = fill_marks(
    &JOB_NOTICES.question_settled_order,
    &[
      ("question", &number),
      ("item", &item),
      ("answer", &answer),
      ("why", reply["why"].as_str().unwrap_or_default()),
    ],
  );

  instruction(
    "job-question-settled",
    id,
    orderer,
    format!("Question #{id} was settled on its recommendation"),
    order,
  )
}

/// Whether a job's end is a failure the owning account's private room is told of as well: its outcome `failed` or
/// `blocked`, its orderer a room of its own.
pub fn owner_hears_failure(member: &Value, orderer: &Orderer) -> bool {
  orderer.room.is_some() && matches!(member["outcome"].as_str(), Some("failed" | "blocked"))
}

/// A job that failed in `room`, told in `owner_room`, the private room of the account it belongs to, or where the
/// receiver places it where that is none.
pub fn failed(member: &Value, room: Option<i64>, owner_room: Option<i64>) -> Value {
  let item = member["itemId"].as_i64().unwrap_or_default();
  let order = fill_marks(
    &JOB_NOTICES.failed_order,
    &[
      ("job", &member["id"].as_i64().unwrap_or_default().to_string()),
      ("item", &item.to_string()),
      ("worker", member["workerName"].as_str().unwrap_or_default()),
      ("outcome", member["outcome"].as_str().unwrap_or_default()),
      ("room", &room.map_or_else(|| "none".to_owned(), |room| room.to_string())),
    ],
  );

  instruction(
    "job-failed",
    item,
    &Orderer {
      room: owner_room,
      ..Orderer::default()
    },
    format!("The job of item #{item} failed"),
    order,
  )
}

/// A job's wait owed to its item's orderer as it begins (「A job's wait is told as it begins」), the orderer read as
/// a job's end reads it, so a job service that does not answer sends it to the room the job was launched for; a
/// deployment naming no job service or no receiver tells nothing, and a notice the store would not take is said
/// and fails nothing.
pub async fn tell_waiting(
  db: &sea_orm::DatabaseConnection,
  vars: &BTreeMap<String, String>,
  member: &Value,
  why: &str,
) {
  let (Some(_), Some(_)) = (JobService::of(vars), outbox::Receiver::of(vars)) else {
    return;
  };
  let item = member["itemId"].as_i64().unwrap_or_default();
  let worker = member["workerName"].as_str().unwrap_or_default();

  if item <= 0 {
    return;
  }

  let orderer = crate::job_end::orderer(vars, member).await;

  match outbox::owe(db, vars, Notice::instruction(waiting(item, worker, why, &orderer), Keep::Once)).await {
    Ok(()) => {
      println!("job of item #{item}: its wait owed to its orderer");

      if let Err(why) = store::run(
        db,
        r#"UPDATE "jobs" SET "wait_unowed_at" = NULL WHERE "id" = $1"#,
        vec![member["id"].as_i64().unwrap_or_default().into()],
      )
      .await
      {
        eprintln!("job of item #{item}: its wait was not marked owed: {}", why.detail);
      }
    }
    Err(why) => eprintln!("job of item #{item}: its wait was not owed: {why}"),
  }
}

/// A job standing `starting` past the policy's span, with what it waits for as it stands now.
pub fn starting_long(item: i64, worker: &str, minutes: i64, why: &str, orderer: &Orderer) -> Value {
  let order = fill_marks(
    &JOB_NOTICES.starting_order,
    &[
      ("item", &item.to_string()),
      ("worker", worker),
      ("minutes", &minutes.to_string()),
      ("why", why),
    ],
  );

  instruction(
    "job-starting-long",
    item,
    orderer,
    format!("The job of item #{item} stays starting"),
    order,
  )
}

/// Every job of an item standing `starting` past `starting_seconds` whose orderer was not told so yet, told once
/// (docs/agent-control.md, 「A job that stays starting is told once more」). Answers how many were told.
pub async fn long_starts(
  db: &sea_orm::DatabaseConnection,
  vars: &BTreeMap<String, String>,
) -> Result<usize, String> {
  if JobService::of(vars).is_none() || outbox::Receiver::of(vars).is_none() {
    return Ok(0);
  }

  let now = crate::now_ms();
  let span = crate::notice_settings::STARTING_SECONDS.millis(db).await;
  let rows = store::all(
    db,
    r#"SELECT "id", "started_at", "held_for" FROM "jobs" WHERE "state" = 'starting' AND "item_id" > 0
         AND "start_told_at" IS NULL AND "started_at" <= $1 ORDER BY "id""#,
    vec![(now - span).into()],
  )
  .await
  .map_err(|why| why.detail)?;
  let mut told = 0;

  for row in rows {
    let id: i64 = row.try_get("", "id").map_err(|why| why.to_string())?;
    let started: i64 = row.try_get("", "started_at").map_err(|why| why.to_string())?;
    let held: Option<String> = row.try_get("", "held_for").map_err(|why| why.to_string())?;
    let (member, _) = crate::control::work::job(db, id).await.map_err(|why| why.error)?;
    let item = member["itemId"].as_i64().unwrap_or_default();
    let worker = member["workerName"].as_str().unwrap_or_default();
    let why = held.unwrap_or_else(|| JOB_NOTICES.starting_unsaid.clone());
    let orderer = crate::job_end::orderer(vars, &member).await;
    let notice = starting_long(item, worker, (now - started) / 60_000, &why, &orderer);

    match outbox::owe(db, vars, Notice::instruction(notice, Keep::Once)).await {
      Ok(()) => {
        store::run(
          db,
          r#"UPDATE "jobs" SET "start_told_at" = $1 WHERE "id" = $2"#,
          vec![now.into(), id.into()],
        )
        .await
        .map_err(|why| why.detail)?;
        println!("job of item #{item}: its long start owed to its orderer");
        told += 1;
      }
      Err(why) => eprintln!("job of item #{item}: its long start was not owed: {why}"),
    }
  }

  Ok(told)
}

/// The waits no notice is owed for yet, owed (docs/agent-control.md, 「An item's change is told to its orderer」):
/// each job still waiting, of an item, whose wait began at least `owe_grace_seconds` ago and was not owed — a stop
/// of agency's cut it off, or the store refused it. Answers how many were owed.
pub async fn unowed_waits(
  db: &sea_orm::DatabaseConnection,
  vars: &BTreeMap<String, String>,
) -> Result<usize, String> {
  if JobService::of(vars).is_none() || outbox::Receiver::of(vars).is_none() {
    return Ok(0);
  }

  let grace = crate::notice_settings::NOTICE_OWE_GRACE_SECONDS.millis(db).await;
  let rows = store::all(
    db,
    r#"SELECT "id", "held_for" FROM "jobs" WHERE "held_for" IS NOT NULL AND "wait_unowed_at" <= $1
         AND "item_id" > 0 AND "state" IN ('starting', 'running', 'reviewing')
       ORDER BY "id""#,
    vec![(crate::now_ms() - grace).into()],
  )
  .await
  .map_err(|why| why.detail)?;
  let mut owed = 0;

  for row in rows {
    let id: i64 = row.try_get("", "id").map_err(|why| why.to_string())?;
    let why: String = row.try_get("", "held_for").map_err(|why| why.to_string())?;
    let (member, _) = crate::control::work::job(db, id).await.map_err(|why| why.error)?;

    tell_waiting(db, vars, &member, &why).await;
    println!("job {id}: its wait owed, no notice of it having been written");
    owed += 1;
  }

  Ok(owed)
}

/// Every job's long wait told again and raised (docs/agent-control.md, 「A long wait is told again and raised」): the
/// moment each present wait began marked as its `heldFor` is first seen and cleared once it is cleared; each job
/// still waiting `wait_retell_seconds` after its wait was last told told to its orderer again, and each that has
/// waited `wait_raise_seconds` told once to the owner's private room. Answers how many were told.
pub async fn long_waits(
  db: &sea_orm::DatabaseConnection,
  vars: &BTreeMap<String, String>,
) -> Result<usize, String> {
  if JobService::of(vars).is_none() || outbox::Receiver::of(vars).is_none() {
    return Ok(0);
  }

  let now = crate::now_ms();
  let fault = |why: store::Fault| why.detail;

  store::run(
    db,
    r#"UPDATE "jobs" SET "wait_since" = $1 WHERE "held_for" IS NOT NULL AND "wait_since" IS NULL
         AND "state" IN ('starting', 'running', 'reviewing')"#,
    vec![now.into()],
  )
  .await
  .map_err(fault)?;
  store::run(
    db,
    r#"UPDATE "jobs" SET "wait_since" = NULL, "wait_told_at" = NULL, "wait_raised_at" = NULL
       WHERE "wait_since" IS NOT NULL
         AND ("held_for" IS NULL OR "state" NOT IN ('starting', 'running', 'reviewing'))"#,
    vec![],
  )
  .await
  .map_err(fault)?;

  let retell = now - crate::notice_settings::WAIT_RETELL_SECONDS.millis(db).await;
  let raise = now - crate::notice_settings::WAIT_RAISE_SECONDS.millis(db).await;
  let rows = store::all(
    db,
    r#"SELECT "id", "held_for", "wait_since", "wait_told_at", "wait_raised_at" FROM "jobs"
       WHERE "wait_since" IS NOT NULL AND "item_id" > 0 AND "wait_unowed_at" IS NULL
         AND (COALESCE("wait_told_at", "wait_since") <= $1 OR ("wait_raised_at" IS NULL AND "wait_since" <= $2))
       ORDER BY "id""#,
    vec![retell.into(), raise.into()],
  )
  .await
  .map_err(fault)?;
  let mut told = 0;

  for row in rows {
    let read = |why: sea_orm::DbErr| why.to_string();
    let id: i64 = row.try_get("", "id").map_err(read)?;
    let why: String = row.try_get("", "held_for").map_err(read)?;
    let since: i64 = row.try_get("", "wait_since").map_err(read)?;
    let last: Option<i64> = row.try_get("", "wait_told_at").map_err(read)?;
    let raised: Option<i64> = row.try_get("", "wait_raised_at").map_err(read)?;
    let (member, _) = crate::control::work::job(db, id).await.map_err(|why| why.error)?;
    let item = member["itemId"].as_i64().unwrap_or_default();
    let worker = member["workerName"].as_str().unwrap_or_default();
    let minutes = ((now - since) / 60_000).to_string();
    let marks = [
      ("item", item.to_string()),
      ("worker", worker.to_owned()),
      ("minutes", minutes),
      ("why", why),
    ];
    let marks: Vec<(&str, &str)> = marks.iter().map(|(key, value)| (*key, value.as_str())).collect();

    if last.unwrap_or(since) <= retell {
      let orderer = crate::job_end::orderer(vars, &member).await;
      let order = fill_marks(&JOB_NOTICES.waiting_again_order, &marks);
      let notice =
        instruction("job-waiting", item, &orderer, format!("The job of item #{item} still waits"), order);

      outbox::owe(db, vars, Notice::instruction(notice, Keep::Once)).await?;
      store::run(
        db,
        r#"UPDATE "jobs" SET "wait_told_at" = $1 WHERE "id" = $2"#,
        vec![now.into(), id.into()],
      )
      .await
      .map_err(fault)?;
      println!("job of item #{item}: its long wait owed to its orderer again");
      told += 1;
    }

    if raised.is_none() && since <= raise {
      let order = fill_marks(&JOB_NOTICES.waiting_long_order, &marks);
      let notice = instruction(
        "job-waiting-long",
        item,
        &Orderer::default(),
        format!("The job of item #{item} has waited long"),
        order,
      );

      outbox::owe(db, vars, Notice::instruction(notice, Keep::Once)).await?;
      store::run(
        db,
        r#"UPDATE "jobs" SET "wait_raised_at" = $1 WHERE "id" = $2"#,
        vec![now.into(), id.into()],
      )
      .await
      .map_err(fault)?;
      println!("job of item #{item}: its long wait raised to the owner");
      told += 1;
    }
  }

  Ok(told)
}

/// Every job's review long waited told again, raised, and past its park span given up (docs/job-review.md,
/// 「The checks」): the moment each present review wait began with no turn running marked and cleared once the
/// review moves, each job still so waiting `review_retell_seconds` after its wait was last told told to its
/// orderer again, each that has waited `review_raise_seconds` told once to the owner's private room as well, and
/// each that has waited `review_park_seconds` gives its checkout up, its review parked so it holds no seat, and
/// its orderer told `job-review-held` to hand the turn it waits on. Answers how many were told.
pub async fn long_reviews(
  db: &sea_orm::DatabaseConnection,
  vars: &BTreeMap<String, String>,
) -> Result<usize, String> {
  let can_tell = JobService::of(vars).is_some() && outbox::Receiver::of(vars).is_some();

  if !can_tell {
    eprintln!("queue: a review's long wait is not told: no job service or no receiver is named");
  }

  let now = crate::now_ms();
  let fault = |why: store::Fault| why.detail;
  // The review waits for a turn agency itself owes: the close's, the stage on the live system's, or the check due
  // to its orderer. A turn going out is no wait of this clock; an owner's question and a review parked on one are
  // a wait that keeps its moment but is told to nobody again.
  const STANDING: &str = r#""state" = 'reviewing' AND "review_turn" IS NULL
         AND ("review_check" IS NOT NULL OR COALESCE("review_waits" IN ('close', 'live'), false)
              OR "review_question" IS NOT NULL)"#;
  const TOLD: &str = r#""review_question" IS NULL AND "review_parked" = false"#;

  store::run(
    db,
    &format!(r#"UPDATE "jobs" SET "review_since" = $1 WHERE {STANDING} AND "review_since" IS NULL"#),
    vec![now.into()],
  )
  .await
  .map_err(fault)?;
  store::run(
    db,
    &format!(
      r#"UPDATE "jobs" SET "review_since" = NULL, "review_told_at" = NULL, "review_wait_raised_at" = NULL
         WHERE "review_since" IS NOT NULL AND NOT ({STANDING})"#
    ),
    vec![],
  )
  .await
  .map_err(fault)?;
  store::run(
    db,
    &format!(
      r#"UPDATE "jobs" SET "review_told_at" = NULL, "review_wait_raised_at" = NULL
         WHERE ("review_told_at" IS NOT NULL OR "review_wait_raised_at" IS NOT NULL) AND NOT ({TOLD})"#
    ),
    vec![],
  )
  .await
  .map_err(fault)?;

  let retell = now - crate::notice_settings::REVIEW_RETELL_SECONDS.millis(db).await;
  let raise = now - crate::notice_settings::REVIEW_RAISE_SECONDS.millis(db).await;
  let park = now - crate::notice_settings::REVIEW_PARK_SECONDS.millis(db).await;
  let rows = store::all(
    db,
    r#"SELECT "id", "item_id", "worker_name", "assignment_id", "review_since", "review_told_at",
              "review_wait_raised_at", "review_check", "review_waits", "review_stage", "review_round"
       FROM "jobs"
       WHERE "review_since" IS NOT NULL AND "item_id" > 0 AND "state" = 'reviewing'
         AND "review_question" IS NULL AND "review_parked" = false
         AND (COALESCE("review_told_at", "review_since") <= $1
              OR ("review_wait_raised_at" IS NULL AND "review_since" <= $2)
              OR "review_since" <= $3)
       ORDER BY "id""#,
    vec![retell.into(), raise.into(), park.into()],
  )
  .await
  .map_err(fault)?;
  let mut told = 0;

  for row in rows {
    let read = |why: sea_orm::DbErr| why.to_string();
    let id: i64 = row.try_get("", "id").map_err(read)?;
    let item: i64 = row.try_get("", "item_id").map_err(read)?;
    let worker: String = row.try_get("", "worker_name").map_err(read)?;
    let assignment: Option<i64> = row.try_get("", "assignment_id").map_err(read)?;
    let since: i64 = row.try_get("", "review_since").map_err(read)?;
    let last: Option<i64> = row.try_get("", "review_told_at").map_err(read)?;
    let raised: Option<i64> = row.try_get("", "review_wait_raised_at").map_err(read)?;
    let check: Option<String> = row.try_get("", "review_check").map_err(read)?;
    let waits: Option<String> = row.try_get("", "review_waits").map_err(read)?;
    let stage: Option<i64> = row.try_get("", "review_stage").map_err(read)?;
    let round: i64 = row.try_get("", "review_round").map_err(read)?;
    let why = match waits.as_deref() {
      Some("close") => JOB_NOTICES.review_why_close.clone(),
      Some("live") => JOB_NOTICES.review_why_live.clone(),
      _ if check.is_some() => JOB_NOTICES.review_why_check.clone(),
      _ => JOB_NOTICES.review_why_unsaid.clone(),
    };
    let minutes = (now - since) / 60_000;
    let marks = [
      ("job", id.to_string()),
      ("item", item.to_string()),
      ("worker", worker.clone()),
      ("minutes", minutes.to_string()),
      ("why", why),
    ];
    let marks: Vec<(&str, &str)> = marks.iter().map(|(key, value)| (*key, value.as_str())).collect();

    // A review that never moves past its park span holds no seat: its checkout is given up and its review parked,
    // so the next turn it is handed takes them again (docs/job-review.md, 「The checks」). The seat is given back
    // where a job waits for that agent, and the orderer is told so the turn the review waits on can be handed.
    if since <= park {
      if let Some(assignment) = assignment
        && let Err(why) = store::run(
          db,
          r#"UPDATE "assignments" SET "state" = 'released', "changed_at" = $1
             WHERE "id" = $2 AND "state" IN ('held', 'running')"#,
          vec![now.into(), assignment.into()],
        )
        .await
      {
        eprintln!("job {id}: its checkout {worker} was not given up: {}", why.detail);
        continue;
      }

      store::run(db, r#"UPDATE "jobs" SET "review_parked" = true WHERE "id" = $1"#, vec![id.into()])
        .await
        .map_err(fault)?;
      crate::job_review_moves::moved(db, id, crate::job_review_moves::GAVE_UP, "agency", stage, round)
        .await;
      println!("job {id}: gave its checkout {worker} up while its review waited {minutes} minutes");
      told += 1;

      if can_tell {
        let (member, _) = crate::control::work::job(db, id).await.map_err(|why| why.error)?;
        let orderer = crate::job_end::orderer(vars, &member).await;
        let order = fill_marks(&JOB_NOTICES.review_held_order, &marks);
        let notice = instruction(
          "job-review-held",
          item,
          &orderer,
          format!("The job of item #{item} gave its checkout up"),
          order,
        );

        match outbox::owe(db, vars, Notice::instruction(notice, Keep::Once)).await {
          Ok(()) => println!("job of item #{item}: its checkout given up owed to its orderer"),
          Err(why) => eprintln!("job of item #{item}: its checkout given up was not owed: {why}"),
        }
      }

      continue;
    }

    if !can_tell {
      continue;
    }

    let (member, _) = crate::control::work::job(db, id).await.map_err(|why| why.error)?;

    if last.unwrap_or(since) <= retell {
      let orderer = crate::job_end::orderer(vars, &member).await;
      let order = fill_marks(&JOB_NOTICES.review_waiting_order, &marks);
      let notice = instruction(
        "job-review-waiting",
        item,
        &orderer,
        format!("The job of item #{item} stands under review with no turn running"),
        order,
      );

      match outbox::owe(db, vars, Notice::instruction(notice, Keep::Once)).await {
        Ok(()) => {
          store::run(
            db,
            r#"UPDATE "jobs" SET "review_told_at" = $1 WHERE "id" = $2"#,
            vec![now.into(), id.into()],
          )
          .await
          .map_err(fault)?;
          crate::job_review_moves::moved(db, id, crate::job_review_moves::RETOLD, "agency", stage, round)
            .await;
          println!("job of item #{item}: its long review owed to its orderer again");
          told += 1;
        }
        Err(why) => eprintln!("job of item #{item}: its long review was not owed: {why}"),
      }
    }

    if raised.is_none() && since <= raise {
      let order = fill_marks(&JOB_NOTICES.review_waiting_long_order, &marks);
      let notice = instruction(
        "job-review-waiting-long",
        item,
        &Orderer::default(),
        format!("The job of item #{item} has stood under review long"),
        order,
      );

      outbox::owe(db, vars, Notice::instruction(notice, Keep::Once)).await?;
      store::run(
        db,
        r#"UPDATE "jobs" SET "review_wait_raised_at" = $1 WHERE "id" = $2"#,
        vec![now.into(), id.into()],
      )
      .await
      .map_err(fault)?;
      crate::job_review_moves::moved(db, id, crate::job_review_moves::RAISED, "agency", stage, round).await;
      println!("job of item #{item}: its long review raised to the owner");
      told += 1;
    }
  }

  Ok(told)
}

/// A job whose first turn went out on `road` told to its orderer (docs/agent-control.md, 「A job's start is told to
/// its orderer」); a deployment naming no job service or no receiver tells nothing, and a notice the store would not
/// take is said and fails nothing.
pub async fn tell_started(
  db: &sea_orm::DatabaseConnection,
  vars: &BTreeMap<String, String>,
  member: &Value,
  road: &str,
) {
  let (Some(_), Some(_)) = (JobService::of(vars), outbox::Receiver::of(vars)) else {
    return;
  };
  let item = member["itemId"].as_i64().unwrap_or_default();

  if item <= 0 {
    return;
  }

  let minutes = (crate::now_ms() - member["startedAt"].as_i64().unwrap_or_else(crate::now_ms)) / 60_000;
  let order = fill_marks(
    &JOB_NOTICES.started_order,
    &[
      ("item", &item.to_string()),
      ("worker", member["workerName"].as_str().unwrap_or_default()),
      (
        "agent",
        member["agentName"]
          .as_str()
          .unwrap_or_else(|| member["workerName"].as_str().unwrap_or_default()),
      ),
      ("road", road),
      ("minutes", &minutes.max(0).to_string()),
    ],
  );
  let orderer = crate::job_end::orderer(vars, member).await;
  let notice =
    instruction("job-started", item, &orderer, format!("The job of item #{item} started"), order);

  match outbox::owe(db, vars, Notice::instruction(notice, Keep::Once)).await {
    Ok(()) => println!("job of item #{item}: its start owed to its orderer"),
    Err(why) => eprintln!("job of item #{item}: its start was not owed: {why}"),
  }
}
