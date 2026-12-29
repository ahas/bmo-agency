//! A registration's line at the gateway's front (docs/own-llm.md, 「The gateway」): its most runs at once, its
//! addresses' seats and the one a request is given, the order its waiting requests go in, and the wait of a
//! request its engine answered busy.

use std::collections::{BTreeSet, HashMap};
use std::sync::Arc;
use std::time::Duration;

use futures_util::FutureExt;
use llm_gateway::lines::{Address, Asker, Line, Lines, Pass, lines_of};
use store::registry::{RegisteredAddress, Registration};

fn line(most: Option<usize>) -> Line {
  Line {
    most,
    ..Line::default()
  }
}

fn most(name: &str, most: usize) -> HashMap<String, Line> {
  HashMap::from([(name.to_owned(), line(Some(most)))])
}

// A registration of no most of its own whose addresses are the nodes given, each its own seat with its most.
fn seated(name: &str, nodes: &[(&str, Option<usize>)]) -> HashMap<String, Line> {
  let addresses = nodes
    .iter()
    .map(|(node, most)| Address {
      node: (*node).to_owned(),
      seat: format!("{name}@{node}"),
      most: *most,
    })
    .collect();

  HashMap::from([(
    name.to_owned(),
    Line {
      addresses,
      ..Line::default()
    },
  )])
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

  lines.know(HashMap::from([("flash".to_owned(), line(Some(1))), ("open".to_owned(), line(None))]));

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
  let mut waited = Box::pin(lines.after_busy(Duration::from_secs(3600)));

  assert!(waited.as_mut().now_or_never().is_none(), "it waits while nothing ends");
  drop(held);
  assert!(waited.now_or_never().is_some(), "a request in hand ending sends it on");
}

// A request naming the registration alone is given the free seat with the fewest requests in hand, the
// registration's order among equals, and is sent under that node's name; a registration of one address is sent
// as it was named.
#[tokio::test]
async fn a_request_naming_the_registration_alone_goes_to_the_address_with_a_free_seat() {
  let lines = Arc::new(Lines::default());
  let mut known = seated("pair", &[("alpha", Some(1)), ("bravo", Some(3))]);

  known.extend(seated("single", &[("only", None)]));
  lines.know(known);

  let first = lines.enter("pair").now_or_never().flatten().expect("sent at once");
  let second = lines.enter("pair").now_or_never().flatten().expect("sent at once");
  let third = lines.enter("pair").now_or_never().flatten().expect("sent at once");

  assert_eq!(first.sent_as(), Some("pair@alpha"), "the first of equals in the registration's order");
  assert_eq!(second.sent_as(), Some("pair@bravo"));
  assert_eq!(third.sent_as(), Some("pair@bravo"), "the full seat is passed over");
  assert_eq!((lines.seat_in_hand("pair@alpha"), lines.seat_in_hand("pair@bravo")), (1, 2));
  assert_eq!(lines.in_hand("pair"), 3);

  let single = lines.enter("single").now_or_never().flatten().expect("sent at once");

  assert_eq!(single.sent_as(), None);
  drop((first, second, third));
  assert_eq!((lines.seat_in_hand("pair@alpha"), lines.seat_in_hand("pair@bravo")), (0, 0));
  assert_eq!(lines.in_hand("pair"), 0);
}

// Where every seat is full a request naming the registration alone waits, and goes at the first address freed;
// a later request pinned to that address does not pass it.
#[tokio::test]
async fn with_every_seat_full_a_request_waits_and_goes_at_the_first_address_freed() {
  let lines = Arc::new(Lines::default());

  lines.know(seated("pair", &[("alpha", Some(1)), ("bravo", Some(1))]));

  let _alpha = lines.enter("pair").now_or_never().flatten().expect("sent at once");
  let bravo = lines.enter("pair").now_or_never().flatten().expect("sent at once");
  let mut waiting = Box::pin(lines.enter("pair"));
  let mut pinned = Box::pin(lines.enter("pair@bravo"));

  assert!(waiting.as_mut().now_or_never().is_none(), "every seat is full");
  assert!(pinned.as_mut().now_or_never().is_none());
  assert_eq!(lines.waiting("pair"), 2);

  drop(bravo);

  assert!(pinned.as_mut().now_or_never().is_none(), "the later pinned request does not pass it");

  let went = waiting.now_or_never().flatten().expect("it goes at the address freed");

  assert_eq!(went.sent_as(), Some("pair@bravo"));
  drop(went);
  assert!(pinned.now_or_never().flatten().is_some(), "then the pinned one");
}

