//! The brain (docs/api.md, 「Calls agency makes」) through the client it publishes: the brain an agent is
//! given as it is registered, and what its reset and removal take of what it remembers. Everything an agent
//! remembers is its own brain, found by the agent's key, so agency lets that brain go whole; a preview only
//! finds it. A chat launch reads the persona that brain renders of the layers it names, and a notice of an item's
//! job reads the memories the brain holds about the item.

use std::sync::Arc;

use bmo_brain_client::{
  Brain as BrainMember, BrainClient, BrainKind, BrainsQuery, ClientFailure, ConsolidationQuery,
  Declaration, DeclaredMemory, HolderReach, Learning, MemoriesQuery, NewBrain, NewMemory, PersonaQuery,
  PromptLine, RecallHealth, SubjectsQuery, Tending,
};
use harness_machine::app_guidance::Piece;
use serde::Deserialize;
use serde_json::Value;

use super::{Asking, Keyed, PeerAddress, PeerFault, Refusal, Variables, keyed_call};

// The lessons the deployment's first chat agent starts with (docs/supervisors.md, 「A fresh brain's starting lessons」).
const FIRST_LESSONS: &str = include_str!("../../../deploy/first-lessons.json");

#[derive(Deserialize)]
struct Lessons {
  lessons: Vec<Lesson>,
}

#[derive(Deserialize)]
struct Lesson {
  text: String,
  situations: Vec<String>,
}

fn first_lessons() -> Result<Vec<Learning>, serde_json::Error> {
  serde_json::from_str::<Lessons>(FIRST_LESSONS)?
    .lessons
    .into_iter()
    .map(|lesson| {
      let situations: Vec<Value> = lesson
        .situations
        .iter()
        .map(|text| serde_json::json!({ "text": text, "new": true }))
        .collect();

      serde_json::from_value(serde_json::json!({
        "type": "rule",
        "text": lesson.text,
        "situations": situations,
        "source": "own",
        "labels": { "source": "seed" },
        "actorName": "install",
      }))
    })
    .collect()
}

/// Where the deployment names the brain.
pub const ADDRESS: Variables = Variables {
  url: "AGENCY_BRAIN_URL",
  token: "AGENCY_BRAIN_TOKEN",
};

const PEER: &str = "brain";

/// What a reset of an agent took of the brain, or would take: the brains let go, counted, and what it could
/// not do.
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct BrainReset {
  #[serde(default)]
  pub took: Value,
  #[serde(default)]
  pub could_not: Vec<String>,
}

/// What became of the ask to make an agent's brain.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Made {
  /// The brain made one.
  Made,
  /// The brain already kept one under the agent's key, so nothing was made.
  Kept,
  /// No brain is deployed, so none was asked for.
  Undeployed,
}

/// What the agent's brain rendered of its persona.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Rendered {
  /// The rendering, empty where no layer named stands in the brain.
  Text(String),
  /// The agent has no brain.
  NoBrain,
  /// No brain is deployed, so none was asked.
  Undeployed,
}

/// The label a sleep's summary carries, its value the day the sleep was for (docs/sleep.md, 「The run」).
pub const SLEEP_LABEL: &str = "sleep";

/// The type of the subject a memory about an item is linked to, its key the item's number.
pub const ITEM_SUBJECT: &str = "item";

// The types of a memory that is owed, as the brain's `docs/design.md`, 「Recall」, lists them.
const OWED_TYPES: &str = "followup,promise,check,state";

/// The type a sleep's summary is written as.
pub const SLEEP_TYPE: &str = "reflection";

/// Who a sleep's summary is written as.
pub const SLEEP_ACTOR: &str = "sleep";

/// What an agent's brain holds to sleep on: its unconsolidated episodes, and the rows written since its last
/// sleep (all of them where it never slept).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Pending {
  pub unconsolidated: i64,
  pub written_since: i64,
}

impl Pending {
  /// Whether there is anything to sleep on.
  pub fn any(&self) -> bool {
    self.unconsolidated > 0 || self.written_since > 0
  }
}

