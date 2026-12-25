//! What a supervisor's settings close of its sessions (docs/supervisors.md, 「Its settings」): its brain
//! switch, which takes away every capability through which a session reaches a brain, its reference switch,
//! which takes away those through which it reaches the gate's reading of the brain, and its tool limit,
//! which keeps only the capabilities it names, leaves out the servers and the program's own tools the chat line
//! holds under a capability it does not name, and starts the program with no built-in tool but those it keeps. A
//! supervisor whose settings hold neither is handed everything, as every supervisor is by default. Where its
//! program stands on a node, the servers that run with this machine's addresses and secrets are handed as the tool
//! host's entries that carry their work instead (docs/person-nodes.md, 「A supervisor's tools on a node」). Where
//! the tool host carries entries one of those servers does not, its namespace and capability stand in the record and
//! the configuration beside the server, reached with `bmo use` and shown by no name of their own. A supervisor of
//! one room is always held to a limit (`Limits::of_a_room`).

use policy::person_nodes::PERSON_NODES;
use policy::providers::Sends;
use policy::roles::ROLES;
use policy::run_lines::{Hosted, RUN_LINES};
use policy::supervisors::SUPERVISORS;
use std::sync::Arc;

use crate::Refusal;
use crate::control::supervisor_settings::Settings;
use crate::lines::fault;
use crate::lines::plugged::{self, Lines};
use crate::places::Ground;

/// The line a supervisor's sends go out on, whose `held` names what a limit closes outside the tool host.
const CHAT_LINE: &str = "chat";

/// A supervisor's brain switch, reference switch and tool limit, as its settings hold them, and whether its program
/// stands on a node.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Limits {
  brain_on: bool,
  reference_on: bool,
  tools_allowed: Option<Vec<String>>,
  on_node: bool,
  lines: Arc<Lines>,
}

impl Limits {
  /// What a session is handed where no supervisor's settings close anything.
  pub fn open() -> Self {
    Self {
      brain_on: true,
      reference_on: true,
      tools_allowed: None,
      on_node: false,
      lines: Arc::default(),
    }
  }

  pub fn new(brain_on: bool, reference_on: bool, tools_allowed: Option<Vec<String>>) -> Self {
    Self {
      brain_on,
      reference_on,
      tools_allowed,
      on_node: false,
      lines: Arc::default(),
    }
  }

  /// The same limits over the lines as what plugs in leaves them.
  pub fn over(mut self, lines: Arc<Lines>) -> Self {
    self.lines = lines;
    self
  }

  pub fn lines(&self) -> &Lines {
    &self.lines
  }

  /// The same limits for a supervisor whose program stands on a node, or does not.
  pub fn standing_on_node(mut self, on_node: bool) -> Self {
    self.on_node = on_node;
    self
  }

  /// The same limits held to what a supervisor of one room may have (docs/supervisors.md, 「A supervisor of one
  /// room」): its tool limit, or where it has none everything offered but what operates the platform, less the
  /// capabilities no such supervisor holds. It is handed the tool host's entries in the place of the servers as a
  /// program on a node is, since those servers reach past what its record names.
  pub fn of_a_room(mut self) -> Self {
    self.tools_allowed = Some(held_in_a_room(&self.lines, self.tools_allowed.take()));
    self.on_node = true;
    self
  }

  /// The supervisor's limits, read afresh from its settings, and whether its program stands on a node: the one its
  /// account's runs stand on (docs/person-nodes.md, 「Which node is a person's」).
  pub async fn of(ground: &Ground, supervisor: &str) -> Result<Self, Refusal> {
    let db = &ground.db;
    let settings = Settings::of(db, supervisor)
      .await
      .map_err(|refused| fault(format!("{supervisor}'s settings could not be read: {}", refused.error)))?;
    let on_node = crate::person_nodes::supervisor_node(db, supervisor).await?.is_some();

    let bound = crate::supervisors::named(db, supervisor)
      .await?
      .is_some_and(|row| row.bound_room.is_some());
    let limits = Self::new(settings.brain_on, settings.reference_on, settings.tools_allowed)
      .standing_on_node(on_node)
      .over(plugged::current(ground).await);

    Ok(if bound { limits.of_a_room() } else { limits })
  }

  /// Whether the supervisor's program stands on a node.
  pub fn on_node(&self) -> bool {
    self.on_node
  }

  pub fn brain_on(&self) -> bool {
    self.brain_on
  }

  /// The capabilities a record keeps of those it would hold: none the brain is reached through where the
  /// brain is off, none the gate's reading of it is reached through where the reference is off, and only
  /// those the limit names where it names any. It never widens them.
  pub fn narrowed(&self, capabilities: Vec<String>) -> Vec<String> {
    capabilities
      .into_iter()
      .filter(|capability| self.brain_on || !ROLES.brain.contains(capability))
      .filter(|capability| self.reference_on || !ROLES.reference.contains(capability))
      .filter(|capability| self.allows(capability))
      .collect()
  }

  /// Whether the chat line's configuration keeps the server of that name: every server no `held` entry
  /// names, and each one whose capability the limit allows, unless the program stands on a node, where no server of
  /// this machine's files stands and the tool host's entries stand in for the others it carries.
  pub fn keeps_server(&self, server: &str) -> bool {
    if self.on_node && self.lines.servers().iter().any(|one| one.name == server) {
      return false;
    }

    self
      .lines
      .held(CHAT_LINE)
      .iter()
      .filter(|held| held.servers.iter().any(|name| name == server))
      .all(|held| self.allows(&held.capability) && !(self.on_node && held.hosted.is_some()))
  }

