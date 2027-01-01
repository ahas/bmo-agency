//! The one road resolution (docs/provider-order.md, 「Whether a road can answer」): the one place that decides
//! where a supervisor's or a role's run goes out now. The row's own order is walked from the top; every
//! provider of it answers for itself whether it can answer now — the owner's switch, its presence on this
//! machine, its balance and its logins — and whether it has quota above the row's share, each out of its own
//! member, and the first that can carries the run on the model, effort and thinking its entry names, on the
//! first login with quota where the provider holds logins. A row the owner forced a provider on walks that
//! provider alone. A run whose caller fixes its road — an item's model, a repository's pin, a run of a role
//! that follows the supervisor asking it, a native co-worker on its caller's provider, a session's named road — walks that
//! road alone. A road walked alone is waited for while it cannot answer, never left. The resolution knows no
//! provider by name. A move off the top of the order, a return to it and an order that cannot answer at all
//! are each published once, as the facts of `road.changed` (docs/api.md, 「Events」).

use harness_providers::{Machine, Provider};
use policy::fill_marks;
use policy::roads::ROADS;
use serde::{Deserialize, Serialize};
use usage_windows::Slot;

use crate::control::claude_accounts::{self, Judging, moment_words};
use crate::control::harness;
use crate::events::Event;
use crate::now_ms;
use crate::order::{self, Entry, Order};
use crate::places::Ground;
use crate::queue::settings;
use crate::repositories::Pin;
use crate::supply::Shortfall;

/// The row a run is of: a supervisor or a role, by name.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Row<'a> {
  Supervisor(&'a str),
  Role(&'a str),
}

impl Row<'_> {
  /// The row's name.
  pub fn name(&self) -> &str {
    match self {
      Self::Supervisor(name) | Self::Role(name) => name,
    }
  }

  // The key what is kept of its road stands under.
  fn kept_key(&self) -> String {
    match self {
      Self::Supervisor(name) => format!("road_kept:supervisor:{name}"),
      Self::Role(name) => format!("road_kept:role:{name}"),
    }
  }
}

/// What the resolution is asked: the row, the line its runs go out on, its order, the user a run is made for,
/// the providers a job already left in this job with why, which its walk counts as unable to answer, and the
/// road the caller fixed where it fixes one.
#[derive(Clone, Copy, Debug)]
pub struct Ask<'a> {
  pub row: Row<'a>,
  pub line: &'a str,
  pub order: &'a Order,
  /// The logins a provider that holds logins is walked over: those of whom the run is for, a person's own, a unit's
  /// own or the ones lent to a person; none for a run nobody stands behind.
  pub user: claude_accounts::Carrying,
  pub left: &'a [Closed],
  pub fixed: Option<&'a Entry>,
}

impl<'a> Ask<'a> {
  /// A row's own run, walking its order.
  pub fn of(row: Row<'a>, line: &'a str, order: &'a Order) -> Self {
    Self {
      row,
      line,
      order,
      user: claude_accounts::Carrying::Nobody,
      left: &[],
      fixed: None,
    }
  }

  /// The same question asked for whom the run is for: the logins it walks are theirs.
  pub fn carrying(self, user: claude_accounts::Carrying) -> Self {
    Self { user, ..self }
  }
}

/// One road: the provider work goes out on, the model, and the login where the provider holds logins.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Road {
  pub provider: String,
  pub model: String,
  pub account: Option<String>,
}

impl Road {
  /// The road an entry of a list goes out on.
  pub fn of(entry: &Entry) -> Self {
    Self {
      provider: entry.provider.clone(),
      model: entry.model.clone(),
      account: entry.account.clone(),
    }
  }

  /// Whether an entry of a list is this road: the same provider, account and model.
  pub fn names(&self, entry: &Entry) -> bool {
    (&self.provider, &self.account, &self.model) == (&entry.provider, &entry.account, &entry.model)
  }

  /// The road as a sentence names it: its provider and model, and its login where it has one.
  pub fn words(&self) -> String {
    match &self.account {
      Some(account) => format!("{} · {} ({account})", self.provider, self.model),
      None => format!("{} · {}", self.provider, self.model),
    }
  }
}

/// The line a job's prompt is opened with as it goes out again on the next road, ahead of its own words.
pub fn continued(from: &Road, why: &str, prompt: &str) -> String {
  let line = fill_marks(&ROADS.job.continued, &[("from", &from.words()), ("why", why)]);

  format!("{line}\n\n{prompt}")
}

/// The media the model a run goes out on reads natively, for its record's `reads` label
/// (docs/provider-order.md, 「The media a model reads」): the provider's own declaration for the name the
/// run goes out with; on the registry's road, where that name reaches no rule, the declaration for the model
/// the registration's row names, so every registration on one engine reads what that engine reads. Nothing
/// for a model no rule reaches, a provider agency does not carry, or a road the store cannot be read for.
pub async fn reads(ground: &Ground, provider: &str, model: &str) -> Vec<policy::providers::Media> {
  let Some(declared) = harness_providers::provider(provider).map(|provider| provider.declared()) else {
    return Vec::new();
  };
  let own = declared.media_of(model);

  if !own.is_empty() {
    return own.to_vec();
  }

  if provider == crate::control::registry::PROVIDER
    && let Ok(Some(held)) = crate::control::registry::registration(&ground.db, model).await
  {
    return declared.media_of(&held.model).to_vec();
  }

  Vec::new()
}

/// Why one provider cannot answer now: its reason, what a person does to reopen it where a person can, and
/// the epoch second it reopens on its own where it waits for one.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Closed {
  pub provider: String,
  /// The account of the road it closes, where the road names one.
  #[serde(skip_serializing_if = "Option::is_none")]
  pub account: Option<String>,
  /// The one model of the provider it closes, on that very account; none where it closes every model.
  #[serde(skip_serializing_if = "Option::is_none")]
  pub model: Option<String>,
  pub reason: String,
  /// Whether the reason is a block a failure of no clear kind left, an outage, which an agent's fallback does not
  /// stand in for (docs/role-agents.md, 「An agent's fallback roads」).
  #[serde(skip)]
  pub outage: bool,
  #[serde(skip)]
  pub command: Option<String>,
  #[serde(skip)]
  pub reopens_at: Option<i64>,
  #[serde(skip)]
  pub cause: Cause,
}

/// What kind of thing closes a road, as a room is told it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Cause {
  /// A usage limit, with the epoch second it ends where that is known.
  Limit(Option<i64>),
  /// A login or key a person has to see to.
  Own,
  /// Anything else on the model's side.
  #[default]
  Road,
}

/// Why nothing answers on a road now, in the word a room is told (docs/supply.md, 「Why none is left」), and the
/// epoch second it ends where a limit's end is known.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct Closing {
  pub why: &'static str,
  pub until: Option<i64>,
}

impl Closing {
  // The word for a model's side that does not answer, which no source's shortfall is.
  const ROAD_CLOSED: &'static str = "road-closed";

