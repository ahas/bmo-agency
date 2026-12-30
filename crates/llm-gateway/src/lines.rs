//! A registration's line at the front (docs/own-llm.md, 「The gateway」): every model request naming a
//! registration stands in it, by the registration's own name or pinned to one of its nodes, so a run's subagents
//! count in it as its own requests do. A request is sent once its registration and one of its addresses' seats
//! both have room, and holds a place in each until it ends. A registration's most and an address's most are told
//! on every beat, so a lowered one holds back the next request and cuts none in hand, and a raised one lets the
//! waiting ones go at once; one that holds no number has room for every request.
//!
//! An address is a seat (docs/providers.md, 「One model at several addresses」): a custom provider's address is one
//! seat across every model the provider lists, a model's own address one seat of its own. A request pinned to a
//! node waits for that node's seat; one naming the registration alone takes the free seat with the fewest
//! requests in hand, the registration's order among equals.
//!
//! Every waiting request of every line is judged in one order, the watch requests first, then the others and
//! last the background ones ([`BACKGROUND_HEADER`]), each kind as it came: each time a count changes, each that
//! can go goes, in that order. A background request takes only a seat with no request in hand and never the lent
//! node, or on a registration of no seat here goes only while it has none, and waits while another of its
//! registration does. The only clock a wait keeps is the lent node's (below). A request its engine answered busy
//! gives its places back and stands at the end of its line again.
//!
//! A card service's addresses are the nodes the served table holds an entry `<name>@<node>` for. A watch request
//! is lent a node of its registration: the others are sent to the rest, one pinned to the lent node too unless a
//! program session asks it. The node is free again a short span
//! after the last watch request ends, or once it is gone; a registration of one node lends none.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use store::registry::{RegisteredAddress, Registration};
use tokio::sync::Notify;
use tokio::time::Instant;

pub use policy::gateway::BACKGROUND_HEADER;

/// One address of a registration as its line counts it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Address {
  /// The node label a request pins it by, `<name>@<node>`.
  pub node: String,
  /// The seat its requests are counted under, shared by every registration naming the same key.
  pub seat: String,
  /// How many requests its seat is sent at once, none for no limit of its own.
  pub most: Option<usize>,
}

/// A registration as its line counts it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Line {
  /// The registration's most runs at once, none where it holds no number.
  pub most: Option<usize>,
  /// Its addresses in the registration's order; for one naming a card service, the nodes the served table holds.
  pub addresses: Vec<Address>,
  /// The card service it names, whose nodes its addresses are.
  pub card: Option<String>,
}

/// What a request is told apart by in its line.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Asker {
  /// A request of no program's session.
  #[default]
  Alone,
  /// A program session's request, which stays on the node it pins.
  Session,
  /// A watch request, which is lent a node.
  Watch,
  /// A background request, which waits for an empty seat behind every other.
  Background,
}

impl Asker {
  // Its place in the order the waiting requests are judged.
  fn rank(self) -> u8 {
    match self {
      Asker::Watch => 0,
      Asker::Alone | Asker::Session => 1,
      Asker::Background => 2,
    }
  }
}

// The nodes of a card registration the served table holds an entry for, each a seat of its service's there, since
// one engine stands behind it whichever registration names it.
fn card_addresses(registration: &str, service: &str, served: &BTreeSet<String>) -> Vec<Address> {
  let entry = format!("{registration}@");

  served
    .iter()
    .filter_map(|name| name.strip_prefix(&entry))
    .map(|node| Address {
      node: node.to_owned(),
      seat: format!("card/{service}@{node}"),
      most: None,
    })
    .collect()
}

fn lent_span() -> Duration {
  Duration::from_secs(policy::gateway::GATEWAY.watch_keep_seconds)
}

// A most as the registry holds it: a whole number from 1, anything else none.
fn most_of(most: Option<i64>) -> Option<usize> {
  most.filter(|most| *most > 0).and_then(|most| usize::try_from(most).ok())
}

// The seat an address is counted under: its provider's own address where a custom provider laid it, else the
// model's address.
fn seat_of(registration: &str, address: &RegisteredAddress) -> String {
  match (&address.provider, &address.provider_node) {
    (Some(provider), Some(node)) => format!("provider/{provider}@{node}"),
    _ => format!("{registration}@{}", address.node),
  }
}

