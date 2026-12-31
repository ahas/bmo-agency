//! A role's agents as the owner lists, adds, changes and removes them (docs/role-agents.md, 「Changing the
//! agents」; docs/api.md, 「role agents」): each a seat of a role with the one road its runs go out on. A field
//! is judged before anything is written.

use std::collections::BTreeMap;
use std::sync::{Arc, LazyLock};

use axum::http::{Method, StatusCode};
use axum::response::{IntoResponse, Response};
use policy::control_words::CONTROL_WORDS;
use policy::roles::ROLES;
use regex::Regex;
use serde_json::{Value, json};

use super::claude_accounts::Judging;
use super::{Bearer, Call, Refused, Route, answer, unprocessable, whole};
use crate::access::{self, Acting, Part};
use crate::agent_roles::{self, AgentRole};
use crate::now_ms;
use crate::order::{self, Empty};
use crate::order_run::dispatch;
use crate::organisation::composition;
use crate::peak_hours::{self, Peaks};
use crate::places::Ground;
use crate::road::Road;
use crate::role_agents::{self, RoleAgent};

pub(super) static NAME: LazyLock<Regex> =
  LazyLock::new(|| Regex::new(&ROLES.name_pattern).expect("the policy's role name pattern reads"));

fn unknown(name: &str) -> Refused {
  Refused::new(
    StatusCode::NOT_FOUND,
    format!("No agent is named {name}; `bmo role-agent list` names every agent."),
  )
}

/// What stands of the agents a view answers now: the agents a slot request stands let in on or a seated run stands
/// on, and the agents that take no other run, as a launch reads them (docs/role-agents.md, 「When an agent is
/// busy」).
#[derive(Default)]
pub struct Standing {
  carrying: Vec<String>,
  busy: Vec<String>,
  // The agents resting for their provider's peak hours, by name, with when each is free of them.
  peak: BTreeMap<String, i64>,
}

impl Standing {
  /// The standing of one role's agents.
  pub async fn of_role(ground: &Ground, role: &str) -> Result<Self, store::Fault> {
    let mut carrying = role_agents::carrying(&ground.db, role).await?;
    let seated = ground.sessions.seated_runs().into_iter().filter(|run| run.role == role);

    carrying.extend(seated.map(|run| run.seat));

    Ok(Self {
      carrying,
      busy: crate::agent_capacity::carried(&ground.db, None).await?.full(),
      peak: resting(ground, &role_agents::of_role(&ground.db, role).await?).await?,
    })
  }

  /// The standing of every agent.
  pub async fn every(ground: &Ground) -> Result<Self, store::Fault> {
    let mut carrying = role_agents::carrying_any(&ground.db).await?;

    carrying.extend(ground.sessions.seated_runs().into_iter().map(|run| run.seat));

    Ok(Self {
      carrying,
      busy: crate::agent_capacity::carried(&ground.db, None).await?.full(),
      peak: resting(ground, &role_agents::every(&ground.db).await?).await?,
    })
  }
}

async fn resting(ground: &Ground, agents: &[RoleAgent]) -> Result<BTreeMap<String, i64>, store::Fault> {
  let peaks = Peaks::read(&ground.db, agents).await.map_err(|why| store::Fault::new(why.error))?;
  let now = peak_hours::now();

  Ok(
    agents
      .iter()
      .filter_map(|agent| peaks.rests(agent, now).map(|until| (agent.name.clone(), until)))
      .collect(),
  )
}

/// An agent as the routes answer it: every field of its row, whether a run a supervisor asks of it goes out on that
/// supervisor's road, its role following where `role_follows` says so, whether it carries a slot request now, and
/// whether it is busy, taking no other run now.
pub fn view(agent: &RoleAgent, role_follows: bool, standing: &Standing) -> Value {
  let mut shown = serde_json::to_value(agent).unwrap_or(Value::Null);

  shown["peakRestUntil"] = json!(standing.peak.get(&agent.name));
  shown["peakWorkUntil"] = json!(agent.peak_work_until.filter(|until| *until > peak_hours::now()));
  shown["followsSupervisor"] = json!(agent.follows(role_follows));
  shown["carries"] = json!(standing.carrying.contains(&agent.name));
  shown["busy"] = json!(standing.busy.contains(&agent.name));
  shown["roads"] = json!(agent.roads());
  shown["roadInUse"] = json!(agent.in_use());
  shown["fixed"] = json!(agent.fixed_groups().iter().map(|group| group.word()).collect::<Vec<_>>());

  if let Some(shown) = shown.as_object_mut() {
    shown.remove("fallbacks");
  }

  shown
}

// What refuses the account or the unit a body names for a seat.
const SEAT_ACCOUNT: &str = "ownerAccount: a login account's id, or null for none.";
const SEAT_UNIT: &str = "ownerUnit: an organisation unit's id, or null for none.";

// The id a body names for a seat: a whole number, a text of digits, or null for none.
fn seat_id(named: &Value, refusal: &str) -> Result<Option<i64>, Refused> {
  let held = match named {
    Value::Null => return Ok(None),
    Value::Number(number) => {
      return number.as_i64().map(Some).ok_or_else(|| unprocessable(refusal));
    }
    Value::String(held) => held.trim().to_owned(),
    _ => return Err(unprocessable(refusal)),
  };

  if held.is_empty() {
    return Ok(None);
  }

  held.parse::<i64>().map(Some).map_err(|_| unprocessable(refusal))
}

// A field that is text or null: none where the body clears it or names nothing.
fn text(value: &Value, field: &str) -> Result<Option<String>, Refused> {
  match value {
    Value::Null => Ok(None),
    Value::String(held) if held.trim().is_empty() => Ok(None),
    Value::String(held) => Ok(Some(held.trim().to_owned())),
    _ => Err(unprocessable(format!("{field}: text, or null for none."))),
  }
}

// A field that is a list of names or null.
fn names(value: &Value, field: &str) -> Result<Option<Vec<String>>, Refused> {
  match value {
    Value::Null => Ok(None),
    Value::Array(listed) => listed
      .iter()
      .map(|one| one.as_str().map(str::trim).filter(|name| !name.is_empty()).map(str::to_owned))
      .collect::<Option<Vec<String>>>()
      .map(Some)
      .ok_or_else(|| unprocessable(format!("{field}: a list of names, or null for none."))),
    _ => Err(unprocessable(format!("{field}: a list of names, or null for none."))),
  }
}

// The longest name an agent is shown by.
const LABEL_MOST: usize = 64;

// The agent checked and written alone (docs/role-agents.md, 「Every write of an agent row is checked and written
// as one step」): an add whose key another took meanwhile, and any write shown alike with another agent of its
// owner, refused 409 naming that agent and the step past it.
pub(super) async fn written_alone(ground: &Ground, agent: &RoleAgent, fresh: bool) -> Result<(), Refused> {
  match role_agents::write_alone(&ground.db, agent, fresh).await? {
    Ok(()) => Ok(()),
    Err(role_agents::Clash::Named) => Err(name_taken(&agent.name)),
    Err(role_agents::Clash::Shown(twin)) => Err(label_taken(agent, &twin)),
  }
}

