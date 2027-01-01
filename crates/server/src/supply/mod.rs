//! A person's supply inside a road (docs/supply.md): the supply hook, the source a run takes as it starts, its
//! reservations and their settlement, the meter that extends them while the run goes and finds a source run out,
//! and the facts told. A run of no account or of the administrator's account takes no source of a person's and is
//! only recorded; every rule here holds for the runs of the other accounts. Which sources a person's run may take
//! is the hook's order; where organisation supply goes out is read off the delegation chain (`sources`).

pub mod hook;
pub mod meter;
pub mod reservations;
pub mod sources;
pub mod told;
pub mod withheld;

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use policy::fill_marks;
use policy::organisation::ORGANISATION;
use policy::supply::SUPPLY;
use store::{one, run};

use crate::Refusal;
use crate::control::claude_accounts::{
  Carrying, Judging, carried_for_user, closed_why, held_for_user, limit_end, moment_words, walk_for_user,
};
use crate::places::Ground;
use crate::platform_reads::Asker;
pub use hook::Kind;

/// The source of a person's own credential.
pub const PERSONAL: &str = "personal";
/// The source the deployment's own runs go out on, which reserve nothing: the platform's.
pub const PLATFORM: &str = "platform";
/// The Claude Code provider, whose credentials are its accounts.
pub const CLAUDE_CODE: &str = "claude-code";
/// The provider whose models are the deployment's own registrations, which no person brings.
pub const REGISTERED: &str = "registered";

/// The source a run goes out on.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Source {
  /// The platform's own credentials, reserved nowhere: a run of no account (docs/supply.md, 「The sources」).
  Deployment,
  /// The person's own credential: a Claude login or key of theirs, or their own key of a gateway road.
  Personal,
  /// A gateway road's member or a registration the person owns, which no key of theirs carries
  /// (docs/supply.md, 「Owned supply」).
  Owned,
  /// An organisation unit's own credential, on the person's path, with the store's row of the reservation it
  /// goes out on (docs/supply.md, 「Organisation supply」).
  Organisation { unit: i64, reservation: i64 },
}

impl Source {
  /// The word the ledger keeps of it.
  pub fn word(&self) -> &str {
    match self {
      Self::Deployment => PLATFORM,
      Self::Personal | Self::Owned => PERSONAL,
      Self::Organisation { .. } => &ORGANISATION.sources.organisation_word,
    }
  }

  /// Whether the credential is a person's own, a road member or registration they own, or their
  /// organisation's: a refusal of it is theirs to answer for, so it rests their source for its person to top
  /// up or set again and blocks no road (`docs/supply.md`, 「Running out mid-send」).
  pub fn is_persons_own(&self) -> bool {
    matches!(self, Self::Personal | Self::Owned | Self::Organisation { .. })
  }

  /// The reservation it goes out on, where it holds one.
  pub fn reservation(&self) -> Option<i64> {
    match self {
      Self::Organisation { reservation, .. } => Some(*reservation),
      _ => None,
    }
  }
}

/// The source word of an organisation's own credential in an order.
pub fn organisation_word() -> &'static str {
  &ORGANISATION.sources.organisation_word
}

/// A run's supply as it was chosen: the key its asks are made under, the person, the road and the source, and the
/// order the hook gave, which a source that runs out hands on along.
#[derive(Clone, Debug, PartialEq)]
pub struct Chosen {
  pub run: String,
  pub account: Option<i64>,
  pub provider: String,
  pub model: String,
  pub source: Source,
  pub order: Vec<String>,
  /// The units on the person's path whose own supply the run may take, the nearest first; none where the chain
  /// leaves organisation supply closed.
  pub units: Vec<i64>,
  /// The next step a money ask of the run takes.
  pub step: i64,
  /// The key row the run's road names, which a gateway road's run goes out on alone (docs/supply.md, 「A road
  /// naming a credential」).
  pub key: Option<i64>,
}

impl Chosen {
  /// The deployment's own run: on the platform's credentials, reserved nowhere.
  pub fn deployment(run: String, provider: &str, model: &str) -> Self {
    Self {
      run,
      account: None,
      provider: provider.to_owned(),
      model: model.to_owned(),
      source: Source::Deployment,
      order: Vec::new(),
      units: Vec::new(),
      step: 0,
      key: None,
    }
  }
}

/// What the choice comes to: a source to go out on, or none left with the sentence that says so.
#[derive(Clone, Debug, PartialEq)]
pub enum Choice {
  Go(Chosen),
  Closed(Closed),
}

/// Why no source is left for a run: what kept the last source tried from taking it. It names the sentence a person
/// is told and the word the room's line carries (docs/supply.md, 「Running out mid-send」 and 「The facts told」).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shortfall {
  /// The order named no source.
  NoOrder,
  /// The person's chain closed every source the order named.
  Withheld,
  /// The person holds no open login or key of their own for the road's provider.
  NoPersonal,
  /// The provider refused the person's own key for the road.
  OwnRefused,
  /// No unit of the person's path holds an open credential for the road's provider.
  NoOrganisation,
  /// The hook refused a reservation of the organisation's own supply.
  OrganisationRefused,
  /// The person's chain withholds the run's model.
  ModelWithheld,
  /// The source the run went out on ran out mid-run and no other took it.
  RanOut,
  /// The run's road names a credential whose source the person's order does not hold.
  CredentialClosed,
  /// A login the source holds is at its usage limit.
  Limit,
  /// A login or key the source holds cannot answer: switched off, to be signed in again, refused or out of
  /// balance.
  OwnClosed,
}

