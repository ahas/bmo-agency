//! A registration's most runs at once held as a line at the gateway's front (docs/own-llm.md, 「The gateway」).

use std::collections::HashMap;
use std::sync::Arc;

use futures_util::FutureExt;
use llm_gateway::lines::Lines;

fn most(name: &str, most: usize) -> HashMap<String, usize> {
  HashMap::from([(name.to_owned(), most)])
}

// A request past the most waits rather than being sent, and goes once one in hand ends; a request pinned to a
// node counts in its registration's line, and a name holding no most never waits.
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
      .expect("a name holding no most never waits")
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