// A write refused for reading alike with another agent of its owner and place.
fn label_taken(agent: &RoleAgent, twin: &RoleAgent) -> Refused {
  Refused::new(
    StatusCode::CONFLICT,
    format!(
      "The agent {twin}, shown as {other}, reads alike with {name}, shown as {shown}, and no two agents of one \
       owner in one place are shown alike. Choose another label with `bmo role-agent set {name} --set \
       label=<name>`, or change {twin}'s first.",
      twin = twin.name,
      other = twin.shown(),
      shown = agent.shown(),
      name = agent.name,
    ),
  )
  .with_code("label-taken")
}

// The agent as its row now stands, the label its write gave it among it; the one handed where the read finds none.
async fn as_written<C: sea_orm::ConnectionTrait>(db: &C, agent: RoleAgent) -> Result<RoleAgent, Refused> {
  Ok(role_agents::named(db, &agent.name).await?.unwrap_or(agent))
}

// An add refused for a key another agent holds.
fn name_taken(name: &str) -> Refused {
  Refused::new(
    StatusCode::CONFLICT,
    format!(
      "An agent is already named {name}; choose another name, or change that agent with `bmo role-agent set {name}`."
    ),
  )
}

/// The name an agent is shown by as a body gives it: text of at most `LABEL_MOST` characters with no control
/// character, or null or blank for none, which shows the agent by its key.
pub(crate) fn label_judged(value: &Value) -> Result<Option<String>, Refused> {
  let label = text(value, "label")?;

  if label
    .as_ref()
    .is_some_and(|label| label.chars().count() > LABEL_MOST || label.chars().any(char::is_control))
  {
    return Err(
      unprocessable(format!(
        "label: at most {LABEL_MOST} characters with no control character, or null to show the agent by its key."
      ))
      .with_code("bad-label")
      .with_field("label"),
    );
  }

  Ok(label)
}

/// The body's settings of how an agent runs and what it lays over its role laid over it, each judged.
pub(crate) fn settings_laid(ground: &Ground, agent: &mut RoleAgent, body: &Value) -> Result<(), Refused> {
  if let Some(sessions) = body.get("sessions") {
    agent.sessions = sessions
      .as_str()
      .and_then(policy::roles::Sessions::of)
      .ok_or_else(|| unprocessable(CONTROL_WORDS.agent_roles.sessions.as_str()))?;
  }

  if let Some(keeps) = body.get("keepsCache") {
    agent.keeps_cache = keeps.as_bool().ok_or_else(|| unprocessable("keepsCache: true or false."))?;
  }
  // Whether a run a supervisor asks of it goes out on that supervisor's road, its own road standing where none
  // does; null gives its role's setting back (docs/role-agents.md, 「An agent that follows its asker」).
  if let Some(follows) = body.get("followsAsker") {
    agent.follows_asker = match follows {
      Value::Null => None,
      Value::Bool(on) => Some(*on),
      _ => return Err(unprocessable("followsAsker: true or false, or null for its role's.")),
    };
  }

  if let Some(ratio) = body.get("foldRatio") {
    agent.fold_ratio = match ratio {
      Value::Null => None,
      ratio => Some(
        ratio
          .as_f64()
          .filter(|ratio| *ratio > 0.0 && *ratio <= 1.0)
          .ok_or_else(|| unprocessable("foldRatio: a share above 0 and at most 1, or null for none."))?,
      ),
    };
  }

  if let Some(prompt) = body.get("prompt") {
    agent.prompt = text(prompt, "prompt")?;
  }

  // Each provider named is laid alone: a text is its own, an empty one gives its runs none, null gives the role's
  // back, and a provider the body does not name stands as it was.
  if let Some(named) = body.get("providerPrompts") {
    let refused = || {
      unprocessable(
        "providerPrompts: an object naming providers, each with a text, an empty one for none, or null for its \
         role's.",
      )
    };

    for (provider, text) in named.as_object().ok_or_else(refused)? {
      if super::harness::named(provider).is_err() {
        return Err(unprocessable(format!("providerPrompts: {provider} is no provider of this build.")));
      }

      match text {
        Value::Null => {
          agent.provider_prompts.remove(provider);
        }
        Value::String(text) => {
          let text = if text.trim().is_empty() { String::new() } else { text.clone() };

          agent.provider_prompts.insert(provider.clone(), text);
        }
        _ => return Err(refused()),
      }
    }
  }

  if let Some(bundles) = body.get("bundles") {
    agent.bundles = names(bundles, "bundles")?;

    if let Some(unknown) = agent
      .bundles
      .iter()
      .flatten()
      .find(|named| !ROLES.bundles.iter().any(|bundle| &bundle.name == *named))
    {
      return Err(unprocessable(format!("bundles: {unknown} is no bundle the policy declares.")));
    }
  }

  if let Some(skills) = body.get("skills") {
    agent.skills = names(skills, "skills")?;

    let carried = crate::lines::agent_plugin::carried(&crate::lines::Trees::of(ground));

    if let Some(unknown) = agent.skills.iter().flatten().find(|named| !carried.contains(*named)) {
      return Err(unprocessable(format!(
        "skills: {unknown} is no skill this release carries or a service offers."
      )));
    }
  }

  if let Some(off) = body.get("mcpOff") {
    let mut off = names(off, "mcpOff")?.unwrap_or_default();

    off.sort();
    off.dedup();
    agent.mcp_off = off;
  }

  Ok(())
}

/// The body's fields laid over an agent, each judged.
pub(crate) async fn judged(ground: &Ground, held: RoleAgent, body: &Value) -> Result<RoleAgent, Refused> {
  let held_road = (held.provider.clone(), held.model.clone());
  let mut agent = held;

  // Its roads are added, changed, removed and moved one at a time (docs/role-agents.md, 「An agent's roads」), never
  // written whole here; the fields below change its first road.
  if body.get("roads").is_some() || body.get("fallbacks").is_some() {
    return Err(unprocessable(
      "roads: change an agent's roads one at a time with POST /role-agents/{name}/roads, PATCH or DELETE /role-agents/{name}/roads/{position} or POST /role-agents/{name}/roads/{position}/move.",
    ));
  }

  standing_laid(&mut agent, body)?;
  road_laid(&mut agent, body, held_road)?;
  enabled_laid(ground, &mut agent, body).await?;
  switches_laid(&mut agent, body)?;
  settings_laid(ground, &mut agent, body)?;
  road_checked(ground, &mut agent).await?;

  Ok(agent)
}

// Whose seat it is, the name it is shown by and the node it stands on.
fn standing_laid(agent: &mut RoleAgent, body: &Value) -> Result<(), Refused> {
  // The account whose seat it is, its login account's id, or none for the deployment's own.
  if let Some(account) = body.get("ownerAccount") {
    agent.owner_account = seat_id(account, SEAT_ACCOUNT)?;
  }

  // Or the organisation unit whose seat it is, which stands in place of an account (docs/api.md, 「Who a caller acts for」).
  if let Some(unit) = body.get("ownerUnit") {
    agent.owner_unit = seat_id(unit, SEAT_UNIT)?;
  }

  if agent.owner_account.is_some() && agent.owner_unit.is_some() {
    return Err(unprocessable("A row stands under an account or under a unit, never under both."));
  }

  // The name it is shown by, apart from its key; null gives the key back (docs/role-agents.md, 「What an agent row
  // holds」). Any characters a person reads stand in it, a slash among them.
  if let Some(label) = body.get("label") {
    agent.label = label_judged(label)?;
  }

  // The node its runs stand on, its home (docs/role-agents.md, 「What an agent is」); null gives this machine
  // back. Whether the node stands open to it is judged after the owner is settled (`home_judged`).
  if let Some(node) = body.get("homeNode") {
    agent.home_node = text(node, "homeNode")?;
  }

  Ok(())
}