/// Every registration's line as the registry reads.
pub fn lines_of(registry: &[Registration]) -> HashMap<String, Line> {
  registry
    .iter()
    .map(|registration| {
      let addresses = if registration.card_service.is_some() {
        Vec::new()
      } else {
        registration
          .addresses
          .iter()
          .map(|address| Address {
            node: address.node.clone(),
            seat: seat_of(&registration.name, address),
            most: most_of(address.most_runs),
          })
          .collect()
      };
      let card = registration.card_service.clone();

      (
        registration.name.clone(),
        Line {
          most: most_of(registration.most_runs),
          addresses,
          card,
        },
      )
    })
    .collect()
}

// What a request let in holds: the seat it took, if any, the name it is sent under where its line chose the
// node, the node it is lent where it watches, and how many others its seat had in hand.
#[derive(Default)]
struct Grant {
  seat: Option<String>,
  sent_as: Option<String>,
  lent: Option<String>,
  beside: Option<usize>,
}

// A registration's lending to its watch requests: the node while one is lent, how many of them are in hand, and
// when the last one ended. The count outlives the node, so a request ending after its node went disturbs none.
struct Lent {
  node: Option<String>,
  in_hand: usize,
  ended: Instant,
}

impl Lent {
  // When the node is free again, where nothing but time holds it.
  fn free_at(&self) -> Option<Instant> {
    (self.node.is_some() && self.in_hand == 0).then(|| self.ended + lent_span())
  }
}

struct Waiter {
  registration: String,
  /// The node a request naming `<name>@<node>` is pinned to.
  pinned: Option<String>,
  asker: Asker,
  /// Set once the request is let in, its places taken, until its caller picks it up.
  granted: Option<Grant>,
}

#[derive(Default)]
struct Counts {
  /// Each registration's line as the registry last read; a name it leaves out stands on no registration.
  registered: HashMap<String, Line>,
  /// Every name the served table holds an entry under.
  served: BTreeSet<String>,
  /// The lines requests are judged by: the registry's, a card registration's addresses those served.
  lines: HashMap<String, Line>,
  /// Each registration's lending to its watch requests.
  lent: HashMap<String, Lent>,
  /// Each registration's requests in hand now.
  in_hand: HashMap<String, usize>,
  /// Each seat's requests in hand now, of every registration counted under it.
  seats_in_hand: HashMap<String, usize>,
  /// Every waiting request in the order it is judged: by its asker's rank, then by its ticket, the first come
  /// first.
  waiting: BTreeMap<Key, Waiter>,
  /// The ticket the next request to stand in a line takes.
  next_ticket: u64,
}

// A waiting request's place in that order: its asker's rank, then its ticket.
type Key = (u8, u64);

// Whether a waiting request can go now, with what it would take.
fn fits(
  lines: &HashMap<String, Line>,
  in_hand: &HashMap<String, usize>,
  seats_in_hand: &HashMap<String, usize>,
  lent: &HashMap<String, Lent>,
  waiter: &Waiter,
) -> Option<Grant> {
  // A registration gone from the registry while its request waited holds it back no longer.
  let Some(line) = lines.get(&waiter.registration) else {
    return Some(Grant::default());
  };
  let held = |seat: &str| seats_in_hand.get(seat).copied().unwrap_or_default();
  let background = waiter.asker == Asker::Background;
  let room = |address: &&Address| {
    let most = if background { 1 } else { address.most.unwrap_or(usize::MAX) };

    held(&address.seat) < most
  };
  let registered = in_hand.get(&waiter.registration).copied().unwrap_or_default();
  let seatless = || (!background || registered == 0).then(Grant::default);

  if registered >= line.most.unwrap_or(usize::MAX) {
    return None;
  }
  let lent = lent.get(&waiter.registration).and_then(|lent| lent.node.as_deref());
  let taking = |address: &Address| Grant {
    seat: Some(address.seat.clone()),
    beside: Some(held(&address.seat)),
    ..Grant::default()
  };

  let watching = waiter.asker == Asker::Watch;
  let several = line.addresses.len() > 1;

  match &waiter.pinned {
    // A request stays on the node it pins, but for one of no session or a background one pinned to the lent node.
    Some(node)
      if !matches!(waiter.asker, Asker::Alone | Asker::Background) || lent != Some(node.as_str()) =>
    {
      match line.addresses.iter().find(|address| &address.node == node) {
        // A watch request pinning a node is lent it, where no other node is lent.
        Some(address) => room(&address).then(|| Grant {
          lent: (watching && several && lent.is_none_or(|lent| lent == node)).then(|| node.clone()),
          ..taking(address)
        }),
        // A node the line holds no address of takes the registration's place alone.
        None => seatless(),
      }
    }
    None if line.addresses.is_empty() => seatless(),
    _ => {
      let chosen = line
        .addresses
        .iter()
        .filter(|address| lent.is_none_or(|lent| (address.node == lent) == watching))
        .filter(room)
        .min_by_key(|address| held(&address.seat))?;

      Some(Grant {
        sent_as: several.then(|| format!("{}@{}", waiter.registration, chosen.node)),
        lent: (watching && several).then(|| chosen.node.clone()),
        ..taking(chosen)
      })
    }
  }
}

