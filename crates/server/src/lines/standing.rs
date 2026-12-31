//! What a line stands on the gateway (docs/own-llm.md, 「Claude Code in the pane」): the model a run goes out
//! on — a registration of the registry's, or a member of an external provider's road — the address of a
//! registration its session is placed on, and the command the program is stood on, with the place's
//! settings, the picker's row and the headers and variables the run carries to the gateway. Beside them the
//! two readings a kept session is judged by: how long an unused one stands, and what the prefix it opened
//! against reduces to.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use harness_providers::claude_code::ClaudeCode;
use harness_providers::registered::Registered;
use harness_providers::{Machine, Provider};
use policy::control_words::CONTROL_WORDS;
use policy::fill_marks;
use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};

use super::claude;
use super::place::{Holds, Place, write_place_settings};
use super::prefix::{PrefixReading, prefix_digest};
use super::worker::worker_run;
use super::{Trees, fault};
use crate::control::registry;
use crate::places::Ground;
use crate::places::trust::{config_file, ready_config};
use crate::worker_session::warmth;
use crate::{Refusal, now_ms};
use store::{all, run};

/// How long a worker's kept session on a model stands unused before its record is retired: the cache
/// lifetime its Claude Code session is judged warm by, or the life the environment gives a session where
/// that is sooner (docs/sessions.md, 「A worker's session per model」), so no session whose cache has gone
/// is resumed.
pub async fn session_ttl_ms(ground: &Ground, model: &str) -> Option<i64> {
  let configured = ground
    .vars()
    .get("BMO_WORKER_SESSION_TTL_MINUTES")
    .and_then(|minutes| minutes.trim().parse::<i64>().ok())
    .filter(|minutes| *minutes > 0)
    .map(|minutes| minutes * 60_000);
  let lifetime = warmth::lifetime_ms("claude-code", model);

  warmth::record_ttl_ms(configured, lifetime)
}

/// The prefix the worker line opens a session on in `cwd`, on `model` at `effort` — the line's own where
/// none is named — as one short word.
pub async fn worker_prefix_digest(
  ground: &Ground,
  trees: &Trees,
  cwd: &str,
  model: &str,
  effort: Option<&str>,
) -> Result<String, Refusal> {
  let source = trees.source.to_string_lossy().into_owned();
  // The run this stands for is no one's yet, so it names no login and its base prompt is the line's own.
  let mut line = worker_run(ground, trees, None, None, model, &source).await?;

  if let Some(effort) = effort {
    line.effort = effort.to_owned();
  }

  let args = claude::worker_args(&line, &line.settings, None)?;

  Ok(prefix_digest(&PrefixReading {
    cwd: Path::new(cwd),
    args: &args,
    code_root: &trees.code,
    source_root: &trees.source,
    data_root: &trees.data,
    home: &trees.home,
    plugin_dir: &line.plugin_dir,
    settings: &line.settings,
    rules: &line.rules,
    mcp_config: &line.mcp_config,
  }))
}

/// The tree the place's status verb is run out of: the deployed one where it holds the verbs' binary, the
/// running code's otherwise.
pub fn status_root(ground: &Ground) -> PathBuf {
  if ground.roots.deploy.join(super::place::STATUS_BINARY).exists() {
    ground.roots.deploy.clone()
  } else {
    ground.code_root()
  }
}

/// The member a road holds by a name, or the refusal naming it.
pub fn member_model(machine: &Machine, road: &'static str, name: &str) -> Result<GatewayModel, Refusal> {
  let members = harness_providers::member::road_members(machine, road).map_err(fault)?;
  let held = members.into_iter().find(|one| one.member.name == name).ok_or_else(|| {
    let not_held = harness_providers::provider(road)
      .and_then(|provider| provider.not_registered())
      .unwrap_or("Not a model of that provider");

    fault(format!("{not_held}: {name}"))
  })?;

  Ok(GatewayModel::member(machine, road, &held))
}

// The provider whose models are the registry's registrations, carried by Claude Code on the gateway.
const REGISTERED_PROVIDER: &str = "registered";

