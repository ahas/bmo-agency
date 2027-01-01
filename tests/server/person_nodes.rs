//! An account's node (docs/person-nodes.md, 「Which node is a person's」): its record, the supervisors and role runs
//! of the account placed there, the hub node it must be, a run's wait while the node's link is not heard, placed
//! again by the present records and ended where its supervisor was removed, and who reaches a node (「Who reaches
//! a node」).

use std::collections::HashMap;
use std::path::Path;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Duration;

use agency_server::Service;
use agency_server::config::Config;
use agency_server::places::Ground;
use agency_server::supervisor_run::run::placed;
use agent_session::SessionId;
use harness_providers::Machine;

use agency_server::peers::Asking;
use agency_server::peers::machines::{Machines, NodeKind, NodeRead, NodeRow};
use agency_server::person_nodes;
use agency_server::person_nodes::{
  ActingFor, Caller, NodeWait, Placement, RunPlaced, Waited, asker_placed, run_placed, supervisors_placed,
  until_placed, wait_bound_of,
};
use agency_server::places::AgentRow;
use agency_server::relations::Relations;
use agency_server::role_agents::composed_as;
use agency_server::watches::links::{link_heard, mark_place_on, place_cwd, place_node};

use crate::support::rows;
use crate::support::scratch::Scratch;

/// A node service keeping an SSH node, a hub node reserved for a service and a person's hub node.
struct TwoNodes;

impl Machines for TwoNodes {
  fn link_up<'a>(&'a self, _node: &'a str) -> Asking<'a, bool> {
    Box::pin(async { Ok(false) })
  }

  fn node_rows(&self) -> Asking<'_, Vec<NodeRow>> {
    let row = |node: &str, kind| NodeRow {
      node: node.into(),
      label: None,
      kind,
      state: "connected".into(),
      detail: None,
    };

    Box::pin(async move { Ok(vec![row("box", NodeKind::Ssh), row("pc-7", NodeKind::Hub)]) })
  }

  fn ssh_login<'a>(&'a self, _node: &'a str) -> Asking<'a, Option<Vec<String>>> {
    Box::pin(async { Ok(None) })
  }

  fn node_reads(&self) -> Asking<'_, Vec<NodeRead>> {
    let read = |name: &str, kind, role: Option<&str>| NodeRead {
      name: name.into(),
      label: name.into(),
      kind,
      role: role.map(str::to_owned),
      state: "connected".into(),
      checked_at: None,
    };

    Box::pin(async move {
      Ok(vec![
        read("box", NodeKind::Ssh, None),
        read("engine", NodeKind::Hub, Some("voice")),
        read("pc-7", NodeKind::Hub, None),
      ])
    })
  }
}

// A record's marks: co-owned and own, not the default.
fn marks(co_owned: bool, own: bool) -> person_nodes::Marks {
  person_nodes::Marks {
    co_owned,
    own,
    default: false,
  }
}

// "an account's nodes are set, kept one a node, listed and taken away"
#[tokio::test]
async fn an_account_s_nodes_are_set_kept_one_a_node_listed_and_taken_away() {
  let scratch = Scratch::new().await;
  let db = scratch.db();

  person_nodes::set(db, "7", "box", marks(false, false)).await.unwrap().unwrap();
  person_nodes::set(db, "7", "pc-7", marks(false, false)).await.unwrap().unwrap();

  let every = person_nodes::every(db).await.unwrap();

  assert_eq!(
    every
      .iter()
      .map(|one| (one.owner_account.as_str(), one.node.as_str()))
      .collect::<Vec<_>>(),
    [("7", "box"), ("7", "pc-7")],
    "an account stands on several nodes, one record each; setting another leaves the first standing"
  );
  assert_eq!(
    person_nodes::node_of(db, "7").await.unwrap().as_deref(),
    Some("account-7"),
    "an account's runs stand on its isolation node whatever its records name"
  );
  assert_eq!(
    person_nodes::pc_of(db, "7").await.unwrap().as_deref(),
    Some("pc-7"),
    "the newest record names the account's PC"
  );
  person_nodes::set(
    db,
    "7",
    "box",
    person_nodes::Marks {
      default: true,
      ..marks(false, false)
    },
  )
  .await
  .unwrap()
  .unwrap();
  assert_eq!(
    person_nodes::pc_of(db, "7").await.unwrap().as_deref(),
    Some("box"),
    "the default node is the account's PC, newer records or not"
  );
  person_nodes::set(
    db,
    "7",
    "pc-7",
    person_nodes::Marks {
      default: true,
      ..marks(false, false)
    },
  )
  .await
  .unwrap()
  .unwrap();
  assert_eq!(
    person_nodes::every(db)
      .await
      .unwrap()
      .iter()
      .filter(|one| one.is_default)
      .map(|one| one.node.as_str())
      .collect::<Vec<_>>(),
    ["pc-7"],
    "one default an account: marking another clears the first"
  );
  assert!(person_nodes::clear_one(db, "7", "pc-7").await.unwrap());
  assert!(!person_nodes::clear_one(db, "7", "pc-7").await.unwrap());
  assert_eq!(
    person_nodes::pc_of(db, "7").await.unwrap().as_deref(),
    Some("box"),
    "taking one node away leaves the account's PC its other"
  );
  assert_eq!(person_nodes::owners_of(db, "box").await.unwrap(), ["7"]);
  assert!(person_nodes::clear(db, "7").await.unwrap());
  assert!(!person_nodes::clear(db, "7").await.unwrap());
  assert_eq!(
    person_nodes::node_of(db, "7").await.unwrap().as_deref(),
    Some("account-7"),
    "an account with no record works on its isolation node"
  );
}

