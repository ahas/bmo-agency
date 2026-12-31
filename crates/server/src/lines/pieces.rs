//! A supervisor's send as a send of its resident program on the chat line (docs/agents.md, 「Conversational
//! agents」; docs/supervisors.md, 「What a send shows」): the chat line's words with the system prompt its
//! settings compose in place of the program's own, in the supervisor's own folder, on the room's session —
//! the one it resumes, or one it opens — and the room, the supervisor, the run and the messages the send
//! answers among the run's own variables. On the registry's provider the program is Claude Code on the
//! gateway, sized to the registration and placed on one of its nodes; on Claude Code's own, the program on
//! the login the walk offers the supervisor, as every Claude run is.

use std::collections::BTreeMap;
use std::path::PathBuf;

use agent_host::place::ResidentCommand;
use harness_machine::supervisor_prompt;
use harness_providers::Machine;
use harness_providers::claude_code::ClaudeCode;
use indexmap::IndexMap;
use policy::chat_line::CHAT_LINE;
use policy::fill_marks;
use policy::providers::registered::REGISTERED;
use policy::run_lines::RUN_LINES;
use policy::supervisor_runner::SUPERVISOR_RUNNER;
use serde_json::Value;

use super::chat::{Hands, Words, denied, standing_words};
use super::claude::{Command, Runs, Session, command_env, line_environment};
use super::place::{Holds, Place, write_place_settings};
use super::standing::{GatewayModel, OnGateway, gateway_command, status_root};
use super::worker::{Reasoning, effort_of, system_prompt_file};
use super::{Trees, fault};
use crate::Refusal;
use crate::control::claude_accounts::{self, Account, Carrying};
use crate::control::registry::{self, Registration};
use crate::order::Entry;
use crate::places::Ground;
use crate::places::trust::config_file;
use crate::supervisor_run::live_road;
use crate::supervisor_run::room_settings;
use crate::supervisors::Supervisor;

/// The line a supervisor's send goes out on: the chat line, as every conversational agent's does.
pub const LINE: &str = super::chat::LINE;

/// What the program says of a session it is asked to resume and holds no record of.
pub const LOST_SESSION: &str = "No conversation found with session ID";

/// The words the program says when the session it was asked to resume cannot be continued: the record
/// stands, but the state it ends on is one the program will not take up.
pub const STALE_SESSION: &str = "No deferred tool marker found in the resumed session";

/// Whether an error line says the session the send named is gone or cannot be continued. Either way the
/// session is let go and the send is asked again once on a fresh one.
pub fn lost_session(said: &str) -> bool {
  said.contains(LOST_SESSION) || said.contains(STALE_SESSION)
}

/// One send's run as its runner asks for it.
pub struct SupervisorSend<'a> {
  pub agent: &'a str,
  /// The key of the place the program stands in: the supervisor's name for its main program, a room's own key
  /// for a room that keeps a program of its own (docs/supervisors.md, 「A room with a program of its own」).
  pub place: &'a str,
  /// The id the send's session goes by across the boundary.
  pub session: &'a str,
  pub chat_id: i64,
  pub provider: &'a str,
  pub model: &'a str,
  pub system: &'a str,
  pub prompt: &'a str,
  /// The harness session the send goes on in, and the place it stands on; none opens a new one.
  pub resume: Option<(&'a str, Option<&'a str>)>,
  /// The session a send that resumes none opens, where its caller chose it before the send, so the card it holds
  /// was asked under the same work key as the session's later sends (docs/own-llm.md, 「An engine the card
  /// master stands」); none opens one of a new id.
  pub opens: Option<&'a str>,
  /// The card the send holds, on a registration naming a card service: the send is placed on its node whatever
  /// its session last stood on, and sized to the window its instance opened (docs/own-llm.md, 「An engine the
  /// card master stands」, 「The context window」).
  pub card: Option<&'a crate::cards::Held>,
  pub run: &'a str,
  /// The messages the send answers.
  pub answers: &'a [i64],
  /// Its generation settings, in the order they were saved.
  pub generation: &'a IndexMap<String, Value>,
  /// The moment the send took its words, in unix milliseconds, which a reset begun after it overtakes
  /// (docs/supervisors.md, 「What the reset cuts off」).
  pub began: i64,
  /// The entry a live talk's own session goes out on, which gives the send its effort, thinking and advisor in
  /// place of the supervisor's road (`supervisor_run::live_road`).
  pub talk: Option<&'a Entry>,
}