/// The gateway model a road's model is, with its window and answer ceiling: a registration, or a member of an
/// external provider's road. None for a road whose model is not on the gateway, such as Claude Code's own.
pub async fn gateway_model(
  ground: &Ground,
  machine: &Machine,
  provider: &str,
  model: &str,
  card: Option<&crate::cards::Held>,
) -> Result<Option<GatewayModel>, Refusal> {
  match provider {
    REGISTERED_PROVIDER => {
      let registration = super::pieces::registration_named(ground, model).await?;
      let window = crate::cards::window(ground, &registration, card).await?;

      Ok(Some(GatewayModel::registration(machine, &registration, window)))
    }
    road if crate::chat_stand_in::member_declared(road) => {
      let provider = harness_providers::provider(road)
        .ok_or_else(|| fault(format!("{road} is no provider of this build")))?;

      member_model(machine, provider.name(), model).map(Some)
    }
    _ => Ok(None),
  }
}

/// The model a run on the gateway goes out on: a registration, or a member of an external provider's road.
/// The home, the window, the answer ceiling and the thinking default are the model's own.
#[derive(Clone, Debug)]
pub struct GatewayModel {
  /// The name the run is sent under.
  pub name: String,
  /// What the program shows in its picker.
  pub label: String,
  /// The home Claude Code keeps the model's records under.
  pub home: PathBuf,
  pub context_tokens: i64,
  pub answer_tokens: i64,
  /// Whether a run on it thinks where its effort names neither thinking nor no thinking.
  pub thinking: bool,
  /// The registration behind it, where it is one; none for a member.
  pub registration: Option<registry::Registration>,
  /// The road it belongs to, where it is a member; none for a registration.
  pub road: Option<&'static str>,
}

impl GatewayModel {
  /// A registration's model, its home under the registry's homes, sized to the window a run on it reads
  /// (`cards::window`).
  pub fn registration(machine: &Machine, held: &registry::Registration, window: i64) -> Self {
    Self {
      name: held.name.clone(),
      label: held.label.clone(),
      home: Registered::home(machine, &held.name),
      context_tokens: window,
      answer_tokens: held.answer_tokens,
      thinking: held.thinking,
      registration: Some(held.clone()),
      road: None,
    }
  }

  /// A member of a road, its home under the road's homes.
  pub fn member(machine: &Machine, road: &'static str, held: &harness_providers::member::Road) -> Self {
    Self {
      name: held.member.name.clone(),
      label: held.member.label.clone().unwrap_or_else(|| held.member.name.clone()),
      home: harness_providers::member::home(machine, road, &held.member.name),
      context_tokens: held.context_tokens,
      answer_tokens: held.answer_tokens,
      thinking: held.thinking,
      registration: None,
      road: Some(road),
    }
  }

  /// The name the run is sent under, on the node it is placed on where it is a registration's.
  pub fn placed(&self, node: &Option<String>) -> String {
    match (&self.registration, node) {
      (Some(_), Some(node)) => format!("{}@{node}", self.name),
      _ => self.name.clone(),
    }
  }
}

/// A line's run on a registered model's road, as its place stands it: the registration it names, the effort
/// its thinking is read from, the folder it works in, the settings its place is given, whether a person's
/// typed line is composed, whether its shell is guarded, and the sampling it asks the gateway for.
pub struct OnGateway<'a> {
  /// The agent the run is of: its supply, its account and the name its requests carry.
  pub agent: &'a str,
  /// The key of the place the run's program stands in, which its settings, hooks and record files are written
  /// under — the agent's name, or a room's own key for a room that keeps a program of its own.
  pub place: &'a str,
  pub model: &'a str,
  pub effort: &'a str,
  pub cwd: &'a str,
  pub settings: serde_json::Map<String, Value>,
  /// What the place's hooks are asked: the run's line's holds, and the shell guard where its program carries one.
  pub holds: Holds,
  pub sampling: Option<String>,
  /// The role whose saved prefix the run's requests start from on an engine that keeps role files.
  pub role: Option<&'a str>,
  /// What the run says of its demands, which a request asked for a card at the gateway's door names.
  pub card_terms: harness_machine::card_master::CardTerms,
  /// Whether the run thinks, where its caller knows it otherwise than by the effort word.
  pub thinking: Option<bool>,
  /// The most tokens the run's thinking may spend, where its road names a budget; the gateway writes it into
  /// the model request (docs/provider-order.md, 「Effort and thinking」).
  pub thinking_budget: Option<i64>,
  /// The Claude Code effort word the run goes out with, where the provider's words differ from Claude
  /// Code's.
  pub claude_effort: Option<&'a str>,
  /// The backend effort word the gateway is asked with, where the provider has one.
  pub backend_effort: Option<&'a str>,
  /// The share of its window the run's session compacts at inside a send, where the run is a role's whose seat names
  /// its compaction threshold; the fold the answer ceiling leaves stands where it comes first.
  pub compact_at: Option<f64>,
}