// The fields of its first road.
fn road_laid(
  agent: &mut RoleAgent,
  body: &Value,
  held_road: (Option<String>, Option<String>),
) -> Result<(), Refused> {
  if let Some(provider) = body.get("provider") {
    agent.provider = text(provider, "provider")?;
  }

  if let Some(model) = body.get("model") {
    agent.model = text(model, "model")?;
  }

  // The first road's account; a road moved to another provider naming none keeps none.
  if let Some(account) = body.get("account") {
    agent.account = text(account, "account")?;
  } else if agent.provider != held_road.0 {
    agent.account = None;
  }

  if let Some(effort) = body.get("effort") {
    agent.effort = text(effort, "effort")?;
  }

  if let Some(thinking) = body.get("thinking") {
    agent.thinking = text(thinking, "thinking")?;
  }

  // An advisor was the old model's: a road moved to another provider or model and naming none keeps none.
  if let Some(advisor) = body.get("advisor") {
    agent.advisor = text(advisor, "advisor")?;
  } else if (agent.provider.clone(), agent.model.clone()) != held_road {
    agent.advisor = None;
  }

  // A subagent model is its provider's word, not the road's model's: only a road moved to another provider and
  // naming none keeps none.
  if let Some(model) = body.get("subagentModel") {
    agent.subagent_model = text(model, "subagentModel")?;
  } else if agent.provider != held_road.0 {
    agent.subagent_model = None;
  }

  if let Some(tokens) = body.get("answerTokens") {
    agent.answer_tokens = match tokens {
      Value::Null => None,
      tokens => Some(
        whole(tokens)
          .filter(|tokens| *tokens > 0)
          .ok_or_else(|| unprocessable("answerTokens: a whole number above zero, or null for none."))?,
      ),
    };
  }

  if let Some(tokens) = body.get("thinkingBudget") {
    agent.thinking_budget = match tokens {
      Value::Null => None,
      tokens => Some(
        whole(tokens)
          .filter(|tokens| *tokens > 0)
          .ok_or_else(|| unprocessable("thinkingBudget: a whole number above zero, or null for none."))?,
      ),
    };
  }

  Ok(())
}

async fn enabled_laid(ground: &Ground, agent: &mut RoleAgent, body: &Value) -> Result<(), Refused> {
  if let Some(enabled) = body.get("enabled") {
    let enabled = enabled.as_bool().ok_or_else(|| unprocessable("enabled: true or false."))?;

    if enabled
      && let Some(refused) =
        role_agents::place_use_refused(&ground.db, agent).await.map_err(Refused::failed)?
    {
      return Err(refused);
    }

    agent.enabled = enabled;
    agent.withdrawn = false;
  }

  Ok(())
}

fn switches_laid(agent: &mut RoleAgent, body: &Value) -> Result<(), Refused> {
  if let Some(declared) = body.get("declared") {
    agent.declared = declared.as_bool().ok_or_else(|| unprocessable("declared: true or false."))?;
  }

  // The place it takes work of its own from: one queue's name, or null for a seat of no place, which asks for
  // nothing and takes only the runs that name it (docs/role-agents.md, 「The place a seat belongs to」).
  if let Some(place) = body.get("place") {
    agent.place = text(place, "place")?;
  }

  if let Some(rest) = body.get("rest") {
    agent.rest = rest.as_bool().ok_or_else(|| unprocessable("rest: true or false."))?;
  }

  if let Some(peak_rest) = body.get("peakRest") {
    agent.peak_rest = peak_rest_judged(peak_rest)?;
  }

  if let Some(place_use) = body.get("placeUse") {
    agent.place_use = place_use.as_bool().ok_or_else(|| unprocessable("placeUse: true or false."))?;
  }

  Ok(())
}

// Its road is a provider and a model together, or neither; a road named is judged as an order's entry is.
async fn road_checked(ground: &Ground, agent: &mut RoleAgent) -> Result<(), Refused> {
  match (&agent.provider, &agent.model) {
    (None, None) => {
      agent.effort = None;
      agent.thinking = None;
      agent.thinking_budget = None;
      agent.answer_tokens = None;

      if agent.advisor.is_some() {
        return Err(unprocessable(
          "advisor: an agent following its supervisor consults the supervisor's advisor; name a road first.",
        ));
      }

      if agent.subagent_model.is_some() {
        return Err(unprocessable(
          "subagentModel: an agent following its supervisor names no subagent model; name a road first.",
        ));
      }
    }
    (Some(provider), Some(model)) => {
      let entry = json!([{
        "provider": provider,
        "model": model,
        "effort": agent.effort,
        "thinking": agent.thinking,
        "thinkingBudget": agent.thinking_budget,
        "answerTokens": agent.answer_tokens,
        "advisor": agent.advisor,
        "subagentModel": agent.subagent_model,
      }]);

      order::judge(Judging::of(ground), &ground.machine(), &entry, Empty::Refused)
        .await
        .map_err(|refusal| {
          let error = if refusal.field == order::ADVISOR {
            format!("advisor: {}", refusal.error)
          } else if refusal.field == order::SUBAGENT_MODEL {
            format!("subagentModel: {}", refusal.error)
          } else if refusal.field == order::THINKING_BUDGET {
            format!("thinkingBudget: {}", refusal.error)
          } else {
            refusal.error
          };

          unprocessable(error)
        })?;

      if let Some(first) = agent.entry() {
        account_judged(ground, &first, agent.owner_account, agent.owner_unit).await?;
      }
    }
    _ => {
      return Err(unprocessable(
        "An agent's road names its provider together with its model, or neither: give both, or leave both out to follow the role's order.",
      ));
    }
  }

  Ok(())
}

pub(super) fn peak_rest_judged(value: &Value) -> Result<bool, Refused> {
  value
    .as_bool()
    .ok_or_else(|| unprocessable("peakRest: true or false.").with_field("peakRest"))
}

/// `peakWork` laid on an agent whose other fields are judged (docs/peak-hours.md, 「An agent that rests at peak」):
/// true works through the peak it rests for now, false rests again; an agent not resting at peak keeps none.
pub(super) async fn peak_work_judged(
  ground: &Ground,
  agent: &mut RoleAgent,
  body: &Value,
) -> Result<(), Refused> {
  if let Some(work) = body.get("peakWork") {
    let work = work
      .as_bool()
      .ok_or_else(|| unprocessable("peakWork: true or false.").with_field("peakWork"))?;

    agent.peak_work_until = if work {
      let peaks = Peaks::read(&ground.db, [&*agent]).await?;
      let now = peak_hours::now();

      if peaks.rests(agent, now).is_none() {
        return Err(
          Refused::new(StatusCode::CONFLICT, format!("{} is not resting for peak hours.", agent.shown()))
            .with_code("not-peak-resting"),
        );
      }

      peaks.latest_end(agent, now)
    } else {
      None
    };
  }

  if !agent.peak_rest {
    agent.peak_work_until = None;
  }

  Ok(())
}

