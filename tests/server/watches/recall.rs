//! The watch on memory recall (`agency_server::watches::recall`): what it owes the owner as the brain's account of
//! its recalls and the step recall's cut lines change.

use std::sync::Mutex;

use agency_server::peers::brain::{Brain, BrainReset, Made, Rendered};
use agency_server::peers::{Asking, PeerFault};
use agency_server::verbs::step_recall::{CUT_FILE, LOST_FILE};
use agency_server::watches::recall::watch;
use bmo_brain_client::{RecallHealth, RecallState};

use crate::support::peers::stand;
use crate::support::scratch::Scratch;

// A brain whose health is what the test last set.
#[derive(Default)]
struct Reading(Mutex<Option<Result<RecallState, ()>>>);

impl Brain for Reading {
  fn make<'a>(&'a self, _: &'a str, _: &'a str, _: Option<i64>) -> Asking<'a, Made> {
    Box::pin(async { Ok(Made::Undeployed) })
  }

  fn forget<'a>(&'a self, _: &'a str) -> Asking<'a, ()> {
    Box::pin(async { Ok(()) })
  }

  fn reset<'a>(&'a self, _: &'a str, _: bool) -> Asking<'a, BrainReset> {
    Box::pin(async { Ok(BrainReset::default()) })
  }

  fn discipline(&self) -> Asking<'_, String> {
    Box::pin(async { Ok(String::new()) })
  }

  fn persona<'a>(&'a self, _: &'a str, _: &'a str) -> Asking<'a, Rendered> {
    Box::pin(async { Ok(Rendered::Undeployed) })
  }

  fn recall_health(&self) -> Asking<'_, Option<RecallHealth>> {
    let set = *self.0.lock().unwrap();

    Box::pin(async move {
      match set {
        None => Ok(None),
        Some(Ok(state)) => Ok(Some(RecallHealth {
          state,
          recalls: 10,
          late: 3,
          unranked: 0,
          words_only: 0,
          read: 0,
          unread: 0,
          longest: None,
        })),
        Some(Err(())) => Err(PeerFault::Unreachable {
          peer: "brain",
          detail: "refused".to_owned(),
        }),
      }
    })
  }
}

// What a pass of the watch owed the owner, each as its order, with `cuts` lines left for it first.
struct Watched {
  scratch: Scratch,
  data: tempfile::TempDir,
  brain: Reading,
}

impl Watched {
  async fn new() -> Self {
    Self {
      scratch: Scratch::new().await,
      data: tempfile::tempdir().unwrap(),
      brain: Reading::default(),
    }
  }

  async fn pass(&self, said: Option<Result<RecallState, ()>>, cuts: usize) -> Vec<String> {
    let (peers, vars) = stand().await;

    *self.brain.0.lock().unwrap() = said;

    if cuts > 0 {
      std::fs::create_dir_all(self.data.path().join("agency")).unwrap();
      std::fs::write(self.data.path().join(CUT_FILE), "1 timeout\n".repeat(cuts)).unwrap();
    }

    watch(self.scratch.db(), &self.brain, &vars, self.data.path()).await.unwrap();

    assert!(!self.data.path().join(CUT_FILE).exists());

    let said = peers.lock().unwrap().instructed();

    said.iter().map(|body| body["said"]["order"].as_str().unwrap().to_owned()).collect()
  }
}

/// a state read once tells nothing; read twice running it is told once, and so is the return to well
#[tokio::test]
async fn a_lasting_state_and_its_end_are_each_told_once() {
  let watched = Watched::new().await;
  let late = Some(Ok(RecallState::Late));
  let well = Some(Ok(RecallState::Well));

  assert!(watched.pass(well, 0).await.is_empty());
  assert!(watched.pass(well, 0).await.is_empty());
  assert!(watched.pass(late, 0).await.is_empty());
  assert!(watched.pass(well, 0).await.is_empty());
  assert!(watched.pass(late, 0).await.is_empty());

  let told = watched.pass(late, 0).await;

  assert_eq!(told.len(), 1);
  assert!(
    told[0].starts_with("memory recall is late after well; last 15m: 10 recalls, 3 late"),
    "{told:?}"
  );
  assert!(watched.pass(late, 0).await.is_empty());
  assert!(watched.pass(well, 0).await.is_empty());

  let told = watched.pass(well, 0).await;

  assert_eq!(told.len(), 1);
  assert!(told[0].starts_with("memory recall is well after late"), "{told:?}");
}

/// five cut step recalls a pass make `cut`, four do not, and an unanswering brain is `unanswered`
#[tokio::test]
async fn cut_steps_and_a_silent_brain_are_states_of_their_own() {
  let watched = Watched::new().await;
  let well = Some(Ok(RecallState::Well));

  assert!(watched.pass(well, 4).await.is_empty());
  assert!(watched.pass(well, 4).await.is_empty());
  assert!(watched.pass(well, 5).await.is_empty());

  let told = watched.pass(well, 5).await;

  assert!(told[0].starts_with("memory recall is cut after well"), "{told:?}");
  assert!(told[0].ends_with("step recalls cut since the last read: 5"), "{told:?}");
  assert!(watched.pass(Some(Err(())), 0).await.is_empty());

  let told = watched.pass(Some(Err(())), 0).await;

  assert!(told[0].starts_with("memory recall is unanswered after cut"), "{told:?}");
}

/// a brain whose health says nothing of its recalls is told of by nothing, whatever the steps left
#[tokio::test]
async fn a_brain_that_says_nothing_of_its_recalls_is_judged_by_nothing() {
  let watched = Watched::new().await;

  assert!(watched.pass(None, 9).await.is_empty());
  assert!(watched.pass(None, 9).await.is_empty());
}

/// the file the lost lines stand in is left by the watch, which takes the cut lines alone
#[tokio::test]
async fn the_lost_lines_stand_after_a_pass() {
  let watched = Watched::new().await;
  let lost = watched.data.path().join(LOST_FILE);

  std::fs::create_dir_all(watched.data.path().join("agency")).unwrap();
  std::fs::write(&lost, "1 unseen 11\n").unwrap();
  watched.pass(Some(Ok(RecallState::Well)), 1).await;

  assert_eq!(std::fs::read_to_string(&lost).unwrap(), "1 unseen 11\n");
}