  fn of_cause(cause: Cause) -> Self {
    let (why, until) = match cause {
      Cause::Limit(until) => (Shortfall::Limit.word(), until),
      Cause::Own => (Shortfall::OwnClosed.word(), None),
      Cause::Road => (Self::ROAD_CLOSED, None),
    };

    Self { why, until }
  }

  /// What a run with no supply source left comes to.
  pub fn of_supply(closed: &crate::supply::Closed) -> Self {
    Self {
      why: closed.why.word(),
      until: closed.reopens_at.map(|at| at.div_euclid(1000)),
    }
  }
}

impl Closed {
  /// A reason with nothing a person does and no moment it reopens.
  pub fn plain(provider: &str, reason: impl Into<String>) -> Self {
    Self {
      provider: provider.to_owned(),
      account: None,
      model: None,
      reason: reason.into(),
      outage: false,
      command: None,
      reopens_at: None,
      cause: Cause::Road,
    }
  }

  /// Whether this closes the road of an entry.
  pub fn closes(&self, entry: &Entry) -> bool {
    self.provider == entry.provider
      && match &self.model {
        Some(model) => *model == entry.model && self.account == entry.account,
        None => self.account.is_none() || self.account == entry.account,
      }
  }
}

/// What one provider of the walk answers of itself for the row now.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Answer {
  /// It cannot answer now, and why.
  Cannot(Closed),
  /// It can, on this road.
  Can(Road),
}

/// One provider of the walk, with the entry the row would go out on there and what it answered.
#[derive(Clone, Debug, PartialEq)]
pub struct Step {
  pub provider: String,
  pub entry: Entry,
  pub answer: Answer,
}

/// Where a row's run goes now, and why.
#[derive(Clone, Debug, PartialEq)]
pub struct Resolution {
  pub row: String,
  pub supervisor: bool,
  /// Every provider of the walk in its order, with what it answered.
  pub steps: Vec<Step>,
  /// Whether the caller fixed the road or the owner forced the row's provider, so the walk was that road
  /// alone.
  pub fixed: bool,
  /// What chose a job's provider and model; none for a run that is no job.
  pub chosen_by: Option<ChosenBy>,
  /// Why a job of a role all of whose switched-on agents name no road has no road to go out on: no
  /// supervisor asked it, or the one it named names no provider. Its start refuses the job with this
  /// sentence (docs/repositories.md, 「A job」); none for a run that has a walk.
  pub no_road: Option<String>,
}

/// What chose a job's provider and model, the first that stands of three (docs/repositories.md, 「A model an
/// item names」).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChosenBy {
  /// The model its item's `model` label names.
  Item,
  /// Its repository's pinned model.
  Pin,
  /// Its role's agents, in their order.
  Order,
}

impl ChosenBy {
  /// The word a job answers it with.
  pub fn word(self) -> &'static str {
    match self {
      Self::Item => "item",
      Self::Pin => "pin",
      Self::Order => "order",
    }
  }
}

impl Resolution {
  /// The road work goes out on now: the first of the walk that can answer.
  pub fn road(&self) -> Option<&Road> {
    self.going().map(|(road, _)| road)
  }

  /// The road work goes out on now, with the entry it goes out on there.
  pub fn going(&self) -> Option<(&Road, &Entry)> {
    self.steps.iter().find_map(|step| match &step.answer {
      Answer::Can(road) => Some((road, &step.entry)),
      _ => None,
    })
  }

  /// The accounts a run that goes out now walks, in order (docs/provider-order.md, 「A row's roads, in their
  /// order」): the account of the road it goes out on, then that of each road after it that is one run's to walk with
  /// it and can answer, up to the first that is not; none where the road names no account, whose run takes the
  /// accounts its supply orders.
  pub fn walked_accounts(&self) -> Vec<String> {
    let Some(at) = self.steps.iter().position(|step| matches!(step.answer, Answer::Can(_))) else {
      return Vec::new();
    };
    let first = &self.steps[at];

    // A key a gateway road names is its supply's to send under, never a login to walk (docs/supply.md, 「A road
    // naming a credential」).
    if first.entry.account.is_none()
      || crate::credentials::key_id(first.entry.account.as_deref().unwrap_or("")).is_some()
    {
      return Vec::new();
    }

    self.steps[at..]
      .iter()
      .take_while(|step| step.entry.walks_with(&first.entry))
      .filter_map(|step| match &step.answer {
        Answer::Can(road) => road.account.clone(),
        _ => None,
      })
      .collect()
  }

  /// The step the road work goes out on now stands on, with its entry.
  pub fn taken(&self) -> Option<&Step> {
    self.steps.iter().find(|step| matches!(step.answer, Answer::Can(_)))
  }

  /// Every road of the walk that can answer now, in the walk's order.
  pub fn open(&self) -> impl Iterator<Item = &Road> {
    self.steps.iter().filter_map(|step| match &step.answer {
      Answer::Can(road) => Some(road),
      _ => None,
    })
  }

  /// Every provider of the walk that cannot answer now, with why.
  /// Whether every road the walk closed was closed for a clear reason, read before anything went out: no block an
  /// outage left among them (docs/role-agents.md, 「An agent's fallback roads」).
  pub fn clear(&self) -> bool {
    self.closed().iter().all(|closed| !closed.outage)
  }

  pub fn closed(&self) -> Vec<&Closed> {
    self
      .steps
      .iter()
      .filter_map(|step| match &step.answer {
        Answer::Cannot(closed) => Some(closed),
        _ => None,
      })
      .collect()
  }

  /// The providers passed ahead of the road work goes out on, each with why it could not answer.
  pub fn passed(&self) -> Vec<&Closed> {
    let mut passed = vec![];

    for step in &self.steps {
      match &step.answer {
        Answer::Can(_) => break,
        Answer::Cannot(closed) => passed.push(closed),
      }
    }

    passed
  }

  /// The key what is kept of this walk's road stands under: its row's, and the provider and model at the head of
  /// its walk. Runs of one role walk different roads — an item's model, a repository's pin, the asker's road, the
  /// role's own order — so each walk keeps its own, and a run on one walk answering never tells another's road back.
  pub fn kept_key(&self) -> String {
    let row = if self.supervisor { Row::Supervisor(&self.row) } else { Row::Role(&self.row) };

    match self.head() {
      Some(head) => format!("{}:{}:{}", row.kept_key(), head.provider, head.model),
      None => row.kept_key(),
    }
  }

  /// The head of the walk: the first provider of the order, on the model it would go out on there.
  pub fn head(&self) -> Option<Road> {
    let step = self.steps.first()?;

    match &step.answer {
      Answer::Can(road) => Some(road.clone()),
      _ => Some(Road {
        provider: step.provider.clone(),
        model: step.entry.model.clone(),
        account: None,
      }),
    }
  }

  /// What a person does to reopen the first road a person can reopen, and which provider it is.
  pub fn command(&self) -> Option<(&str, &str)> {
    self
      .closed()
      .into_iter()
      .find_map(|closed| closed.command.as_deref().map(|command| (closed.provider.as_str(), command)))
  }