// The owner an agent a member adds or changes is filed under (docs/api.md, 「Who a caller acts for」): their own
// account, a body naming another refused. A unit holds no seat, only declarations, which the declarations' routes
// keep (docs/role-agents.md, 「The agents an account is given」). The platform's call keeps the account the body
// gives, files a seat that names none under the administrator's account, since every seat is a person's, and leaves
// a declaration it writes here the platform's own.
async fn filed(ground: &Ground, acting: Acting, agent: &mut RoleAgent) -> Result<(), Refused> {
  if agent.owner_unit.is_some() && !agent.declared {
    return Err(
      Refused::new(
        StatusCode::UNPROCESSABLE_ENTITY,
        format!(
          "The role agent {} names a unit, which holds no seat: a unit declares agents instead",
          agent.name
        ),
      )
      .with_code("unit-holds-no-seat")
      .with_field("ownerUnit"),
    );
  }

  if acting == Acting::Service {
    if agent.declared {
      agent.owner_account = None;
    }

    return Ok(());
  }

  if agent.declared {
    return Err(
      Refused::new(
        StatusCode::FORBIDDEN,
        format!("The role agent {} is a declaration, which the declarations' routes keep", agent.name),
      )
      .with_code("forbidden"),
    );
  }

  let owner = acting
    .files_under(ground, agent.owner_account, &format!("the role agent {}", agent.name))
    .await?;

  agent.owner_account = owner;

  Ok(())
}

// The home node judged: a hub node the node service keeps, and an owned node the agent's account is among the
// owners of, whoever writes it, the platform's call included: an agent of no account stands on a node owned by an
// account the relations answer `admin` on the platform. A shared node, one no record names, takes no agent, since agents run on owned
// nodes alone (docs/person-nodes.md, 「Shared nodes and owned nodes」; docs/role-agents.md, 「What an agent is」).
async fn home_judged(ground: &Ground, agent: &mut RoleAgent) -> Result<(), Refused> {
  let Some(node) = agent.home_node.clone() else {
    return Ok(());
  };

  let kept = ground
    .peers
    .machines
    .node_reads()
    .await
    .map_err(|why| Refused::new(StatusCode::BAD_GATEWAY, why.to_string()).with_code("upstream-failed"))?
    .into_iter()
    .find(|read| read.name == node);

  match kept {
    None => {
      return Err(
        unprocessable(format!(
          "{node} is no node the node service keeps: name a hub node the console's node screen lists, or join \
           the machine to the hub first"
        ))
        .with_code("no-such-node"),
      );
    }
    Some(read) if read.kind != crate::peers::machines::NodeKind::Hub => {
      return Err(unprocessable(format!(
        "{node} is an ssh node: no agent place stands on it; the node's link carries the place only on a hub node, \
         so name a hub node the console's node screen lists, or leave homeNode null for this machine"
      )));
    }
    Some(_) => {}
  }

  let owners = crate::person_nodes::owners_of(&ground.db, &node).await?;

  let account = agent.owner_account.map(|account| account.to_string());
  let mut platform_owner = None;

  if account.is_none() {
    for owner in &owners {
      if let Ok(user) = owner.parse::<i64>()
        && crate::relations::is_admin(ground, user).await?
      {
        platform_owner = Some(owner.clone());
        break;
      }
    }
  }

  match crate::person_nodes::home_refused(&node, &owners, account.as_deref(), platform_owner.as_deref()) {
    None => Ok(()),
    Some(why) => Err(unprocessable(why)),
  }
}

/// A role whose seats changed lets in at once the reserved slots a seat more frees.
pub(crate) async fn seats_changed(
  db: &sea_orm::DatabaseConnection,
  events: &crate::events::Bus,
  role: &str,
) -> Result<(), Refused> {
  let promoted = dispatch::promote_role(db, role, now_ms()).await.map_err(Refused::failed)?;

  for request in &promoted {
    dispatch::announce(events, request);
  }

  Ok(())
}

/// `GET /role-agents`: every agent the caller reaches, by role and name, narrowed to one role's by `role`. The
/// platform's call, every one; a member's, the seats filed under their own account (docs/api.md, 「Who a caller acts
/// for」). A declaration is listed by the declarations' route.
pub struct RoleAgentList;

impl Route for RoleAgentList {
  const METHOD: Method = Method::GET;
  const PATH: &'static str = "/role-agents";
  const TAKES_RUN_TOKEN: bool = true;

  async fn answer(&self, call: Call) -> Result<Response, Refused> {
    let acting = Acting::of(&call).await?;
    let role = call.query("role");
    let standing = Standing::every(call.ground()).await?;
    let following: Vec<String> = agent_roles::every(call.store())
      .await?
      .into_iter()
      .filter(|held| held.follows_asker)
      .map(|held| held.name)
      .collect();
    let chain = crate::organisation::resources::chain(call.ground());
    let mut reach = crate::organisation::resources::Reach::of_call(acting, &call, &chain).await?;
    let mut items: Vec<Value> = Vec::new();

    for agent in role_agents::every(call.store()).await? {
      if role.as_deref().is_some_and(|named| agent.role != named) {
        continue;
      }

      if !reach.reaches_row(agent.owner_account, agent.owner_unit).await? {
        continue;
      }

      items.push(view(&agent, following.contains(&agent.role), &standing));
    }

    Ok(answer(StatusCode::OK, json!({ "items": items })))
  }
}

crate::moved!(RoleAgentList {
  id: "listRoleAgents",
  tag: "roles",
  summary: "Every agent of every role the caller reaches, by role and name, or one role's. A run's session token takes it.",
  params: [ROLE_IN_QUERY, OWNER_ACCOUNT_IN_QUERY, UNIT_IN_QUERY, UNIT_SUBTREE_IN_QUERY, PLATFORM_IN_QUERY],
  answers: [200: RoleAgentPage],
});

/// `GET /role-agents/{agentName}`: one agent, as the list answers it.
pub struct RoleAgentRead;

impl Route for RoleAgentRead {
  const METHOD: Method = Method::GET;
  const PATH: &'static str = "/role-agents/{agentName}";
  const TAKES_RUN_TOKEN: bool = true;

  async fn answer(&self, call: Call) -> Result<Response, Refused> {
    let name = call.param("agentName").unwrap_or_default().to_owned();
    let agent = role_agents::named(call.store(), &name)
      .await?
      .filter(|agent| !agent.declared)
      .ok_or_else(|| unknown(&name))?;

    let chain = crate::organisation::resources::chain(call.ground());
    // An agent the reader does not reach is answered as none stood there, as an unseen supervisor is.
    if !crate::organisation::resources::Reach::new(call.ground(), &chain, Acting::of(&call).await?)
      .reaches_row(agent.owner_account, agent.owner_unit)
      .await?
    {
      return Err(unknown(&name));
    }

    let follows = agent_roles::named(call.store(), &agent.role)
      .await?
      .is_some_and(|role| role.follows_asker);
    let standing = Standing::of_role(call.ground(), &agent.role).await?;

    Ok(answer(StatusCode::OK, view(&agent, follows, &standing)))
  }
}

crate::moved!(RoleAgentRead {
  id: "getRoleAgent",
  tag: "roles",
  summary: "One agent of a role. A run's session token takes it.",
  params: [AGENT_NAME_IN_PATH],
  answers: [200: RoleAgent],
  codes: ["not-found"],
});