impl Counts {
  // The lines laid again over what the registry and the served table now hold; a lent node gone from its line,
  // or left the only one, is lent no longer.
  fn lay(&mut self) {
    self.lines = self.registered.clone();
    for (name, line) in &mut self.lines {
      if let Some(service) = &line.card {
        line.addresses = card_addresses(name, service, &self.served);
      }
    }
    for (name, lent) in &mut self.lent {
      let line = self.lines.get(name).filter(|line| line.addresses.len() > 1);

      lent.node = lent
        .node
        .take()
        .filter(|node| line.is_some_and(|line| line.addresses.iter().any(|address| &address.node == node)));
    }
  }

  // Every waiting request that can go now let in, in their order, each taking its places before the next is
  // judged; a background one waits while another of its registration does.
  fn admit(&mut self) {
    let now = Instant::now();
    let Counts {
      lines,
      in_hand,
      seats_in_hand,
      lent,
      waiting,
      ..
    } = self;

    for lent in lent.values_mut() {
      if lent.free_at().is_some_and(|free_at| free_at <= now) {
        lent.node = None;
      }
    }

    let mut held_back = BTreeSet::new();

    for waiter in waiting.values_mut().filter(|waiter| waiter.granted.is_none()) {
      let background = waiter.asker == Asker::Background;

      if background && held_back.contains(&waiter.registration) {
        continue;
      }
      if let Some(grant) = fits(lines, in_hand, seats_in_hand, lent, waiter) {
        *in_hand.entry(waiter.registration.clone()).or_default() += 1;
        if let Some(seat) = &grant.seat {
          *seats_in_hand.entry(seat.clone()).or_default() += 1;
        }
        if let Some(node) = &grant.lent {
          let lent = lent.entry(waiter.registration.clone()).or_insert(Lent {
            node: None,
            in_hand: 0,
            ended: now,
          });

          lent.node = Some(node.clone());
          lent.in_hand += 1;
        }
        waiter.granted = Some(grant);
      } else if !background {
        held_back.insert(waiter.registration.clone());
      }
    }
  }

  fn give_back(&mut self, registration: &str, seat: Option<&str>, watched: bool) {
    if watched && let Some(lent) = self.lent.get_mut(registration) {
      lent.in_hand = lent.in_hand.saturating_sub(1);
      lent.ended = Instant::now();
    }
    if let Some(in_hand) = self.in_hand.get_mut(registration) {
      *in_hand = in_hand.saturating_sub(1);
    }
    if let Some(in_hand) = seat.and_then(|seat| self.seats_in_hand.get_mut(seat)) {
      *in_hand = in_hand.saturating_sub(1);
    }
  }
}

/// The registrations' lines.
#[derive(Default)]
pub struct Lines {
  counts: Mutex<Counts>,
  /// Told each time a request in hand ends, a waiting one leaves or the lines change, for the requests waiting.
  freed: Notify,
}

/// A request's places among its registration's requests in hand and its seat's, given back when it is dropped.
pub struct Pass {
  lines: Arc<Lines>,
  registration: String,
  seat: Option<String>,
  sent_as: Option<String>,
  /// Whether it holds its registration's lent node.
  watched: bool,
  beside: Option<usize>,
}

impl Pass {
  /// How many other requests its seat had in hand as it was let in, none where it took no seat.
  pub fn beside(&self) -> Option<usize> {
    self.beside
  }

  /// The name the request is sent under, `<name>@<node>` of the node its line chose: where it named a
  /// registration of several addresses alone, or was moved off the lent node; none where it goes as it named
  /// itself.
  pub fn sent_as(&self) -> Option<&str> {
    self.sent_as.as_deref()
  }
}

impl Drop for Pass {
  fn drop(&mut self) {
    {
      let mut counts = self.lines.counts.lock().unwrap();

      counts.give_back(&self.registration, self.seat.as_deref(), self.watched);
      counts.admit();
    }
    self.lines.freed.notify_waiters();
  }
}

// A request's place among the waiting ones, left when its caller goes before it picks its turn up; places taken
// for it and not picked up are given back.
struct Waiting<'a> {
  lines: &'a Lines,
  key: Key,
  let_in: bool,
}