/// The send composed: the command the supervisor's program stands on, the send's own variables among its
/// environment; the session that command opens or resumes; the model and effort its answer is written down
/// under, the place its session is kept as standing on, and the registration's window where the run is
/// one's.
pub struct ComposedSend {
  /// The system prompt's file the program reads.
  pub system_path: PathBuf,
  pub command: ResidentCommand,
  pub session: String,
  pub prompt: String,
  pub model: String,
  pub effort: Option<String>,
  pub placement: Option<String>,
  pub window: Option<Window>,
  /// The Claude login the run goes out on, where it goes out on one of the deployment's.
  pub account: Option<String>,
  /// The moment the send took its words, as its variables carry it.
  pub began: i64,
  /// The variables the send hands its run where they are not the command's own: a stand-in road's, whose
  /// command keeps the send's variables and the road's tap out of the program's identity.
  pub run_env: Option<BTreeMap<String, String>>,
  /// The run as a stand-in road describes it, which a loop reads its send by.
  pub given: Option<Value>,
}

/// What a run on a registration was sized to: its window, and the home its program keeps its records under.
pub struct Window {
  pub context_tokens: i64,
  pub home: PathBuf,
}

/// What the place's settings ask of the program: the shell guard every conversational agent's program
/// carries, its own background work carried apart as the chat line declares, so the work's end comes back to
/// the room it was launched in (docs/agent-control.md, 「Background work on a line that carries it apart」),
/// and a person's typed line put in as typed, since only the supervisor's typed lines are composed.
pub fn holds() -> Holds {
  Holds {
    chat_line: true,
    shell_guard: true,
    carry_background: RUN_LINES.background_apart(LINE),
    unrecorded_work: RUN_LINES.holds_unrecorded_work(LINE),
    ..Holds::default()
  }
}

/// What the run is handed of the settings: the answer ceiling where they name one, and the rest as its
/// sampling, a setting the chat template reads under the template's own field.
pub fn generation_run(values: &IndexMap<String, Value>) -> (Option<i64>, IndexMap<String, Value>) {
  let generation = &policy::supervisors::GENERATION;
  let mut ceiling = None;
  let mut sampling = IndexMap::new();
  let mut template = IndexMap::new();

  for (name, value) in values {
    if name == "max_tokens" {
      ceiling = value.as_i64().or_else(|| value.as_f64().map(|value| value as i64));
      continue;
    }

    match generation.setting(name) {
      Some(setting) if setting.template => {
        template.insert(name.clone(), value.clone());
      }
      _ if value.is_number() => {
        sampling.insert(name.clone(), value.clone());
      }
      _ => {}
    }
  }

  if !template.is_empty() {
    sampling.insert("chat_template_kwargs".to_owned(), serde_json::to_value(&template).unwrap_or_default());
  }

  (ceiling, sampling)
}

/// The login the walk offers an agent now on Claude Code's own road, none where it carries no login of the
/// deployment's, and the refusal where every login it carries is closed.
pub async fn walked_login(ground: &Ground, agent: &str) -> Result<Option<Account>, Refusal> {
  walked_login_for(ground, agent, agent, false).await
}