  /// Why no road of the walk can answer: a limit where one is at its limit, with the soonest known end, else a
  /// login or key a person has to see to, else the model's side.
  pub fn closing(&self) -> Closing {
    let causes = || self.closed().into_iter().map(|closed| closed.cause);
    let limited = causes().any(|cause| matches!(cause, Cause::Limit(_)));
    let cause = if limited {
      let ends = causes().filter_map(|cause| match cause {
        Cause::Limit(until) => until,
        _ => None,
      });

      Cause::Limit(ends.min())
    } else if causes().any(|cause| cause == Cause::Own) {
      Cause::Own
    } else {
      Cause::Road
    };

    Closing::of_cause(cause)
  }

  /// The epoch second the first road that waits for a moment reopens on its own.
  pub fn reopens_at(&self) -> Option<i64> {
    self.closed().into_iter().filter_map(|closed| closed.reopens_at).min()
  }

  /// What a job waiting for a road says it waits for, as short as it can: each closed provider with its reason,
  /// joined with a semicolon; the sentence of a role with no road where there is no provider to name.
  pub fn brief(&self) -> String {
    if let Some(none) = self.no_road.as_ref() {
      return none.clone();
    }

    self
      .closed()
      .into_iter()
      .map(|closed| {
        fill_marks(&ROADS.closed.brief, &[("provider", &closed.provider), ("reason", &closed.reason)])
      })
      .collect::<Vec<_>>()
      .join("; ")
  }

  /// The sentence a closed road is held with: every provider's reason, the moment the first road that waits
  /// for one reopens, and what a person does to reopen the first a person can.
  pub fn sentence(&self) -> String {
    let words = &ROADS.closed;
    let mut lines = vec![if self.fixed { words.named.clone() } else { words.head.clone() }];

    for closed in self.closed() {
      lines.push(fill_marks(
        &words.provider,
        &[("provider", &closed.provider), ("reason", &closed.reason)],
      ));
    }

    if let Some(at) = self.reopens_at() {
      lines.push(fill_marks(&words.reopens, &[("at", &moment_words(at))]));
    }

    if let Some((provider, command)) = self.command() {
      lines.push(fill_marks(&words.person, &[("provider", provider), ("command", command)]));
    }

    lines.join("\n")
  }
}

/// Where a job of a role at a checkout goes out now, the first that stands of three (docs/repositories.md, 「A
/// model an item names」): the model its item names, else its repository's pinned model, each walked alone,
/// waited for and never left; else the roads of its role's agents, in their order. A role whose switched-on
/// agents all follow their asker goes out on the road of the supervisor that asks the job, the one its `asked_by`
/// names, first; where they name roads of their own those come after it, and where they name none the role has no
/// road where that supervisor names none (docs/provider-order.md, 「Runs on another's road」). The
/// role's roads are only those of the seats the job may be let in on, `taker`'s, so no other owner's login is walked.
/// The role is the job role where none is named. The providers the job already left count as unable to answer.
#[allow(clippy::too_many_arguments)]
pub async fn for_job(
  ground: &Ground,
  role: Option<&str>,
  checkout: Option<&str>,
  item: Option<&Pin>,
  left: &[Closed],
  asked_by: Option<&str>,
  user: claude_accounts::Carrying,
  taker: &crate::role_agents::Taker,
) -> Result<Resolution, String> {
  let role = role.unwrap_or_else(|| crate::agent_roles::job_role());
  let held = crate::agent_roles::named(&ground.db, role)
    .await
    .map_err(|why| why.detail)?
    .ok_or_else(|| crate::agent_roles::unknown(role))?;
  let own_order = held.order_for(taker);
  let pin = match checkout {
    Some(checkout) => crate::queue::workers::repository_of(&ground.db, checkout)
      .await
      .map_err(|why| why.detail)?
      .and_then(|repository| repository.pin),
    None => None,
  };
  // An item's model and a pin go out at the effort the role's agent on their provider names.
  let (fixed, chosen_by) = match (item, pin) {
    (Some(item), _) => (Some(own_order.entry_on(item)), ChosenBy::Item),
    (None, Some(pin)) => (Some(own_order.entry_on(&pin)), ChosenBy::Pin),
    (None, None) => (None, ChosenBy::Order),
  };
  // Where the role has no road of its own, the road it follows is its asker's, a one-entry order that waits
  // for that provider and never moves off it. An ask no supervisor makes, and one whose supervisor names no
  // provider, has no road to follow, which its start refuses.
  let (fixed, follow, no_road) = match (fixed, held.names_no_road()) {
    (Some(fixed), _) => (Some(fixed), None, None),
    // Where its agents follow their asker and name roads of their own, the asker's road goes first and theirs
    // after it, so they stand where no supervisor asks or the asker's road cannot answer (docs/role-agents.md,
    // 「An agent that follows its asker」).
    (None, false) if held.runs_follow() => {
      let supervisor = match asked_by {
        Some(name) => crate::supervisors::named(&ground.db, name).await.map_err(|why| why.detail)?,
        None => None,
      };
      // Another login of the asker's model is a road of its own, so only the asker's very road is passed.
      let follow = supervisor.and_then(|supervisor| supervisor.road()).map(|asker| {
        let own = own_order
          .entries
          .iter()
          .filter(|own| {
            (&own.provider, &own.model, &own.account) != (&asker.provider, &asker.model, &asker.account)
          })
          .cloned()
          .collect::<Vec<_>>();

        Order {
          entries: std::iter::once(asker).chain(own).collect(),
          forced: None,
        }
      });

      (None, follow, None)
    }
    (None, false) => (None, None, None),
    (None, true) => {
      let supervisor = match asked_by {
        Some(name) => crate::supervisors::named(&ground.db, name).await.map_err(|why| why.detail)?,
        None => None,
      };

      match supervisor.as_ref().and_then(|supervisor| supervisor.road()) {
        Some(entry) => (
          None,
          Some(Order {
            entries: vec![entry],
            forced: None,
          }),
          None,
        ),
        None => (None, None, Some(no_road_sentence(&held.name, asked_by, supervisor.is_some()))),
      }
    }
  };
  let order = follow.as_ref().unwrap_or(&own_order);
  let ask = Ask {
    left,
    fixed: fixed.as_ref(),
    ..Ask::of(Row::Role(&held.name), &held.line, order).carrying(user)
  };
  let resolution = resolve(ground, &ask).await?;

  Ok(Resolution {
    chosen_by: Some(chosen_by),
    no_road,
    ..resolution
  })
}

/// Where a job's send goes out on one road its agent holds, a fallback of it, named whole with its effort, thinking
/// and advisor (docs/role-agents.md, 「An agent's fallback roads」).
pub async fn for_job_on(
  ground: &Ground,
  role: Option<&str>,
  entry: &Entry,
  left: &[Closed],
  user: claude_accounts::Carrying,
) -> Result<Resolution, String> {
  let role = role.unwrap_or_else(|| crate::agent_roles::job_role());
  let held = crate::agent_roles::named(&ground.db, role)
    .await
    .map_err(|why| why.detail)?
    .ok_or_else(|| crate::agent_roles::unknown(role))?;
  let ask = Ask {
    left,
    fixed: Some(entry),
    ..Ask::of(Row::Role(&held.name), &held.line, &held.order).carrying(user)
  };
  let resolution = resolve(ground, &ask).await?;

  Ok(Resolution {
    chosen_by: Some(ChosenBy::Item),
    ..resolution
  })
}

