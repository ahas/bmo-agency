//! What a job's turn tells whoever keeps the jobs, and what it is handed back (docs/api.md, 「Hooks」). Agency carries
//! the turn and knows nothing of what its moments mean to the job: each is asked at a hook point as it comes, and
//! where nobody registered, the turn goes on as one whose moments nobody follows.

use crate::door::stall::StallChange;
use crate::door::tool_clock::{FailingCommand, FinishedRun};
use crate::door::turn::RoundStanding;
use crate::hooks::HookPoint;
use crate::places::Ground;
use crate::road::{Road, continued};

/// One moment of a job's turn.
#[derive(Clone, Debug, PartialEq)]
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
  /// The turn ended, however it did.
  Ended,
}

/// A check of the turn marked as going round in a loop: what the turn is told, and what its log keeps.
#[derive(Clone, Debug, PartialEq, Eq)]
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

  fn default_answer(_ask: Self::Ask) -> Self::Answer {
    None
  }
}

/// A login a job's turn left for the next one of its road, why, and the prompt it was carrying.
#[derive(Clone, Debug, PartialEq, Eq)]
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

  fn default_answer(left: RoadLeft) -> String {
    continued(&left.from, &left.why, &left.prompt)
  }
}

/// One moment of a job's turn told; the mark it was answered with. A turn of no job tells nobody.
pub async fn tell(ground: &Ground, job: Option<i64>, moment: Moment) -> Option<Marked> {
  ground.hooks.ask::<JobMoment>((job?, moment)).await
}