/// The login the walk offers an agent now on Claude Code's own road for a program standing here or, where
/// `on_node`, on a node, which takes only a login that runs there, since an endpoint account's key stays on
/// this machine; none where the road carries no login of the deployment's, and the refusal where every login
/// it carries is closed.
pub(crate) async fn walked_login_for(
  ground: &Ground,
  agent: &str,
  place: &str,
  on_node: bool,
) -> Result<Option<Account>, Refusal> {
  let run_agent = run_agent_of(ground, agent).await;
  // The logins the agent's supply takes: a person's own or those of others they may use, its owner's otherwise
  // (docs/supply.md, 「Choosing a source as a run starts」); a run of an account whose agent names no owner, the
  // account's its place was placed for, as a role's run on the model gateway goes out on that account's key.
  let owner = match crate::role_agents::carrying_of(&ground.db, &run_agent).await {
    Carrying::Nobody => {
      Carrying::of_account(crate::apart_places::account_of(&ground.roots.data, agent).as_deref())
    }
    owner => owner,
  };
  let kept_as = room_settings::supply_name(&ground.db, &run_agent, place)
    .await
    .map_err(|why| fault(why.detail))?;
  let carrying =
    crate::supply::carrying(crate::supply::chosen_for(&ground.roots.data, &kept_as).as_ref(), owner);
  let roads = road_accounts(ground, &run_agent, place).await?;

  // A row whose roads name their accounts goes out on the first login its roads offer that answers, in its list's
  // order: a road naming an account offers that account, and one naming none, in its own place in the list, the
  // logins its supply carries (docs/provider-order.md, 「A row's roads, in their order」).
  if roads.iter().any(Option::is_some) {
    let judging = claude_accounts::Judging::of(ground);
    // A road naming a login offers it only to a run that may go out on it (docs/supply.md, 「Who owns a login」).
    let usable = claude_accounts::usable_named(judging, carrying)
      .await
      .map_err(|refused| fault(refused.error))?;

    for road in &roads {
      let offered = match road {
        Some(account) => claude_accounts::walk_named(judging, std::slice::from_ref(account), None)
          .await
          .map(|named| named.into_iter().filter(|login| usable.contains(&login.id)).collect()),
        None => claude_accounts::walk_for_user(judging, carrying, None).await,
      }
      .map_err(|refused| fault(refused.error))?;

      if let Some(login) = offered.into_iter().find(|login| !on_node || login.runs_on_nodes()) {
        return Ok(Some(login));
      }
    }

    return Err(fault(format!("{agent}: no Claude login its roads name answers now")));
  }

  let login = claude_accounts::walk_for_user(claude_accounts::Judging::of(ground), carrying, None)
    .await
    .map_err(|refused| fault(refused.error))?
    .into_iter()
    .find(|login| !on_node || login.runs_on_nodes());

  if login.is_none()
    && !claude_accounts::carried_for_user(claude_accounts::Judging::of(ground), carrying)
      .await
      .map_err(|refused| fault(refused.error))?
      .is_empty()
  {
    return Err(fault(format!("{agent}: no Claude login answers now")));
  }

  Ok(login)
}

// The agent a run's login is walked for: a role's session runs as the seat of the slot it was started on, or the
// seat its send is composed as (docs/role-agents.md, 「What a run reads off its agent」), whose roads and owner it
// reads; any other thrown-away session's place as its session's agent; anything else as itself.
async fn run_agent_of(ground: &Ground, agent: &str) -> String {
  if let Some(seat) = crate::role_agents::composed_seat() {
    return seat;
  }

  let seat = match crate::apart_places::session_of(&ground.roots.data, agent) {
    Some(session) => crate::role_agents::session_seat(&ground.db, &session).await.ok().flatten(),
    None => None,
  };

  seat
    .or_else(|| crate::apart_places::session_agent(&ground.roots.data, agent))
    .unwrap_or_else(|| agent.to_owned())
}

// The accounts a supervisor's or an agent's roads on Claude Code name, in its list's order, a road naming none
// standing as none in its place; each once.
async fn road_accounts(ground: &Ground, agent: &str, place: &str) -> Result<Vec<Option<String>>, Refusal> {
  let supervisor = room_settings::supervisor_at(ground, agent, place)
    .await
    .map_err(|why| fault(why.detail))?;
  let roads = match supervisor {
    Some(supervisor) => supervisor.roads(),
    None => match crate::role_agents::named(&ground.db, agent).await {
      Ok(Some(held)) => held.roads(),
      _ => Vec::new(),
    },
  };

  let accounts = roads
    .into_iter()
    .filter(|road| road.provider == "claude-code")
    .map(|road| road.account)
    .fold(Vec::new(), |mut named, account| {
      if !named.contains(&account) {
        named.push(account);
      }

      named
    });

  Ok(accounts)
}