/// What agency asks the brain.
pub trait Brain: Send + Sync {
  /// The agent's own brain made under its key, named as given, where the brain keeps none yet: filed under
  /// the id of the login account owning it, and refused where none is named.
  fn make<'a>(&'a self, agent: &'a str, name: &'a str, owner: Option<i64>) -> Asking<'a, Made>;
  /// As `make`, the brain made left out of every list that names no agent's key; nothing where no brain is
  /// deployed.
  fn make_unlisted<'a>(&'a self, _agent: &'a str, _name: &'a str, _owner: Option<i64>) -> Asking<'a, Made> {
    Box::pin(async { Ok(Made::Undeployed) })
  }
  /// The shipped starting lessons written into the agent's brain, only where it holds no memory at all.
  fn first_lessons<'a>(&'a self, _agent: &'a str) -> Asking<'a, ()> {
    Box::pin(async { Ok(()) })
  }
  /// The agent's brain let go whole, once nothing writes there.
  fn forget<'a>(&'a self, agent: &'a str) -> Asking<'a, ()>;
  /// The agent's brain taken whole or, for a preview, found and counted with nothing taken.
  fn reset<'a>(&'a self, agent: &'a str, preview: bool) -> Asking<'a, BrainReset>;
  /// The discipline a supervisor's system prompt carries: how it reads and writes its brain every send.
  fn discipline(&self) -> Asking<'_, String>;
  /// The pieces apps declare for one line's prompt; none where no brain is deployed.
  fn prompts(&self, _line: PromptLine) -> Asking<'_, Option<Vec<Piece>>> {
    Box::pin(async { Ok(None) })
  }
  /// The persona the agent's brain renders of the layers named, comma-separated.
  fn persona<'a>(&'a self, agent: &'a str, layers: &'a str) -> Asking<'a, Rendered>;
  /// How the brain's recalls of the last quarter hour went; none where no brain is deployed or it does not say.
  fn recall_health(&self) -> Asking<'_, Option<RecallHealth>> {
    Box::pin(async { Ok(None) })
  }
  /// What the agent's brain holds to sleep on; none where the agent has no brain.
  fn pending<'a>(&'a self, _agent: &'a str) -> Asking<'a, Option<Pending>> {
    Box::pin(async { Ok(None) })
  }
  /// A sleep's summary written into the agent's brain: one reflection labelled with the day it slept for.
  fn slept<'a>(&'a self, _agent: &'a str, _date: &'a str, _summary: &'a str) -> Asking<'a, ()> {
    Box::pin(async { Ok(()) })
  }
  /// A tending of the agent's brain started, or gone on with where one was cut off, and how it stands; none where
  /// the agent has no brain or the brain is not set up to tend.
  fn tend<'a>(&'a self, _agent: &'a str) -> Asking<'a, Option<Tending>> {
    Box::pin(async { Ok(None) })
  }
  /// How the latest tending of the agent's brain stands, starting none.
  fn tending<'a>(&'a self, _agent: &'a str) -> Asking<'a, Option<Tending>> {
    Box::pin(async { Ok(None) })
  }
  /// The ids of the active memories of an owed type the agent's brain holds about an item; none where the
  /// agent has no brain or the brain knows no such item.
  fn item_memories<'a>(&'a self, _agent: &'a str, _item: i64) -> Asking<'a, Vec<i64>> {
    Box::pin(async { Ok(Vec::new()) })
  }
  /// A holder's lessons stood in the brains of the agents one account owns (the brain's `docs/design.md`,
  /// 「What a holder leaves」); nothing where the account owns no agent's brain yet.
  fn hold<'a>(
    &'a self,
    _holder: &'a str,
    _account: &'a str,
    _lessons: &'a [DeclaredMemory],
  ) -> Asking<'a, ()> {
    Box::pin(async { Ok(()) })
  }
  /// A holder's lessons taken out of every brain they stand in.
  fn let_go_holder<'a>(&'a self, _holder: &'a str) -> Asking<'a, ()> {
    Box::pin(async { Ok(()) })
  }
}

/// No brain deployed: no agent has a brain, so nothing is counted or taken.
pub struct NoBrain;

impl Brain for NoBrain {
  fn make<'a>(&'a self, _agent: &'a str, _name: &'a str, _owner: Option<i64>) -> Asking<'a, Made> {
    Box::pin(async { Ok(Made::Undeployed) })
  }

  fn forget<'a>(&'a self, _agent: &'a str) -> Asking<'a, ()> {
    Box::pin(async { Ok(()) })
  }

  fn reset<'a>(&'a self, _agent: &'a str, _preview: bool) -> Asking<'a, BrainReset> {
    Box::pin(async { Ok(BrainReset::default()) })
  }

  fn discipline(&self) -> Asking<'_, String> {
    Box::pin(async { Ok(String::new()) })
  }

  fn persona<'a>(&'a self, _agent: &'a str, _layers: &'a str) -> Asking<'a, Rendered> {
    Box::pin(async { Ok(Rendered::Undeployed) })
  }
}