/// The command Claude Code stands on for a line on a model of the gateway: the model's home settled, the
/// place's settings with the model's row in the program's picker, the words the line makes of the name the
/// run is sent under and its thinking — the place's settings handed through the home's own — and the
/// gateway's variables; the session stood on the registration's address given, on none in particular where
/// none is named; with the model's name.
pub async fn gateway_command(
  ground: &Ground,
  machine: &Machine,
  held: &GatewayModel,
  mut on: OnGateway<'_>,
  answer_tokens: Option<i64>,
  placement: Option<String>,
  words: impl FnOnce(&str, &str, bool, &Path) -> Result<Vec<String>, Refusal>,
) -> Result<(agent_host::place::ResidentCommand, String), Refusal> {
  let trees = Trees::of(ground);
  let home = held.home.clone();
  // Whether the run thinks is the answer of the provider it goes out on — a member's road, else the registry's —
  // which reads its own words (docs/provider-order.md, 「Effort and thinking」).
  let provider: &dyn Provider = match held.road.and_then(harness_providers::provider) {
    Some(member) => member,
    None => &Registered,
  };
  let thinking = provider.run_thinks(on.thinking, on.effort, Some(held.thinking));

  std::fs::create_dir_all(&home).map_err(|why| fault(format!("{}: {why}", home.display())))?;
  ready_config(config_file(&home), Some(on.cwd.to_owned())).await;

  let place = Place::of(&trees.data, on.place);
  // The model's row in the program's picker, whose label the program shows at the top of its screen in
  // place of the name the run is sent under (docs/own-llm.md, 「Claude Code in the pane」): the run as it
  // is placed.
  let placed = held.placed(&placement);
  let mut picked = std::mem::take(&mut on.settings);

  picked.insert(
    "modelPicker".to_owned(),
    json!({ "options": [{ "model": placed.clone(), "label": held.label }] }),
  );

  let holds = Holds {
    max_subagents: crate::notice_settings::max_subagents(&ground.db).await,
    ..on.holds
  };
  let settings = write_place_settings(&place.path, picked, &status_root(ground), holds)?;
  let answer_tokens = answer_tokens.unwrap_or(held.answer_tokens);

  window_holds_answer(held, answer_tokens, placement.as_deref())?;

  let supply = run_supply(ground, machine, held, &on, placed).await?;
  let claude_word = on.claude_effort.unwrap_or(if thinking { "medium" } else { "low" });
  let mut args = words(&supply.name, claude_word, thinking, &settings)?;

  if let Some(at) = args.iter().position(|arg| arg == "--settings")
    && let Some(given) = args.get(at + 1).cloned()
  {
    args[at + 1] = keyed_settings_at(&home, Some(&given), &supply.key_file)?.to_string_lossy().into_owned();
  }

  let run = GatewayRun {
    home: &home,
    place: &place,
    supply: &supply,
    thinking,
    answer_tokens,
  };
  let env = gateway_environment(ground, held, &on, run);
  let command = agent_host::place::ResidentCommand {
    args,
    cwd: PathBuf::from(on.cwd),
    env,
    login_file: Some(config_file(&home)),
  };

  Ok((command, held.name.clone()))
}

fn window_holds_answer(held: &GatewayModel, answer_tokens: i64, node: Option<&str>) -> Result<(), Refusal> {
  // A window read from a card leaves the answer ceiling unchecked until now: one that leaves no room in it is
  // refused, since the program would fold at once and the engine refuse every request.
  if held
    .registration
    .as_ref()
    .is_some_and(|registration| registration.card_service.is_some())
    && answer_tokens >= held.context_tokens
  {
    return Err(fault(fill_marks(
      &CONTROL_WORDS.cards.answer_past_window,
      &[
        ("answer", &answer_tokens.to_string()),
        ("name", &held.name),
        ("window", &held.context_tokens.to_string()),
        ("node", node.unwrap_or(&CONTROL_WORDS.cards.any_node)),
      ],
    )));
  }

  Ok(())
}