impl Shortfall {
  /// The word the room's line and the `supply.changed` fact carry.
  pub fn word(self) -> &'static str {
    match self {
      Self::NoOrder => "no-order",
      Self::Withheld => "withheld",
      Self::NoPersonal => "no-personal",
      Self::OwnRefused => "own-refused",
      Self::NoOrganisation => "no-organisation",
      Self::OrganisationRefused => "organisation-refused",
      Self::ModelWithheld => "model-withheld",
      Self::CredentialClosed => "credential-closed",
      Self::RanOut => "ran-out",
      Self::Limit => "limit",
      Self::OwnClosed => "own-closed",
    }
  }

  // The policy's sentence for it, with its marks still to fill.
  fn sentence(self) -> &'static str {
    let words = &SUPPLY.words.closed;

    match self {
      Self::NoOrder => &words.no_order,
      Self::Withheld => &words.withheld,
      Self::NoPersonal => &words.no_personal,
      Self::OwnRefused => &words.own_refused,
      Self::NoOrganisation => &words.no_organisation,
      Self::OrganisationRefused => &words.organisation_refused,
      Self::ModelWithheld => &words.model_withheld,
      Self::RanOut => &words.ran_out,
      Self::CredentialClosed => &words.credential_closed,
      Self::Limit => &words.limit,
      Self::OwnClosed => &words.own_closed,
    }
  }

  // How much a reason says of why a run has no source: a limit most, then a login or key held and closed, and
  // holding none least.
  fn telling(self) -> u8 {
    match self {
      Self::Limit => 3,
      Self::OwnClosed | Self::OwnRefused | Self::CredentialClosed | Self::OrganisationRefused => 2,
      Self::Withheld | Self::ModelWithheld | Self::RanOut => 1,
      Self::NoOrder | Self::NoPersonal | Self::NoOrganisation => 0,
    }
  }
}

/// No source left for a run.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Closed {
  pub why: Shortfall,
  pub source: String,
  pub reason: String,
  pub reopens_at: Option<i64>,
  pub sentence: String,
}

impl Closed {
  /// No source left, the last one tried named with why, and the one sentence a person is told for that reason.
  pub fn of(why: Shortfall, source: &str, reason: String, reopens_at: Option<i64>) -> Self {
    let reopens = reopens_at.map_or_else(String::new, |at| {
      fill_marks(&SUPPLY.words.reopens, &[("at", &moment_words(at / 1000))])
    });
    let sentence = fill_marks(
      why.sentence(),
      &[("source", source), ("reopens", &reopens), ("settings", &SUPPLY.words.settings_section)],
    );

    Self {
      why,
      source: source.to_owned(),
      reason,
      reopens_at,
      sentence,
    }
  }

  // Of this closing and a later source's, the one a person is told: the more telling reason, of two limits the
  // one that ends sooner, and otherwise the later.
  fn or_told(self, next: Self) -> Self {
    let sooner = |closed: &Self| closed.reopens_at.unwrap_or(i64::MAX);
    let keeps = match self.why.telling().cmp(&next.why.telling()) {
      std::cmp::Ordering::Greater => true,
      std::cmp::Ordering::Less => false,
      std::cmp::Ordering::Equal => self.why == Shortfall::Limit && sooner(&self) < sooner(&next),
    };

    if keeps { self } else { next }
  }
}

/// What a run asks as it starts.
#[derive(Clone, Debug)]
pub struct Asked<'a> {
  pub kind: Kind,
  /// The run's own number: the job's id, or the ledger run a supervisor's send opened.
  pub id: i64,
  pub agent: &'a str,
  pub account: Option<i64>,
  pub provider: &'a str,
  pub model: &'a str,
  /// The credential the run's road names, where it names one: a Claude account, or a key as `key:<row>`
  /// (docs/supply.md, 「A road naming a credential」).
  pub credential: Option<&'a str>,
  pub job: Option<i64>,
  pub supervisor: Option<&'a str>,
  pub room: Option<i64>,
}

// Each agent's supply as its last run chose it, by the data root it was chosen under and the agent, so two
// stores a process serves at once never read each other's.
static CHOSEN: Mutex<Option<HashMap<(PathBuf, String), Chosen>>> = Mutex::new(None);

fn chosen_map<T>(work: impl FnOnce(&mut HashMap<(PathBuf, String), Chosen>) -> T) -> T {
  let mut held = CHOSEN.lock().unwrap_or_else(|poisoned| poisoned.into_inner());

  work(held.get_or_insert_with(HashMap::new))
}

/// The supply an agent's run goes out on now, where its run chose one.
pub fn chosen_for(data_root: &Path, agent: &str) -> Option<Chosen> {
  chosen_map(|map| map.get(&(data_root.to_path_buf(), agent.to_owned())).cloned())
}

/// The name a job's supply is kept under beside its checkout's.
pub fn job_key(job: i64) -> String {
  format!("job:{job}")
}

/// The supply an agent's run goes out on from now.
pub fn remember(data_root: &Path, agent: &str, chosen: &Chosen) {
  chosen_map(|map| map.insert((data_root.to_path_buf(), agent.to_owned()), chosen.clone()));
}

/// A run's supply kept for its agent, and a person's source that is not the one their agent's last run took
/// told as a move (docs/supply.md, 「The facts told」).
pub async fn settle_choice(
  ground: &Ground,
  agent: &str,
  chosen: &Chosen,
  job: Option<i64>,
  told: &told::Told,
) {
  let before = chosen_for(&ground.roots.data, agent);

  remember(&ground.roots.data, agent, chosen);
  told::reopened(ground, told).await;

  let Some(before) = before.filter(|before| chosen.account.is_some() && before.account == chosen.account)
  else {
    return;
  };

  if before.source.word() != chosen.source.word() {
    let why = fill_marks(&SUPPLY.words.taken_first, &[("source", chosen.source.word())]);

    told::moved_on(ground, chosen, job, told, before.source.word(), chosen.source.word(), &why).await;
  }
}

/// The person a run is for, whoever they are; none for the deployment's own runs.
pub async fn person(_ground: &Ground, account: Option<i64>) -> Result<Option<i64>, Refusal> {
  Ok(account)
}

/// The account a named agent's runs are for: the supervisor's, else the role agent's.
pub async fn account_of(ground: &Ground, agent: &str) -> Result<Option<i64>, Refusal> {
  Ok(acting(ground, agent).await?.account.and_then(|account| account.parse().ok()))
}