// A request pinned to a full node waits for that node alone, and a later request naming the registration alone
// goes at once at a free node past it.
#[tokio::test]
async fn a_request_pinned_to_a_full_node_holds_back_no_request_a_free_node_serves() {
  let lines = Arc::new(Lines::default());

  lines.know(seated("pair", &[("alpha", Some(1)), ("bravo", Some(1))]));

  let held = lines.enter("pair@alpha").now_or_never().flatten().expect("sent at once");
  let mut pinned = Box::pin(lines.enter("pair@alpha"));

  assert!(pinned.as_mut().now_or_never().is_none(), "its node is full");

  let later = lines.enter("pair").now_or_never().flatten().expect("a free node serves it at once");

  assert_eq!(later.sent_as(), Some("pair@bravo"));
  assert!(pinned.as_mut().now_or_never().is_none(), "the pinned one still waits for its node");
  drop(held);
  assert!(pinned.now_or_never().flatten().is_some(), "it goes once its node frees");
}

// A background request goes only to an empty seat, a seat another registration holds included, and behind an
// urgent one that came after it.
#[tokio::test]
async fn a_background_request_takes_only_an_empty_seat_and_goes_behind_the_urgent() {
  let lines = Arc::new(Lines::default());
  let mut known = seated("one", &[("alpha", Some(2))]);
  let shared = known["one"].clone();

  known.insert("other".to_owned(), shared);
  lines.know(known);

  let held = lines.enter("other").now_or_never().flatten().expect("sent at once");
  let mut background = Box::pin(lines.enter_as("one", Asker::Background));

  assert!(background.as_mut().now_or_never().is_none(), "the seat has room but is not empty");

  let urgent = lines.enter("one").now_or_never().flatten().expect("an urgent one takes the room");
  let mut next = Box::pin(lines.enter("one"));

  assert!(next.as_mut().now_or_never().is_none(), "the seat is full");
  drop(held);

  let next = next.now_or_never().flatten().expect("the later urgent one goes first");

  assert!(background.as_mut().now_or_never().is_none());
  drop((urgent, next));
  assert!(background.now_or_never().flatten().is_some(), "it goes once the seat is empty");
}

#[tokio::test]
async fn a_background_request_on_a_line_of_no_seat_waits_until_none_is_in_hand() {
  let lines = Arc::new(Lines::default());

  lines.know(HashMap::from([("card".to_owned(), line(None))]));

  let held = lines.enter("card").now_or_never().flatten().expect("sent at once");
  let mut background = Box::pin(lines.enter_as("card", Asker::Background));
  let mut pinned = Box::pin(lines.enter_as("card@alpha", Asker::Background));

  assert!(background.as_mut().now_or_never().is_none());
  assert!(pinned.as_mut().now_or_never().is_none());

  let urgent = lines.enter("card").now_or_never().flatten().expect("an urgent one goes at once");

  drop(held);
  assert!(background.as_mut().now_or_never().is_none(), "one is still in hand");
  drop(urgent);

  let went = background.now_or_never().flatten().expect("it goes once none is in hand");

  assert!(pinned.as_mut().now_or_never().is_none(), "one background request at a time");
  drop(went);
  assert!(pinned.now_or_never().flatten().is_some());
}

fn registration(name: &str, addresses: Vec<RegisteredAddress>) -> Registration {
  Registration {
    name: name.into(),
    label: name.into(),
    model: "served-model".into(),
    context_tokens: Some(32_768),
    answer_tokens: 4_096,
    thinking: false,
    walked: false,
    keeps_research: false,
    card_service: None,
    role_files: false,
    owner_account: None,
    owner_unit: None,
    most_runs: None,
    reranker: false,
    addresses,
  }
}