  /// What stands in on the tool host for the servers of `line` the configuration leaves out because the program
  /// stands on a node: each capability's hosted entries, where the limit allows the capability; none where the
  /// program stands on no node.
  pub fn hosted(&self, line: &str) -> Vec<Hosted> {
    match self.on_node {
      true => self.carrying(line),
      false => vec![],
    }
  }

  /// What the tool host carries of `line` for a program standing where this one does: on a node, the entries
  /// standing in for the servers its configuration leaves out; at home, the entries carrying work its servers do
  /// not (`Hosted::at_home`), which the configuration and the record name beside those servers.
  pub fn carried(&self, line: &str) -> Vec<Hosted> {
    let mut carried = self.carrying(line);

    carried.retain(|hosted| self.on_node || hosted.at_home);
    carried
  }

  /// The hosted entries of each capability of `line` the limit allows, wherever the program stands.
  fn carrying(&self, line: &str) -> Vec<Hosted> {
    self
      .lines
      .held(line)
      .into_iter()
      .filter(|held| self.allows(&held.capability))
      .filter_map(|held| held.hosted)
      .collect()
  }

  /// The tool host's namespaces a configuration and a record of `line` name: the line's, then those the entries it
  /// carries add, each once.
  pub fn namespaces(&self, line: &str) -> Vec<String> {
    let carried = self.carried(line);

    once_each(
      self
        .lines
        .namespaces(line)
        .iter()
        .chain(carried.iter().flat_map(|hosted| &hosted.namespaces)),
    )
  }

  /// The entries a record of `line` shows by name: the line's, then those the entries standing in for its servers
  /// on a node show, each once. What the tool host carries beside servers that stand in the configuration is
  /// shown by no name of its own, those servers showing their own tools.
  pub fn shown(&self, line: &str) -> Vec<String> {
    let hosted = self.hosted(line);

    once_each(self.lines.shown(line).iter().chain(hosted.iter().flat_map(|hosted| &hosted.shown)))
  }

  /// The chat line's denied list, `denied` as the line declares it, with every program tool whose
  /// capability the limit leaves out after it.
  pub fn denied(&self, denied: &str) -> String {
    let closed: Vec<&str> = RUN_LINES
      .held(CHAT_LINE)
      .iter()
      .filter(|held| !self.allows(&held.capability))
      .flat_map(|held| held.tools.iter().map(String::as_str))
      .filter(|tool| !denied.split(',').any(|named| named.trim() == *tool))
      .collect();

    std::iter::once(denied)
      .filter(|denied| !denied.is_empty())
      .chain(closed)
      .collect::<Vec<_>>()
      .join(",")
  }

  /// The built-in tools the chat line's program is started with and no other, where a limit is held: those no
  /// capability gives that a limited program keeps, then those under each capability the limit allows. None
  /// where no limit is held, so the program keeps every tool of its own but the denied list.
  pub fn kept(&self) -> Option<String> {
    self.tools_allowed.as_ref()?;

    let held = RUN_LINES
      .held(CHAT_LINE)
      .iter()
      .filter(|held| self.allows(&held.capability))
      .flat_map(|held| held.tools.iter());
    let mut kept: Vec<&str> = vec![];

    for tool in RUN_LINES.limited_keeps(CHAT_LINE).iter().chain(held) {
      if !kept.contains(&tool.as_str()) {
        kept.push(tool);
      }
    }

    Some(kept.join(","))
  }

  fn allows(&self, capability: &str) -> bool {
    self
      .tools_allowed
      .as_ref()
      .is_none_or(|allowed| allowed.iter().any(|named| named == capability))
  }
}

/// Every capability a supervisor's tool limit may name: what the chat line gives, every bundle the policy
/// declares, what the chat line holds outside the tool host, and the capabilities that operate the platform, which
/// an administrator's supervisor holds.
pub fn offered(lines: &Lines) -> Vec<String> {
  let held = lines.held(CHAT_LINE);
  let capabilities = lines.capabilities(CHAT_LINE);
  let administrator = lines.administrator_capabilities();

  once_each(
    capabilities
      .iter()
      .chain(ROLES.bundles.iter().map(|bundle| &bundle.name))
      .chain(held.iter().map(|held| &held.capability))
      .chain(&PERSON_NODES.administrator_capabilities)
      .chain(&administrator),
  )
}

/// The capabilities that operate the platform: the policy's, and those a placed tool gives an administrator.
pub fn operating(lines: &Lines) -> Vec<String> {
  let placed = lines.administrator_capabilities();

  once_each(PERSON_NODES.administrator_capabilities.iter().chain(&placed))
}

/// The capabilities a supervisor of one room holds under a tool limit of `named`, or under none.
pub fn held_in_a_room(lines: &Lines, named: Option<Vec<String>>) -> Vec<String> {
  let mut held = named.unwrap_or_else(|| {
    let mut all = offered(lines);
    let operating = operating(lines);

    all.retain(|capability| !operating.contains(capability));
    all
  });

  held.retain(|capability| !SUPERVISORS.bound.withheld_capabilities.contains(capability));
  held
}

/// Whether a supervisor's sends on `provider` can be held to a tool limit: a provider whose surface carries its own
/// sends stands a program that takes its tools whole or not at all.
pub fn keeps_a_limit(provider: &str) -> bool {
  !harness_providers::provider(provider)
    .and_then(|declared| declared.declared().resident.as_ref())
    .is_some_and(|resident| resident.sends == Sends::Inbox)
}

// Each name once, in the order first met.
fn once_each<'a>(names: impl Iterator<Item = &'a String>) -> Vec<String> {
  let mut held: Vec<String> = vec![];

  for name in names {
    if !held.contains(name) {
      held.push(name.clone());
    }
  }

  held
}
