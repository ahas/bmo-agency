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
//! Every waiting request of every line is judged each time a count changes, and each that can go goes: the
//! urgent ones in the order they came, then the background ones ([`BACKGROUND_HEADER`]) in theirs, so among its
//! own kind a request is passed only by later ones taking a place it cannot use. A background request takes only
//! a seat with no request in hand, or on a registration of no seat here goes only while it has none, and waits
//! while an urgent one of its registration does. The waits keep no clock of their own. A request its engine
//! answered busy gives its places back and stands at the end of its line again.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use store::registry::{RegisteredAddress, Registration};
use tokio::sync::Notify;

/// The header a request names itself background work by, with the value `1`.
pub const BACKGROUND_HEADER: &str = "x-bmo-background";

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
  /// Its addresses in the registration's order; none for one naming a card service, whose door chooses its node.
  pub addresses: Vec<Address>,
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

      (
        registration.name.clone(),
        Line {
          most: most_of(registration.most_runs),
          addresses,
        },
      )
    })
    .collect()
}

// What a request let in holds: the seat it took, if any, and the name it is sent under where its line chose
// the node.
struct Grant {
  seat: Option<String>,
  sent_as: Option<String>,
}

struct Waiter {
  registration: String,
  /// The node a request naming `<name>@<node>` is pinned to.
  pinned: Option<String>,
  background: bool,
  /// Set once the request is let in, its places taken, until its caller picks it up.
  granted: Option<Grant>,
}

#[derive(Default)]
struct Counts {
  /// Each registration's line as the registry last read; a name it leaves out stands on no registration.
  lines: HashMap<String, Line>,
  /// Each registration's requests in hand now.
  in_hand: HashMap<String, usize>,
  /// Each seat's requests in hand now, of every registration counted under it.
  seats_in_hand: HashMap<String, usize>,
  /// Every waiting request by its ticket, the first come first.
  waiting: BTreeMap<u64, Waiter>,
  /// The ticket the next request to stand in a line takes.
  next_ticket: u64,
}

// Whether a waiting request can go now, with what it would take.
fn fits(
  lines: &HashMap<String, Line>,
  in_hand: &HashMap<String, usize>,
  seats_in_hand: &HashMap<String, usize>,
  waiter: &Waiter,
) -> Option<Grant> {
  let free = Grant {
    seat: None,
    sent_as: None,
  };
  // A registration gone from the registry while its request waited holds it back no longer.
  let Some(line) = lines.get(&waiter.registration) else {
    return Some(free);
  };
  let held = |seat: &str| seats_in_hand.get(seat).copied().unwrap_or_default();
  let room = |address: &&Address| {
    let most = if waiter.background { 1 } else { address.most.unwrap_or(usize::MAX) };

    held(&address.seat) < most
  };
  let registered = in_hand.get(&waiter.registration).copied().unwrap_or_default();
  let seatless = || (!waiter.background || registered == 0).then_some(free);

  if registered >= line.most.unwrap_or(usize::MAX) {
    return None;
  }
  match &waiter.pinned {
    Some(node) => match line.addresses.iter().find(|address| &address.node == node) {
      Some(address) => room(&address).then(|| Grant {
        seat: Some(address.seat.clone()),
        sent_as: None,
      }),
      // A node the line holds no address of, a card's among them, takes the registration's place alone.
      None => seatless(),
    },
    None if line.addresses.is_empty() => seatless(),
    None => {
      let chosen = line.addresses.iter().filter(room).min_by_key(|address| held(&address.seat))?;

      Some(Grant {
        seat: Some(chosen.seat.clone()),
        sent_as: (line.addresses.len() > 1).then(|| format!("{}@{}", waiter.registration, chosen.node)),
      })
    }
  }
}