// Whose supply a run goes out on: the agent it is, the name it is sent under and the key it carries.
struct RunSupply {
  run_agent: String,
  name: String,
  key_file: PathBuf,
}

async fn run_supply(
  ground: &Ground,
  machine: &Machine,
  held: &GatewayModel,
  on: &OnGateway<'_>,
  placed: String,
) -> Result<RunSupply, Refusal> {
  // A person's run goes out under their own call key, and on their own key's member where its supply is
  // personal and its member is not theirs already (docs/own-llm.md, 「The keys」 and 「Personal members」;
  // docs/supply.md, 「Owned supply」).
  // The run is its agent's, a thrown-away session's place read as its session's agent — a job's checkout — and its
  // account the one the run's supply was chosen for — a job's is its holder's, whose checkout names no account —
  // else the one the agent itself is for, else the one a thrown-away session's place was placed for: a role's run
  // stands on its seat's owner's node, which is handed that account's call key and never the gateway's own.
  let run_agent =
    crate::apart_places::session_agent(&ground.roots.data, on.agent).unwrap_or_else(|| on.agent.to_owned());
  let kept_as = crate::supervisor_run::room_settings::supply_name(&ground.db, &run_agent, on.place)
    .await
    .map_err(|why| fault(why.detail))?;
  let chosen = crate::role_agents::composed_seat()
    .and_then(|seat| crate::supply::chosen_for(&ground.roots.data, &seat))
    .or_else(|| crate::supply::chosen_for(&ground.roots.data, &kept_as));
  let account = match &chosen {
    Some(chosen) => chosen.account,
    None => crate::supply::account_of(ground, on.agent).await?,
  }
  .or_else(|| {
    crate::apart_places::account_of(&ground.roots.data, on.agent).and_then(|account| account.parse().ok())
  });
  let person = crate::supply::person(ground, account).await?;
  let name = match (&held.registration, person) {
    (None, Some(_)) => crate::supply::personal_member(chosen.as_ref(), machine, &placed).unwrap_or(placed),
    _ => placed,
  };
  // Every account's run goes out on its own call key, the administrator's and a supervisor's serving the platform
  // among them; the gateway reads whose supply each key reaches. A run of no account goes out on the road's own key,
  // being the deployment's own (docs/supply.md, 「The sources」).
  let platform = chosen.as_ref().is_some_and(|chosen| chosen.source == crate::supply::Source::Deployment);
  let key_file = match account.filter(|_| !platform) {
    Some(account) => crate::call_keys::ensure(&ground.db, &ground.roots.data, account).await?,
    // The road's own key is the platform's supply, read only where the unit's key holds it.
    None => {
      crate::platform_reads::Asker::Own
        .holds(ground, "viewer", crate::platform_reads::SUPPLY)
        .await?;
      Registered::key_file(machine)
    }
  };

  Ok(RunSupply {
    run_agent,
    name,
    key_file,
  })
}

// Where a gateway run stands and what it is supplied.
struct GatewayRun<'a> {
  home: &'a Path,
  place: &'a Place,
  supply: &'a RunSupply,
  thinking: bool,
  answer_tokens: i64,
}