// An address the provider `box` laid from its own address `gpu`, which takes one request at once.
fn laid() -> RegisteredAddress {
  RegisteredAddress {
    node: "box-gpu".into(),
    url: "http://127.0.0.1:18031/v1/chat/completions".into(),
    protocol: "openai".into(),
    provider: Some("box".into()),
    provider_node: Some("gpu".into()),
    most_runs: Some(1),
    key_file: None,
    key_owned: false,
    placed_at: None,
    role_files: false,
    reach_port: None,
    headers: Default::default(),
  }
}

// A custom provider's address is one seat across every model it lists, since one engine stands behind it: a
// request on one model holds back a request on the other, by name or pinned, until it ends.
#[tokio::test]
async fn a_providers_address_counts_its_requests_across_every_model_it_serves() {
  let lines = Arc::new(Lines::default());

  lines.know(lines_of(&[registration("first", vec![laid()]), registration("second", vec![laid()])]));

  let held = lines.enter("first").now_or_never().flatten().expect("sent at once");

  assert_eq!(lines.seat_in_hand("provider/box@gpu"), 1);

  let mut other = Box::pin(lines.enter("second"));
  let mut pinned = Box::pin(lines.enter("second@box-gpu"));

  assert!(other.as_mut().now_or_never().is_none(), "the provider's seat is full");
  assert!(pinned.as_mut().now_or_never().is_none());
  drop(held);

  let other = other.now_or_never().flatten().expect("the first to wait goes once the seat frees");

  assert_eq!(other.sent_as(), None, "a model of one address is sent as named");
  assert_eq!(lines.seat_in_hand("provider/box@gpu"), 1);
  drop(other);
  assert!(pinned.now_or_never().flatten().is_some());
}

// A card registration's line over a table serving it on the nodes given.
fn carded(name: &str, nodes: &[&str]) -> Arc<Lines> {
  let lines = Arc::new(Lines::default());
  let mut registered = registration(name, Vec::new());

  registered.card_service = Some("arena".into());
  lines.know(lines_of(&[registered]));
  lines.serve(served(name, nodes));
  lines
}

fn served(name: &str, nodes: &[&str]) -> BTreeSet<String> {
  nodes.iter().map(|node| format!("{name}@{node}")).chain([name.to_owned()]).collect()
}

fn sent(lines: &Arc<Lines>, model: &str, asker: Asker) -> Pass {
  lines.enter_as(model, asker).now_or_never().flatten().expect("sent at once")
}

// A card registration's addresses are the nodes the served table holds, each counted on its own.
#[tokio::test]
async fn a_card_registrations_requests_go_to_the_served_node_with_the_fewest_in_hand() {
  let lines = carded("flash", &["alpha", "bravo"]);
  let first = sent(&lines, "flash", Asker::Alone);
  let second = sent(&lines, "flash", Asker::Alone);

  assert_eq!((first.sent_as(), second.sent_as()), (Some("flash@alpha"), Some("flash@bravo")));
  assert_eq!(lines.seat_in_hand("card/arena@bravo"), 1);
}

#[tokio::test(start_paused = true)]
async fn a_watch_request_is_lent_a_node_the_others_keep_off_until_ten_seconds_after_it_ends() {
  let lines = carded("flash", &["alpha", "bravo"]);
  let watch = sent(&lines, "flash", Asker::Watch);

  assert_eq!(watch.sent_as(), Some("flash@alpha"));

  let held = [
    sent(&lines, "flash", Asker::Alone),
    sent(&lines, "flash", Asker::Session),
    sent(&lines, "flash@alpha", Asker::Alone),
  ];

  assert!(
    held.iter().all(|pass| pass.sent_as() == Some("flash@bravo")),
    "they keep off the lent node"
  );

  let stays = sent(&lines, "flash@alpha", Asker::Session);

  assert_eq!((stays.sent_as(), stays.beside()), (None, Some(1)), "a session keeps the node it pins");
  drop((watch, stays, held));
  // A beat tells the same registry and table again.
  lines.serve(served("flash", &["alpha", "bravo"]));
  tokio::time::advance(Duration::from_secs(9)).await;
  assert_eq!(sent(&lines, "flash", Asker::Alone).sent_as(), Some("flash@bravo"), "still lent");
  tokio::time::advance(Duration::from_secs(1)).await;
  assert_eq!(sent(&lines, "flash", Asker::Alone).sent_as(), Some("flash@alpha"), "free again");
}

