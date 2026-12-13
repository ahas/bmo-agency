//! What a job's turn tells whoever keeps the jobs, and what it is handed back (docs/api.md, 「Hooks」). Agency carries
//! the turn and knows nothing of what its moments mean to the job: each is asked at a hook point as it comes, and
//! where nobody registered, the turn goes on as one whose moments nobody follows.

use serde::{Deserialize, Serialize};

use crate::door::stall::StallChange;
use crate::door::tool_clock::{FailingCommand, FinishedRun};
use crate::door::turn::RoundStanding;
use crate::hooks::HookPoint;
use crate::job_hold::Hold;
use crate::places::Ground;
use crate::road::{Road, continued};

/// One moment of a job's turn.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum Moment {
  /// The turn stands still, or moves again after it did.
  Stall(StallChange),
  /// A background command the turn rests on keeps reporting failures in its own log while it goes.
  RunFailing(FailingCommand),
  /// A shell command of the turn ended.
  RunFinished(FinishedRun),
  /// Agency's words on a background notice went into the program.
  Woken(RoundStanding),
  /// The program wrote nothing after those words and its session was ended.
  Killed(RoundStanding),
  /// A loop the words put into the turn did not break ended the job.
  Looped,
  /// The run waits, for what the hold names; `begins` where the wait begins here.
  Waits { hold: Hold, begins: bool },
  /// The run waits no longer.
  WaitsNoMore,
  /// The turn ended, however it did.
  Ended,
  /// The turn's program did not outlive a restart, and its job goes out again on the session that program worked
  /// in, its words opened with these.
  Resumes { worked: Resumed, words: String },
  /// A turn this process took up from the one before it came to its end, with the session its program worked in
  /// where its record says one.
  PickedUpEnded {
    worked: Option<Resumed>,
    end: Box<agent_session::TurnEnd>,
    /// The key of the command the turn went out under, which its end keeps to agency's own process.
    prefix: Option<String>,
  },
}

/// A check of the turn marked as going round in a loop: what the turn is told, and what its log keeps.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Marked {
  pub words: String,
  pub note: String,
}

/// The point a job's turn tells its moments at, by the job. Only a finished command is ever answered with a mark.
pub struct JobMoment;

impl HookPoint for JobMoment {
  type Ask = (i64, Moment);
  type Answer = Option<Marked>;
  const NAME: &'static str = "job-moment";
  const KEPT: bool = true;

  fn default_answer(_ask: Self::Ask) -> Self::Answer {
    None
  }
}

/// A login a job's turn left for the next one of its road, why, and the prompt it was carrying.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RoadLeft {
  pub job: i64,
  pub from: Road,
  pub to: Road,
  pub why: String,
  pub prompt: String,
}

/// The point that answers the prompt a job's turn goes out with on the next login of its road: by default the one it
/// carried, opened with the line saying it continues the work.
pub struct JobRoadLeft;

impl HookPoint for JobRoadLeft {
  type Ask = RoadLeft;
  type Answer = String;
  const NAME: &'static str = "job-road-left";
  const KEPT: bool = true;

  fn default_answer(left: RoadLeft) -> String {
    continued(&left.from, &left.why, &left.prompt)
  }
}

/// One moment of a job's turn told; the mark it was answered with. A turn of no job tells nobody.
pub async fn tell(ground: &Ground, job: Option<i64>, moment: Moment) -> Option<Marked> {
  ground.hooks.ask::<JobMoment>((job?, moment)).await
}

/// The session a job's last turn answered on, the road it stands on, the effort it answered at and the key of
/// the command it went out under, where its line read one.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Resumed {
  pub provider: String,
  /// The account the session was opened on, where its provider holds logins.
  #[serde(default)]
  pub account: Option<String>,
  pub model: String,
  pub session: String,
  #[serde(default)]
  pub effort: Option<String>,
  #[serde(default)]
  pub prefix: Option<String>,
}

impl Resumed {
  /// Whether a turn going out on `taken` at `effort` can continue it: the same provider and model, and the same
  /// effort where both name one. A moved prefix is told by the turn's own line, which puts the turn back.
  pub fn on(&self, taken: &Road, effort: Option<&str>) -> bool {
    let same_effort = match (self.effort.as_deref(), effort) {
      (Some(held), Some(asked)) => held == asked,
      _ => true,
    };

    self.provider == taken.provider && self.model == taken.model && same_effort
  }
}

/// The point a job's session is told at before it is handed over, so what the job leaves is kept first.
pub struct SessionHandedOver;

impl HookPoint for SessionHandedOver {
  type Ask = String;
  type Answer = ();
  const NAME: &'static str = "job-session-handed-over";
  const KEPT: bool = true;

  fn default_answer(_session: String) {}
}

/// The point told of an agent or a role added, changed, switched or removed, since what could not go may go now.
pub struct AgentsChanged;

impl HookPoint for AgentsChanged {
  type Ask = ();
  type Answer = ();
  const NAME: &'static str = "agents-changed";
  const KEPT: bool = true;

  fn default_answer(_: ()) {}
}

crate::wired!(JobMoment);
crate::wired!(JobRoadLeft);
crate::wired!(SessionHandedOver);
crate::wired!(AgentsChanged);