/// The account whose supply a named agent's runs go out on: `account_of`'s, a supervisor serving the platform's
/// among them, since a run is always its account's (docs/supervisors.md, 「Serving the platform」).
pub async fn payer_of(ground: &Ground, agent: &str) -> Result<Option<i64>, Refusal> {
  Ok(acting(ground, agent).await?.account.and_then(|account| account.parse().ok()))
}

/// The account a supervisor's runs go out on the supply of: its own, whether or not it serves the platform.
pub fn payer_of_supervisor(supervisor: &crate::supervisors::Supervisor) -> Option<i64> {
  supervisor.owner_account
}

async fn acting(ground: &Ground, agent: &str) -> Result<crate::person_nodes::ActingFor, Refusal> {
  crate::person_nodes::acting_for(
    &ground.db,
    &ground.roots.data,
    crate::person_nodes::Caller {
      agent,
      role: None,
      checkout: None,
    },
    None,
  )
  .await
}

/// The Claude logins a run walks, for the supply it goes out on: a person's own on personal supply, none on a platform
/// source, which holds no Claude login, a unit's own on organisation supply, and otherwise those of `owner`, whom the
/// run's agent belongs to (docs/supply.md, 「Who owns a login」).
pub fn carrying(chosen: Option<&Chosen>, owner: Carrying) -> Carrying {
  match chosen.map(|chosen| (&chosen.source, chosen.account)) {
    Some((Source::Personal | Source::Owned, Some(account))) => Carrying::Own(account),
    Some((Source::Organisation { unit, .. }, Some(_))) => Carrying::Organisation(*unit),
    _ => owner,
  }
}

/// The name a gateway road's run is sent under on the person's own key or their organisation's: its member's
/// name marked with the person or the unit (docs/own-llm.md, 「Personal members」); none where the run goes out on
/// the member's own name, the platform's, one the person owns, or one the unit itself owns — a member filed
/// under the unit carries the unit's own key and needs no variant (`docs/supply.md`, 「Organisation supply」).
pub fn personal_member(
  chosen: Option<&Chosen>,
  machine: &harness_providers::Machine,
  name: &str,
) -> Option<String> {
  let chosen = chosen?;

  if let (Some(key), Source::Personal | Source::Organisation { .. }, Some(_)) =
    (chosen.key, &chosen.source, chosen.account)
  {
    return Some(format!("{name}@k{key}"));
  }

  match (&chosen.source, chosen.account) {
    (Source::Personal, Some(account)) => Some(format!("{name}@u{account}")),
    (Source::Organisation { unit, .. }, Some(_)) => {
      let own = harness_providers::member::member_named(machine, &chosen.provider, name)
        .is_ok_and(|held| held.is_some_and(|member| member.unit == Some(*unit)));

      (!own).then(|| format!("{name}@o{unit}"))
    }
    _ => None,
  }
}

/// The organisation unit a model is filed under, none where no unit owns it: a registration by its own row, a
/// gateway road's member by the members file; a Claude account's unit is read by the walk of its logins
/// (docs/supply.md, 「Owned supply」).
pub async fn model_unit(ground: &Ground, provider: &str, model: &str) -> Result<Option<i64>, Refusal> {
  match provider {
    CLAUDE_CODE => Ok(None),
    REGISTERED => Ok(
      one(
        &ground.db,
        r#"SELECT "owner_unit" FROM "registered_models" WHERE "name" = $1"#,
        vec![model.into()],
      )
      .await?
      .map(|row| row.try_get::<Option<i64>>("", "owner_unit"))
      .transpose()?
      .flatten(),
    ),
    road => Ok(
      harness_providers::member::member_named(&ground.machine(), road, model)
        .map_err(Refusal::failed)?
        .and_then(|member| member.unit),
    ),
  }
}

/// The account that owns the model a run on the road goes out on, none for the platform's: a gateway road's
/// member by the members file, a registration by its own row; a Claude account's owner is read by the walk
/// of its logins (docs/supply.md, 「Owned supply」).
pub async fn owner_of(ground: &Ground, provider: &str, model: &str) -> Result<Option<i64>, Refusal> {
  match provider {
    CLAUDE_CODE => Ok(None),
    REGISTERED => Ok(
      one(
        &ground.db,
        r#"SELECT "owner_account" FROM "registered_models" WHERE "name" = $1"#,
        vec![model.into()],
      )
      .await?
      .map(|row| row.try_get::<Option<i64>>("", "owner_account"))
      .transpose()?
      .flatten(),
    ),
    road => Ok(
      harness_providers::member::member_named(&ground.machine(), road, model)
        .map_err(Refusal::failed)?
        .and_then(|member| member.account),
    ),
  }
}

/// The person's own supply open for the road's provider, where one is: a Claude login or key that can answer
/// now; on a gateway road the road's member they own, else an open key of the road; or the registration they
/// own.
pub async fn personal_source(
  ground: &Ground,
  account: i64,
  provider: &str,
  model: &str,
) -> Result<Option<Source>, Refusal> {
  if provider == CLAUDE_CODE {
    let open = !walk_for_user(Judging::of(ground), Carrying::Own(account), Some(model))
      .await
      .map_err(|refused| Refusal::failed(refused.error))?
      .is_empty();

    return Ok(open.then_some(Source::Personal));
  }

  if owner_of(ground, provider, model).await? == Some(account) {
    // A local AI of theirs carries their runs only while it is on and their chain allows it (docs/supply.md, 「A
    // person's local AI」).
    if provider == REGISTERED && crate::local_ai::is_local(&ground.db, model).await? {
      let on = crate::local_ai::of_person(&ground.db, account)
        .await?
        .iter()
        .any(|one| one.registration == model && one.enabled);

      if !on || local_withheld(ground, account).await {
        return Ok(None);
      }
    }

    return Ok(Some(Source::Owned));
  }

  if provider == REGISTERED {
    return Ok(None);
  }

  let keyed = one(
    &ground.db,
    r#"SELECT 1 AS "open" FROM "personal_supply"
       WHERE "owner_account" = $1 AND "road" = $2 AND "enabled" AND "refused_at" IS NULL LIMIT 1"#,
    vec![account.into(), provider.into()],
  )
  .await?
  .is_some();

  Ok(keyed.then_some(Source::Personal))
}