fn gateway_environment(
  ground: &Ground,
  held: &GatewayModel,
  on: &OnGateway<'_>,
  run: GatewayRun<'_>,
) -> BTreeMap<String, String> {
  let GatewayRun {
    home,
    place,
    supply,
    thinking,
    answer_tokens,
  } = run;

  // A budget belongs to a run that thinks: the switch stands over it where the run thinks not.
  let thinking_budget = on.thinking_budget.filter(|_| thinking);
  let mut headers =
    gateway_headers(on.sampling.as_deref(), ClaudeCode.long_tools(), on.role, thinking_budget);

  headers.push(format!("x-bmo-run: {}", supply.run_agent));

  headers.extend(on.card_terms.headers());

  if let Some(word) = on.backend_effort {
    headers.push(format!("x-bmo-effort: {word}"));
  }

  let mut env: BTreeMap<String, Option<String>> =
    ground.env().iter().map(|(name, value)| (name.clone(), Some(value.clone()))).collect();

  env.extend(
    policy::providers::claude_code::CLAUDE_CODE
      .launch
      .variables
      .iter()
      .map(|(name, value)| (name.clone(), Some(value.clone()))),
  );

  for (variable, value) in
    gateway_variables(ground, held, home, &supply.name, answer_tokens, on.compact_at, &headers)
  {
    env.insert(variable.to_owned(), value);
  }

  if !thinking {
    env.insert(claude::THINKING_TOKENS.to_owned(), Some("0".to_owned()));
  }

  // The program's own error stream goes to the place, where the pane's loop and a person both read it. A
  // program that ends before its prompt leaves its reason there rather than on a pane that is gone.
  env.insert(
    agent_host::place::STDERR_VARIABLE.to_owned(),
    Some(place.path.join("stderr.log").to_string_lossy().into_owned()),
  );

  env.into_iter().filter_map(|(name, value)| Some((name, value?))).collect()
}

/// Where a new session on the registration a model names stands, recorded as given now; nowhere in
/// particular on a registration of one address, or a model the registry does not hold.
pub async fn place_registered(ground: &Ground, model: &str) -> Result<Option<String>, Refusal> {
  match registry::registration(&ground.db, model)
    .await
    .map_err(|refused| fault(refused.error))?
  {
    Some(held) => place_registration(ground, &held).await,
    None => Ok(None),
  }
}

// Where a new session on a registration stands: on one of several addresses, by a smooth weighted round, each
// address weighted by its most requests at once, one where it names none. Every address gains its weight, the
// address standing highest is given the session — the one given a session least recently, then the
// registration's own order, among equals — and gives the whole of the weights back; so sessions spread over the
// addresses as their mosts stand, and an address newly added joins the round at once rather than catching up on
// the sessions the others were given. Recorded as given now; on a registration of one address, nowhere in
// particular (docs/providers.md, 「One model at several addresses」).
async fn place_registration(
  ground: &Ground,
  held: &registry::Registration,
) -> Result<Option<String>, Refusal> {
  if held.addresses.len() < 2 {
    return Ok(None);
  }

  let rows = all(
    &ground.db,
    r#"SELECT "node", "placed_at", "placed_weight", "most_runs" FROM "registered_model_addresses"
       WHERE "registration" = $1 ORDER BY "position", "node""#,
    vec![held.name.as_str().into()],
  )
  .await?;
  let mut round = Vec::with_capacity(rows.len());
  let mut mosts = Vec::with_capacity(rows.len());

  for row in rows {
    let most = row.try_get::<Option<i64>>("", "most_runs")?.filter(|most| *most > 0).unwrap_or(1);

    mosts.push(most);
    round.push((
      row.try_get::<String>("", "node")?,
      row.try_get::<i64>("", "placed_weight")? + most,
      row.try_get::<Option<i64>>("", "placed_at")?.unwrap_or(-1),
    ));
  }

  let whole: i64 = mosts.iter().sum();
  let Some(chosen) = round
    .iter()
    .enumerate()
    .max_by(|(at, one), (other_at, other)| {
      one.1.cmp(&other.1).then(other.2.cmp(&one.2)).then(other_at.cmp(at))
    })
    .map(|(at, _)| at)
  else {
    return Ok(None);
  };

  for (at, (node, weight, _)) in round.iter().enumerate() {
    let given = at == chosen;

    run(
      &ground.db,
      r#"UPDATE "registered_model_addresses" SET "placed_weight" = $1,
           "placed_at" = CASE WHEN $2 THEN $3 ELSE "placed_at" END
         WHERE "registration" = $4 AND "node" = $5"#,
      vec![
        (if given { weight - whole } else { *weight }).into(),
        given.into(),
        (now_ms() / 1000).into(),
        held.name.as_str().into(),
        node.as_str().into(),
      ],
    )
    .await?;
  }

  Ok(Some(round[chosen].0.clone()))
}

