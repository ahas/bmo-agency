//! The watch on memory recall (docs/agent-control.md, 「A recall that falls behind is told to the owner」): the
//! brain's account of its late, unranked and words-only recalls and the lines the step recall left where it was
//! cut, read on a clock and told to the owner as they change.

use std::collections::BTreeMap;
use std::path::Path;
use std::time::Duration;

use bmo_brain_client::{RecallHealth, RecallState};
use policy::fill_marks;
use policy::job_notices::JOB_NOTICES;
use sea_orm::DatabaseConnection;

use crate::outbox::{self, Keep, Notice, Receiver};
use crate::peers::PeerFault;
use crate::peers::brain::Brain;
use crate::queue::orderer::Orderer;
use crate::queue::settings;
use crate::verbs::step_recall::CUT_FILE;

/// The settings rows the state read last and the state last told to the owner stand in.
pub const SEEN: &str = "recall_state_seen";
pub const TOLD: &str = "recall_state_told";

const WELL: &str = "well";
const UNANSWERED: &str = "unanswered";
const CUT: &str = "cut";

// The lines left since the last pass, taken: the file is moved aside first, so a line written meanwhile waits for
// the next.
fn taken_cuts(data: &Path) -> usize {
  let file = data.join(CUT_FILE);
  let aside = file.with_extension("read");

  if std::fs::rename(&file, &aside).is_err() {
    return 0;
  }

  let lines = std::fs::read_to_string(&aside).map_or(0, |text| text.lines().count());
  let _ = std::fs::remove_file(&aside);

  lines
}

fn word(state: RecallState) -> &'static str {
  match state {
    RecallState::Well => WELL,
    RecallState::Late => "late",
    RecallState::Unranked => "unranked",
    RecallState::WordsOnly => "words-only",
  }
}

// What the brain says of its recalls: none where there is nothing to judge, a brain that says nothing of them or
// refuses agency the asking; an error where it did not answer.
async fn asked(brain: &dyn Brain) -> Result<Option<RecallHealth>, String> {
  let bound = Duration::from_secs(JOB_NOTICES.recall_answer_seconds);

  match tokio::time::timeout(bound, brain.recall_health()).await {
    Ok(Ok(health)) => Ok(health),
    Ok(Err(why @ (PeerFault::Unreachable { .. } | PeerFault::Malformed { .. }))) => Err(why.to_string()),
    Ok(Err(why @ PeerFault::Failed { status: 500.., .. })) => Err(why.to_string()),
    Ok(Err(why)) => {
      eprintln!("recall: the brain's health was not read: {why}");

      Ok(None)
    }
    Err(_) => Err("no answer in time".to_owned()),
  }
}

fn figures(health: Option<&RecallHealth>, cuts: usize) -> String {
  let said = health.map(|health| {
    fill_marks(
      &JOB_NOTICES.recall_figures,
      &[
        ("recalls", &health.recalls.to_string()),
        ("late", &health.late.to_string()),
        ("unranked", &health.unranked.to_string()),
        ("words_only", &health.words_only.to_string()),
        ("longest", &health.longest.as_ref().map_or(0, |longest| longest.total_ms).to_string()),
      ],
    )
  });
  let cut = fill_marks(&JOB_NOTICES.recall_cuts, &[("cuts", &cuts.to_string())]);

  said.map_or(cut.clone(), |said| format!("{said}; {cut}"))
}

/// One pass of the watch: the cut lines taken and the brain asked. A state read on two passes running that is not
/// the one last told is owed once to the owner's private room; the return to `well` rides the next round. A brain
/// that says nothing of its recalls is judged by nothing, and a deployment that names no receiver keeps and tells
/// nothing.
pub async fn watch(
  db: &DatabaseConnection,
  brain: &dyn Brain,
  vars: &BTreeMap<String, String>,
  data: &Path,
) -> Result<(), String> {
  let cuts = taken_cuts(data);

  if Receiver::of(vars).is_none() {
    return Ok(());
  }

  let (state, health) = match asked(brain).await {
    Err(why) => {
      eprintln!("recall: the brain did not answer: {why}");

      (UNANSWERED, None)
    }
    Ok(None) => return Ok(()),
    Ok(Some(health)) => {
      let state = match health.state {
        RecallState::Well if cuts >= JOB_NOTICES.recall_cut_lines => CUT,
        said => word(said),
      };

      (state, Some(health))
    }
  };
  let fault = |why: crate::Refusal| why.detail;
  let seen = settings::get(db, SEEN).await.map_err(fault)?;

  settings::set(db, SEEN, state).await.map_err(fault)?;

  let told = settings::get(db, TOLD).await.map_err(fault)?.unwrap_or_else(|| WELL.to_owned());

  if seen.as_deref() != Some(state) || told == state {
    return Ok(());
  }

  let order = fill_marks(
    &JOB_NOTICES.recall_order,
    &[("now", state), ("was", &told), ("figures", &figures(health.as_ref(), cuts))],
  );
  let body = crate::watches::availability::owner_instruction(
    "recall-state",
    "recall-state",
    format!("Memory recall is {state}"),
    order,
    &Orderer::default(),
  );
  let notice = Notice::instruction(body, Keep::Once);
  let notice = if state == WELL { notice.riding() } else { notice };

  outbox::owe(db, vars, notice).await?;
  settings::set(db, TOLD, state).await.map_err(fault)?;
  println!("recall: moved from {told} to {state}, owed to the owner");

  Ok(())
}