// Whether the person's chain forbids them a local AI of their own; an account service that does not answer forbids
// it too, so no run goes out on what the chain may close.
async fn local_withheld(ground: &Ground, account: i64) -> bool {
  !crate::local_ai::allowed(ground, account).await.unwrap_or(false)
}

/// Whether the run's model is a local AI of the person's that their chain forbids.
async fn own_local_withheld(
  ground: &Ground,
  account: i64,
  provider: &str,
  model: &str,
) -> Result<bool, Refusal> {
  if provider != REGISTERED || owner_of(ground, provider, model).await? != Some(account) {
    return Ok(false);
  }

  Ok(crate::local_ai::is_local(&ground.db, model).await? && local_withheld(ground, account).await)
}

/// Whether the person holds a key of their own for the road that its provider refused, where none of theirs is open.
async fn own_key_refused(ground: &Ground, account: i64, provider: &str) -> Result<bool, Refusal> {
  if provider == CLAUDE_CODE || provider == REGISTERED {
    return Ok(false);
  }

  Ok(
    one(
      &ground.db,
      r#"SELECT 1 AS "refused" FROM "personal_supply"
         WHERE "owner_account" = $1 AND "road" = $2 AND "enabled" AND "refused_at" IS NOT NULL LIMIT 1"#,
      vec![account.into(), provider.into()],
    )
    .await?
    .is_some(),
  )
}

/// The nearest unit of `units` whose own supply is open for the road's provider, where one is: a Claude account
/// of the unit's that can answer now for a Claude Code road, an open key of the unit's or a member of the road
/// the unit itself owns for a gateway road, or the run's model as a registration filed under the unit for the
/// registry's provider (docs/supply.md, 「Organisation supply」).
pub async fn organisation_source(
  ground: &Ground,
  units: &[i64],
  provider: &str,
  model: &str,
) -> Result<Option<i64>, Refusal> {
  for unit in units {
    let open = match provider {
      CLAUDE_CODE => !walk_for_user(Judging::of(ground), Carrying::Organisation(*unit), Some(model))
        .await
        .map_err(|refused| Refusal::failed(refused.error))?
        .is_empty(),
      // A registration answers the walk by its filing alone, as a person's own one answers personal supply;
      // whether the engine behind it stands is the gateway's to answer at the request.
      REGISTERED => model_unit(ground, REGISTERED, model).await? == Some(*unit),
      road => {
        one(
          &ground.db,
          r#"SELECT 1 AS "open" FROM "personal_supply"
             WHERE "owner_unit" = $1 AND "road" = $2 AND "enabled" AND "refused_at" IS NULL LIMIT 1"#,
          vec![(*unit).into(), road.into()],
        )
        .await?
        .is_some()
          || harness_providers::member::member_named(&ground.machine(), road, model)
            .map_err(Refusal::failed)?
            .is_some_and(|member| member.unit == Some(*unit))
      }
    };

    if open {
      return Ok(Some(*unit));
    }
  }

  Ok(None)
}

/// Whether the person's supply carries a run on each of `models` of a provider now, as a run's start walks it but
/// reserving nothing (docs/role-agents.md, 「A person's own agents」): a source of the hook's order holding a
/// credential for the road. The deployment's own runs go out on every road.
pub async fn carries(
  ground: &Ground,
  account: i64,
  provider: &str,
  models: &[String],
) -> Result<Vec<bool>, Refusal> {
  let Some(account) = person(ground, Some(account)).await? else {
    return Ok(vec![true; models.len()]);
  };
  let ask = hook::OrderAsk {
    run: format!("road-choice-{account}-{}", crate::now_ms()),
    account,
    provider: provider.to_owned(),
    model: models.first().cloned().unwrap_or_default(),
    kind: Kind::Send,
    job: None,
    supervisor: None,
    room: None,
  };
  // A provider the owner switched off or the person's chain closes carries nothing, as a run of it would find
  // its walk ended before any source (docs/supply.md, 「A closed provider is read as closed, not as absent」).
  if provider_state(ground, provider, account).await?.is_some() {
    return Ok(vec![false; models.len()]);
  }

  // A model the chain withholds carries nothing either; a chain that does not answer leaves the models unjudged,
  // and nothing is let through on it (docs/account-isolation.md, 「The platform mode」).
  let withheld = withheld::resolved(ground, provider, crate::chain::Subject::Person(account))
    .await
    .map_err(|why| {
      crate::relations::Unanswered(format!(
        "the models of {provider} withheld for account {account}: {why}"
      ))
    })?;

  let order = hook::order(&ground.hooks, ask).await.unwrap_or_else(|| vec![PERSONAL.to_owned()]);
  let units = sources::units_for(ground, account, &order).await;
  let mut carried = Vec::with_capacity(models.len());

  for model in models {
    if withheld.contains_key(model) {
      carried.push(false);
      continue;
    }

    let mut any = false;

    for source in &order {
      // A word naming no source agency knows carries nothing (docs/supply.md, 「The sources」).
      any = if source == PERSONAL {
        personal_source(ground, account, provider, model).await?.is_some()
      } else if source == organisation_word() {
        organisation_source(ground, &units, provider, model).await?.is_some()
      } else {
        false
      };

      if any {
        break;
      }
    }

    carried.push(any);
  }

  Ok(carried)
}

/// Who stands a provider off for a person: the owner's switch, or their chain holding
/// `provider.<code>.offered` off below a link that said it, with that link; none where its sources stand open
/// for them (docs/supply.md, 「A closed provider is read as closed, not as absent」).
pub enum ProviderOff {
  Owner,
  Chain(Option<String>),
}

impl ProviderOff {
  /// The word the reads carry it by.
  pub fn word(&self) -> &'static str {
    match self {
      Self::Owner => "owner",
      Self::Chain(_) => "chain",
    }
  }

  /// The link that closed the provider, where the chain did.
  pub fn link(&self) -> Option<String> {
    match self {
      Self::Owner => None,
      Self::Chain(from) => from.clone(),
    }
  }
}

