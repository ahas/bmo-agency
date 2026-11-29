//! A registration's line at the gateway's front (docs/own-llm.md, 「The gateway」): its most runs at once, the
//! order its waiting requests go in, and the wait of a request its engine answered busy.

use std::collections::HashMap;
use std::sync::Arc;

use futures_util::FutureExt;
use llm_gateway::lines::Lines;

fn most(name: &str, most: usize) -> HashMap<String, Option<usize>> {
  HashMap::from([(name.to_owned(), Some(most))])
}

// A request past the most waits rather than being sent, and goes once one in hand ends; a request pinned to a
// node counts in its registration's line, as a run's subagents' requests naming it do, and a name standing on no
// registration never waits.
#[tokio::test]
async fn a_request_past_its_registrations_most_waits_until_one_in_hand_ends() {
  let lines = Arc::new(Lines::default());

  lines.know(most("flash", 2));

  let first = lines.enter("flash").now_or_never().flatten().expect("the first is sent at once");
  let _second = lines.enter("flash@n3").now_or_never().flatten().expect("the second is sent at once");
  let mut third = Box::pin(lines.enter("flash"));

  assert!(third.as_mut().now_or_never().is_none(), "the third waits while two are in hand");
  assert!(
    lines
      .enter("other")
      .now_or_never()
      .expect("a name standing on no registration never waits")
      .is_none()
  );

  drop(first);

  let _third = third.now_or_never().flatten().expect("the third goes once the first ends");

  assert_eq!(lines.in_hand("flash"), 2);
}

// A most lowered under requests in hand cuts none of them and holds back the next until fewer than it stand;
// a most raised lets a waiting request go at once.
#[tokio::test]
async fn a_lowered_most_cuts_no_request_in_hand_and_a_raised_one_lets_the_waiting_go() {
  let lines = Arc::new(Lines::default());

  lines.know(most("flash", 3));

  let first = lines.enter("flash").now_or_never().flatten().expect("sent");
  let second = lines.enter("flash").now_or_never().flatten().expect("sent");

  lines.know(most("flash", 1));

  assert_eq!(lines.in_hand("flash"), 2, "the two in hand stand");

  let mut next = Box::pin(lines.enter("flash"));

  assert!(next.as_mut().now_or_never().is_none(), "the next waits under the lowered most");

  drop(first);

  assert!(next.as_mut().now_or_never().is_none(), "one in hand still meets a most of one");

  lines.know(most("flash", 2));

  assert!(next.now_or_never().flatten().is_some(), "a raised most lets it go");

  drop(second);
}

// The waiting requests go in the order they came, a registration with no most of its own sends every request at
// once, and a waiting request whose caller goes leaves the line so the one behind it is not held.
#[tokio::test]
async fn waiting_requests_go_first_come_and_one_whose_caller_goes_leaves_the_line() {
  let lines = Arc::new(Lines::default());

  lines.know(HashMap::from([("flash".to_owned(), Some(1)), ("open".to_owned(), None)]));

  let first = lines.enter("flash").now_or_never().flatten().expect("sent at once");
  let mut second = Box::pin(lines.enter("flash"));
  let mut third = Box::pin(lines.enter("flash"));

  assert!(second.as_mut().now_or_never().is_none());
  assert!(third.as_mut().now_or_never().is_none());
  assert_eq!(lines.waiting("flash"), 2);

  let _open = lines.enter("open").now_or_never().flatten().expect("no most sends at once");
  let _open_too = lines.enter("open@n3").now_or_never().flatten().expect("no most sends at once");

  assert_eq!(lines.in_hand("open"), 2);

  drop(first);

  assert!(third.as_mut().now_or_never().is_none(), "the third never goes before the second");

  let second = second.now_or_never().flatten().expect("the second goes first");

  drop(second);

  let third_pass = third.now_or_never().flatten().expect("then the third");
  let mut fourth = Box::pin(lines.enter("flash"));
  let mut fifth = Box::pin(lines.enter("flash"));

  assert!(fourth.as_mut().now_or_never().is_none());
  assert!(fifth.as_mut().now_or_never().is_none());
  drop(fourth);
  assert_eq!(lines.waiting("flash"), 1, "a caller gone leaves the line");
  drop(third_pass);
  assert!(fifth.now_or_never().flatten().is_some(), "the one behind it is not held");
}

// A request its engine answered busy waits until a request in hand ends rather than for its whole span.
#[tokio::test]
async fn a_busy_request_waits_no_longer_than_a_request_in_hand_ending() {
  let lines = Arc::new(Lines::default());

  lines.know(most("flash", 2));

  let held = lines.enter("flash").now_or_never().flatten().expect("sent");
  let mut waited = Box::pin(lines.after_busy(std::time::Duration::from_secs(3600)));

  assert!(waited.as_mut().now_or_never().is_none(), "it waits while nothing ends");
  drop(held);
  assert!(waited.now_or_never().is_some(), "a request in hand ending sends it on");
}
