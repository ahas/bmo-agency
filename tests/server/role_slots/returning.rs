//! A job going back to the agent it left.

use super::*;

// A job's request going back to the agent it last held in the role is let in on it before any other request
// waiting for it, whoever asked first (docs/role-slots.md, 「The line」).
static ASKS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

fn of_owner<'a>(role: &'a str, owner: &str) -> Asked<'a> {
  Asked {
    request_key: format!("test:{owner}:{}", ASKS.fetch_add(1, std::sync::atomic::Ordering::Relaxed)),
    owner: owner.to_owned(),
    wanted: Wanted {
      role,
      path: Some("/checkouts/one"),
      fixed: None,
      agent: None,
    },
    place_key: None,
    ..Asked::default()
  }
}

async fn ask_as(ground: &Ground, role: &str, owner: &str) -> dispatch::Request {
  enqueue(ground, &of_owner(role, owner), "job", async |_, _| Ok(())).await.unwrap()
}

async fn gives_back(ground: &Ground, held: &dispatch::Request) {
  assert!(finish(&ground.db, &ground.events, &held.token, "released", false).await.unwrap());
}

async fn seated(ground: &Ground, scratch: &Scratch, role: &str, count: usize) {
  deepseek_balance(ground, 5.0).await;
  crate::support::rows::stage_roles(scratch.db()).await;
  crate::support::rows::seats_of_no_owner(scratch.db(), role, &vec![("deepseek", "deepseek-flash"); count])
    .await;
}

// Job 1 holds an agent of the role and gives it back; job 2 takes the agent it left; job 3 then waits for the
// role, and job 1 asks it again — once, where `asks` — while it is busy: job 1's new request, job 2's holding, job
// 3's waiting one and the agent left.
async fn gone_and_asking_again(
  ground: &Ground,
  role: &str,
  asks: bool,
) -> (dispatch::Request, dispatch::Request, dispatch::Request, String) {
  let first = ask_as(ground, role, "job-1").await;

  assert!(admitted(ground, &first).await);

  let left = the_seat(ground, &first).await.unwrap();

  gives_back(ground, &first).await;

  let holder = ask_as(ground, role, "job-2").await;

  assert!(admitted(ground, &holder).await);
  assert_eq!(the_seat(ground, &holder).await.as_deref(), Some(left.as_str()));

  let longer = ask_as(ground, role, "job-3").await;

  assert!(!admitted(ground, &longer).await, "{role}: the agent is busy");

  let back = ask_as(ground, role, "job-1").await;

  if asks {
    assert!(!admitted(ground, &back).await, "{role}: the agent is busy");
  }

  (back, holder, longer, left)
}

#[tokio::test(flavor = "multi_thread")]
async fn a_job_going_back_to_its_agent_is_let_in_on_it_before_a_request_that_waited_longer() {
  for role in ["worker", "verifier"] {
    for back_asks_first in [false, true] {
      let scratch = Scratch::new().await;
      let home = tempfile::tempdir().unwrap();
      let ground = seeded(scratch.db(), home.path()).await;

      seated(&ground, &scratch, role, 1).await;

      let (back, holder, longer, left) = gone_and_asking_again(&ground, role, true).await;

      gives_back(&ground, &holder).await;

      let why = format!("{role}, going back asks first {back_asks_first}");

      if back_asks_first {
        assert!(admitted(&ground, &back).await, "{why}");
        assert!(!admitted(&ground, &longer).await, "{why}");
      } else {
        assert!(!admitted(&ground, &longer).await, "{why}: the agent is kept for the job that left it");
        assert!(admitted(&ground, &back).await, "{why}");
        assert!(!admitted(&ground, &longer).await, "{why}");
      }

      assert_eq!(the_seat(&ground, &back).await.as_deref(), Some(left.as_str()), "{why}");
      assert!(first_ask_waits_as(&ground, role, "job-4").await, "{why}");
    }
  }
}

async fn first_ask_waits_as(ground: &Ground, role: &str, owner: &str) -> bool {
  dispatch::first_ask_waits(ground, &of_owner(role, owner), "job").await.unwrap()
}

#[tokio::test(flavor = "multi_thread")]
async fn two_agents_freed_at_once_go_to_the_job_going_back_and_to_the_one_that_waited_longer() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let ground = seeded(scratch.db(), home.path()).await;

  seated(&ground, &scratch, "worker", 2).await;

  let one = ask_as(&ground, "worker", "job-1").await;
  let other = ask_as(&ground, "worker", "job-2").await;

  assert!(admitted(&ground, &one).await);
  assert!(admitted(&ground, &other).await);
  assert_eq!(the_seat(&ground, &other).await.as_deref(), Some("worker-02"));
  gives_back(&ground, &other).await;

  let holder = ask_as(&ground, "worker", "job-3").await;

  assert!(admitted(&ground, &holder).await);
  assert_eq!(the_seat(&ground, &holder).await.as_deref(), Some("worker-02"));

  let longer = ask_as(&ground, "worker", "job-4").await;
  let back = ask_as(&ground, "worker", "job-2").await;

  assert!(!admitted(&ground, &longer).await);
  gives_back(&ground, &one).await;
  gives_back(&ground, &holder).await;

  assert!(admitted(&ground, &longer).await, "the other free agent is its own");
  assert_eq!(the_seat(&ground, &longer).await.as_deref(), Some("worker-01"));
  assert!(admitted(&ground, &back).await, "and the agent job 2 left is left for it");
  assert_eq!(the_seat(&ground, &back).await.as_deref(), Some("worker-02"));
}