pub async fn provider_state(
  ground: &Ground,
  provider: &str,
  person: i64,
) -> Result<Option<ProviderOff>, Refusal> {
  if !crate::control::harness::provider_enabled(&ground.db, provider)
    .await
    .map_err(|refused| Refusal::failed(refused.error))?
  {
    return Ok(Some(ProviderOff::Owner));
  }

  if !harness_providers::ARCHIVE_PROVIDERS.contains(&provider) {
    return Ok(None);
  }

  let key = format!("provider.{provider}.offered");
  let answer =
    crate::chain::resolve(&crate::apps::service(ground), &key, crate::chain::Subject::Person(person)).await;
  // A chain that does not answer leaves the offer unjudged, and nothing is let through on it
  // (docs/account-isolation.md, 「The platform mode」).
  let answered = answer.map_err(|why| {
    crate::relations::Unanswered(format!("the offer of provider {provider} for account {person}: {why}"))
  })?;

  if crate::chain::flag(answered.as_ref(), true) {
    return Ok(None);
  }

  // The link that closed the provider is the outermost that said so: what it closes, no link below opens.
  let from = answered
    .as_ref()
    .and_then(|answer| answer["layers"].as_array())
    .into_iter()
    .flatten()
    .find(|layer| layer["value"] == serde_json::Value::Bool(false))
    .and_then(|layer| layer["link"].as_str())
    .map(str::to_owned);

  Ok(Some(ProviderOff::Chain(from)))
}

/// The order a person's run walks: the hook's, or personal supply alone where nobody is registered, with the units
/// of their path organisation supply goes out on where the order names it.
///
/// Answers too whether the hook answered and named no source at all.
async fn order_of(
  ground: &Ground,
  asked: &Asked<'_>,
  run: &str,
  account: i64,
) -> (Vec<String>, Vec<i64>, bool) {
  let (order, withheld) = match hooked_order(ground, asked, run, account).await {
    Some(order) => {
      let withheld = order.is_empty();

      (order, withheld)
    }
    None => (vec![PERSONAL.to_owned()], false),
  };
  let units = sources::units_for(ground, account, &order).await;

  (order, units, withheld)
}

async fn hooked_order(ground: &Ground, asked: &Asked<'_>, run: &str, account: i64) -> Option<Vec<String>> {
  let ask = hook::OrderAsk {
    run: run.to_owned(),
    account,
    provider: asked.provider.to_owned(),
    model: asked.model.to_owned(),
    kind: asked.kind,
    job: asked.job,
    supervisor: asked.supervisor.map(str::to_owned),
    room: asked.room,
  };

  hook::order(&ground.hooks, ask).await
}

/// The key a run's money asks are made under: its kind, its number and the moment it chose, so a run after a
/// restart never takes an earlier run's key.
fn run_key(asked: &Asked<'_>) -> String {
  let kind = match asked.kind {
    Kind::Job => "job",
    Kind::Send => "send",
  };

  format!("{kind}-{}-{}", asked.id, crate::now_ms())
}

/// The source a run takes as it starts (docs/supply.md, 「Choosing a source as a run starts」): the deployment's
/// own runs the platform's, unreserved; a person's the first of their order that can take it inside the road,
/// their organisation's only once the hook reserved it, and none otherwise.
pub async fn choose(ground: &Ground, asked: &Asked<'_>) -> Result<Choice, Refusal> {
  let run = run_key(asked);
  let Some(account) = person(ground, asked.account).await? else {
    // The deployment's own run goes out on the platform's supply, which agency's key must hold.
    Asker::Own.holds(ground, "viewer", crate::platform_reads::SUPPLY).await?;

    return Ok(Choice::Go(Chosen::deployment(run, asked.provider, asked.model)));
  };
  let (order, units, withheld) = order_of(ground, asked, &run, account).await;

  if withheld {
    return Ok(Choice::Closed(order_withheld()));
  }

  if let Some(closed) = road_closed(ground, asked.provider, asked.model, Some(account)).await? {
    return Ok(Choice::Closed(closed));
  }

  let (order, units) = match asked.credential {
    Some(reference) => match named_sources(ground, asked.provider, reference, account, order, units).await?
    {
      Ok(narrowed) => narrowed,
      Err(closed) => return Ok(Choice::Closed(closed)),
    },
    None => (order, units),
  };
  let mut chosen = Chosen {
    run,
    account: Some(account),
    provider: asked.provider.to_owned(),
    model: asked.model.to_owned(),
    source: Source::Personal,
    order: order.clone(),
    units,
    step: 1,
    key: asked.credential.and_then(crate::credentials::key_id),
  };

  match next_walked_source(ground, &mut chosen, &order, named_login_of(asked)).await? {
    Ok(()) => Ok(Choice::Go(chosen)),
    Err(closed) => Ok(Choice::Closed(closed)),
  }
}

// The order a run on a road naming one credential walks (docs/supply.md, 「A road naming a credential」): the one
// source of the person's order that credential is, their own or the unit's that owns it, or, where their order does
// not hold it or the credential is no one's they stand for, why the run takes none. A credential the store no longer
// holds leaves the order as it is: the road's judgement closes such a road before the run asks.
async fn named_sources(
  ground: &Ground,
  provider: &str,
  reference: &str,
  account: i64,
  order: Vec<String>,
  units: Vec<i64>,
) -> Result<Result<(Vec<String>, Vec<i64>), Closed>, Refusal> {
  use crate::credentials;

  let Some(owner) = credentials::owner_named(&ground.db, provider, reference)
    .await
    .map_err(|refused| Refusal::failed(refused.error))?
  else {
    return Ok(Ok((order, units)));
  };
  let closed = |source: &str| {
    let reason =
      fill_marks(&SUPPLY.words.credential_closed, &[("credential", reference), ("source", source)]);

    Closed::of(Shortfall::CredentialClosed, source, reason, None)
  };
  let path = sources::path_for(ground, account).await;

  Ok(credentials::sources_for(credentials::wanted(owner, account, &path), &order, &units).map_err(closed))
}