// Why a job of a role all of whose switched-on agents name no road cannot start: the road its agents are on,
// the supervisor whose road it follows where one asked, and the reason none stands
// (docs/repositories.md, 「A job」).
fn no_road_sentence(role: &str, asked_by: Option<&str>, asked_a_supervisor: bool) -> String {
  let why = match asked_by.filter(|_| asked_a_supervisor) {
    Some(name) => format!("the supervisor {name} names no provider to go out on"),
    None => "no supervisor asked this job".to_owned(),
  };

  format!(
    "The {role} role's switched-on agents are on no road, so a job of it goes out on the road of the \
     supervisor that asks it, and {why}"
  )
}

/// Where a row's run goes out now (docs/provider-order.md, 「Whether a road can answer」): a road the caller fixes
/// stands over a provider the owner forced on the row, which stands over the order.
pub async fn resolve(ground: &Ground, ask: &Ask<'_>) -> Result<Resolution, String> {
  let machine = ground.machine();
  let forced = ask.order.forced.as_ref().map(|forced| ask.order.entry_on(forced));
  let alone = ask.fixed.or(forced.as_ref());
  let walked: Vec<&Entry> = match alone {
    Some(entry) => vec![entry],
    None => ask.order.entries.iter().collect(),
  };
  let ask = &Ask {
    fixed: alone,
    ..*ask
  };
  let mut steps = vec![];

  for entry in walked {
    let provider = harness::named(&entry.provider).map_err(|refused| refused.error)?;
    let mut asked = step(ground, &machine, ask, provider, entry).await?;

    // A provider this job already left is one that cannot answer it, for the reason it was left.
    if let Some(left) = ask.left.iter().find(|left| left.closes(entry)) {
      asked.answer = Answer::Cannot(left.clone());
    }

    steps.push(asked);
  }

  // A road a walk left for its provider's failure is passed over while its block stands and a later road of
  // the order can answer; a road walked alone never is.
  if ask.fixed.is_none() {
    pass_blocked(ground, &mut steps).await;
  }

  Ok(Resolution {
    row: ask.row.name().to_owned(),
    supervisor: matches!(ask.row, Row::Supervisor(_)),
    steps,
    fixed: ask.fixed.is_some(),
    chosen_by: None,
    no_road: None,
  })
}

// One provider of the walk asked whether it can answer for the row now, every part of the answer its own
// member's: the owner's switch, its presence on this machine,
// the balance it offers where the entry's model costs, the quota it has left above the row's share and the
// logins it holds.
async fn step(
  ground: &Ground,
  machine: &Machine,
  ask: &Ask<'_>,
  provider: &dyn Provider,
  entry: &Entry,
) -> Result<Step, String> {
  let db = &ground.db;
  let name = provider.name();
  let step = |answer: Answer| Step {
    provider: name.to_owned(),
    entry: entry.clone(),
    answer,
  };
  let refused = |refused: crate::control::Refused| refused.error;
  let cannot = |closed: Closed| Ok(step(Answer::Cannot(closed)));

  if !harness::provider_enabled(db, name).await.map_err(refused)? {
    return cannot(Closed::plain(name, &ROADS.reasons.off));
  }

  if let Some(missing) = harness::missing(db, machine, provider).await.map_err(refused)? {
    return cannot(Closed::plain(name, missing.text));
  }

  if let Some(closed) = balance_spent(ground, provider, Some(&entry.model)).await {
    return cannot(closed);
  }

  if let Some(closed) = refused_until(ground, name, &entry.model).await {
    return cannot(closed);
  }

  let quota = order::quota(ground, provider, ask.user, Some(&entry.model)).await;

  if !quota.has && !provider.holds_logins() {
    return cannot(Closed {
      reopens_at: quota.resets_at,
      cause: Cause::Limit(quota.resets_at),
      ..Closed::plain(name, no_quota(&quota))
    });
  }

  let account = if provider.holds_logins()
    && let Some(id) = &entry.account
  {
    match named_login(ground, ask.user, name, id, &entry.model).await? {
      Ok(()) => Some(id.clone()),
      Err(closed) => return cannot(closed),
    }
  } else if provider.holds_logins() {
    match logins(ground, ask, name, &entry.model, &quota).await? {
      Ok(account) => account,
      Err(closed) => return cannot(closed),
    }
  } else if let Some(reference) = &entry.account {
    match named_key(ground, name, reference).await? {
      Ok(()) => Some(reference.clone()),
      Err(closed) => return cannot(closed),
    }
  } else {
    None
  };

  Ok(step(Answer::Can(Road {
    provider: name.to_owned(),
    model: entry.model.clone(),
    account,
  })))
}

// Whether the key a gateway road names can carry a run now (docs/supply.md, 「A road naming a credential」): held, of
// the road's provider, switched on and not found refused. A key that cannot is a clear reason, read before anything
// goes out, so the next road of the list is taken.
async fn named_key(ground: &Ground, provider: &str, reference: &str) -> Result<Result<(), Closed>, String> {
  let key = match crate::credentials::key_id(reference) {
    Some(id) => crate::credentials::key(&ground.db, id).await.map_err(|refused| refused.error)?,
    None => None,
  };
  let reason = match &key {
    Some(key) if key.road == provider && key.open() => return Ok(Ok(())),
    Some(key) if key.road != provider => &ROADS.reasons.key_gone,
    Some(key) if key.refused_at.is_some() => &ROADS.reasons.key_refused,
    Some(_) => &ROADS.reasons.key_off,
    None => &ROADS.reasons.key_gone,
  };

  Ok(Err(Closed {
    account: Some(reference.to_owned()),
    cause: Cause::Own,
    ..Closed::plain(provider, fill_marks(reason, &[("key", reference)]))
  }))
}

// Why a road whose provider answered when it can serve again cannot answer until that moment, where such a block
// stands on it: no health answer opens it sooner, and an agent's fallback road stands in for it no more than
// for an outage (docs/provider-order.md, 「A road that fails」).
async fn refused_until(ground: &Ground, provider: &str, model: &str) -> Option<Closed> {
  let standing = crate::queue::routes::standing_block(&ground.db, &selection(provider, model), now_ms())
    .await
    .ok()??;

  if standing.kind.as_deref() != Some(RETRY_AFTER) {
    return None;
  }

  let until = standing.until.div_euclid(1000);
  let reason =
    fill_marks(&ROADS.blocks.refused, &[("until", &moment_words(until)), ("reason", &standing.reason)]);

  Some(Closed {
    reopens_at: Some(until),
    outage: true,
    ..Closed::plain(provider, reason)
  })
}