#[tokio::test]
async fn a_watch_request_naming_its_node_is_lent_it() {
  let lines = carded("flash", &["alpha", "bravo"]);
  let _watch = sent(&lines, "flash@bravo", Asker::Watch);

  assert_eq!(sent(&lines, "flash@bravo", Asker::Alone).sent_as(), Some("flash@alpha"));
}

#[tokio::test]
async fn a_lent_node_gone_from_the_table_is_lent_no_longer() {
  let lines = carded("flash", &["alpha", "bravo", "charlie"]);
  let watch = sent(&lines, "flash", Asker::Watch);

  lines.serve(served("flash", &["bravo", "charlie"]));

  let again = sent(&lines, "flash", Asker::Watch);

  assert_eq!(again.sent_as(), Some("flash@bravo"), "another node is lent");
  drop(watch);
  assert_eq!(sent(&lines, "flash", Asker::Alone).sent_as(), Some("flash@charlie"));
}

// With one node standing nothing is lent: a watch request only goes before the others that wait.
#[tokio::test]
async fn on_one_node_a_watch_request_only_goes_to_the_front_of_the_line() {
  let lines = Arc::new(Lines::default());

  lines.know(most("flash", 1));

  let held = sent(&lines, "flash", Asker::Alone);
  let mut other = Box::pin(lines.enter("flash"));
  let mut watch = Box::pin(lines.enter_as("flash", Asker::Watch));

  assert!(other.as_mut().now_or_never().is_none());
  assert!(watch.as_mut().now_or_never().is_none());
  drop(held);
  assert!(other.as_mut().now_or_never().is_none(), "the later watch request goes first");

  let watch = watch.now_or_never().flatten().expect("sent");

  drop(watch);
  assert!(other.now_or_never().flatten().is_some());
}

// A request waiting for nothing but the lent node goes once the span passes, with nothing else told.
#[tokio::test(start_paused = true)]
async fn a_request_waiting_for_the_lent_node_goes_once_the_span_passes() {
  let lines = Arc::new(Lines::default());

  lines.know(seated("pair", &[("alpha", None), ("bravo", Some(1))]));

  drop(sent(&lines, "pair", Asker::Watch));

  let _bravo = sent(&lines, "pair", Asker::Alone);
  let asked = tokio::time::Instant::now();
  let went = lines.enter("pair").await.expect("sent");

  assert_eq!(went.sent_as(), Some("pair@alpha"));
  assert_eq!(asked.elapsed().as_secs(), 10);
}

#[tokio::test(start_paused = true)]
async fn a_background_request_does_not_take_the_lent_node_though_it_stands_empty() {
  let lines = carded("flash", &["alpha", "bravo"]);

  drop(sent(&lines, "flash", Asker::Watch));

  let other = sent(&lines, "flash", Asker::Alone);
  let mut background = Box::pin(lines.enter_as("flash", Asker::Background));
  let mut pinned = Box::pin(lines.enter_as("flash@alpha", Asker::Background));

  assert!(background.as_mut().now_or_never().is_none());
  assert!(pinned.as_mut().now_or_never().is_none());
  drop(other);

  let went = background.now_or_never().flatten().expect("the other node is empty");

  assert_eq!(went.sent_as(), Some("flash@bravo"));
  assert!(pinned.as_mut().now_or_never().is_none(), "one background request on a node at a time");
}