// "a node another account's record names is refused unless both records are shared"
#[tokio::test]
async fn a_node_another_account_s_record_names_is_refused_unless_both_records_are_shared() {
  let scratch = Scratch::new().await;
  let db = scratch.db();
  let taken = |by: &str| person_nodes::Taken {
    node: "pc-7".into(),
    by: by.into(),
  };

  person_nodes::set(db, "7", "pc-7", marks(false, false)).await.unwrap().unwrap();
  assert_eq!(
    person_nodes::set(db, "8", "pc-7", marks(true, false)).await.unwrap(),
    Err(taken("7")),
    "7's is not shared"
  );

  person_nodes::set(db, "7", "pc-7", marks(true, false)).await.unwrap().unwrap();
  assert_eq!(
    person_nodes::set(db, "8", "pc-7", marks(false, false)).await.unwrap(),
    Err(taken("7")),
    "8's is not shared"
  );
  person_nodes::set(db, "8", "pc-7", marks(true, false)).await.unwrap().unwrap();
  assert_eq!(
    person_nodes::set(db, "7", "pc-7", marks(false, false)).await.unwrap(),
    Err(taken("8")),
    "an account sharing a node cannot take it back to itself while another shares it"
  );

  let every = person_nodes::every(db).await.unwrap();

  assert_eq!(
    every
      .iter()
      .map(|one| (one.owner_account.as_str(), one.node.as_str(), one.co_owned))
      .collect::<Vec<_>>(),
    [("7", "pc-7", true), ("8", "pc-7", true)]
  );
  assert_eq!(person_nodes::owners_of(db, "pc-7").await.unwrap(), ["7", "8"]);
}

// "a record names any node the node service keeps that it reserves for no service, and its PC marks stand
// on a hub node alone"
#[tokio::test]
async fn a_record_names_any_kept_node_and_its_pc_marks_stand_on_a_hub_node_alone() {
  let unmarked = person_nodes::Marks::default();
  let owned = marks(false, true);
  let defaulted = person_nodes::Marks {
    co_owned: false,
    own: false,
    default: true,
  };

  // A member's record holds a hub node or a node reached over SSH alike: ownership is one rule for every account.
  assert_eq!(person_nodes::refusal(&TwoNodes, "pc-7", unmarked, false).await.unwrap(), None);
  assert_eq!(person_nodes::refusal(&TwoNodes, "box", unmarked, false).await.unwrap(), None);
  // The marks that name the PC stand where a hub link reaches it: an SSH node lends reach alone.
  assert_eq!(
    person_nodes::refusal(&TwoNodes, "box", owned, false).await.unwrap().as_deref(),
    Some(
      "box is no hub node, so it is no PC of the account: a record naming it carries neither `own` nor \
       `default`; name a hub node the console's node screen lists for that mark, or hold box unmarked"
    )
  );
  assert_eq!(
    person_nodes::refusal(&TwoNodes, "box", defaulted, false).await.unwrap().as_deref(),
    person_nodes::refusal(&TwoNodes, "box", owned, false).await.unwrap().as_deref(),
    "the default mark names the PC as the own mark does"
  );
  assert_eq!(person_nodes::refusal(&TwoNodes, "pc-7", owned, false).await.unwrap(), None);
  // A node reserved for a service is the administrator's account's alone to hold: a person holding one would
  // turn a platform machine into an owned node.
  assert_eq!(
    person_nodes::refusal(&TwoNodes, "engine", unmarked, false).await.unwrap().as_deref(),
    Some(
      "engine is reserved for voice, so it is no account's own machine: name another node; only a platform \
       administrator frees a reserved node"
    )
  );
  // The administrator's own machine is this one, so any kept node and any mark stands for that account.
  assert_eq!(person_nodes::refusal(&TwoNodes, "engine", unmarked, true).await.unwrap(), None);
  assert_eq!(person_nodes::refusal(&TwoNodes, "box", owned, true).await.unwrap(), None);
  assert_eq!(
    person_nodes::refusal(&TwoNodes, "gone", unmarked, false).await.unwrap().as_deref(),
    Some(
      "gone is no node the node service keeps: name one the console's node screen lists, or join the machine \
       to the hub first"
    )
  );
}

// "an account reaches the nodes its records name, and the administrator's account reaches the platform's
// shared nodes besides, in the node list's own order"
#[tokio::test]
async fn an_account_reaches_its_records_nodes_and_the_administrator_reaches_the_shared_ones_besides() {
  let scratch = Scratch::new().await;
  let db = scratch.db();

  person_nodes::set(db, "7", "box", marks(false, false)).await.unwrap().unwrap();
  person_nodes::set(db, "1", "pc-7", marks(false, false)).await.unwrap().unwrap();

  assert_eq!(person_nodes::reached(db, &TwoNodes, "7", false).await.unwrap(), ["box"]);
  assert_eq!(
    person_nodes::reached(db, &TwoNodes, "8", false).await.unwrap(),
    Vec::<String>::new(),
    "an account no record names reaches nothing of anyone's"
  );
  // The administrator reaches its own records' nodes and the shared ones besides, the reserved node among
  // them, in the node service's order; a node another account's record names stays that account's.
  assert_eq!(person_nodes::reached(db, &TwoNodes, "1", true).await.unwrap(), ["engine", "pc-7"]);
  assert_eq!(
    person_nodes::reached(db, &TwoNodes, "1", false).await.unwrap(),
    ["pc-7"],
    "without the administrator's account a plain account reaches its records alone"
  );

  person_nodes::clear(db, "7").await.unwrap();

  assert_eq!(
    person_nodes::reached(db, &TwoNodes, "1", true).await.unwrap(),
    ["box", "engine", "pc-7"],
    "a node whose last record went stands shared"
  );
}

