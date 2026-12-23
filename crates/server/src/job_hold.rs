//! What a job may wait for, each kind by the name every reader of it answers, and a hold of one as it is told.

/// Its round rests on background work its own program left running: a test run, a subagent, a workflow, a wait.
pub const BACKGROUND_WORK: &str = "background-work";
/// Its send holds nothing open but shell commands, and the oldest of them has stood past the span this reading
/// waits out before it calls a command a wait (`policy/resting.toml`).
pub const COMMAND: &str = "command";
/// Its own question still waits for an answer, or the owner's word holds its review.
pub const ANSWER: &str = "answer";
/// The line has not let its send in at a seat yet.
pub const SEAT: &str = "seat";
/// No road of its walk answers, or the one it runs on answered that it cannot serve it now.
pub const ROAD: &str = "road";
/// The card its run was asked for has not been granted.
pub const CARD: &str = "card";
/// No supply is left for the run its person's login signs.
pub const SUPPLY: &str = "supply";
/// A checkout of a repository the item lends has none to give yet.
pub const CHECKOUT: &str = "checkout";
/// Its report stands before its orderer for a check, or the review owes it a send of its own: the close's, or the
/// stage on the live system's.
pub const REVIEW: &str = "review";
/// The machine has no room for what it asks: memory, load or disk.
pub const ROOM: &str = "room";
/// Every kind the answer gives out, each named by the reader that opens the wait it stands for.
pub const KINDS: [&str; 10] = [
  BACKGROUND_WORK,
  COMMAND,
  ANSWER,
  SEAT,
  ROAD,
  CARD,
  SUPPLY,
  CHECKOUT,
  ROOM,
  REVIEW,
];

/// A hold one of the waiters puts on a job's row: which wait it is, the one thing that kind names where it names
/// one, and the sentence the job's log and its orderer's notice carry.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize)]
#[serde(into = "Written")]
pub struct Hold {
  pub kind: &'static str,
  pub of: Option<String>,
  pub why: String,
}

impl Hold {
  /// A hold whose kind names nothing beside itself.
  pub fn bare(kind: &'static str, why: impl Into<String>) -> Self {
    Self {
      kind,
      of: None,
      why: why.into(),
    }
  }

  /// A hold naming the one thing its kind names.
  pub fn naming(kind: &'static str, of: impl Into<String>, why: impl Into<String>) -> Self {
    Self {
      kind,
      of: Some(of.into()),
      why: why.into(),
    }
  }
}

// A hold as it is written across the boundary: its kind as a word, read back as one of the kinds.
#[derive(serde::Serialize, serde::Deserialize)]
struct Written {
  kind: String,
  of: Option<String>,
  why: String,
}

impl From<Hold> for Written {
  fn from(hold: Hold) -> Self {
    Self {
      kind: hold.kind.to_owned(),
      of: hold.of,
      why: hold.why,
    }
  }
}

impl From<Written> for Hold {
  // A kind of ours is read as itself; one this side does not know, written by a newer agency, as a word kept once for
  // the process, so an older reader still reads the rest of what it is told.
  fn from(written: Written) -> Self {
    let kind = KINDS
      .into_iter()
      .find(|kind| *kind == written.kind)
      .unwrap_or_else(|| unknown_kind(written.kind));

    Self {
      kind,
      of: written.of,
      why: written.why,
    }
  }
}

fn unknown_kind(kind: String) -> &'static str {
  static KEPT: std::sync::Mutex<Vec<&'static str>> = std::sync::Mutex::new(Vec::new());

  let mut kept = KEPT.lock().unwrap_or_else(|poisoned| poisoned.into_inner());

  match kept.iter().find(|one| **one == kind) {
    Some(one) => one,
    None => {
      let one: &'static str = Box::leak(kind.into_boxed_str());

      kept.push(one);
      one
    }
  }
}

impl<'de> serde::Deserialize<'de> for Hold {
  fn deserialize<D: serde::Deserializer<'de>>(read: D) -> Result<Self, D::Error> {
    Written::deserialize(read).map(Self::from)
  }
}