// The open roads of a walk that stand blocked passed over, each with its block's reason, ahead of the first
// open road that stands unblocked; where every open road is blocked, none is passed, since a block is the
// walk's memory of a failure and no reason a provider cannot answer (docs/provider-order.md, 「A road that fails」).
async fn pass_blocked(ground: &Ground, steps: &mut [Step]) {
  let now = now_ms();
  let mut blocked = vec![];

  for (at, step) in steps.iter().enumerate() {
    let Answer::Can(road) = &step.answer else { continue };

    match blocked_now(ground, road, now).await {
      Some(closed) => blocked.push((at, closed)),
      None => {
        for (at, closed) in blocked {
          steps[at].answer = Answer::Cannot(closed);
        }

        return;
      }
    }
  }
}

// The block standing on a road now, as the reason it is passed over, where one stands. A registration
// blocked for an outage whose engine answers its health, and is not set aside, is opened again at once instead,
// once agency's gateway in front of it answers too.
async fn blocked_now(ground: &Ground, road: &Road, now: i64) -> Option<Closed> {
  let selection = selection_of(road);
  let standing = crate::queue::routes::standing_block(&ground.db, &selection, now).await.ok()??;

  if standing.kind.as_deref() == Some(BlockKind::Outage.word())
    && crate::queue::routes::own_services(&road.provider)
    && crate::control::registry::registration_health(&ground.db, &ground.roots.data, &road.model)
      .await
      .ok()
      .flatten()
      // A server can list its models while failing every request, so a list alone opens nothing again.
      .is_some_and(|health| health.aside.is_none() && !health.listed_only)
    && !gateway_down(ground, road).await
  {
    let _ = crate::queue::routes::clear_route_block(&ground.db, &selection).await;

    return None;
  }

  let until = standing.until.div_euclid(1000);
  let reason =
    fill_marks(&ROADS.blocks.passed, &[("until", &moment_words(until)), ("reason", &standing.reason)]);

  // A block's own end may be a span guessed for the kind, so a limit's end is only what its words state.
  let cause = match standing.kind.as_deref() {
    Some(kind) if kind == BlockKind::Limit { resets_at: None }.word() => {
      Cause::Limit(match BlockKind::of_words(&standing.reason) {
        Some(BlockKind::Limit { resets_at }) => resets_at,
        _ => None,
      })
    }
    Some(kind) if kind == BlockKind::Access.word() => Cause::Own,
    _ => Cause::Road,
  };

  Some(Closed {
    cause,
    reopens_at: Some(until),
    outage: standing.kind.as_deref().is_none_or(|kind| kind == BlockKind::Outage.word()),
    ..Closed::plain(&road.provider, reason)
  })
}

/// Whether the road goes through agency's model gateway and the gateway cannot serve it now: the connection
/// refused, as while the gateway restarts, or a server error, as while it has no table to serve yet
/// (docs/provider-order.md, 「A road that fails」). The look goes under the gateway's own key where it reads, so
/// it reaches the table check; a road whose provider's models the gateway does not serve is never down by it.
pub async fn gateway_down(ground: &Ground, road: &Road) -> bool {
  if !harness::named(&road.provider).is_ok_and(|provider| provider.models_on_gateway()) {
    return false;
  }

  let machine = ground.machine();
  let url = harness_machine::gateway::url(machine.var("BMO_LLM_GATEWAY_URL"));
  let key = std::fs::read_to_string(harness_providers::registered::Registered::key_file(&machine)).ok();
  let mut look = crate::transport_road::client(&url)
    .get(format!("{url}/v1/models"))
    .timeout(std::time::Duration::from_secs(ROADS.job.gateway_look_seconds));

  if let Some(key) = key.as_deref().map(str::trim).filter(|key| !key.is_empty()) {
    look = look.bearer_auth(key);
  }

  match look.send().await {
    Ok(answer) => answer.status().is_server_error(),
    Err(_) => true,
  }
}

/// The moment the block a send's answer wrote on a road opens, where one stands now: the provider answered that
/// it cannot serve now, and no other reading of the road sees that answer. A road a job's own send closed is
/// waited for while its block stands, never passed over (docs/provider-order.md, 「A road that fails」).
pub async fn block_until(ground: &Ground, road: &Road) -> Option<i64> {
  crate::queue::routes::standing_block(&ground.db, &selection_of(road), now_ms())
    .await
    .ok()
    .flatten()
    .map(|standing| standing.until)
}

// A road as a block's selection names it.
fn selection_of(road: &Road) -> String {
  selection(&road.provider, &road.model)
}

// A provider's model as a block's selection names it.
fn selection(provider: &str, model: &str) -> String {
  format!("{provider}::{model}")
}

// The word a block is kept under where the provider named when it can answer again: such a road cannot answer
// until then, for every walk (docs/provider-order.md, 「A road that fails」).
const RETRY_AFTER: &str = "retry-after";

/// The kind of failure a walk left a road for, which says how long the road's block stands
/// (docs/provider-order.md, 「A road that fails」).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BlockKind {
  /// A server error, a refused connection, or a failure no kind is read off.
  Outage,
  /// A credential or a balance refused.
  Access,
  /// A limit met, with the epoch second it resets where the failure names one.
  Limit { resets_at: Option<i64> },
  /// A server error whose words name the seconds before the provider can answer again.
  RetryAfter { seconds: i64 },
}

impl BlockKind {
  /// The kind a failure's words read as, by the one failure reading every run asks; none for a request the
  /// road refused for its shape, which is the work's own failure and blocks nothing.
  pub fn of_words(why: &str) -> Option<Self> {
    use crate::job_run::claude::failure::{self, AccountFailure, Failure};

    if failure::request_refused(why, None) {
      return None;
    }

    Some(match failure::of_errored(why, None, "") {
      Failure::Limit { resets_at, .. } => Self::Limit { resets_at },
      Failure::Account {
        failure: AccountFailure::Limit,
        ..
      } => Self::Limit { resets_at: None },
      Failure::Account {
        failure: AccountFailure::Login,
        ..
      } => Self::Access,
      _ => failure::retry_after_from_text(why).map_or(Self::Outage, |seconds| Self::RetryAfter { seconds }),
    })
  }

  /// Whether the kind is a refused credential or balance, or a limit met: met on a person's own source it is
  /// that source's to wait for, and the road stands open for every other run
  /// (`docs/supply.md`, 「Running out mid-send」). An outage is the road's whatever pays for the run.
  pub fn is_credential(self) -> bool {
    matches!(self, Self::Access | Self::Limit { .. })
  }

  /// The word the kind is kept and said under.
  pub fn word(self) -> &'static str {
    match self {
      Self::Outage => "outage",
      Self::Access => "access",
      Self::Limit { .. } => "limit",
      Self::RetryAfter { .. } => RETRY_AFTER,
    }
  }

  /// The moment, in epoch milliseconds, a block of this kind written at `now` opens.
  pub fn until(self, now: i64) -> i64 {
    let spans = &ROADS.blocks;

    match self {
      Self::Outage => now + spans.outage_seconds * 1000,
      Self::Access => now + spans.access_seconds * 1000,
      Self::Limit {
        resets_at: Some(at),
      } if at * 1000 > now => at * 1000,
      Self::Limit { .. } => now + spans.limit_seconds * 1000,
      Self::RetryAfter { seconds } => now + seconds.min(spans.retry_after_most_seconds) * 1000,
    }
  }

  /// The moment a block of this kind written at `now` for a failure of these words opens: a refused access whose
  /// words say the balance is spent stands far longer, since only its owner topping it up opens it again.
  pub fn until_for(self, why: &str, now: i64) -> i64 {
    if self == Self::Access && crate::job_run::claude::failure::balance_refused(why) {
      return now + ROADS.blocks.balance_seconds * 1000;
    }

    self.until(now)
  }
}