impl Counts {
  // Every waiting request that can go now let in, the urgent ones before the background ones and each kind in
  // the order they came, each taking its places before the next is judged.
  fn admit(&mut self) {
    self.admit_kind(false, &BTreeSet::new());

    let urgent = self
      .waiting
      .values()
      .filter(|waiter| !waiter.background && waiter.granted.is_none())
      .map(|waiter| waiter.registration.clone())
      .collect();

    self.admit_kind(true, &urgent);
  }

  fn admit_kind(&mut self, background: bool, held_back: &BTreeSet<String>) {
    let Counts {
      lines,
      in_hand,
      seats_in_hand,
      waiting,
      ..
    } = self;

    let judged = waiting.values_mut().filter(|waiter| {
      waiter.background == background
        && waiter.granted.is_none()
        && !held_back.contains(&waiter.registration)
    });

    for waiter in judged {
      if let Some(grant) = fits(lines, in_hand, seats_in_hand, waiter) {
        *in_hand.entry(waiter.registration.clone()).or_default() += 1;
        if let Some(seat) = &grant.seat {
          *seats_in_hand.entry(seat.clone()).or_default() += 1;
        }
        waiter.granted = Some(grant);
      }
    }
  }

  fn give_back(&mut self, registration: &str, seat: Option<&str>) {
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
}

impl Pass {
  /// The name the request is sent under, `<name>@<node>` of the node its line chose, where it named a
  /// registration of several addresses alone; none where it goes as it named itself.
  pub fn sent_as(&self) -> Option<&str> {
    self.sent_as.as_deref()
  }
}

impl Drop for Pass {
  fn drop(&mut self) {
    {
      let mut counts = self.lines.counts.lock().unwrap();

      counts.give_back(&self.registration, self.seat.as_deref());
      counts.admit();
    }
    self.lines.freed.notify_waiters();
  }
}

// A request's place among the waiting ones, left when its caller goes before it picks its turn up; places taken
// for it and not picked up are given back.
struct Waiting<'a> {
  lines: &'a Lines,
  ticket: u64,
  let_in: bool,
}

impl Drop for Waiting<'_> {
  fn drop(&mut self) {
    if self.let_in {
      return;
    }
    {
      let mut counts = self.lines.counts.lock().unwrap();

      if let Some(waiter) = counts.waiting.remove(&self.ticket)
        && let Some(grant) = waiter.granted
      {
        counts.give_back(&waiter.registration, grant.seat.as_deref());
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

      counts.lines = lines;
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
  /// with every waiting request in the order they came; none at once where the name stands on no registration.
  pub async fn enter(self: &Arc<Self>, model: &str) -> Option<Pass> {
    self.stand(model, false).await
  }

  /// As [`Lines::enter`], for a request that waits for an empty seat behind every urgent one.
  pub async fn enter_background(self: &Arc<Self>, model: &str) -> Option<Pass> {
    self.stand(model, true).await
  }

  async fn stand(self: &Arc<Self>, model: &str, background: bool) -> Option<Pass> {
    let mut waiting = {
      let mut counts = self.counts.lock().unwrap();
      let (registration, pinned) = Lines::line_of(&counts, model)?;
      let ticket = counts.next_ticket;

      counts.next_ticket += 1;
      counts.waiting.insert(
        ticket,
        Waiter {
          registration,
          pinned,
          background,
          granted: None,
        },
      );
      counts.admit();
      Waiting {
        lines: self,
        ticket,
        let_in: false,
      }
    };

    loop {
      // Asked to be told before the grant is read, so one made between the two is never missed.
      let freed = self.freed.notified();
      {
        let mut counts = self.counts.lock().unwrap();

        if counts.waiting.get(&waiting.ticket).is_some_and(|waiter| waiter.granted.is_some()) {
          let waiter = counts.waiting.remove(&waiting.ticket).expect("a granted request stands");
          let grant = waiter.granted.expect("granted");

          waiting.let_in = true;
          return Some(Pass {
            lines: Arc::clone(self),
            registration: waiter.registration,
            seat: grant.seat,
            sent_as: grant.sent_as,
          });
        }
      }
      freed.await;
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