/// The registration a run names, with an address, or the refusal naming it.
pub async fn registration_named(ground: &Ground, model: &str) -> Result<Registration, Refusal> {
  registry::registration(&ground.db, model)
    .await
    .map_err(|refused| fault(refused.error))?
    .filter(|held| held.offered())
    .ok_or_else(|| fault(format!("{}: {model}", REGISTERED.presence.not_registered)))
}

/// The provider a supervisor is pinned to, where agency carries it and its model has an address where the
/// registry serves it; otherwise the sentence saying why its sends cannot go out.
pub async fn pinned_provider(
  ground: &Ground,
  provider: Option<&str>,
  model: Option<&str>,
) -> Result<&'static dyn harness_providers::Provider, String> {
  let refused = &SUPERVISOR_RUNNER.refused;
  let (Some(provider), Some(model)) = (provider, model) else {
    return Err(refused.no_pin.clone());
  };
  let Some(found) = harness_providers::provider(provider) else {
    return Err(fill_marks(&refused.no_provider, &[("provider", provider)]));
  };

  if found.not_registered().is_some() && registration_named(ground, model).await.is_err() {
    return Err(fill_marks(&refused.no_model, &[("model", model)]));
  }

  Ok(found)
}

/// Whether a supervisor's program on the provider takes the platform's harness opening where the supervisor
/// chooses no base prompt (docs/supervisors.md, 「What a send is given」): every program on Claude Code does,
/// and a program that carries its own sends through its inbox, a harness of its own, keeps its own prompt.
pub fn takes_harness(provider: &str) -> bool {
  !crate::chat_stand_in::inbox_declared(provider)
}

// The road a send goes out on, as the supervisor's row names it, with the thinking and effort it asks and the
// advisor it consults: the road's (docs/launch-lines.md, 「The model, the effort and the thinking are the road's」),
// the advisor on the supervisor's own road alone, where its provider takes one (docs/provider-order.md, 「The
// advisor」). A live talk's own entry stands in for all of it.
fn road_taken(
  supervisor: Option<&Supervisor>,
  send: &SupervisorSend<'_>,
) -> (Option<Entry>, Reasoning, Option<String>) {
  if let Some(talk) = send.talk {
    return (Some(talk.clone()), live_road::reasoning(talk), talk.advisor_taken());
  }

  let same = |road: &Entry| road.provider == send.provider && road.model == send.model;
  let road = supervisor.and_then(|supervisor| supervisor.roads().into_iter().find(same));
  let reasoning = Reasoning {
    thinking: road.as_ref().and_then(Entry::thinks),
    level: None,
  };
  let advisor = supervisor
    .and_then(|supervisor| supervisor.road())
    .filter(same)
    .and_then(|road| road.advisor_taken());

  (road, reasoning, advisor)
}