/// Why a send's end says its road stopped answering rather than the work failing, where it does
/// (`docs/provider-order.md`, 「A road that fails」; `docs/cache-fallback.md`, 「Automatic walks only on
/// providers, in order」): the provider refusing its quota, its window, its balance or its credential, its
/// last login closing under it, answering with a server error or refusing the connection, or the road
/// switched off — read off the end's own failure, its engine's error, and its words through the one failure
/// reading every run asks. A send that answered, was stopped from outside, or whose request the provider
/// refused for its shape never says so. `key` names the work the send went out on, as the failure reading
/// says it.
pub fn stopped_answering(end: &agent_session::SendEnd, key: &str) -> Option<String> {
  use agent_session::{AccountFailure, Failure, Outcome};

  if matches!(end.outcome, Outcome::Answered | Outcome::Stopped | Outcome::Reprepared) {
    return None;
  }

  let words = end
    .reason
    .clone()
    .or_else(|| end.answer.clone())
    .or_else(|| end.failure.as_ref().map(Failure::words))
    .unwrap_or_default();
  let said = || {
    Some(if words.trim().is_empty() {
      "its road stopped answering".to_owned()
    } else {
      words.clone()
    })
  };

  match &end.failure {
    Some(Failure::Stopped | Failure::Closed { sent: false, .. }) => return None,
    Some(
      Failure::Limit { .. }
      | Failure::Unavailable { .. }
      | Failure::Account {
        failure: AccountFailure::Limit | AccountFailure::Login | AccountFailure::Outage,
        ..
      },
    ) => return said(),
    _ => {}
  }

  use crate::job_run::claude::failure::{self as reading, AccountFailure as Read};

  let engine = end.engine_error.as_ref().and_then(|engine| engine.kind.as_deref());

  if reading::request_refused(&words, engine) {
    return None;
  }

  if matches!(
    engine,
    Some(
      "rate_limit"
        | "billing_error"
        | "authentication_error"
        | "authentication_failed"
        | "server_error"
        | "overloaded"
    )
  ) {
    return said();
  }

  match reading::of_errored(&words, engine, key) {
    reading::Failure::Limit { .. }
    | reading::Failure::Account {
      failure: Read::Limit | Read::Login | Read::Outage,
      ..
    } => said(),
    _ => None,
  }
}

/// A send that went out and that its model's side then refused, which its engine's error says, ended as a closing
/// of its road, which it does not block (docs/api.md, 「Sessions」, a send's end). A send that answered, never went
/// in, failed for the work or for the shape of its request, or already says it is closed, stays as it is.
pub fn end_closed(end: &mut agent_session::SendEnd, key: &str) {
  use agent_session::Failure;

  if end.engine_error.is_none() || matches!(end.failure, Some(Failure::Closed { .. })) {
    return;
  }

  let Some(reason) = stopped_answering(end, key) else {
    return;
  };
  let closing = Closing::of_cause(refusal_cause(end, &reason, key));

  end.failure = Some(Failure::Closed {
    why: closing.why.to_owned(),
    until: closing.until,
    sent: true,
    reason,
  });
}

// What the model's side refused a send for, read off the end's own failure, its engine's error and its words.
fn refusal_cause(end: &agent_session::SendEnd, words: &str, key: &str) -> Cause {
  use crate::job_run::claude::failure::{self as reading, AccountFailure as Read};
  use agent_session::{AccountFailure, Failure};

  match &end.failure {
    Some(Failure::Limit { resets_at, .. }) => return Cause::Limit(*resets_at),
    Some(Failure::Account { failure, .. }) => match failure {
      AccountFailure::Limit => return Cause::Limit(None),
      AccountFailure::Login | AccountFailure::NodeToken => return Cause::Own,
      AccountFailure::Outage => return Cause::Road,
    },
    _ => {}
  }

  let engine = end.engine_error.as_ref().and_then(|engine| engine.kind.as_deref());

  if matches!(engine, Some("billing_error" | "authentication_error" | "authentication_failed")) {
    return Cause::Own;
  }

  match reading::of_errored(words, engine, key) {
    reading::Failure::Limit { resets_at, .. } => Cause::Limit(resets_at),
    reading::Failure::Account {
      failure: Read::Limit,
      ..
    } => Cause::Limit(None),
    reading::Failure::Account {
      failure: Read::Login,
      ..
    } => Cause::Own,
    _ => Cause::Road,
  }
}

/// Whether a send's end says the model refused it because the session and the answer room asked for do not fit
/// its context (`docs/job-review.md`, 「Parts」). Read off the end's words as `stopped_answering` reads them; such
/// a refusal blocks no road, since the road answered. An answered, stopped or reprepared send never is.
pub fn context_refused(end: &agent_session::SendEnd) -> bool {
  use agent_session::{Failure, Outcome};

  if matches!(end.outcome, Outcome::Answered | Outcome::Stopped | Outcome::Reprepared) {
    return false;
  }

  let words = end
    .reason
    .clone()
    .or_else(|| end.answer.clone())
    .or_else(|| end.failure.as_ref().map(Failure::words))
    .unwrap_or_default();
  let engine = end.engine_error.as_ref().and_then(|engine| engine.kind.as_deref());

  crate::job_run::claude::failure::context_refused(&words, engine)
}

/// The road a walk leaves for its provider's failure blocked, for the span the failure's kind holds, its reason
/// naming the kind and the failure's words (docs/provider-order.md, 「A road that fails」). A
/// failure of the work itself blocks nothing, and neither does one on a provider that holds logins, whose
/// failure is its login's, rested by its own account walk. Answers the kind written, none where nothing was.
pub async fn leave(ground: &Ground, road: &Road, why: &str) -> Option<BlockKind> {
  if harness::named(&road.provider).is_ok_and(|provider| provider.holds_logins()) {
    return None;
  }

  let kind = BlockKind::of_words(why)?;
  let reason = fill_marks(&ROADS.blocks.reason, &[("kind", kind.word()), ("why", why.trim())]);
  let written = crate::queue::routes::block_route(
    &ground.db,
    &selection_of(road),
    kind.until_for(why, now_ms()),
    &reason,
    Some(kind.word()),
  )
  .await;

  match written {
    Ok(true) => Some(kind),
    Ok(false) => None,
    Err(why) => {
      eprintln!("road {}: its block was not written: {}", road.words(), why.detail);
      None
    }
  }
}

// Why a provider with no quota left cannot answer: the window its reading found full.
fn no_quota(quota: &order::Quota) -> String {
  fill_marks(&ROADS.reasons.quota, &[("window", quota.window.as_deref().unwrap_or_default())])
}