/// `POST /role-agents`: an agent added to a role.
pub struct RoleAgentCreate;

impl Route for RoleAgentCreate {
  const METHOD: Method = Method::POST;
  const PATH: &'static str = "/role-agents";
  const TAKES_RUN_TOKEN: bool = true;

  async fn answer(&self, mut call: Call) -> Result<Response, Refused> {
    let body = call.body().await?;
    let acting = Acting::of(&call).await?;
    let db = call.store();
    let role = body.get("role").and_then(Value::as_str).map(str::trim).unwrap_or_default().to_owned();
    let Some(held) = agent_roles::named(db, &role).await? else {
      return Err(unprocessable(agent_roles::unknown(&role)).with_code("unknown-role"));
    };
    // A name the add gives is judged now; one it leaves out is given once the agent's owner is known, numbered
    // among that owner's own agents of the role (docs/role-agents.md, 「What an agent is」).
    let given = body.get("name").map(|name| text(name, "name")).transpose()?.flatten();

    if let Some(name) = &given {
      if !NAME.is_match(name) {
        return Err(unprocessable("name: lower-case letters, digits and hyphens, as a role's name is."));
      }

      if role_agents::named(db, name).await?.is_some() {
        return Err(name_taken(name));
      }
    }

    let name = given.clone().unwrap_or_else(|| role.clone());

    let mut fresh = RoleAgent {
      place: Some(crate::queue::GLOBAL_PLACE.to_owned()),
      ..composition::fresh(&role, Some(name))
    };
    // The road's account is judged for the owner the agent is filed under, so a person's is set before it.
    if body.get("ownerAccount").is_none() && body.get("ownerUnit").is_none() {
      fresh.owner_account = acting.person();
    }

    let mut agent = judged(call.ground(), fresh, &body).await?;

    // A role the person's composition turns off takes no agent of theirs (docs/role-agents.md, 「The agents an
    // account is given」).
    if let Acting::Person(person) = acting
      && crate::organisation::declared::role_off(call.ground(), person, &agent.role).await?
    {
      return Err(
        Refused::new(
          StatusCode::FORBIDDEN,
          format!("The role {} is off for the signed-in person", agent.role),
        )
        .with_code("role-off"),
      );
    }

    filed(call.ground(), acting, &mut agent).await?;

    // A person adding an agent of their own lays no setting on it they could not change on it afterwards.
    if let Acting::Person(person) = acting
      && agent.owner_account == Some(person)
    {
      let mut named = body.clone();

      if let Some(fields) = named.as_object_mut() {
        fields.retain(|_, value| !value.is_null());
      }

      let touched = crate::organisation::declared::touched(&named);

      crate::organisation::declared::fixed_guard(call.ground(), &agent, &touched).await?;
      crate::organisation::own_agents::change_allowed(call.ground(), person, &named).await?;
    }

    // A person's own role takes agents of its owner alone; to anyone else it is no role.
    if held.owner_account.is_some() && held.owner_account != agent.owner_account {
      return Err(unprocessable(agent_roles::unknown(&agent.role)).with_code("unknown-role"));
    }

    if given.is_none() {
      agent.name = role_agents::next_name(db, &agent.role, agent.owner_account).await?;
    }

    home_judged(call.ground(), &mut agent).await?;
    written_alone(call.ground(), &agent, true).await?;
    let agent = as_written(db, agent).await?;
    seats_changed(db, call.events(), &agent.role).await?;
    queue_told(&call);

    Ok(answer(StatusCode::CREATED, view(&agent, held.follows_asker, &Standing::default())))
  }
}

crate::moved!(RoleAgentCreate {
  id: "createRoleAgent",
  tag: "roles",
  summary: "Add an agent to a role. A run's session token takes it.",
  body: RoleAgentAsk,
  answers: [201: RoleAgent],
  codes: [
    "unprocessable-entity",
    "unknown-role",
    "conflict",
    "label-taken",
    "unit-holds-no-seat",
    "declared-fixed",
    "road-choice-withheld",
    "own-roles-withheld",
    "agent-extensions-withheld",
    "access-unchecked",
  ],
});

/// `POST /role-agents/{agentName}/copies`: the seat copied into a place under its own owner, the copy already there
/// answered where one stands (docs/role-agents.md, 「A seat copied into a place」). Whether the caller may change
/// the seat is judged before the route answers, as every change of it is.
pub struct RoleAgentCopy;

impl Route for RoleAgentCopy {
  const METHOD: Method = Method::POST;
  const PATH: &'static str = "/role-agents/{agentName}/copies";

  async fn answer(&self, mut call: Call) -> Result<Response, Refused> {
    let body = call.body().await?;
    let name = call.param("agentName").unwrap_or_default().to_owned();
    let db = call.store();
    let held = role_agents::named(db, &name).await?.ok_or_else(|| unknown(&name))?;
    let role = agent_roles::named(db, &held.role)
      .await?
      .ok_or_else(|| unprocessable(agent_roles::unknown(&held.role)))?;

    if held.declared {
      return Err(unprocessable(format!(
        "{name} is a declaration, which takes no run and is never copied."
      )));
    }

    if held.copied_from.is_some() {
      return Err(unprocessable(format!("{name} is a copy, which is never copied again.")));
    }

    if !held.place_use {
      return Err(
        Refused::new(
          StatusCode::CONFLICT,
          format!("{name} has place use off, so it is copied into no project."),
        )
        .with_code("place-use-off"),
      );
    }

    let Some(place) = text(body.get("place").unwrap_or(&Value::Null), "place")? else {
      return Err(unprocessable("place: the queue the copy takes work of its own from."));
    };
    let (copy, made) = match role_agents::copy_alone(db, &held, &place).await? {
      Ok(copied) => copied,
      Err(twin) => return Err(label_taken(&held, &twin)),
    };

    if made {
      seats_changed(db, call.events(), &copy.role).await?;
      queue_told(&call);
    }

    let status = if made { StatusCode::CREATED } else { StatusCode::OK };
    let standing = Standing::of_role(call.ground(), &copy.role).await?;

    Ok(answer(status, view(&copy, role.follows_asker, &standing)))
  }
}

crate::moved!(RoleAgentCopy {
  id: "copyRoleAgent",
  tag: "roles",
  summary: "Copy a seat into a place under its owner, answering the copy already there where one stands.",
  params: [AGENT_NAME_IN_PATH],
  body: RoleAgentCopyAsk,
  answers: [200: RoleAgent, 201: RoleAgent],
  codes: ["not-found", "unprocessable-entity", "forbidden", "label-taken", "place-use-off"],
});

/// `PATCH /role-agents/{agentName}`: any field of an agent changed.
pub struct RoleAgentChange;

impl Route for RoleAgentChange {
  const METHOD: Method = Method::PATCH;
  const PATH: &'static str = "/role-agents/{agentName}";
  const TAKES_RUN_TOKEN: bool = true;