/// The brain asked through its published client.
pub struct PublishedBrain {
  client: Keyed<BrainClient>,
}

impl Refusal for ClientFailure {
  fn refused(&self) -> bool {
    matches!(
      self,
      Self::Answered {
        status: 401 | 403,
        ..
      }
    )
  }
}

impl PublishedBrain {
  pub fn new(address: PeerAddress) -> Result<Self, String> {
    let client = Keyed::new(PEER, address.token.as_deref(), address.old_token.as_deref(), |token| {
      BrainClient::new(address.url.as_str(), token)
    })?;

    Ok(Self { client })
  }

  /// The agent's brain made where none is kept under its key, filed under its owner's account: refused where
  /// it names none.
  async fn made(
    &self,
    agent: &str,
    name: &str,
    owner: Option<i64>,
    listed: Option<bool>,
  ) -> Result<Made, PeerFault> {
    if self.find(agent).await?.is_some() {
      return Ok(Made::Kept);
    }

    let Some(account) = owner.map(|owner| owner.to_string()) else {
      return Err(PeerFault::Refused {
        peer: PEER,
        code: "no-account".into(),
        message: format!("{agent} is owned by no account to file its brain under"),
      });
    };
    let asked = NewBrain {
      account_key: account,
      agent_key: agent.to_owned(),
      kind: Some(BrainKind::Agent),
      name: Some(name.to_owned()).filter(|name| !name.is_empty()),
      listed,
    };

    keyed_call!(self.client, client => client.brain_add(&asked)).await.map_err(fault)?;

    Ok(Made::Made)
  }

  /// The one agent brain registered for the agent's key, where one is; an org brain never answers for it.
  async fn find(&self, agent: &str) -> Result<Option<BrainMember>, PeerFault> {
    let query = BrainsQuery {
      kind: Some(BrainKind::Agent),
      agent_key: Some(agent.to_owned()),
      limit: Some(1),
      ..BrainsQuery::default()
    };
    let page = keyed_call!(self.client, client => client.brains(&query)).await.map_err(fault)?;

    Ok(page.items.into_iter().next())
  }

  async fn taught(&self, agent: &str) -> Result<(), PeerFault> {
    let Some(brain) = self.find(agent).await? else {
      return Ok(());
    };
    let any = MemoriesQuery {
      limit: Some(1),
      record: Some(false),
      ..MemoriesQuery::default()
    };
    let held = keyed_call!(self.client, client => client.memories(brain.id, &any))
      .await
      .map_err(fault)?;

    if !held.items.is_empty() {
      return Ok(());
    }

    let lessons = first_lessons().map_err(|why| PeerFault::Malformed {
      peer: PEER,
      detail: format!("the shipped lessons: {why}"),
    })?;

    for lesson in lessons {
      keyed_call!(self.client, client => client.learn(brain.id, &lesson))
        .await
        .map_err(fault)?;
    }

    Ok(())
  }

  /// The agent's brain found and, where asked, let go: how many brains went, none where it has none.
  async fn let_go(&self, agent: &str, preview: bool) -> Result<BrainReset, PeerFault> {
    let Some(brain) = self.find(agent).await? else {
      return Ok(BrainReset::default());
    };

    if !preview {
      match keyed_call!(self.client, client => client.brain_let_go(brain.id)).await.map_err(fault) {
        Ok(_) | Err(PeerFault::Failed { status: 404, .. }) => {}
        Err(why) => return Err(why),
      }
    }

    Ok(BrainReset {
      took: serde_json::json!({ "brains": 1 }),
      could_not: vec![],
    })
  }

  /// The persona the agent's brain renders of the layers named, where the agent has a brain; a layer that
  /// does not stand in it is read as an empty rendering.
  async fn rendered(&self, agent: &str, layers: &str) -> Result<Rendered, PeerFault> {
    let Some(brain) = self.find(agent).await? else {
      return Ok(Rendered::NoBrain);
    };
    let query = PersonaQuery {
      layers: Some(layers.to_owned()),
    };

    match keyed_call!(self.client, client => client.persona(brain.id, &query))
      .await
      .map_err(fault)
    {
      Ok(text) => Ok(Rendered::Text(text)),
      Err(PeerFault::Failed { status: 404, .. }) => Ok(Rendered::Text(String::new())),
      Err(why) => Err(why),
    }
  }
}