/// The settings a run on the gateway is handed: those given, where a run is given any, with the helper that
/// prints the key file named — the gateway's own, a person's call key, or a road's own — beside them and the
/// warning a program started in bypass mode stands on passed over, written under the registration's home by
/// what they were made from.
pub(crate) fn keyed_settings_at(
  home: &Path,
  given: Option<&str>,
  key_file: &Path,
) -> Result<PathBuf, Refusal> {
  let mut base = given
    .and_then(|given| std::fs::read_to_string(given).ok())
    .and_then(|text| serde_json::from_str::<Map<String, Value>>(&text).ok())
    .unwrap_or_default();
  let given = given.unwrap_or_default();
  let key = key_file.to_string_lossy().replace('\'', r"'\''");

  base.insert("apiKeyHelper".to_owned(), Value::String(format!("cat '{key}'")));
  base.insert("skipDangerousModePermissionPrompt".to_owned(), Value::Bool(true));

  let dir = home.join("settings");
  let path = dir.join(format!("{}.json", &format!("{:x}", Sha256::digest(given.as_bytes()))[..16]));
  let text = serde_json::to_string_pretty(&base).map_err(|why| fault(why.to_string()))?;
  let fresh = dir.join(format!(
    ".{}.{}",
    path.file_name().map(|name| name.to_string_lossy()).unwrap_or_default(),
    std::process::id()
  ));

  std::fs::create_dir_all(&dir).map_err(|why| fault(format!("{}: {why}", dir.display())))?;
  agent_host::disk::private_file(&fresh)
    .and_then(|mut file| std::io::Write::write_all(&mut file, format!("{text}\n").as_bytes()))
    .and_then(|()| std::fs::rename(&fresh, &path))
    .map_err(|why| fault(format!("{}: {why}", path.display())))?;

  Ok(path)
}

/// The headers a request of a run on the gateway carries: the run's own sampling where it names any, the
/// tools of its program whose calls wait long where it names any, the role its prompt is where its work
/// key names one (docs/own-llm.md, 「Role files」), and the most its thinking may spend where its road names
/// a budget (docs/provider-order.md, 「Effort and thinking」).
pub fn gateway_headers(
  sampling: Option<&str>,
  long_tools: &[String],
  role: Option<&str>,
  thinking_budget: Option<i64>,
) -> Vec<String> {
  let mut headers = Vec::new();

  if let Some(sampling) = sampling {
    headers.push(format!("x-bmo-sampling: {sampling}"));
  }

  if !long_tools.is_empty() {
    headers.push(format!("x-bmo-long-tools: {}", long_tools.join(",")));
  }

  if let Some(role) = role {
    headers.push(format!("x-bmo-role: {role}"));
  }

  if let Some(budget) = thinking_budget {
    headers.push(format!("x-bmo-thinking-budget: {budget}"));
  }

  headers
}

/// The fold share lowered to the run's own compaction threshold where that comes first, and never raised by it: a
/// role's run compacts inside a send at the share its seat names (docs/sessions.md, 「Session compaction」).
pub fn fold_share_within(window: i64, answer: i64, threshold: Option<f64>) -> String {
  let left = left_millionths(window, answer);

  percent(threshold.map_or(left, |threshold| threshold_millionths(threshold).min(left)))
}

/// A compaction threshold, a fraction of the window, as the share Claude Code reads it: in percent, to a
/// ten-thousandth.
pub fn threshold_share(threshold: f64) -> String {
  percent(threshold_millionths(threshold))
}

// What the answer ceiling leaves of the window, in millionths of it.
fn left_millionths(window: i64, answer: i64) -> i128 {
  ((window - answer).max(0) as i128 * 1_000_000 / window.max(1) as i128).clamp(1, 1_000_000)
}

// A threshold in millionths of the window, rounded to the nearest, so a fraction such as 0.48 reads as it was given.
fn threshold_millionths(threshold: f64) -> i128 {
  ((threshold * 1_000_000.0).round() as i128).clamp(1, 1_000_000)
}

// A share in millionths as the percent Claude Code reads.
fn percent(millionths: i128) -> String {
  format!("{}.{:04}", millionths / 10_000, millionths % 10_000)
}