// "a node a unit holds is the unit's, shared to nobody, until an account is designated onto it"
#[tokio::test]
async fn a_unit_s_node_is_shared_to_nobody_and_reached_only_by_its_designated_accounts() {
  let scratch = Scratch::new().await;
  let db = scratch.db();

  person_nodes::give_unit(db, 11, "box").await.unwrap().unwrap();
  person_nodes::set(db, "7", "box", marks(true, false)).await.unwrap().unwrap();

  assert_eq!(person_nodes::reached(db, &TwoNodes, "7", false).await.unwrap(), ["box"]);
  assert_eq!(
    person_nodes::reached(db, &TwoNodes, "1", true).await.unwrap(),
    ["engine", "pc-7"],
    "the administrator's shared reach skips a node a unit holds"
  );
}

// "every supervisor of an account stands on its isolation node, whoever's account it is, a PC holding no session, and
// one serving the platform stands here"
#[tokio::test]
async fn every_supervisor_of_an_account_stands_on_its_isolation_node_and_one_serving_the_platform_here() {
  let scratch = Scratch::new().await;
  let db = scratch.db();

  rows::supervisor(db, "u7", &[("owner_account", 7i64.into())]).await;
  rows::supervisor(db, "u8", &[("owner_account", 8i64.into())]).await;
  rows::supervisor(db, "u9", &[("owner_account", 9i64.into())]).await;
  rows::supervisor(db, "ops", &[("owner_account", 9i64.into()), ("serves_platform", 1i64.into())]).await;
  person_nodes::set(db, "7", "pc-7", marks(false, false)).await.unwrap().unwrap();

  let node =
    |name: &'static str| async move { AgentRow::supervisor_named(db, name).await.unwrap().unwrap().node };

  assert_eq!(node("u7").await.as_deref(), Some("account-7"), "a PC holds no session");
  assert_eq!(
    node("u8").await.as_deref(),
    Some("account-8"),
    "an account with no PC stands on its isolation node"
  );
  assert_eq!(node("u9").await.as_deref(), Some("account-9"), "every account is placed alike");
  assert_eq!(node("ops").await, None, "one serving the platform stands here");
  assert!(
    AgentRow::standing(db)
      .await
      .unwrap()
      .iter()
      .any(|row| row.name == "u7" && row.node.as_deref() == Some("account-7"))
  );
  assert_eq!(
    supervisors_placed(db).await.unwrap(),
    [
      ("ops".into(), None),
      ("u7".into(), Some("account-7".into())),
      ("u8".into(), Some("account-8".into())),
      ("u9".into(), Some("account-9".into())),
    ]
  );
}

// "a role run stands on its seat's account's node, whoever's account it is, and a run on the deployment's own seat
// stands here"
#[tokio::test]
async fn a_role_run_stands_on_its_seat_s_account_s_node_and_one_on_the_deployment_s_own_stands_here() {
  let scratch = Scratch::new().await;
  let db = scratch.db();

  for (name, account) in [
    ("coder-07", Some(7i64)),
    ("coder-08", Some(8)),
    ("coder-09", Some(9)),
    ("coder-01", None),
  ] {
    scratch
      .run(
        r#"INSERT INTO "role_agents" ("name", "role", "owner_account") VALUES ($1, 'coder', $2)"#,
        vec![name.into(), account.into()],
      )
      .await;
  }
  person_nodes::set(db, "7", "pc-7", marks(false, false)).await.unwrap().unwrap();

  let placed = |seat: &'static str| composed_as(seat.to_owned(), run_placed(db, Some("coder"), "/work"));
  let on = |account: Option<&str>, node: Option<&str>| RunPlaced {
    account: account.map(str::to_owned),
    node: node.map(str::to_owned),
  };

  assert_eq!(placed("coder-07").await.unwrap(), on(Some("7"), Some("account-7")));
  assert_eq!(placed("coder-08").await.unwrap(), on(Some("8"), Some("account-8")));
  assert_eq!(
    placed("coder-09").await.unwrap(),
    on(Some("9"), Some("account-9")),
    "every account's seat follows its account to its isolation node"
  );
  assert_eq!(placed("coder-01").await.unwrap(), on(None, None));

  // A job stands where its worker does, whatever its seat's account, and a seat of an account the relations answer
  // a platform administrator may work in this machine's own space, the platform's; a member's may not.
  let seat =
    |name: &'static str| async move { agency_server::role_agents::named(db, name).await.unwrap().unwrap() };

  assert_eq!(seat("coder-09").await.foreign_here(true), None);
  assert!(seat("coder-08").await.foreign_here(false).is_some());
  assert_eq!(
    run_placed(db, Some("coder"), "/work").await.unwrap(),
    on(None, None),
    "a run on no seat stands here"
  );
}