impl PublishedBrain {
  /// The unconsolidated episodes and the rows written since the newest sleep summary the agent's brain holds.
  async fn pending_in(&self, agent: &str) -> Result<Option<Pending>, PeerFault> {
    let Some(brain) = self.find(agent).await? else {
      return Ok(None);
    };
    let latest = MemoriesQuery {
      kind: Some(SLEEP_TYPE.to_owned()),
      status: Some("active".to_owned()),
      label: Some(SLEEP_LABEL.to_owned()),
      limit: Some(1),
      record: Some(false),
      ..MemoriesQuery::default()
    };
    let last = keyed_call!(self.client, client => client.memories(brain.id, &latest))
      .await
      .map_err(fault)?;
    let since = last.items.first().map_or(0, |summary| summary.created_at);
    let since = ConsolidationQuery { since: Some(since) };
    let state = keyed_call!(self.client, client => client.consolidation_since(brain.id, &since))
      .await
      .map_err(fault)?;

    Ok(Some(Pending {
      unconsolidated: state.unconsolidated_count,
      written_since: state.written_since.unwrap_or(0),
    }))
  }

  /// The agent's brain tended or its tending read; a brain with no model to tend with is none.
  async fn tending_of(&self, agent: &str, start: bool) -> Result<Option<Tending>, PeerFault> {
    let Some(brain) = self.find(agent).await? else {
      return Ok(None);
    };
    let answered = if start {
      keyed_call!(self.client, client => client.tend(brain.id)).await
    } else {
      keyed_call!(self.client, client => client.tending(brain.id)).await
    };

    match answered.map_err(fault) {
      Ok(tending) => Ok(Some(tending)),
      Err(PeerFault::Failed { status: 409, .. }) => Ok(None),
      Err(why) => Err(why),
    }
  }

  /// The active owed memories linked to the item's subject in the agent's brain, where it has both.
  async fn memories_of_item(&self, agent: &str, item: i64) -> Result<Vec<i64>, PeerFault> {
    let Some(brain) = self.find(agent).await? else {
      return Ok(Vec::new());
    };
    let named = SubjectsQuery {
      kind: Some(ITEM_SUBJECT.to_owned()),
      key: Some(item.to_string()),
      limit: Some(1),
      ..SubjectsQuery::default()
    };
    let subjects = keyed_call!(self.client, client => client.subjects(brain.id, &named))
      .await
      .map_err(fault)?;
    let Some(subject) = subjects.items.first() else {
      return Ok(Vec::new());
    };
    let linked = MemoriesQuery {
      kind: Some(OWED_TYPES.to_owned()),
      status: Some("active".to_owned()),
      subject_id: Some(subject.id),
      limit: Some(500),
      ..MemoriesQuery::default()
    };
    let page = keyed_call!(self.client, client => client.memories(brain.id, &linked))
      .await
      .map_err(fault)?;

    Ok(page.items.into_iter().map(|memory| memory.id).collect())
  }

  /// The sleep's summary written as a first version, where the agent has a brain.
  async fn summary_in(&self, agent: &str, date: &str, summary: &str) -> Result<(), PeerFault> {
    let Some(brain) = self.find(agent).await? else {
      return Ok(());
    };
    let written = NewMemory {
      kind: SLEEP_TYPE.to_owned(),
      text: summary.to_owned(),
      importance: Some(3),
      actor_name: SLEEP_ACTOR.to_owned(),
      labels: [(SLEEP_LABEL.to_owned(), date.to_owned())].into_iter().collect(),
      ..NewMemory::default()
    };

    keyed_call!(self.client, client => client.memory_add(brain.id, &written))
      .await
      .map_err(fault)?;

    Ok(())
  }
}

fn fault(why: ClientFailure) -> PeerFault {
  match why {
    ClientFailure::Answered {
      status,
      answer: Some(error),
    } => PeerFault::Failed {
      peer: PEER,
      status,
      code: error.code,
      error: error.error,
    },
    ClientFailure::Answered {
      status,
      answer: None,
    } => PeerFault::Failed {
      peer: PEER,
      status,
      code: String::new(),
      error: String::new(),
    },
    ClientFailure::Unreachable(detail) => PeerFault::Unreachable { peer: PEER, detail },
    ClientFailure::Unreadable(detail) => PeerFault::Malformed { peer: PEER, detail },
  }
}