/// The longest wait Claude Code's timers hold, about twenty-four days: the program gives a request up after a
/// wait of its own and its runtime drops a connection silent past one, and neither takes a value meaning
/// none, so both are told this one, which no request reaches (docs/own-llm.md, 「How requests go」).
const NO_WAIT_MS: i64 = 2_147_483_647;

/// Whether a run on the model keeps Claude Code's attribution block: a member of a road whose provider bills a
/// request by it (docs/own-llm.md, 「How requests go」); a registration never does.
fn keeps_attribution(held: &GatewayModel) -> bool {
  declared(held).is_some_and(|declared| declared.keeps_attribution)
}

/// The entry point a run on the model names in its attribution block, where its road's provider names one.
fn claude_entrypoint(held: &GatewayModel) -> Option<String> {
  declared(held).and_then(|declared| declared.claude_entrypoint.clone())
}

/// What the provider of the model's road declares; none for a registration.
fn declared(held: &GatewayModel) -> Option<&'static policy::providers::Declared> {
  held.road.and_then(harness_providers::provider).map(|provider| provider.declared())
}

/// What Claude Code is pointed at the gateway with for a run on a registration, under the name the run is
/// sent as (docs/own-llm.md, 「How requests go」): no login of its own, the registration's home, the
/// gateway's address, the name in every model slot, the subagent's among them, so a subagent the program
/// starts goes out on the run's own model, the window and answer it is sized to and the fold that leaves the answer room,
/// lowered to the run's own compaction threshold where it names one, the longest wait the program and the runtime under
/// it take, so no request is given up on their clocks, and the headers given.
pub(crate) fn gateway_variables(
  ground: &Ground,
  held: &GatewayModel,
  home: &Path,
  name: &str,
  answer_tokens: i64,
  compact_at: Option<f64>,
  headers: &[String],
) -> Vec<(&'static str, Option<String>)> {
  vec![
    ("CLAUDE_CODE_OAUTH_TOKEN", None),
    ("ANTHROPIC_API_KEY", None),
    ("ANTHROPIC_AUTH_TOKEN", None),
    ("CLAUDE_CONFIG_DIR", Some(home.to_string_lossy().into_owned())),
    (
      "ANTHROPIC_BASE_URL",
      Some(harness_machine::gateway::url(
        ground.vars().get("BMO_LLM_GATEWAY_URL").map(String::as_str),
      )),
    ),
    ("ANTHROPIC_MODEL", Some(name.to_owned())),
    ("ANTHROPIC_DEFAULT_OPUS_MODEL", Some(name.to_owned())),
    ("ANTHROPIC_DEFAULT_SONNET_MODEL", Some(name.to_owned())),
    ("ANTHROPIC_DEFAULT_HAIKU_MODEL", Some(name.to_owned())),
    ("CLAUDE_CODE_SUBAGENT_MODEL", Some(name.to_owned())),
    ("CLAUDE_CODE_ATTRIBUTION_HEADER", (!keeps_attribution(held)).then(|| "0".to_owned())),
    ("CLAUDE_CODE_ENTRYPOINT", claude_entrypoint(held)),
    ("CLAUDE_CODE_MAX_CONTEXT_TOKENS", Some(held.context_tokens.to_string())),
    ("CLAUDE_CODE_MAX_OUTPUT_TOKENS", Some(answer_tokens.to_string())),
    (
      claude::COMPACT_SHARE,
      Some(fold_share_within(held.context_tokens, answer_tokens, compact_at)),
    ),
    ("CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC", Some("1".to_owned())),
    // Behind a base URL the program defers its MCP tools behind a tool search the model must call first; a
    // registered model is shown every tool outright instead.
    ("ENABLE_TOOL_SEARCH", Some("false".to_owned())),
    ("API_TIMEOUT_MS", Some(NO_WAIT_MS.to_string())),
    ("CLAUDE_CODE_MAX_RETRIES", Some(policy::gateway::GATEWAY.claude_retries.to_string())),
    ("BUN_CONFIG_HTTP_IDLE_TIMEOUT", Some((NO_WAIT_MS / 1_000).to_string())),
    ("ANTHROPIC_CUSTOM_HEADERS", (!headers.is_empty()).then(|| headers.join("\n"))),
  ]
}