#[tokio::test]
async fn a_run_a_supervisor_asks_on_no_seat_is_its_account_s_on_that_account_s_node() {
  let scratch = Scratch::new().await;
  let db = scratch.db();

  for (name, account, serves_platform) in
    [("owned", Some(7i64), 0i64), ("platform", Some(8), 1), ("unowned", None, 0)]
  {
    scratch
      .run(
        r#"INSERT INTO "supervisors"
             ("name", "session_scope", "prompt_shape", "owner_account", "serves_platform", "created_at", "updated_at")
           VALUES ($1, 'room', 'supervisor', $2, $3, 0, 0)"#,
        vec![name.into(), account.into(), serves_platform.into()],
      )
      .await;
  }

  let of = |account: &str| RunPlaced {
    account: Some(account.into()),
    node: Some(format!("account-{account}")),
  };

  assert_eq!(asker_placed(db, "owned").await.unwrap(), of("7"));
  assert_eq!(
    asker_placed(db, "platform").await.unwrap(),
    of("8"),
    "a run is no supervisor's own program"
  );
  assert_eq!(asker_placed(db, "unowned").await.unwrap(), RunPlaced::default());
  assert_eq!(asker_placed(db, "nobody").await.unwrap(), RunPlaced::default());
}

// "a node's link is heard while it is connected and spoke within twenty seconds"
#[test]
fn a_node_s_link_is_heard_while_it_is_connected_and_spoke_within_twenty_seconds() {
  let data = tempfile::tempdir().unwrap();
  let state = |body: String| {
    std::fs::create_dir_all(data.path().join("nodes/pc-7")).unwrap();
    std::fs::write(data.path().join("nodes/pc-7/link-state.json"), body).unwrap();
  };
  let now = chrono::Utc::now().timestamp_millis();

  assert!(!link_heard(data.path(), "pc-7"), "a node whose link wrote nothing is not heard");
  let link = std::process::id();

  state(format!(r#"{{"state": "connected", "heard": {now}, "pid": {link}}}"#));
  assert!(link_heard(data.path(), "pc-7"));
  state(format!(r#"{{"state": "connected", "heard": {}, "pid": {link}}}"#, now - 60_000));
  assert!(!link_heard(data.path(), "pc-7"));
  state(format!(r#"{{"state": "dropped", "heard": {now}, "pid": {link}}}"#));
  assert!(!link_heard(data.path(), "pc-7"));

  // A link killed before it could say so.
  let mut ended = std::process::Command::new("true").spawn().unwrap();
  let gone = ended.id();

  ended.wait().unwrap();
  state(format!(r#"{{"state": "connected", "heard": {now}, "pid": {gone}}}"#));
  assert!(!link_heard(data.path(), "pc-7"), "a link whose process ended is not heard");
}

/// A run's wait as a test drives it: the node heard where `heard` says so, the placements it reads in turn, the
/// last standing once the rest are read, a stop standing from the ask `stop_at` names on, and what it was told.
struct Driven<Heard> {
  heard: Heard,
  placements: Vec<Placement>,
  read: u32,
  stop_at: Option<u32>,
  asked: u32,
  told: Vec<Option<String>>,
}

impl<Heard: Fn(&str) -> bool + Sync> Driven<Heard> {
  fn new(heard: Heard, placements: Vec<Placement>) -> Self {
    Self {
      heard,
      placements,
      read: 0,
      stop_at: None,
      asked: 0,
      told: Vec::new(),
    }
  }
}

impl<Heard: Fn(&str) -> bool + Send + Sync> NodeWait for Driven<Heard> {
  fn heard(&self, node: &str) -> bool {
    (self.heard)(node)
  }

  async fn present(&mut self) -> Result<Placement, agency_server::Refusal> {
    self.read += 1;

    Ok(if self.placements.len() > 1 {
      self.placements.remove(0)
    } else {
      self.placements[0].clone()
    })
  }

  async fn stopped(&mut self) -> bool {
    self.asked += 1;
    self.stop_at.is_some_and(|at| self.asked >= at)
  }

  async fn told(&mut self, waiting: Option<(&str, i64)>) {
    self.told.push(waiting.map(|(node, _)| node.to_owned()));
  }
}

const EVERY: Duration = Duration::from_secs(5);
const BOUND: Duration = Duration::from_secs(3600);

// "a run waits, asking again, until its node is heard, and goes on at once where it is"
#[tokio::test(start_paused = true)]
async fn a_run_waits_asking_again_until_its_node_is_heard_and_goes_on_at_once_where_it_is() {
  let pc = || Some("pc-7".to_owned());
  let asked = AtomicU32::new(0);
  let mut waiting =
    Driven::new(|_: &str| asked.fetch_add(1, Ordering::SeqCst) >= 3, vec![Placement::On(pc())]);

  assert_eq!(until_placed("chat:1:1", pc(), &mut waiting, EVERY, BOUND).await, Waited::On(pc()));
  assert_eq!(asked.load(Ordering::SeqCst), 4);
  assert_eq!(waiting.told, [pc(), None], "the wait is told as it begins and cleared as it ends");

  let mut heard = Driven::new(|_: &str| true, vec![Placement::Gone]);

  assert_eq!(until_placed("chat:1:2", pc(), &mut heard, EVERY, BOUND).await, Waited::On(pc()));
  assert_eq!(heard.read, 0, "a run on a node heard from goes on without reading again");
  assert!(heard.told.is_empty(), "a run that never waited is told nothing");

  let mut here = Driven::new(|_: &str| false, vec![Placement::Gone]);

  assert_eq!(
    until_placed("chat:1:3", None, &mut here, EVERY, BOUND).await,
    Waited::On(None),
    "a run on this machine waits on nothing"
  );
}

// "a run waiting on a node its account's record no longer names is placed by the present record, and one whose
// supervisor was removed waits no more"
#[tokio::test(start_paused = true)]
async fn a_run_waiting_on_a_node_no_record_names_is_placed_again_and_one_whose_supervisor_went_waits_no_more()
 {
  let mut moved = Driven::new(
    |node: &str| node == "account-7",
    vec![Placement::On(Some("pc-7".to_owned())), Placement::On(Some("account-7".to_owned()))],
  );

  assert_eq!(
    until_placed("chat:1:1", Some("pc-7".to_owned()), &mut moved, EVERY, BOUND).await,
    Waited::On(Some("account-7".to_owned()))
  );

  let mut removed = Driven::new(|_: &str| false, vec![Placement::Gone]);

  assert_eq!(
    until_placed("chat:1:2", Some("pc-7".to_owned()), &mut removed, EVERY, BOUND).await,
    Waited::Gone
  );
  assert_eq!(removed.told, [Some("pc-7".to_owned()), None]);
}

// "a stop standing over a waiting run ends its wait at the next ask"
#[tokio::test(start_paused = true)]
async fn a_stop_standing_over_a_waiting_run_ends_its_wait_at_the_next_ask() {
  let mut stopped = Driven::new(|_: &str| false, vec![Placement::On(Some("pc-7".to_owned()))]);

  stopped.stop_at = Some(3);

  assert_eq!(
    until_placed("chat:1:1", Some("pc-7".to_owned()), &mut stopped, EVERY, BOUND).await,
    Waited::Stopped
  );
  assert_eq!(stopped.read, 2, "the placement is read no more once the stop is seen");
  assert_eq!(stopped.told, [Some("pc-7".to_owned()), None]);
}

// "a run waits on its node no longer than its bound, the reason naming the node and how long"
#[tokio::test(start_paused = true)]
async fn a_run_waits_on_its_node_no_longer_than_its_bound_the_reason_naming_the_node_and_how_long() {
  let mut unheard = Driven::new(|_: &str| false, vec![Placement::On(Some("pc-7".to_owned()))]);
  let began = tokio::time::Instant::now();
  let waited =
    until_placed("chat:1:1", Some("pc-7".to_owned()), &mut unheard, EVERY, Duration::from_secs(600)).await;

  assert_eq!(
    waited,
    Waited::Overdue(
      "pc-7's link was not heard for 10 minutes, so the send ends without starting".to_owned()
    )
  );
  assert_eq!(began.elapsed(), Duration::from_secs(600));
  assert_eq!(unheard.told, [Some("pc-7".to_owned()), None]);
}

#[tokio::test(start_paused = true)]
async fn a_live_talk_s_send_waits_on_its_node_a_minute_alone() {
  assert_eq!(wait_bound_of("u7"), Duration::from_secs(600));
  assert_eq!(wait_bound_of("own-7_u7"), Duration::from_secs(600));

  let mut unheard = Driven::new(|_: &str| false, vec![Placement::On(Some("account-7".to_owned()))]);
  let began = tokio::time::Instant::now();
  let bound = wait_bound_of("live-7_u7");
  let waited = until_placed("chat:1:1", Some("account-7".to_owned()), &mut unheard, EVERY, bound).await;

  assert!(matches!(waited, Waited::Overdue(_)), "{waited:?}");
  assert_eq!(began.elapsed(), Duration::from_secs(60));
}

// "a waiting run's placement is read from the present records: a supervisor whose account's record went stands on
// its isolation node and a removed one nowhere, and a role run's place of the account is marked again"
#[tokio::test]
async fn a_waiting_run_s_placement_is_read_from_the_present_records_and_a_role_run_s_place_is_marked_again()
{
  let scratch = Scratch::new().await;
  let db = scratch.db();
  let home = tempfile::tempdir().unwrap();
  let variables: HashMap<String, String> = HashMap::new();
  let service = Service::new(db.clone(), Config::read(|name| variables.get(name).cloned()).unwrap());
  let machine = Machine::with_env(
    [("HOME".to_owned(), home.path().to_string_lossy().into_owned())],
    home.path().join("data"),
  );
  let ground = Ground::new(&service, &machine, None);
  let node = |agent: &'static str| {
    let ground = &ground;

    async move { placed(ground, agent).await.unwrap().map(|(_, node)| node) }
  };

  rows::supervisor(db, "u7", &[("owner_account", 7i64.into())]).await;
  person_nodes::set(db, "7", "pc-7", marks(false, false)).await.unwrap().unwrap();

  let session = SessionId("coder@apart:3".to_owned());
  let name = agency_server::apart_places::place_name(&session);
  let place = ground.roots.place(&name);

  agency_server::apart_places::mark(&ground, &name, &session, Some("7")).unwrap();
  mark_place_on(&place, Some("pc-7"), "/work").unwrap();

  // A place marked on the PC before is marked again on the isolation node, where the account's runs stand now.
  assert_eq!(node("u7").await, Some(Some("account-7".to_owned())));
  assert_eq!(
    placed(&ground, &name).await.unwrap().map(|(_, node)| node),
    Some(Some("account-7".to_owned()))
  );

  person_nodes::clear(db, "7").await.unwrap();

  assert_eq!(node("u7").await, Some(Some("account-7".to_owned())));
  assert_eq!(
    placed(&ground, &name).await.unwrap().map(|(_, node)| node),
    Some(Some("account-7".to_owned()))
  );
  assert_eq!(
    (place_node(&place).as_deref(), place_cwd(&place).as_deref()),
    (Some("account-7"), Some("/work")),
    "the role run's place is marked with the node it stands on now"
  );

  scratch.run(r#"DELETE FROM "supervisors" WHERE "name" = 'u7'"#, vec![]).await;

  assert_eq!(node("u7").await, None, "a removed supervisor stands nowhere");
}

async fn seven_and_nine_share_a_node(scratch: &Scratch) {
  let db = scratch.db();

  rows::supervisor(db, "u7", &[("owner_account", 7i64.into())]).await;
  rows::supervisor(db, "u9", &[("owner_account", 9i64.into())]).await;
  for (name, account) in [("coder-07", Some(7i64)), ("coder-01", None)] {
    scratch
      .run(
        r#"INSERT INTO "role_agents" ("name", "role", "owner_account") VALUES ($1, 'coder', $2)"#,
        vec![name.into(), account.into()],
      )
      .await;
  }
  scratch
    .run(
      r#"INSERT INTO "role_slot_requests" ("token", "request_key", "owner", "source", "role", "path", "provider",
           "model", "effort", "capacity", "state", "enqueued_at", "class", "seat")
         VALUES ('seven', 'seven', 'u7', 'job', 'coder', '/work/seven/', 'p', 'm', '', 1, 'active', 0,
           'foreground', 'coder-07')"#,
      vec![],
    )
    .await;
  person_nodes::set(db, "7", "pc-7", marks(true, false)).await.unwrap().unwrap();
  person_nodes::set(db, "9", "pc-7", marks(true, false)).await.unwrap().unwrap();
  scratch
    .run(
      r#"INSERT INTO "node_workplaces" ("node", "root", "home", "state", "created_at", "updated_at")
         VALUES ('pc-7', '~/node-root', '/home/tester', 'ready', 0, 0)"#,
      vec![],
    )
    .await;
}

async fn a_unit_s_seat_acts_for_its_unit(scratch: &Scratch, data: &Path, relations: &Relations) {
  let db = scratch.db();
  // A seat filed under an organisation unit answers that unit, so its runs are handed the unit's secret space
  // (docs/accounts.md, 「The secret store」); an account's row names no unit.
  scratch
    .run(
      r#"INSERT INTO "role_agents" ("name", "role", "owner_unit") VALUES ('coder-unit', 'coder', 5)"#,
      vec![],
    )
    .await;
  let acts_as = |agent: &'static str| {
    let data = data.to_owned();

    async move {
      person_nodes::acting_for(
        db,
        &data,
        Caller {
          agent,
          role: None,
          checkout: None,
        },
        Some(relations),
      )
      .await
      .unwrap()
    }
  };

  let acting = acts_as("coder-unit").await;

  assert!(!acting.administrator, "a unit's seat holds no grant of its own");
  assert_eq!(acting.unit, Some(5), "{acting:?}");

  assert_eq!(acts_as("u7").await.unit, None, "an account's agent names no unit");

  // The grants a record holds follow the same judgement.
  let acting = |administrator| ActingFor {
    account: None,
    administrator,
    unit: None,
    platform: false,
  };

  assert_eq!(acting(false).grants(), Vec::<String>::new());
  assert_eq!(acting(true).grants(), ["node.admin", "platform.payment"]);
}

// "an account's caller reaches its own account's nodes alone, and the grant of a platform administrator's supervisor
// the shared nodes and the nodes its account owns"
#[tokio::test]
async fn an_account_s_caller_reaches_its_own_account_s_nodes_and_the_administrator_s_grant_the_shared_ones_and_its_own()
 {
  let scratch = Scratch::new().await;
  let db = scratch.db();
  let data = tempfile::tempdir().unwrap();
  let stub = crate::support::relations::Stub::new().await;
  let relations = &stub.admin(9).relations();

  seven_and_nine_share_a_node(&scratch).await;

  let access = |node: &'static str, agent: &'static str, role: Option<&'static str>, checkout| {
    let data = data.path().to_owned();

    async move {
      person_nodes::access(
        db,
        &data,
        node,
        Caller {
          agent,
          role,
          checkout,
        },
        relations,
      )
      .await
      .unwrap()
    }
  };

  let own = access("pc-7", "u7", None, None).await;

  assert_eq!(own.owners, ["7", "9"]);
  assert_eq!(own.machine_owner, None, "two co-owners, neither marking it its own machine");
  assert_eq!(own.account.as_deref(), Some("7"));
  assert!(own.reaches && !own.administrator);
  // Its account shares the node, so the tool runs its command inside its account's root there.
  assert_eq!(own.root.as_deref(), Some("/home/tester/node-root/accounts/7"));
  assert_eq!(
    access("pc-8", "u7", None, None).await.root,
    None,
    "no root on a node its account does not share"
  );
  assert!(!access("pc-8", "u7", None, None).await.reaches, "another node is not its account's");

  // A node no record names is a shared node, the platform's own, which the grant of a supervisor of an account the
  // relations answer a platform administrator reaches.
  let shared = access("pc-8", "u9", None, None).await;

  assert!(shared.owners.is_empty() && shared.shared && shared.units.is_empty());
  assert_eq!(shared.machine_owner, None, "a shared node is no account's machine");
  assert!(shared.administrator && shared.reaches);
  assert_eq!(shared.account.as_deref(), Some("9"));

  // A caller of no row the store holds acts for no account and holds no grant.
  let nobody = access("pc-8", "bmo", None, None).await;

  assert!(nobody.account.is_none() && !nobody.administrator && !nobody.reaches);

  // The grant reaches an owned node only where the administrator's account is among its owners.
  assert!(
    access("pc-7", "u9", None, None).await.reaches,
    "the administrator's account co-owns pc-7"
  );
  person_nodes::set(db, "8", "pc-6", marks(false, true)).await.unwrap().unwrap();
  let another = access("pc-6", "u9", None, None).await;

  assert!(
    another.administrator && !another.shared && !another.reaches,
    "another person's machine: {another:?}"
  );
  assert_eq!(another.machine_owner.as_deref(), Some("8"), "the one account owning it");

  // A co-owned node one of its accounts marks its own machine belongs to that account, whoever calls.
  person_nodes::set(db, "9", "pc-5", marks(true, true)).await.unwrap().unwrap();
  person_nodes::set(db, "7", "pc-5", marks(true, false)).await.unwrap().unwrap();
  let designated = access("pc-5", "u7", None, None).await;

  assert_eq!(designated.owners, ["7", "9"]);
  assert!(designated.reaches);
  assert_eq!(designated.machine_owner.as_deref(), Some("9"), "the account whose own machine it is");

  // A node a unit holds is owned, by the accounts designated onto it alone; the grant reaches it no more.
  person_nodes::give_unit(db, 5, "unit-box").await.unwrap().unwrap();
  let held = access("unit-box", "u9", None, None).await;

  assert_eq!((held.shared, held.units.as_slice(), held.reaches), (false, &[5i64][..], false));
  person_nodes::set(db, "7", "unit-box", marks(false, false)).await.unwrap().unwrap();
  assert!(access("unit-box", "u7", None, None).await.reaches, "an account designated onto it");
  assert!(!access("unit-box", "u9", None, None).await.reaches);
  assert_eq!(
    person_nodes::give_unit(db, 5, "pc-6").await.unwrap(),
    Err(person_nodes::Taken {
      node: "pc-6".into(),
      by: "8".into()
    }),
    "a person's own machine is no unit's"
  );

  // An isolation node is owned by the account it is named for, and reached by its callers alone.
  let isolated = access("account-7", "u7", None, None).await;

  assert_eq!(isolated.owners, ["7"]);
  assert_eq!(isolated.machine_owner.as_deref(), Some("7"));
  assert!(isolated.reaches);
  assert_eq!(isolated.root, None, "an isolation node is its account's alone");
  assert!(!access("account-8", "u7", None, None).await.reaches, "another account's isolation node");

  // A role agent is read by its name, and a run holding no agent's name by the seat at its role and folder.
  assert_eq!(access("pc-7", "coder-07", None, None).await.account.as_deref(), Some("7"));
  // A role agent or a seat's run of no account is the deployment's own, yet holds no grant and owns no node.
  let unowned = access("pc-8", "coder-01", None, None).await;

  assert!(unowned.account.is_none() && !unowned.administrator && !unowned.reaches);
  assert_eq!(
    access("pc-8", "worker", Some("coder"), Some("/work/seven")).await.account.as_deref(),
    Some("7")
  );
  assert!(!access("pc-8", "worker", Some("coder"), Some("/work/seven")).await.reaches);
  assert!(!access("pc-8", "worker", Some("coder"), Some("/work/other")).await.reaches);

  a_unit_s_seat_acts_for_its_unit(&scratch, data.path(), relations).await;
}

// "a role session's send runs as the seat of the slot it was started on, one asked with no path among them"
#[tokio::test(flavor = "multi_thread")]
async fn a_role_session_s_send_runs_as_the_seat_of_its_slot_one_asked_with_no_path_among_them() {
  use agency_server::order_run::dispatch;
  use agency_server::order_run::dispatch::{Asked, Wanted};
  use agency_server::role_agents::session_seat;

  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let ground = crate::support::grounds::seeded(scratch.db(), home.path()).await;
  let db = &ground.db;

  crate::support::grounds::deepseek_balance(&ground, 5.0).await;

  let asked = Asked {
    request_key: "test:pathless".into(),
    owner: "owner:pathless".into(),
    wanted: Wanted {
      role: "worker",
      path: None,
      fixed: None,
      agent: None,
    },
    ..Asked::default()
  };
  let held = dispatch::enqueue(&ground, &asked, "job", async |_, _| Ok(())).await.unwrap();
  let active = dispatch::acquire(&ground, &held).await.unwrap().expect("let in");
  let seat = active.seat.clone().expect("seated");
  let folder = "/agents/worker";

  scratch
    .run(
      r#"UPDATE "role_agents" SET "owner_account" = '7' WHERE "name" = $1"#,
      vec![seat.clone().into()],
    )
    .await;
  person_nodes::set(db, "7", "pc-7", marks(false, false)).await.unwrap().unwrap();
  dispatch::bind_session(db, &ground.events, &active.token, "worker@run:1").await.unwrap();

  assert_eq!(
    run_placed(db, Some("worker"), folder).await.unwrap(),
    RunPlaced::default(),
    "a slot asked with no path is found at no folder"
  );
  assert_eq!(session_seat(db, "worker@run:1").await.unwrap(), Some(seat.clone()));
  assert_eq!(
    session_seat(db, "worker@run:2").await.unwrap(),
    None,
    "a session no slot was started on"
  );
  assert_eq!(
    composed_as(seat, run_placed(db, Some("worker"), folder)).await.unwrap(),
    RunPlaced {
      account: Some("7".into()),
      node: Some("account-7".into()),
    },
    "run as its slot's seat, the send stands on that seat's account's isolation node"
  );
}

// "who may set a record is the node's: a unit's node takes its own people on its heads' call, an owned node another
// account on its owners' call, a shared node its first owner on the platform's, the administrator judged as a person"
#[test]
fn who_may_set_a_record_is_the_node_s_and_the_administrator_is_judged_as_the_person_it_is() {
  use person_nodes::{Held, SetRefused, Setter, may_set};

  let admin = Setter::Person {
    person: 1,
    administrator: true,
  };
  let member = |person| Setter::Person {
    person,
    administrator: false,
  };
  let records =
    |rows: &[(&str, bool)]| rows.iter().map(|(owner, own)| ((*owner).to_owned(), *own)).collect::<Vec<_>>();

  // A shared node takes its first owner on the platform's call alone: this machine to the administrator's account.
  let none = records(&[]);
  let shared = Held {
    node: "box",
    units: &[],
    records: &none,
  };

  assert_eq!(may_set(admin, "1", &shared, &[], false), Ok(()));
  assert_eq!(may_set(Setter::Deployment, "7", &shared, &[], false), Ok(()));
  assert_eq!(
    may_set(member(7), "7", &shared, &[], false),
    Err(SetRefused::Shared { node: "box".into() })
  );

  // A person's own machine takes another account on its own owner's call alone, the administrator's included.
  let own = records(&[("60", true)]);
  let machine = Held {
    node: "u4",
    units: &[],
    records: &own,
  };

  assert_eq!(
    may_set(admin, "1", &machine, &[], false),
    Err(SetRefused::OwnMachine {
      node: "u4".into(),
      owner: "60".into()
    })
  );
  assert!(may_set(Setter::Deployment, "8", &machine, &[], false).is_err());
  assert_eq!(may_set(member(60), "8", &machine, &[], false), Ok(()));
  assert_eq!(
    may_set(Setter::Deployment, "60", &machine, &[], false),
    Ok(()),
    "its own record is its own"
  );

  // A node accounts own by designation takes another on an owner's call or the deployment's.
  let co = records(&[("56", false), ("65", false)]);
  let pc = Held {
    node: "pc",
    units: &[],
    records: &co,
  };

  assert_eq!(may_set(member(65), "8", &pc, &[], false), Ok(()));
  assert_eq!(may_set(Setter::Deployment, "8", &pc, &[], false), Ok(()));
  assert_eq!(
    may_set(admin, "8", &pc, &[], false),
    Err(SetRefused::NotOwner {
      node: "pc".into(),
      owners: vec!["56".into(), "65".into()],
      person: 1
    }),
    "the administrator owns no node by being one"
  );

  // No account designates itself onto a node it does not own, co-owned records or not.
  let co_owned = records(&[("56", false)]);
  let joined = Held {
    node: "pc",
    units: &[],
    records: &co_owned,
  };

  assert!(matches!(
    may_set(member(8), "8", &joined, &[], false),
    Err(SetRefused::NotOwner { person: 8, .. })
  ));
  assert_eq!(
    may_set(member(56), "56", &joined, &[], false),
    Ok(()),
    "its own record it already holds"
  );

  // A record is taken away by its account, the own machine's owner, a holding unit's head or the deployment.
  use person_nodes::may_clear;

  assert_eq!(may_clear(member(65), "65", Some(&pc), false), Ok(()));
  assert!(
    may_clear(member(65), "56", Some(&pc), false).is_err(),
    "a co-owner takes no other's record"
  );
  assert!(
    may_clear(admin, "60", Some(&machine), false).is_err(),
    "the administrator holds nothing by being one"
  );
  assert_eq!(may_clear(member(60), "8", Some(&machine), false), Ok(()));
  assert_eq!(may_clear(Setter::Deployment, "60", Some(&machine), false), Ok(()));
  assert!(may_clear(admin, "1", None, false).is_ok() && may_clear(admin, "7", None, false).is_err());

  // A unit's node takes the unit's own people alone, on a head's call or the deployment's.
  let held = Held {
    node: "rack",
    units: &[5],
    records: &none,
  };

  assert!(matches!(
    may_set(Setter::Deployment, "7", &held, &[2], false),
    Err(SetRefused::NotInUnit { .. })
  ));
  assert_eq!(may_set(Setter::Deployment, "7", &held, &[2, 5], false), Ok(()));
  assert_eq!(may_set(member(9), "7", &held, &[5], true), Ok(()));
  assert!(matches!(
    may_set(admin, "1", &held, &[5], false),
    Err(SetRefused::NotHead { person: 1, .. })
  ));
  assert_eq!(may_clear(member(9), "7", Some(&held), true), Ok(()));
  assert!(may_clear(admin, "7", Some(&held), false).is_err());
  assert!(
    matches!(may_set(admin, "1", &held, &[], true), Err(SetRefused::NotInUnit { .. })),
    "the administrator's account stands on a unit's node only where the unit is its own"
  );
}

// "an agent stands on an owned node its account owns, one of no account on the administrator's account's, and a shared
// node takes none"
#[test]
fn an_agent_stands_on_an_owned_node_of_its_account_and_a_shared_node_takes_none() {
  let owners = |names: &[&str]| names.iter().map(|name| (*name).to_owned()).collect::<Vec<_>>();

  assert!(
    person_nodes::home_refused("n3", &[], None, Some("1"))
      .unwrap()
      .starts_with("n3 is a shared node")
  );
  assert!(person_nodes::home_refused("n3", &[], Some("7"), None).is_some());
  assert_eq!(person_nodes::home_refused("this-machine", &owners(&["1"]), None, Some("1")), None);
  assert_eq!(person_nodes::home_refused("pc-7", &owners(&["1", "7"]), Some("7"), None), None);
  assert!(
    person_nodes::home_refused("u4", &owners(&["60"]), None, Some("1")).is_some(),
    "another's PC"
  );
  assert!(person_nodes::home_refused("u4", &owners(&["60"]), Some("7"), None).is_some());
}