  async fn answer(&self, mut call: Call) -> Result<Response, Refused> {
    let body = call.body().await?;
    let name = call.param("agentName").unwrap_or_default().to_owned();
    run_may_change(&call, &name).await?;
    let db = call.store();
    let held = role_agents::named(db, &name).await?.ok_or_else(|| unknown(&name))?;
    let role = agent_roles::named(db, &held.role)
      .await?
      .ok_or_else(|| unprocessable(agent_roles::unknown(&held.role)))?;
    let acting = Acting::of(&call).await?;

    if acting != Acting::Service {
      let touched = crate::organisation::declared::touched(&body);

      crate::organisation::declared::fixed_guard(call.ground(), &held, &touched).await?;
    }

    if let Acting::Person(person) = acting
      && held.owner_account == Some(person)
    {
      crate::organisation::own_agents::change_allowed(call.ground(), person, &body).await?;
    }

    let follow = follow_asked(&held, &body)?;
    let own = own_asked(&held, &body, &follow)?;
    let before = held.clone();
    let mut agent = judged(call.ground(), held, &body).await?;

    filed(call.ground(), acting, &mut agent).await?;
    home_judged(call.ground(), &mut agent).await?;
    peak_work_judged(call.ground(), &mut agent, &body).await?;
    agent.hold_changes(&before);
    agent.overrides.retain(|held| !follow.contains(held));

    for setting in own {
      if !agent.overrides_setting(&setting) {
        agent.overrides.push(setting);
      }
    }

    written_alone(call.ground(), &agent, false).await?;
    let agent = as_written(db, agent).await?;

    if agent.declared {
      super::declarations::laid_on_given(call.ground(), &agent).await?;
    }

    role_agents::settle_copies(call.ground()).await?;
    seats_changed(db, call.events(), &agent.role).await?;
    queue_told(&call);

    let mut shown = view(&agent, role.follows_asker, &Standing::of_role(call.ground(), &agent.role).await?);

    // The branch the change takes for the run it carries (docs/change-branches.md).
    if shown["carries"] == json!(true) {
      shown["runningWork"] = json!(RUN_TO_END);
    }

    Ok(answer(StatusCode::OK, shown))
  }
}

// The names a body gives under `key`, each a name of `role_agents::FOLLOWED` of a copy.
fn settings_asked(held: &RoleAgent, body: &Value, key: &str, what: &str) -> Result<Vec<String>, Refused> {
  let Some(asked) = body.get(key) else {
    return Ok(Vec::new());
  };
  let names = asked
    .as_array()
    .map(|names| names.iter().map(|name| name.as_str().map(str::to_owned)).collect::<Option<Vec<_>>>())
    .unwrap_or(None)
    .ok_or_else(|| unprocessable(format!("{key}: a list of the settings {what}.")).with_field(key))?;

  if held.copied_from.is_none() {
    return Err(
      unprocessable(format!("{key}: {} is no copy, which has no source to follow.", held.name))
        .with_field(key),
    );
  }

  if let Some(unknown) = names.iter().find(|name| !role_agents::FOLLOWED.contains(&name.as_str())) {
    return Err(
      unprocessable(format!(
        "{key}: {unknown} is no setting a copy follows; they are {}.",
        role_agents::FOLLOWED.join(", ")
      ))
      .with_field(key),
    );
  }

  Ok(names)
}

// The settings a body's `follow` hands back to the source.
fn follow_asked(held: &RoleAgent, body: &Value) -> Result<Vec<String>, Refused> {
  settings_asked(held, body, "follow", "handed back to the source's value")
}

// The settings a body's `own` marks as the copy's own at the value they have once the request's other fields are
// laid, a setting `follow` names too refused.
fn own_asked(held: &RoleAgent, body: &Value, follow: &[String]) -> Result<Vec<String>, Refused> {
  let names = settings_asked(held, body, "own", "marked as the copy's own")?;

  if let Some(both) = names.iter().find(|name| follow.contains(name)) {
    return Err(
      unprocessable(format!(
        "own: {both} is named in follow too; a setting is handed back or held, not both."
      ))
      .with_field("own"),
    );
  }

  Ok(names)
}

/// The branch of a change whose running work finishes as it started, the change holding from the next run
/// (docs/change-branches.md).
pub const RUN_TO_END: &str = "run-to-end";

crate::moved!(RoleAgentChange {
  id: "changeRoleAgent",
  tag: "roles",
  summary: "Change any field of an agent. A run's session token takes it.",
  params: [AGENT_NAME_IN_PATH],
  body: RoleAgentChange,
  answers: [200: RoleAgent],
  codes: [
    "not-found",
    "unprocessable-entity",
    "label-taken",
    "unit-holds-no-seat",
    "declared-fixed",
    "place-use-off",
    "not-peak-resting",
    "road-choice-withheld",
    "own-roles-withheld",
    "agent-extensions-withheld",
    "access-unchecked",
  ],
});

/// `DELETE /role-agents/{agentName}`: an agent that carries no run, removed.
pub struct RoleAgentDelete;

impl Route for RoleAgentDelete {
  const METHOD: Method = Method::DELETE;
  const PATH: &'static str = "/role-agents/{agentName}";
  const TAKES_RUN_TOKEN: bool = true;

  async fn answer(&self, call: Call) -> Result<Response, Refused> {
    let name = call.param("agentName").unwrap_or_default().to_owned();
    run_may_change(&call, &name).await?;
    let db = call.store();
    let held = role_agents::named(db, &name).await?.ok_or_else(|| unknown(&name))?;

    if role_agents::carrying(db, &held.role).await?.contains(&name) {
      return Err(Refused::new(StatusCode::CONFLICT, format!("{name} carries a run now.")));
    }

    role_agents::remove(db, &name).await?;
    role_agents::settle_copies(call.ground()).await?;
    queue_told(&call);

    Ok(StatusCode::NO_CONTENT.into_response())
  }
}

crate::moved!(RoleAgentDelete {
  id: "deleteRoleAgent",
  tag: "roles",
  summary: "Remove an agent that carries no run. A run's session token takes it.",
  params: [AGENT_NAME_IN_PATH],
  answers: [204],
  codes: ["not-found", "conflict"],
});

// A run's change of the agent `name`, judged here since the front judges a console caller's alone.
fn run_may_change(call: &Call, name: &str) -> impl Future<Output = Result<(), Refused>> + Send + 'static {
  let run = matches!(call.bearer(), Bearer::Run { .. }).then(|| (Acting::of(call), call.shared_ground()));
  let name = name.to_owned();

  async move {
    if let Some((acting, ground)) = run {
      access::judge_as(&ground, acting.await?, Part::RoleAgents, Some(name)).await?;
    }

    Ok(())
  }
}

/// The queue told, apart from the request, of what an agent's or a role's change leaves no launch to take, and the
/// label values published (docs/agent-control.md, 「A label agency does not hold is refused as it is set」).
pub fn queue_told(call: &Call) {
  queue_told_on(call.shared_ground());
}

/// The same, where the call is no longer at hand.
pub fn queue_told_on(ground: Arc<Ground>) {
  tokio::spawn(async move {
    ground.hooks.ask::<crate::job_listener::AgentsChanged>(()).await;
  });
}