impl Brain for PublishedBrain {
  fn recall_health(&self) -> Asking<'_, Option<RecallHealth>> {
    Box::pin(async move {
      let health = keyed_call!(self.client, client => client.health()).await.map_err(fault)?;

      Ok(health.recall)
    })
  }

  fn hold<'a>(
    &'a self,
    holder: &'a str,
    account: &'a str,
    lessons: &'a [DeclaredMemory],
  ) -> Asking<'a, ()> {
    Box::pin(async move {
      let asked = Declaration {
        held_by: holder.to_owned(),
        memories: lessons.to_vec(),
        prompts: Vec::new(),
        within: Some(HolderReach {
          kind: None,
          account_key: account.to_owned(),
          agent_key: None,
        }),
      };

      match keyed_call!(self.client, client => client.declare(&asked)).await.map_err(fault) {
        // The account owns no agent's brain yet: its copies are kept again as its PC is heard.
        Err(PeerFault::Failed { status: 409, .. }) => Ok(()),
        done => done.map(|_| ()),
      }
    })
  }

  fn let_go_holder<'a>(&'a self, holder: &'a str) -> Asking<'a, ()> {
    Box::pin(async move {
      keyed_call!(self.client, client => client.holder_withdraw(holder))
        .await
        .map(|_| ())
        .map_err(fault)
    })
  }

  fn make<'a>(&'a self, agent: &'a str, name: &'a str, owner: Option<i64>) -> Asking<'a, Made> {
    Box::pin(async move { self.made(agent, name, owner, None).await })
  }

  fn make_unlisted<'a>(&'a self, agent: &'a str, name: &'a str, owner: Option<i64>) -> Asking<'a, Made> {
    Box::pin(async move { self.made(agent, name, owner, Some(false)).await })
  }

  fn first_lessons<'a>(&'a self, agent: &'a str) -> Asking<'a, ()> {
    Box::pin(async move { self.taught(agent).await })
  }

  fn forget<'a>(&'a self, agent: &'a str) -> Asking<'a, ()> {
    Box::pin(async move { self.let_go(agent, false).await.map(|_| ()) })
  }

  fn reset<'a>(&'a self, agent: &'a str, preview: bool) -> Asking<'a, BrainReset> {
    Box::pin(async move { self.let_go(agent, preview).await })
  }

  fn prompts(&self, line: PromptLine) -> Asking<'_, Option<Vec<Piece>>> {
    Box::pin(async move {
      let answered = keyed_call!(self.client, client => client.prompts(line)).await.map_err(fault)?;

      serde_json::to_value(answered.items)
        .and_then(serde_json::from_value)
        .map(Some)
        .map_err(|why| PeerFault::Malformed {
          peer: PEER,
          detail: format!("the pieces: {why}"),
        })
    })
  }

  fn discipline(&self) -> Asking<'_, String> {
    Box::pin(async move { keyed_call!(self.client, client => client.discipline()).await.map_err(fault) })
  }

  fn persona<'a>(&'a self, agent: &'a str, layers: &'a str) -> Asking<'a, Rendered> {
    Box::pin(async move { self.rendered(agent, layers).await })
  }

  fn pending<'a>(&'a self, agent: &'a str) -> Asking<'a, Option<Pending>> {
    Box::pin(async move { self.pending_in(agent).await })
  }

  fn tend<'a>(&'a self, agent: &'a str) -> Asking<'a, Option<Tending>> {
    Box::pin(async move { self.tending_of(agent, true).await })
  }

  fn tending<'a>(&'a self, agent: &'a str) -> Asking<'a, Option<Tending>> {
    Box::pin(async move { self.tending_of(agent, false).await })
  }

  fn item_memories<'a>(&'a self, agent: &'a str, item: i64) -> Asking<'a, Vec<i64>> {
    Box::pin(async move { self.memories_of_item(agent, item).await })
  }

  fn slept<'a>(&'a self, agent: &'a str, date: &'a str, summary: &'a str) -> Asking<'a, ()> {
    Box::pin(async move { self.summary_in(agent, date, summary).await })
  }
}

/// The client the address chooses.
pub fn client(address: Option<PeerAddress>) -> Arc<dyn Brain> {
  let Some(address) = address else {
    return Arc::new(NoBrain);
  };

  match PublishedBrain::new(address) {
    Ok(brain) => Arc::new(brain),
    Err(why) => {
      eprintln!("agency: the brain's address did not read: {why}");

      Arc::new(NoBrain)
    }
  }
}