// A provider that offers a balance and whose own road's last reading is at or below zero: closed to a run on
// `model`, or to every run where none is named, with where its member says the balance is topped up. A
// balance never read, a keeping that cannot be read, and a model the provider says costs nothing close
// nothing.
async fn balance_spent(ground: &Ground, provider: &dyn Provider, model: Option<&str>) -> Option<Closed> {
  let offers = provider.balance()?;
  let kept = match ground
    .windows
    .balance(Slot {
      mode: provider.name(),
      account: "",
    })
    .await
  {
    Ok(kept) => kept?,
    Err(fault) => {
      eprintln!("road: the balance of {}: not read: {fault}", provider.name());
      return None;
    }
  };

  if kept.balance.amount > 0.0 || !order::balance_closes(ground, offers, model) {
    return None;
  }

  let amount = format!("{}", kept.balance.amount);
  let reason =
    fill_marks(&ROADS.reasons.balance, &[("amount", &amount), ("currency", &kept.balance.currency)]);

  Some(Closed {
    command: Some(offers.declared().top_up.clone()),
    cause: Cause::Own,
    ..Closed::plain(provider.name(), reason)
  })
}

// Whether the one account a road names answers its model now (docs/cache-fallback.md, 「The account judgement」):
// it is registered, it is carried for whom the run is for, as the run's start offers it (docs/supply.md, 「Who owns
// a login」), and the account judgement finds it open; where it does not, the road is closed with that account's own
// reason, what a person does where a person can and the moment it reopens where it rests.
async fn named_login(
  ground: &Ground,
  user: claude_accounts::Carrying,
  name: &str,
  id: &str,
  model: &str,
) -> Result<Result<(), Closed>, String> {
  let judging = Judging::of(ground);
  let refused = |refused: crate::control::Refused| refused.error;
  let accounts = claude_accounts::accounts(&ground.db).await.map_err(refused)?;
  let Some(account) = accounts.into_iter().find(|one| one.id == id) else {
    return Ok(Err(Closed {
      account: Some(id.to_owned()),
      cause: Cause::Own,
      ..Closed::plain(name, format!("{}: no account {id} is registered", ROADS.reasons.no_login))
    }));
  };

  if !claude_accounts::usable_named(judging, user).await.map_err(refused)?.contains(id) {
    let why = fill_marks(&ROADS.logins.not_carried, &[("account", &account.name)]);

    return Ok(Err(Closed {
      account: Some(id.to_owned()),
      cause: Cause::Own,
      ..Closed::plain(name, format!("{}: {why}", ROADS.reasons.no_login))
    }));
  }
  let Some(why) = claude_accounts::closed_why(judging, &account, Some(model), now_ms())
    .await
    .map_err(refused)?
  else {
    return Ok(Ok(()));
  };
  let reopens_at = match why {
    claude_accounts::LoginClosed::Resting(until)
    | claude_accounts::LoginClosed::ModelResting { until, .. } => Some(until),
    _ => None,
  };
  let cause = match claude_accounts::limit_end(judging, id, &why).await.map_err(refused)? {
    Some(end) => Cause::Limit(Some(end)),
    None => Cause::Own,
  };

  Ok(Err(Closed {
    cause,
    provider: name.to_owned(),
    account: Some(id.to_owned()),
    model: None,
    reason: format!("{}: {}", ROADS.reasons.no_login, why.reason(&account)),
    outage: false,
    command: why.command(&account, &ground.machine()),
    reopens_at,
  }))
}

// The login a provider that holds logins offers the run on `model` first: of the logins open to that model,
// the one with quota left that the quota read counted first, else the account judgement's first.
// A login whose model rests is closed to this run and open to others. Where every login is closed, the
// provider is, with every login's own reason, what a person does for the first a person can reopen, and the
// moment the first that rests reopens; where logins are open but none has quota left, the
// provider is closed for its quota.
async fn logins(
  ground: &Ground,
  ask: &Ask<'_>,
  name: &str,
  model: &str,
  quota: &order::Quota,
) -> Result<Result<Option<String>, Closed>, String> {
  let judging = Judging::of(ground);
  let refused = |refused: crate::control::Refused| refused.error;
  let open = claude_accounts::walk_for_user(judging, ask.user, Some(model)).await.map_err(refused)?;

  if !open.is_empty() {
    if !quota.has {
      return Ok(Err(Closed {
        reopens_at: quota.resets_at,
        cause: Cause::Limit(quota.resets_at),
        ..Closed::plain(name, no_quota(quota))
      }));
    }

    return Ok(Ok(quota.account.clone().or_else(|| open.first().map(|first| first.id.clone()))));
  }

  let carried = claude_accounts::carried_for_user(claude_accounts::Judging::of(ground), ask.user)
    .await
    .map_err(refused)?;

  // A run whose owner holds no login of it, and none lent to them, is refused: it never goes out on a login that is
  // not theirs, nor on the machine's own in its place.
  if carried.is_empty() {
    let held = claude_accounts::held_for_user(judging, ask.user).await.map_err(refused)?;
    let cause = if held.is_empty() { Cause::Road } else { Cause::Own };

    return Ok(Err(Closed {
      cause,
      ..Closed::plain(name, &ROADS.reasons.none_carried)
    }));
  }

  let now = now_ms();
  let machine = ground.machine();
  let mut reasons = vec![];
  let mut command = None;
  let mut reopens_at: Option<i64> = None;
  let mut limit_ends: Option<i64> = None;

  for account in &carried {
    let Some(why) =
      claude_accounts::closed_why(judging, account, Some(model), now).await.map_err(refused)?
    else {
      continue;
    };

    if let Some(end) = claude_accounts::limit_end(judging, &account.id, &why).await.map_err(refused)? {
      limit_ends = Some(limit_ends.map_or(end, |first| first.min(end)));
    }

    reasons.push(why.reason(account));
    command = command.or_else(|| why.command(account, &machine));

    if let claude_accounts::LoginClosed::Resting(until)
    | claude_accounts::LoginClosed::ModelResting { until, .. } = why
    {
      reopens_at = Some(reopens_at.map_or(until, |first| first.min(until)));
    }
  }

  Ok(Err(Closed {
    provider: name.to_owned(),
    account: None,
    model: None,
    reason: format!("{}: {}", ROADS.reasons.no_login, reasons.join("; ")),
    outage: false,
    command,
    reopens_at,
    cause: limit_ends.map_or(Cause::Own, |end| Cause::Limit(Some(end))),
  }))
}

/// Why a provider cannot answer now whatever the row, or none where it can: the owner has it off, it is
/// missing on this machine, or its balance is spent. What the warming asks before it warms a provider's
/// sessions, which leaves the logins to the account judgement it already walks.
pub async fn provider_closed(ground: &Ground, name: &str) -> Result<Option<String>, String> {
  let refused = |refused: crate::control::Refused| refused.error;
  let provider = harness::named(name).map_err(refused)?;

  if !harness::provider_enabled(&ground.db, name).await.map_err(refused)? {
    return Ok(Some(ROADS.reasons.off.clone()));
  }

  if let Some(missing) = harness::missing(&ground.db, &ground.machine(), provider).await.map_err(refused)? {
    return Ok(Some(missing.text));
  }

  Ok(balance_spent(ground, provider, None).await.map(|closed| closed.reason))
}