/// The send of one supervisor, composed.
pub async fn compose(
  ground: &Ground,
  machine: &Machine,
  send: &SupervisorSend<'_>,
) -> Result<ComposedSend, Refusal> {
  let trees = Trees::of(ground);
  let own = crate::supervisors::own_variables(&ground.db, send.agent).await?;
  let supervisor = room_settings::supervisor_at(ground, send.agent, send.place)
    .await
    .map_err(|why| fault(why.detail))?;
  let (road, reasoning, advisor) = road_taken(supervisor.as_ref(), send);
  let mapped = road.as_ref().and_then(|road| road.effort.as_deref());
  let effort = effort_of(ground, machine, send.provider, send.model, mapped, Some(&reasoning))
    .await?
    .unwrap_or_default();
  // Whether the send thinks is its provider's answer, which reads its own words (docs/provider-order.md, 「Effort
  // and thinking」).
  let thinking = harness_providers::provider(send.provider)
    .is_none_or(|provider| provider.run_thinks(reasoning.thinking, &effort, None));
  let system = system_prompt_file(&trees, &format!("supervisor-{}", send.place), send.system)?;
  let roots = supervisor_prompt::Roots {
    assets: trees.code.clone(),
    data: trees.data.clone(),
  };
  let folder = supervisor_prompt::folder(&roots, send.agent);

  std::fs::create_dir_all(&folder).map_err(|why| fault(format!("{}: {why}", folder.display())))?;

  let cwd = folder.to_string_lossy().into_owned();
  let limits = crate::supervisor_limits::Limits::of(ground, send.agent).await?;
  let mcp =
    super::chat::mcp_config(ground, &trees, send.agent, send.place, &limits, &super::chat::acting(&own))?;
  // The send's own variables, which the place holds for the run while the program keeps none of them.
  let variables = [
    ("BMO_RUN_CHAT", send.chat_id.to_string()),
    ("BMO_RUN_AGENT", send.agent.to_owned()),
    ("BMO_RUN_SESSION", send.session.to_owned()),
    (
      "BMO_RUN_MESSAGES",
      send.answers.iter().map(i64::to_string).collect::<Vec<_>>().join(","),
    ),
    ("BMO_RUN_BEGAN", send.began.to_string()),
  ];
  let composing = Composing {
    ground,
    machine,
    send,
    trees,
    own,
    road,
    reasoning,
    advisor,
    effort,
    thinking,
    system,
    folder,
    cwd,
    limits,
    mcp,
    variables,
  };

  // A provider whose surface carries its own sends stands its pane program rather than a program that reads
  // the send's transcript: the program and harness it declares, on the overlay the chat line's words compose,
  // with the harness's key in the program's environment alone.
  match crate::supervisor_limits::keeps_a_limit(send.provider) {
    false => composing.own_harness().await,
    true => composing.on_claude_code().await,
  }
}