// Why the walk may not go out on the road at all, none where it may (docs/supply.md, 「The sources a run walks」):
// the chain kind `provider.<code>.offered` off below a link turns every source of that provider off — the
// person's own, the units' and the platform's alike — and `provider.<code>.withheld-models` naming the road's
// model below a link turns that model's off; none turns either back on. A road the build carries no kind for,
// and a chain that says nothing, stand open.
async fn road_closed(
  ground: &Ground,
  provider: &str,
  model: &str,
  account: Option<i64>,
) -> Result<Option<Closed>, Refusal> {
  if !harness_providers::ARCHIVE_PROVIDERS.contains(&provider) {
    return Ok(None);
  }

  let key = format!("provider.{provider}.offered");

  let Some(account) = account else {
    // A run of no account stands on the platform alone, so the platform link's own word closes it.
    return Ok(match crate::chain_settings::platform(ground, &key).await {
      Ok(Some(serde_json::Value::Bool(false))) => Some(provider_off(provider)),
      _ => None,
    });
  };
  let service = crate::apps::service(ground);
  let offered = crate::chain::resolve(&service, &key, crate::chain::Subject::Person(account))
    .await
    .map_err(Refusal::failed)?;

  if !crate::chain::flag(offered.as_ref(), true) {
    return Ok(Some(provider_off(provider)));
  }

  let withheld = withheld::resolved(ground, provider, crate::chain::Subject::Person(account))
    .await
    .map_err(Refusal::failed)?;

  Ok(withheld.contains_key(model).then(|| model_withheld(provider, model)))
}

/// The first source of `sources` that can take the run, written on it; where none can, why the last one tried
/// could not.
pub async fn next_source(
  ground: &Ground,
  chosen: &mut Chosen,
  sources: &[String],
) -> Result<Result<(), Closed>, Refusal> {
  if let Some(closed) = road_closed(ground, &chosen.provider, &chosen.model, chosen.account).await? {
    return Ok(Err(closed));
  }

  next_walked_source(ground, chosen, sources, None).await
}

// The one login the run's road names, where it names a login rather than a key.
fn named_login_of<'a>(asked: &Asked<'a>) -> Option<&'a str> {
  asked.credential.filter(|reference| crate::credentials::key_id(reference).is_none())
}

// The walk itself, once the provider stands open below the run's links.
async fn next_walked_source(
  ground: &Ground,
  chosen: &mut Chosen,
  sources: &[String],
  login: Option<&str>,
) -> Result<Result<(), Closed>, Refusal> {
  let Some(account) = chosen.account else {
    Asker::Own.holds(ground, "viewer", crate::platform_reads::SUPPLY).await?;
    chosen.source = Source::Deployment;
    return Ok(Ok(()));
  };
  let mut last = no_order();

  for source in sources {
    // A word naming no source agency knows, such as one of the platform's sources that are no more, is passed over
    // (docs/supply.md, 「The sources」).
    let unit = match offer(ground, account, chosen, source, login).await? {
      None => continue,
      Some(Err(closed)) => {
        last = last.or_told(closed);
        continue;
      }
      Some(Ok(Offer::Personal(personal))) => {
        chosen.source = personal;
        return Ok(Ok(()));
      }
      Some(Ok(Offer::Organisation(unit))) => unit,
    };

    match reservations::reserve(ground, chosen, source, unit).await? {
      Ok(row) => {
        chosen.source = Source::Organisation {
          unit,
          reservation: row,
        };
        return Ok(Ok(()));
      }
      Err(reopens_at) => {
        let reason = fill_marks(&SUPPLY.words.refused, &[("source", source)]);

        last = last.or_told(Closed::of(Shortfall::OrganisationRefused, source, reason, reopens_at));
      }
    }
  }

  Ok(Err(last))
}

fn no_order() -> Closed {
  Closed::of(Shortfall::NoOrder, PLATFORM, SUPPLY.words.no_order.clone(), None)
}

// The hook answered an order naming no source: the person's chain closed every one.
fn order_withheld() -> Closed {
  Closed::of(Shortfall::Withheld, PLATFORM, SUPPLY.words.withheld.clone(), None)
}

// The provider's sources stand closed below the run's links.
fn provider_off(provider: &str) -> Closed {
  let reason = fill_marks(&SUPPLY.words.provider_off, &[("provider", provider)]);

  Closed::of(Shortfall::Withheld, PLATFORM, reason, None)
}

// The road's model stands withheld below the run's links.
fn model_withheld(provider: &str, model: &str) -> Closed {
  let reason = fill_marks(&SUPPLY.words.model_withheld, &[("model", model), ("provider", provider)]);

  Closed::of(Shortfall::ModelWithheld, PLATFORM, reason, None)
}

/// What one source of a person's order offers a run before anything is reserved on it.
enum Offer {
  /// The person's own credential, taken as it is.
  Personal(Source),
  /// The nearest unit of the person's path holding an open credential for the road, once the hook reserves it.
  Organisation(i64),
}

impl Offer {
  /// The Claude logins a run on it walks.
  fn carrying(&self, account: i64) -> Carrying {
    match self {
      Self::Personal(_) => Carrying::Own(account),
      Self::Organisation(unit) => Carrying::Organisation(*unit),
    }
  }
}