#[tokio::test(flavor = "multi_thread")]
async fn several_jobs_going_back_to_one_agent_take_it_in_the_order_they_asked() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let ground = seeded(scratch.db(), home.path()).await;

  seated(&ground, &scratch, "worker", 1).await;

  for owner in ["job-1", "job-2"] {
    let held = ask_as(&ground, "worker", owner).await;

    assert!(admitted(&ground, &held).await);
    gives_back(&ground, &held).await;
  }

  let holder = ask_as(&ground, "worker", "job-3").await;

  assert!(admitted(&ground, &holder).await);

  let longer = ask_as(&ground, "worker", "job-4").await;

  assert!(!admitted(&ground, &longer).await);

  let first = ask_as(&ground, "worker", "job-1").await;
  let second = ask_as(&ground, "worker", "job-2").await;

  assert!(!admitted(&ground, &second).await);
  assert!(!admitted(&ground, &first).await);
  gives_back(&ground, &holder).await;

  assert!(!admitted(&ground, &longer).await, "kept for the two that left it");
  assert!(!admitted(&ground, &second).await, "the one that asked first goes first");
  assert!(admitted(&ground, &first).await);
  gives_back(&ground, &first).await;
  assert!(!admitted(&ground, &longer).await);
  assert!(admitted(&ground, &second).await);
}

#[tokio::test(flavor = "multi_thread")]
async fn only_a_job_asking_now_holds_the_agent_it_left() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let ground = seeded(scratch.db(), home.path()).await;

  seated(&ground, &scratch, "worker", 1).await;

  // The job going back has not asked since the other's last ask: it holds nothing.
  let (back, holder, longer, left) = gone_and_asking_again(&ground, "worker", false).await;

  gives_back(&ground, &holder).await;
  assert!(admitted(&ground, &longer).await, "a job that is not asking keeps nothing");
  assert_eq!(the_seat(&ground, &longer).await.as_deref(), Some(left.as_str()));
  assert!(!admitted(&ground, &back).await);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_request_of_no_job_and_one_naming_another_agent_hold_no_agent() {
  // The owner is no job's: the agent it left is any request's.
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let ground = seeded(scratch.db(), home.path()).await;

  seated(&ground, &scratch, "worker", 1).await;

  let first = ask_as(&ground, "worker", "owner-1").await;

  assert!(admitted(&ground, &first).await);
  gives_back(&ground, &first).await;

  let holder = ask_as(&ground, "worker", "owner-2").await;

  assert!(admitted(&ground, &holder).await);

  let longer = ask_as(&ground, "worker", "owner-3").await;

  assert!(!admitted(&ground, &longer).await);

  let back = ask_as(&ground, "worker", "owner-1").await;

  gives_back(&ground, &holder).await;
  assert!(admitted(&ground, &longer).await, "no priority for an owner that is no job's");
  gives_back(&ground, &longer).await;
  assert!(admitted(&ground, &back).await);
  gives_back(&ground, &back).await;

  // A job's request that now names another agent goes to that one, so the agent it left is no more its own.
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let ground = seeded(scratch.db(), home.path()).await;

  seated(&ground, &scratch, "worker", 2).await;

  let first = ask_as(&ground, "worker", "job-1").await;

  assert!(admitted(&ground, &first).await);
  assert_eq!(the_seat(&ground, &first).await.as_deref(), Some("worker-01"));
  gives_back(&ground, &first).await;

  let holder = ask_as(&ground, "worker", "job-2").await;

  assert!(admitted(&ground, &holder).await);

  let busy = ask_as(&ground, "worker", "job-5").await;

  assert!(admitted(&ground, &busy).await);

  let longer = ask_as(&ground, "worker", "job-3").await;

  assert!(!admitted(&ground, &longer).await);

  let mut elsewhere = of_owner("worker", "job-1");

  elsewhere.wanted.agent = Some("worker-02");

  let moved = enqueue(&ground, &elsewhere, "job", async |_, _| Ok(())).await.unwrap();

  gives_back(&ground, &holder).await;
  assert!(admitted(&ground, &longer).await, "worker-01 is no more the moved job's");
  assert_eq!(the_seat(&ground, &longer).await.as_deref(), Some("worker-01"));
  assert!(!admitted(&ground, &moved).await);
}