/// A road a body names, judged as every road is, its account against the agent's owner (docs/role-agents.md, 「An
/// agent's roads」).
async fn road_judged(ground: &Ground, agent: &RoleAgent, body: &Value) -> Result<order::Entry, Refused> {
  let field = |name: &str| text(body.get(name).unwrap_or(&Value::Null), name);
  let (Some(provider), Some(model)) = (field("provider")?, field("model")?) else {
    return Err(unprocessable("A road names its provider together with its model."));
  };
  let answer_tokens = match body.get("answerTokens") {
    None | Some(Value::Null) => None,
    Some(tokens) => Some(
      whole(tokens)
        .filter(|tokens| *tokens > 0)
        .ok_or_else(|| unprocessable("answerTokens: a whole number above zero, or null for none."))?,
    ),
  };
  let thinking_budget = match body.get("thinkingBudget") {
    None | Some(Value::Null) => None,
    Some(tokens) => Some(
      whole(tokens)
        .filter(|tokens| *tokens > 0)
        .ok_or_else(|| unprocessable("thinkingBudget: a whole number above zero, or null for none."))?,
    ),
  };
  let entry = order::Entry {
    provider,
    account: field("account")?,
    model,
    effort: field("effort")?,
    thinking: field("thinking")?,
    thinking_budget,
    answer_tokens,
    advisor: field("advisor")?,
    subagent_model: field("subagentModel")?,
  };

  entry_judged(ground, agent, &entry).await?;

  Ok(entry)
}

// One road judged as every road is: its provider and model, its advisor and subagent model against its provider,
// and its account
// registered, on a provider that holds logins, and one the agent's owner may use.
async fn entry_judged(ground: &Ground, agent: &RoleAgent, entry: &order::Entry) -> Result<(), Refused> {
  let judged = json!([entry]);

  order::judge(Judging::of(ground), &ground.machine(), &judged, Empty::Refused)
    .await
    .map_err(|refusal| {
      unprocessable(if refusal.field == order::ADVISOR {
        format!("advisor: {}", refusal.error)
      } else if refusal.field == order::SUBAGENT_MODEL {
        format!("subagentModel: {}", refusal.error)
      } else if refusal.field == order::THINKING_BUDGET {
        format!("thinkingBudget: {}", refusal.error)
      } else {
        refusal.error
      })
    })?;

  account_judged(ground, entry, agent.owner_account, agent.owner_unit).await
}

/// The credential a road names judged (docs/provider-order.md, 「What a road is」; docs/supply.md, 「A road naming a
/// credential」): on a provider that holds logins, a registered account; on a gateway road, a key of that road
/// as `key:<row>`; on any other provider, none. Either is one the row's owner may name: the platform's for a row of
/// no person and no unit, a person's own or their path's units' for a person's, the unit's own or its path's for a
/// unit's.
pub async fn account_judged(
  ground: &Ground,
  entry: &order::Entry,
  owner: Option<i64>,
  unit: Option<i64>,
) -> Result<(), Refused> {
  let Some(id) = &entry.account else { return Ok(()) };
  let holds_logins =
    harness_providers::provider(&entry.provider).is_some_and(|provider| provider.holds_logins());
  let keyed = crate::credentials::key_id(id).is_some();

  if !holds_logins && !(keyed && crate::credentials::keyed_road(&entry.provider)) {
    return Err(unprocessable(format!(
      "account: {} holds no logins and no keys, so a road on it names no credential.",
      entry.provider
    )));
  }

  if holds_logins && keyed {
    return Err(unprocessable(format!("account: {} names its logins, never a key.", entry.provider)));
  }

  let Some(credential_owner) = crate::credentials::owner_named(&ground.db, &entry.provider, id).await?
  else {
    return Err(unprocessable(if keyed {
      format!("account: no key {id} of {} is held.", entry.provider)
    } else {
      format!("account: no account {id} is registered.")
    }));
  };
  let holder = crate::credentials::holder(ground, owner, unit).await;

  if !holder.may_name(credential_owner) {
    return Err(unprocessable(format!("account: {id} is no credential this row's owner may use.")));
  }

  Ok(())
}

// A position a path names, counted from 0.
fn position(call: &Call) -> Result<usize, Refused> {
  call
    .param("position")
    .and_then(|position| position.parse::<usize>().ok())
    .ok_or_else(|| unprocessable("position: a whole number counted from 0."))
}

// Refused where a list of this length holds no road at the position.
fn road_at(agent: &RoleAgent, at: usize, len: usize) -> Result<(), Refused> {
  if at >= len {
    return Err(Refused::new(
      StatusCode::NOT_FOUND,
      format!("{} holds no road at position {at}.", agent.name),
    ));
  }

  Ok(())
}

// The agent a road route names and its role, held for its change.
async fn road_target(
  db: &sea_orm::DatabaseConnection,
  name: &str,
) -> Result<(RoleAgent, AgentRole), Refused> {
  let held = role_agents::named(db, name).await?.ok_or_else(|| unknown(name))?;
  let role = agent_roles::named(db, &held.role)
    .await?
    .ok_or_else(|| unprocessable(agent_roles::unknown(&held.role)))?;

  Ok((held, role))
}

// Whom a change of an agent's roads acts for, refused where it may not make it: a member's change of an agent given
// of a fixed declaration is refused as every change of it is, and a person changing their own agent's roads needs
// the chain's leave to choose a road (docs/role-agents.md, 「An agent's roads」).
async fn roads_open(
  ground: std::sync::Arc<Ground>,
  acting: Acting,
  agent: &RoleAgent,
) -> Result<Acting, Refused> {
  if acting == Acting::Service {
    return Ok(acting);
  }

  crate::organisation::declared::fixed_guard(&ground, agent, &[crate::role_agents::Group::Roads]).await?;

  if let Acting::Person(person) = acting
    && agent.owner_account == Some(person)
  {
    crate::organisation::own_agents::may_choose_road(&ground, person)
      .await?
      .required("road-choice-withheld", "choose a road")?;
  }

  Ok(acting)
}

/// The agent's roads set to this list: the first road's fields on the row, the rest after it.
pub fn roads_set(agent: &mut RoleAgent, roads: Vec<order::Entry>) {
  let mut roads = roads.into_iter();
  let first = roads.next();

  agent.provider = first.as_ref().map(|road| road.provider.clone());
  agent.account = first.as_ref().and_then(|road| road.account.clone());
  agent.model = first.as_ref().map(|road| road.model.clone());
  agent.effort = first.as_ref().and_then(|road| road.effort.clone());
  agent.thinking = first.as_ref().and_then(|road| road.thinking.clone());
  agent.thinking_budget = first.as_ref().and_then(|road| road.thinking_budget);
  agent.answer_tokens = first.as_ref().and_then(|road| road.answer_tokens);
  agent.advisor = first.as_ref().and_then(|road| road.advisor.clone());
  agent.subagent_model = first.as_ref().and_then(|road| road.subagent_model.clone());
  agent.fallbacks = roads.collect();
}

// The agent written with its roads changed, answered as the routes answer an agent, with the branch its running
// work takes (docs/change-branches.md).
async fn roads_written(
  ground: &Ground,
  events: &crate::events::Bus,
  role: &AgentRole,
  agent: &RoleAgent,
) -> Result<Response, Refused> {
  role_agents::write(&ground.db, agent).await?;
  seats_changed(&ground.db, events, &agent.role).await?;

  let mut shown = view(agent, role.follows_asker, &Standing::of_role(ground, &agent.role).await?);

  if shown["carries"] == json!(true) {
    shown["runningWork"] = json!(RUN_TO_END);
  }

  Ok(answer(StatusCode::OK, shown))
}