// Whether `source` of the order holds a credential that can take the run, or why it cannot: the person's own or their
// organisation's; none for a word naming no source agency knows, which the walk passes over.
async fn offer(
  ground: &Ground,
  account: i64,
  chosen: &Chosen,
  source: &str,
  login: Option<&str>,
) -> Result<Option<Result<Offer, Closed>>, Refusal> {
  if source == PERSONAL {
    if let Some(personal) = personal_source(ground, account, &chosen.provider, &chosen.model).await? {
      return Ok(Some(Ok(Offer::Personal(personal))));
    }

    if own_local_withheld(ground, account, &chosen.provider, &chosen.model).await? {
      return Ok(Some(Err(Closed::of(
        Shortfall::Withheld,
        PERSONAL,
        SUPPLY.words.withheld.clone(),
        None,
      ))));
    }

    let reason = fill_marks(&SUPPLY.words.no_personal, &[("provider", &chosen.provider)]);
    let (why, reopens_at) = personal_shortfall(ground, account, chosen, login).await?;

    return Ok(Some(Err(Closed::of(why, PERSONAL, reason, reopens_at))));
  }

  if source == organisation_word() {
    return Ok(Some(
      match organisation_source(ground, &chosen.units, &chosen.provider, &chosen.model).await? {
        Some(unit) => Ok(Offer::Organisation(unit)),
        None => {
          let reason = fill_marks(&ORGANISATION.sources.no_organisation, &[("provider", &chosen.provider)]);
          let (why, reopens_at) = organisation_shortfall(ground, chosen, login).await?;

          Err(Closed::of(why, source, reason, reopens_at))
        }
      },
    ));
  }

  Ok(None)
}

// Why the person's own supply cannot take the run, and the epoch millisecond it reopens where a limit closes it:
// what they hold for the road and cannot use now, or that they hold nothing for it.
async fn personal_shortfall(
  ground: &Ground,
  account: i64,
  chosen: &Chosen,
  login: Option<&str>,
) -> Result<(Shortfall, Option<i64>), Refusal> {
  let provider = chosen.provider.as_str();

  if provider == CLAUDE_CODE {
    let shut = logins_shortfall(ground, Carrying::Own(account), &chosen.model, login).await?;

    return Ok(shut.unwrap_or((Shortfall::NoPersonal, None)));
  }

  if own_key_refused(ground, account, provider).await? {
    return Ok((Shortfall::OwnRefused, None));
  }

  // A model of theirs that personal supply did not take is a local AI they switched off.
  let held = if provider == REGISTERED {
    owner_of(ground, provider, &chosen.model).await? == Some(account)
  } else {
    key_held(ground, "owner_account", account, provider).await?
  };

  Ok((if held { Shortfall::OwnClosed } else { Shortfall::NoPersonal }, None))
}

// Why no unit of the person's path can take the run, as `personal_shortfall` answers for their own supply.
async fn organisation_shortfall(
  ground: &Ground,
  chosen: &Chosen,
  login: Option<&str>,
) -> Result<(Shortfall, Option<i64>), Refusal> {
  let mut shut: Option<(Shortfall, Option<i64>)> = None;

  for unit in &chosen.units {
    let of_unit = match chosen.provider.as_str() {
      CLAUDE_CODE => logins_shortfall(ground, Carrying::Organisation(*unit), &chosen.model, login).await?,
      // A registration answers by its filing alone, so none is held and closed.
      REGISTERED => None,
      road => key_held(ground, "owner_unit", *unit, road)
        .await?
        .then_some((Shortfall::OwnClosed, None)),
    };

    shut = match (shut, of_unit) {
      (Some((Shortfall::Limit, held)), Some((Shortfall::Limit, next))) => {
        Some((Shortfall::Limit, held.into_iter().chain(next).min()))
      }
      (held @ Some((Shortfall::Limit, _)), _) => held,
      (held, next) => next.or(held),
    };
  }

  Ok(shut.unwrap_or((Shortfall::NoOrganisation, None)))
}

// Why the Claude logins carried for `carrying`, or the one of them the road names, cannot answer a run on
// `model`: a limit where one of them is at its limit, with the soonest epoch millisecond one opens, else closed;
// none where none is held.
async fn logins_shortfall(
  ground: &Ground,
  carrying: Carrying,
  model: &str,
  login: Option<&str>,
) -> Result<Option<(Shortfall, Option<i64>)>, Refusal> {
  let judging = Judging::of(ground);
  let failed = |refused: crate::control::Refused| Refusal::failed(refused.error);
  let now = crate::now_ms();
  let mut held = false;
  let mut opens: Option<i64> = None;

  for account in held_for_user(judging, carrying).await.map_err(failed)? {
    if login.is_some_and(|login| account.id != login) {
      continue;
    }

    held = true;

    if let Some(why) = closed_why(judging, &account, Some(model), now).await.map_err(failed)?
      && let Some(end) = limit_end(judging, &account.id, &why).await.map_err(failed)?
    {
      opens = Some(opens.map_or(end, |first| first.min(end)));
    }
  }

  Ok(held.then(|| match opens {
    Some(end) => (Shortfall::Limit, Some(end * 1000)),
    None => (Shortfall::OwnClosed, None),
  }))
}