// ---- the facts of a row's road ----

/// What is kept of a row's road between its runs: the road it moved to, or that nothing could answer.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "kebab-case")]
pub enum Kept {
  Moved { road: Road },
  Closed,
}

/// One fact of a row's road, published once (docs/api.md, 「Events」).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Fact {
  Moved {
    from: Option<Road>,
    to: Road,
    reasons: Vec<Closed>,
  },
  Returned {
    from: Option<Road>,
    to: Road,
  },
  Closed {
    reasons: Vec<Closed>,
    command: Option<String>,
    reopens_at: Option<i64>,
  },
}

/// What a row's road comes to as work goes out on `took` — none where nothing could — against what was kept
/// of it: the fact to publish, where one is new, and what is kept after it. Work on the head of its walk
/// with nothing kept is no fact; a move to where the last move already went is none either, and nor is a
/// closed road that was already closed. Work back on the head of its walk is told only once a run there has
/// `answered`: one that only goes out tells nothing and leaves what is kept as it was.
pub fn fact(
  kept: Option<&Kept>,
  resolution: &Resolution,
  took: Option<&Road>,
  failed: &[Closed],
  answered: bool,
) -> (Option<Fact>, Option<Kept>) {
  let Some(took) = took else {
    let fact = (kept != Some(&Kept::Closed)).then(|| Fact::Closed {
      reasons: resolution.closed().into_iter().cloned().chain(failed.iter().cloned()).collect(),
      command: resolution.command().map(|(_, command)| command.to_owned()),
      reopens_at: resolution.reopens_at(),
    });

    return (fact, Some(Kept::Closed));
  };
  let head = resolution.head();

  if head.as_ref().is_none_or(|head| head.provider == took.provider) {
    if !answered && kept.is_some() {
      return (None, kept.cloned());
    }

    let fact = match kept {
      Some(Kept::Moved { road }) => Some(Fact::Returned {
        from: Some(road.clone()),
        to: took.clone(),
      }),
      Some(Kept::Closed) => Some(Fact::Returned {
        from: None,
        to: took.clone(),
      }),
      None => None,
    };

    return (fact, None);
  }

  let again = matches!(kept, Some(Kept::Moved { road }) if road.provider == took.provider && road.model == took.model);
  let fact = (!again).then(|| Fact::Moved {
    from: match kept {
      Some(Kept::Moved { road }) => Some(road.clone()),
      _ => head.clone(),
    },
    to: took.clone(),
    reasons: resolution.passed().into_iter().cloned().chain(failed.iter().cloned()).collect(),
  });

  (fact, Some(Kept::Moved { road: took.clone() }))
}

/// A row's road moved off the head of its walk: the road it moved from and to, and why each provider passed
/// could not answer.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RoadMoved {
  pub fact: &'static str,
  pub supervisor: Option<String>,
  pub role: Option<String>,
  pub from: Option<Road>,
  pub to: Road,
  pub reasons: Vec<Closed>,
}

impl Event for RoadMoved {
  const NAME: &'static str = "road.changed";
}

/// A row's road back on the head of its walk after a move.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RoadReturned {
  pub fact: &'static str,
  pub supervisor: Option<String>,
  pub role: Option<String>,
  pub from: Option<Road>,
  pub to: Road,
}

impl Event for RoadReturned {
  const NAME: &'static str = "road.changed";
}

/// Nothing in a row's walk can answer: the head of that walk, every provider's reason, what a person does to
/// reopen the first road a person can, and the moment the first that waits for one reopens.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RoadClosed {
  pub fact: &'static str,
  pub supervisor: Option<String>,
  pub role: Option<String>,
  pub head: Option<Road>,
  pub reasons: Vec<Closed>,
  pub command: Option<String>,
  pub reopens_at: Option<i64>,
}

impl Event for RoadClosed {
  const NAME: &'static str = "road.changed";
}

/// That a row's work goes out on `took` now (none where nothing in its order could answer), told once: the
/// fact it comes to published on the bus, and what is kept of the road written for the next run. `failed`
/// are the roads the work was tried on and that did not answer, beside the ones the resolution passed. Work
/// back on the head of its walk is told by [`answered`], once a run there has answered.
pub async fn went(ground: &Ground, resolution: &Resolution, took: Option<&Road>, failed: &[Closed]) {
  told(ground, resolution, took, failed, false).await;
}

/// That a run on `took` answered: where the row's road had moved or closed and `took` is the head of its walk,
/// the road is back, told once (docs/provider-order.md, 「The facts told」).
pub async fn answered(ground: &Ground, resolution: &Resolution, took: &Road) {
  told(ground, resolution, Some(took), &[], true).await;
}

// What is kept of every row's road is read, judged and written by one run at a time, so runs that go out or
// answer together tell one fact once.
static TELLING: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

async fn told(
  ground: &Ground,
  resolution: &Resolution,
  took: Option<&Road>,
  failed: &[Closed],
  answered: bool,
) {
  let _one_at_a_time = TELLING.lock().await;
  let db = &ground.db;
  let key = resolution.kept_key();
  let kept = match settings::get(db, &key).await {
    Ok(kept) => kept.and_then(|text| serde_json::from_str::<Kept>(&text).ok()),
    Err(why) => {
      return eprintln!("road {}: what was kept of it could not be read: {}", resolution.row, why.detail);
    }
  };
  let (fact, after) = fact(kept.as_ref(), resolution, took, failed, answered);

  if after != kept {
    let written = match &after {
      Some(after) => settings::set(db, &key, &serde_json::to_string(after).unwrap_or_default()).await,
      None => settings::forget(db, &key).await,
    };

    if let Err(why) = written {
      eprintln!("road {}: what is kept of it was not written: {}", resolution.row, why.detail);
    }
  }

  let key = resolution.row.clone();
  let (supervisor, role) = if resolution.supervisor {
    (Some(key.clone()), None)
  } else {
    (None, Some(key.clone()))
  };

  match fact {
    None => {}
    Some(Fact::Moved { from, to, reasons }) => {
      println!("road {key}: moved to {}", to.words());
      ground.events.publish(RoadMoved {
        fact: "road-moved",
        supervisor,
        role,
        from,
        to,
        reasons,
      });
    }
    Some(Fact::Returned { from, to }) => {
      println!("road {key}: back on {}", to.words());
      ground.events.publish(RoadReturned {
        fact: "road-returned",
        supervisor,
        role,
        from,
        to,
      });
    }
    Some(Fact::Closed {
      reasons,
      command,
      reopens_at,
    }) => {
      println!("road {key}: no provider of the order can answer");
      ground.events.publish(RoadClosed {
        fact: "road-closed",
        supervisor,
        role,
        head: resolution.head(),
        reasons,
        command,
        reopens_at,
      });
    }
  }
}