// A road route's change kept: the list set on the agent, filed under its caller, written, and the queue told.
async fn roads_kept(
  call: Call,
  acting: Acting,
  mut agent: RoleAgent,
  role: &AgentRole,
  roads: Vec<order::Entry>,
  mark: Option<Road>,
) -> Result<Response, Refused> {
  let before = agent.clone();

  roads_set(&mut agent, roads);
  agent.road_in_use = mark;
  filed(call.ground(), acting, &mut agent).await?;
  agent.hold_changes(&before);

  let written = roads_written(call.ground(), call.events(), role, &agent).await;

  queue_told(&call);
  written
}

/// `POST /role-agents/{agentName}/roads`: one road added to an agent's list at a position, last where none is
/// named.
pub struct RoleAgentRoadAdd;

impl Route for RoleAgentRoadAdd {
  const METHOD: Method = Method::POST;
  const PATH: &'static str = "/role-agents/{agentName}/roads";

  async fn answer(&self, mut call: Call) -> Result<Response, Refused> {
    let body = call.body().await?;
    let name = call.param("agentName").unwrap_or_default().to_owned();
    let (agent, role) = road_target(call.store(), &name).await?;
    let acting = roads_open(call.shared_ground(), Acting::of(&call).await?, &agent).await?;
    let entry = road_judged(call.ground(), &agent, &body).await?;
    let mut roads = agent.roads();

    if order::held_twice(&roads, &entry, None) {
      return Err(unprocessable(format!("{} already holds the road {}.", agent.name, road_words(&entry))));
    }

    let at = match body.get("position") {
      None | Some(Value::Null) => roads.len(),
      Some(position) => whole(position)
        .and_then(|position| usize::try_from(position).ok())
        .filter(|position| *position <= roads.len())
        .ok_or_else(|| unprocessable("position: a whole number from 0 to the number of roads it holds."))?,
    };

    let mark = agent.road_in_use.clone();

    roads.insert(at, entry);
    // The same caller who may change the agent changes its roads: its owner's own, or the unit's head.
    roads_kept(call, acting, agent, &role, roads, mark).await
  }
}

crate::moved!(RoleAgentRoadAdd {
  id: "addRoleAgentRoad",
  tag: "roles",
  summary: "Add one road to an agent's list, at a position.",
  params: [AGENT_NAME_IN_PATH],
  body: RoadAdd,
  answers: [200: RoleAgent],
  codes: ["not-found", "unprocessable-entity", "declared-fixed", "road-choice-withheld"],
});

/// `PATCH /role-agents/{agentName}/roads/{position}`: one road of an agent's list changed, a field given as null
/// cleared.
pub struct RoleAgentRoadChange;

impl Route for RoleAgentRoadChange {
  const METHOD: Method = Method::PATCH;
  const PATH: &'static str = "/role-agents/{agentName}/roads/{position}";

  async fn answer(&self, mut call: Call) -> Result<Response, Refused> {
    let body = call.body().await?;
    let name = call.param("agentName").unwrap_or_default().to_owned();
    let (agent, role) = road_target(call.store(), &name).await?;
    let acting = roads_open(call.shared_ground(), Acting::of(&call).await?, &agent).await?;
    let at = position(&call)?;
    let mut roads = agent.roads();
    road_at(&agent, at, roads.len())?;

    let merged = order::merged_with(&roads[at], &body);
    let entry = road_judged(call.ground(), &agent, &merged).await?;

    if order::held_twice(&roads, &entry, Some(at)) {
      return Err(unprocessable(format!("{} already holds the road {}.", agent.name, road_words(&entry))));
    }

    let mark = if at == agent.in_use() { Some(Road::of(&entry)) } else { agent.road_in_use.clone() };

    roads[at] = entry;
    roads_kept(call, acting, agent, &role, roads, mark).await
  }
}

crate::moved!(RoleAgentRoadChange {
  id: "changeRoleAgentRoad",
  tag: "roles",
  summary: "Change one road of an agent's list.",
  params: [AGENT_NAME_IN_PATH, POSITION_IN_PATH],
  body: RoadChange,
  answers: [200: RoleAgent],
  codes: ["not-found", "unprocessable-entity", "declared-fixed", "road-choice-withheld"],
});

/// `DELETE /role-agents/{agentName}/roads/{position}`: one road of an agent's list removed.
pub struct RoleAgentRoadRemove;

impl Route for RoleAgentRoadRemove {
  const METHOD: Method = Method::DELETE;
  const PATH: &'static str = "/role-agents/{agentName}/roads/{position}";

  async fn answer(&self, call: Call) -> Result<Response, Refused> {
    let name = call.param("agentName").unwrap_or_default().to_owned();
    let (agent, role) = road_target(call.store(), &name).await?;
    let acting = roads_open(call.shared_ground(), Acting::of(&call).await?, &agent).await?;
    let at = position(&call)?;
    let mut roads = agent.roads();

    road_at(&agent, at, roads.len())?;

    let mark = agent.road_in_use.clone().filter(|_| at != agent.in_use());

    roads.remove(at);
    roads_kept(call, acting, agent, &role, roads, mark).await
  }
}

crate::moved!(RoleAgentRoadRemove {
  id: "removeRoleAgentRoad",
  tag: "roles",
  summary: "Remove one road of an agent's list.",
  params: [AGENT_NAME_IN_PATH, POSITION_IN_PATH],
  answers: [200: RoleAgent],
  codes: ["not-found", "unprocessable-entity", "declared-fixed", "road-choice-withheld"],
});

/// `POST /role-agents/{agentName}/roads/{position}/move`: one road of an agent's list moved to `to`.
pub struct RoleAgentRoadMove;

impl Route for RoleAgentRoadMove {
  const METHOD: Method = Method::POST;
  const PATH: &'static str = "/role-agents/{agentName}/roads/{position}/move";

  async fn answer(&self, mut call: Call) -> Result<Response, Refused> {
    let body = call.body().await?;
    let name = call.param("agentName").unwrap_or_default().to_owned();
    let (agent, role) = road_target(call.store(), &name).await?;
    let acting = roads_open(call.shared_ground(), Acting::of(&call).await?, &agent).await?;
    let at = position(&call)?;
    let mut roads = agent.roads();

    road_at(&agent, at, roads.len())?;

    let to = body
      .get("to")
      .and_then(whole)
      .and_then(|to| usize::try_from(to).ok())
      .filter(|to| *to < roads.len())
      .ok_or_else(|| {
        unprocessable("to: the position it moves to, a whole number counted from 0 within the list.")
      })?;
    let moved = roads.remove(at);

    let mark = agent.road_in_use.clone();

    roads.insert(to, moved);
    roads_kept(call, acting, agent, &role, roads, mark).await
  }
}

crate::moved!(RoleAgentRoadMove {
  id: "moveRoleAgentRoad",
  tag: "roles",
  summary: "Move one road of an agent's list to another position.",
  params: [AGENT_NAME_IN_PATH, POSITION_IN_PATH],
  body: FallbackMove,
  answers: [200: RoleAgent],
  codes: ["not-found", "unprocessable-entity", "declared-fixed", "road-choice-withheld"],
});

// A road as a sentence names it: its provider and model, and its account where it names one.
fn road_words(road: &order::Entry) -> String {
  match &road.account {
    Some(account) => format!("{}/{} on {account}", road.provider, road.model),
    None => format!("{}/{}", road.provider, road.model),
  }
}