// Whether a person or unit holds a key for the road at all, switched on or not.
async fn key_held(ground: &Ground, owner: &str, id: i64, road: &str) -> Result<bool, Refusal> {
  Ok(
    one(
      &ground.db,
      &format!(r#"SELECT 1 AS "held" FROM "personal_supply" WHERE "{owner}" = $1 AND "road" = $2 LIMIT 1"#),
      vec![id.into(), road.into()],
    )
    .await?
    .is_some(),
  )
}

/// The logins a person's run on Claude Code's road walks as the supply judges it, reserving nothing (docs/supply.md,
/// 「Who owns a login」): theirs, or their organisation's where their own carry none and their order takes it; none
/// where the judgement closes the road, cannot be asked or finds no person behind the run, the caller then standing
/// on the person's own.
pub async fn judged_logins(
  ground: &Ground,
  account: i64,
  agent: &str,
  kind: Kind,
  id: i64,
) -> Option<Carrying> {
  let asked = Asked {
    kind,
    id,
    agent,
    account: Some(account),
    provider: CLAUDE_CODE,
    model: "",
    credential: None,
    job: (kind == Kind::Job).then_some(id),
    supervisor: None,
    room: None,
  };

  match judged(ground, &asked).await.ok()?.ok()? {
    Carrying::Nobody => None,
    carrying => Some(carrying),
  }
}

/// The logins a run of a role seat walks as the supply judges it, reserving nothing: the seat's owner's, which a
/// person's seat swaps for their organisation's where their own carry none and their order takes it; any other
/// owner's as the seat names them (docs/supply.md, 「Who owns a login」).
pub async fn seat_logins(ground: &Ground, seat: &crate::role_agents::RoleAgent) -> Carrying {
  match seat.carrying() {
    Carrying::Own(account) => judged_logins(ground, account, &seat.name, Kind::Send, 0)
      .await
      .unwrap_or(Carrying::Own(account)),
    other => other,
  }
}

/// The Claude logins a run would walk if it started now, or why none is left, judged as a run's start walks its
/// order but reserving nothing (docs/api.md, 「supervisors」): a person's those of the first source of their order
/// that holds a credential for the road, a source the hook reserves counted as taking it; none for a run no person
/// stands behind.
pub async fn judged(ground: &Ground, asked: &Asked<'_>) -> Result<Result<Carrying, Closed>, Refusal> {
  Ok(judged_supply(ground, asked).await?.carrying)
}

/// A judgement of the road: the logins it is then judged on, or why none is left, and what the supply's own walk
/// came to where it found no source, which the road judged on the person's own logins does not say.
pub struct Judged {
  pub carrying: Result<Carrying, Closed>,
  pub shut: Option<Closed>,
}

/// `judged`, answering what closed the supply too: what a send of the road would end closed with.
pub async fn judged_supply(ground: &Ground, asked: &Asked<'_>) -> Result<Judged, Refusal> {
  let closed_by = |closed: Closed| Judged {
    carrying: Err(closed.clone()),
    shut: Some(closed),
  };
  let going = |carrying: Carrying| Judged {
    carrying: Ok(carrying),
    shut: None,
  };
  let Some(account) = person(ground, asked.account).await? else {
    return Ok(going(Carrying::Nobody));
  };
  let run = format!("road-judged-{account}-{}", crate::now_ms());
  let (order, units, withheld) = order_of(ground, asked, &run, account).await;

  if withheld {
    return Ok(closed_by(order_withheld()));
  }

  if let Some(closed) = road_closed(ground, asked.provider, asked.model, Some(account)).await? {
    return Ok(closed_by(closed));
  }

  let (order, units) = match asked.credential {
    Some(reference) => match named_sources(ground, asked.provider, reference, account, order, units).await?
    {
      Ok(narrowed) => narrowed,
      Err(closed) => return own_or_closed(ground, asked, account, closed).await,
    },
    None => (order, units),
  };
  let chosen = Chosen {
    run,
    account: Some(account),
    provider: asked.provider.to_owned(),
    model: asked.model.to_owned(),
    source: Source::Personal,
    order: order.clone(),
    units,
    step: 1,
    key: None,
  };
  let mut last = no_order();

  for source in &order {
    match offer(ground, account, &chosen, source, named_login_of(asked)).await? {
      None => {}
      Some(Ok(offered)) => return Ok(going(offered.carrying(account))),
      Some(Err(closed)) => last = last.or_told(closed),
    }
  }

  own_or_closed(ground, asked, account, last).await
}

/// Where the judgement finds no source, the person's own logins, the only ones a run of theirs walks, or why none
/// is left. On Claude Code's road a person who holds logins of their own, none of them open now, is judged on those
/// logins, so the road says why each is closed — its limit, its sign-in and the command that signs it in again —
/// rather than that they hold none.
async fn own_or_closed(
  ground: &Ground,
  asked: &Asked<'_>,
  account: i64,
  closed: Closed,
) -> Result<Judged, Refusal> {
  if asked.provider == CLAUDE_CODE
    && asked.credential.is_none()
    && !carried_for_user(Judging::of(ground), Carrying::Own(account))
      .await
      .map_err(|refused| Refusal::failed(refused.error))?
      .is_empty()
  {
    return Ok(Judged {
      carrying: Ok(Carrying::Own(account)),
      shut: Some(closed),
    });
  }

  Ok(Judged {
    carrying: Err(closed.clone()),
    shut: Some(closed),
  })
}

/// The sources of a run's order after personal supply, for a run whose own credential was refused.
pub fn after_personal(chosen: &Chosen) -> Vec<String> {
  chosen.order.iter().filter(|source| *source != PERSONAL).cloned().collect()
}

/// A run on a model the person owns that refused it, passed over to the rest of its order: the next source
/// after personal supply that can take it, or why none can (docs/supply.md, 「Owned supply」).
pub async fn pass_owned(ground: &Ground, chosen: &Chosen) -> Result<Choice, Refusal> {
  let mut next = chosen.clone();

  Ok(match next_source(ground, &mut next, &after_personal(chosen)).await? {
    Ok(()) => Choice::Go(next),
    Err(closed) => Choice::Closed(closed),
  })
}

/// A person's own key for a gateway road, or their organisation unit's, found refused by its provider, where the
/// run went out on one: it waits for its owner, the person told once, and its next key or the next source is taken
/// (docs/supply.md, 「Running out mid-send」 and 「Organisation supply」). A run on a model the person owns, or on a
/// Claude login, marks no key. Answers the key marked.
pub async fn refuse_personal_key(ground: &Ground, chosen: &Chosen) -> Result<Option<i64>, Refusal> {
  let (owner, id) = match (&chosen.source, chosen.account) {
    (Source::Personal, Some(account)) => ("owner_account", account),
    (Source::Organisation { unit, .. }, Some(_)) => ("owner_unit", *unit),
    _ => return Ok(None),
  };
  if chosen.provider == CLAUDE_CODE {
    return Ok(None);
  }
  let road = chosen.provider.as_str();
  let Some(row) = one(
    &ground.db,
    &format!(
      r#"SELECT "id" FROM "personal_supply"
         WHERE "{owner}" = $1 AND "road" = $2 AND "enabled" AND "refused_at" IS NULL ORDER BY "place" LIMIT 1"#
    ),
    vec![id.into(), road.into()],
  )
  .await?
  else {
    return Ok(None);
  };
  let id: i64 = row.try_get("", "id")?;

  run(
    &ground.db,
    r#"UPDATE "personal_supply" SET "refused_at" = $2 WHERE "id" = $1"#,
    vec![id.into(), crate::now_ms().into()],
  )
  .await?;

  Ok(Some(id))
}