// What a send is composed from, whichever road its program takes.
struct Composing<'a> {
  ground: &'a Ground,
  machine: &'a Machine,
  send: &'a SupervisorSend<'a>,
  trees: Trees,
  own: Vec<(String, String)>,
  road: Option<Entry>,
  reasoning: Reasoning,
  advisor: Option<String>,
  effort: String,
  thinking: bool,
  system: PathBuf,
  folder: PathBuf,
  cwd: String,
  limits: crate::supervisor_limits::Limits,
  mcp: PathBuf,
  // The send's own variables, which the place holds for the run while the program keeps none of them.
  variables: [(&'static str, String); 5],
}

// Where a send on Claude Code stands before the road it goes out on is known.
struct Opening {
  session: Session,
  denied: String,
  kept: Option<String>,
  plugin: Option<PathBuf>,
}

impl Composing<'_> {
  async fn own_harness(self) -> Result<ComposedSend, Refusal> {
    let Composing {
      ground,
      machine,
      send,
      own,
      effort,
      thinking,
      system,
      cwd,
      limits,
      mcp,
      variables,
      reasoning,
      ..
    } = self;
    // Such a program takes its tools whole or not at all, so it cannot hold a limited supervisor to the
    // built-in tools its limit keeps (docs/supervisors.md, 「What each capability stands for」).
    if limits.kept().is_some() {
      return Err(fault(format!(
        "{} holds a tool limit, so its sends go out on Claude Code alone and never on a harness of its own.",
        send.agent
      )));
    }

    let mut env = ground.env().clone();

    env.extend(own);
    env.extend(variables.iter().map(|(name, value)| ((*name).to_owned(), value.clone())));

    let compact_at = super::dsh::compact_share(ground, send.agent, send.provider).await;
    let laid = super::dsh::Composed {
      line: LINE,
      provider: send.provider,
      system: Some(&system),
      rules: None,
      // A program told its tools is allowed every one it is shown.
      shown: Some(&CHAT_LINE.tools.shown),
      allowed: Some(&CHAT_LINE.tools.shown),
      cwd: &cwd,
      model: send.model,
      effort: &effort,
      chosen: reasoning.level.is_some(),
      thinking,
      mcp: Some(&mcp),
      compact_at,
    };
    let command =
      super::chat::inbox_command(ground, machine, send.provider, send.place, send.agent, &laid, &env)?;

    Ok(ComposedSend {
      system_path: system,
      command,
      session: uuid::Uuid::new_v4().to_string(),
      prompt: send.prompt.to_owned(),
      model: send.model.to_owned(),
      effort: (!effort.is_empty()).then(|| effort.clone()),
      placement: None,
      window: None,
      account: None,
      began: send.began,
      run_env: Some(env),
      given: Some(serde_json::json!({ "prompt": send.prompt })),
    })
  }

  async fn on_claude_code(self) -> Result<ComposedSend, Refusal> {
    let Composing {
      ground,
      machine,
      send,
      folder,
      ..
    } = &self;
    let gateway =
      super::standing::gateway_model(ground, machine, send.provider, send.model, send.card).await?;
    // On Claude Code's own road the program goes out on the login the walk offers the supervisor now, as every
    // Claude run does, and never on one that cannot answer: where none answers, the send is not run.
    let login = match gateway {
      Some(_) => None,
      None => walked_login_for(ground, send.agent, send.place, false).await?,
    };
    // A program asked to resume a session it keeps no record of ends before it reads a word: such a session
    // is refused in the program's own words, which the send reads as a session gone and opens a new one
    // for. The record stands under the home the program keeps its records in: the model's, the login's
    // directory, or the machine's own.
    let home = match (&gateway, login.as_ref().and_then(|login| login.credential.own_home())) {
      (Some(gateway), _) => gateway.home.clone(),
      (None, Some(home)) => home.to_path_buf(),
      (None, None) => ClaudeCode::machine_config_dir(machine),
    };

    if let Some((id, _)) = send.resume
      && !ClaudeCode::records_under(&home, folder, id).iter().any(|record| record.exists())
    {
      return Err(fault(format!("{LOST_SESSION}: {id}")));
    }

    let session = match send.resume {
      Some((id, _)) => Session::Resume(id.to_owned()),
      None => Session::Open(send.opens.map_or_else(|| uuid::Uuid::new_v4().to_string(), str::to_owned)),
    };
    let plugin = crate::attachments::supervisor_plugin(ground, send.agent, send.place).await?;
    let opening = Opening {
      session,
      denied: self.limits.denied(&denied()),
      kept: self.limits.kept(),
      plugin,
    };

    match gateway {
      Some(gateway) => self.on_gateway(gateway, opening).await,
      None => self.on_login(login, home, opening).await,
    }
  }

  // The words the program is started with, on the model, effort and settings its road settles.
  fn words(
    &self,
    opening: &Opening,
    model: &str,
    effort: &str,
    settings: &std::path::Path,
  ) -> Result<Vec<String>, Refusal> {
    standing_words(
      &Words {
        line: super::chat::LINE,
        model,
        effort,
        advisor: self.advisor.as_deref(),
        system: &self.system,
        mcp: &self.mcp,
        plugin: opening.plugin.as_deref(),
        hands: Hands::AllBut {
          denied: &opening.denied,
          kept: opening.kept.as_deref(),
        },
        host_commands: true,
      },
      settings,
      &opening.session,
    )
  }

  async fn on_login(
    self,
    login: Option<Account>,
    home: PathBuf,
    opening: Opening,
  ) -> Result<ComposedSend, Refusal> {
    let room_skills = super::agent_plugin::room_skills_variable(&self.trees, opening.plugin.as_deref());
    let (ground, send) = (self.ground, self.send);
    let Composing {
      trees, road, cwd, ..
    } = &self;
    let cwd = cwd.clone();
    let place = Place::of(&trees.data, send.place);
    let settings =
      write_place_settings(&place.path, serde_json::Map::new(), &status_root(ground), holds())?;
    let mut env = command_env(
      ground.env(),
      login.as_ref(),
      &Runs::of_place(&trees.data, &place.path),
      self.thinking,
      road.as_ref().and_then(|road| road.thinking_budget),
    )?;

    let args = self.words(&opening, send.model, &self.effort, &settings)?;
    let Composing {
      own,
      effort,
      system,
      variables,
      ..
    } = self;

    env.extend(own.into_iter().map(|(name, value)| (name, Some(value))));
    env.extend(room_skills.map(|(name, value)| (name, Some(value))));
    env.extend(variables.map(|(name, value)| (name.to_owned(), Some(value))));

    let command = Command {
      args,
      cwd: cwd.clone(),
      env,
    };
    let env = line_environment(&command, send.run, login.as_ref());

    Ok(ComposedSend {
      system_path: system,
      command: ResidentCommand {
        args: command.args,
        cwd: PathBuf::from(&cwd),
        env,
        // The login's own file, its folder trusted by the agent host that starts the program, a node's among them
        // (docs/work-nodes.md, 「The logins on a node」).
        login_file: Some(config_file(&home)),
      },
      session: opening.session.id().to_owned(),
      prompt: send.prompt.to_owned(),
      model: send.model.to_owned(),
      effort: (!effort.is_empty()).then_some(effort),
      placement: None,
      window: None,
      account: login.map(|login| login.id),
      began: send.began,
      run_env: None,
      given: None,
    })
  }

  async fn on_gateway(self, gateway: GatewayModel, opening: Opening) -> Result<ComposedSend, Refusal> {
    let room_skills = super::agent_plugin::room_skills_variable(&self.trees, opening.plugin.as_deref());
    let (ground, send) = (self.ground, self.send);
    let Composing {
      machine,
      road,
      reasoning,
      effort,
      cwd,
      ..
    } = &self;
    let (ceiling, sampling) = generation_run(send.generation);
    // A session it resumes stands where it stood; a fresh one is placed where the registration places it and
    // kept as standing there. A member road is placed nowhere: its home is the member's alone.
    let registration = gateway.registration.as_ref();
    let (placement, kept) = match (registration, send.resume) {
      (None, _) => (None, None),
      (Some(_), _) if send.card.is_some() => (send.card.map(|card| card.node.clone()), None),
      (Some(_), Some((_, Some(node)))) => (Some(node.to_owned()), Some(node.to_owned())),
      (Some(_), Some((_, None))) => (super::standing::place_registered(ground, send.model).await?, None),
      (Some(_), None) => {
        let node = super::standing::place_registered(ground, send.model).await?;

        (node.clone(), node)
      }
    };

    if let Some(node) = &placement
      && let Some(registration) = registration
      && !registration.holds_node(node)
    {
      return Err(fault(fill_marks(
        &REGISTERED.presence.node_missing,
        &[("name", &registration.name), ("node", node)],
      )));
    }
    let sampled = (!sampling.is_empty())
      .then(|| serde_json::to_string(&sampling))
      .transpose()
      .map_err(|why| fault(why.to_string()))?;
    let model = gateway;
    let member_thinking = reasoning.thinking.unwrap_or(model.thinking);
    let claude_effort = model.road.and_then(|road| {
      harness_providers::provider(road).and_then(|provider| provider.claude_effort(effort))
    });
    let on = OnGateway {
      agent: send.agent,
      place: send.place,
      model: send.model,
      effort,
      cwd,
      settings: serde_json::Map::new(),
      holds: holds(),
      sampling: sampled,
      role: None,
      card_terms: harness_machine::card_master::CardTerms {
        rank: crate::cards::supervisor_rank(&ground.db, send.agent).await,
        pool: None,
      },
      thinking: model.road.map(|_| member_thinking),
      thinking_budget: road.as_ref().and_then(|road| road.thinking_budget),
      claude_effort,
      backend_effort: model.road.map(|_| effort.as_str()),
      compact_at: None,
    };
    let (mut command, _) =
      gateway_command(ground, machine, &model, on, ceiling, placement, |name, effort, _, settings| {
        self.words(&opening, name, effort, settings)
      })
      .await?;

    let Composing {
      own,
      effort,
      system,
      variables,
      ..
    } = self;

    command.env.extend(own);
    command.env.extend(room_skills);
    command.env.extend(variables.map(|(name, value)| (name.to_owned(), value)));

    Ok(ComposedSend {
      system_path: system,
      command,
      session: opening.session.id().to_owned(),
      prompt: send.prompt.to_owned(),
      model: send.model.to_owned(),
      effort: (!effort.is_empty()).then_some(effort),
      placement: kept,
      window: Some(Window {
        context_tokens: model.context_tokens,
        home: model.home,
      }),
      account: None,
      began: send.began,
      run_env: None,
      given: None,
    })
  }
}