impl Drop for Waiting<'_> {
  fn drop(&mut self) {
    if self.let_in {
      return;
    }
    {
      let mut counts = self.lines.counts.lock().unwrap();

      if let Some(waiter) = counts.waiting.remove(&self.key)
        && let Some(grant) = waiter.granted
      {
        counts.give_back(&waiter.registration, grant.seat.as_deref(), grant.lent.is_some());
      }
      counts.admit();
    }
    self.lines.freed.notify_waiters();
  }
}

impl Lines {
  /// Every registration's line as the registry now reads; a name it leaves out stands on no registration.
  pub fn know(&self, lines: HashMap<String, Line>) {
    {
      let mut counts = self.counts.lock().unwrap();

      counts.registered = lines;
      counts.lay();
      counts.admit();
    }
    self.freed.notify_waiters();
  }

  /// Every name the table now served holds an entry under.
  pub fn serve(&self, names: BTreeSet<String>) {
    {
      let mut counts = self.counts.lock().unwrap();

      counts.served = names;
      counts.lay();
      counts.admit();
    }
    self.freed.notify_waiters();
  }

  /// The registration a model name stands on, with the node it pins: the name's own, else, for
  /// `<name>@<node>`, its registration's.
  fn line_of(counts: &Counts, model: &str) -> Option<(String, Option<String>)> {
    if counts.lines.contains_key(model) {
      return Some((model.to_owned(), None));
    }

    let (name, node) = model.rsplit_once('@')?;

    counts.lines.contains_key(name).then(|| (name.to_owned(), Some(node.to_owned())))
  }

  /// A place for one request naming `model`, waited for until its registration and a seat have room, judged
  /// with every waiting request in their one order; none at once where the name stands on no registration.
  pub async fn enter(self: &Arc<Self>, model: &str) -> Option<Pass> {
    self.enter_as(model, Asker::Alone).await
  }

  /// `enter` for a request told apart by its asker.
  pub async fn enter_as(self: &Arc<Self>, model: &str, asker: Asker) -> Option<Pass> {
    let mut waiting = {
      let mut counts = self.counts.lock().unwrap();
      let (registration, pinned) = Lines::line_of(&counts, model)?;
      let ticket = counts.next_ticket;

      let key = (asker.rank(), ticket);

      counts.next_ticket += 1;
      counts.waiting.insert(
        key,
        Waiter {
          registration,
          pinned,
          asker,
          granted: None,
        },
      );
      counts.admit();
      Waiting {
        lines: self,
        key,
        let_in: false,
      }
    };

    loop {
      // Asked to be told before the grant is read, so one made between the two is never missed.
      let freed = self.freed.notified();
      let free_at = {
        let mut counts = self.counts.lock().unwrap();

        // A lent node free by time alone frees with nothing told.
        counts.admit();
        if counts.waiting.get(&waiting.key).is_some_and(|waiter| waiter.granted.is_some()) {
          let waiter = counts.waiting.remove(&waiting.key).expect("a granted request stands");
          let grant = waiter.granted.expect("granted");

          waiting.let_in = true;
          return Some(Pass {
            lines: Arc::clone(self),
            registration: waiter.registration,
            seat: grant.seat,
            sent_as: grant.sent_as,
            watched: grant.lent.is_some(),
            beside: grant.beside,
          });
        }
        counts
          .waiting
          .get(&waiting.key)
          .and_then(|waiter| counts.lent.get(&waiter.registration))
          .and_then(Lent::free_at)
      };

      match free_at {
        Some(free_at) => tokio::select! {
          () = freed => {}
          () = tokio::time::sleep_until(free_at) => {}
        },
        None => freed.await,
      }
    }
  }

  /// The wait of a request its engine answered busy, before it stands in its line again: until a request in hand
  /// ends or the lines change, or at most `wait`.
  pub async fn after_busy(&self, wait: Duration) {
    let freed = self.freed.notified();

    tokio::select! {
      () = freed => {}
      () = tokio::time::sleep(wait) => {}
    }
  }

  /// How many requests on a registration are in hand now.
  pub fn in_hand(&self, name: &str) -> usize {
    self.counts.lock().unwrap().in_hand.get(name).copied().unwrap_or_default()
  }

  /// How many requests on a seat are in hand now, of every registration counted under it.
  pub fn seat_in_hand(&self, seat: &str) -> usize {
    self.counts.lock().unwrap().seats_in_hand.get(seat).copied().unwrap_or_default()
  }

  /// How many requests on a registration wait their turn now.
  pub fn waiting(&self, name: &str) -> usize {
    let counts = self.counts.lock().unwrap();

    counts
      .waiting
      .values()
      .filter(|waiter| waiter.registration == name && waiter.granted.is_none())
      .count()
  }
}
