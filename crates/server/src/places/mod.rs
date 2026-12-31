//! The places agency's server stands in herdr (docs/agent-control.md, 「One standing pane per supervisor」,
//! 「Which agents are resident」): every supervisor's head, the workbenches, a checkout's folder trusted and
//! its dev server, the nodes' workspaces, the runs' leftovers swept, a renamed checkout's folder moved, a renamed repository brought to its new name and the grown
//! support checkouts settled, stood as the process starts, as it attaches to herdr and on their clocks. A run
//! of a role stands its own program in a place of its own when its send goes out, and nothing here stands one
//! ahead of it.
//!
//! What an agent's program is stays its send's: a head stood here is answered whatever the place holds once
//! the door has written a program into it (docs/agent-control.md, 「One standing pane per supervisor」).

pub mod base_mains;
pub mod branch;
pub mod branch_clashes;
pub mod checkouts;
pub mod claims;
pub mod dev;
pub mod gate_places;
mod ground;
pub mod heads;
pub mod home;
pub mod idle_supports;
pub mod job_trees;
pub mod loan_branch;
pub mod locks;
pub mod nodes;
pub mod process_table;
pub mod renames;
pub mod staleness;
pub mod trust;
pub mod workspace;

use std::sync::Arc;
use std::time::{Duration, Instant};

use self::claims::PaneClaims;
pub use self::ground::{
  AgentRow, DEPLOY_VARIABLE, Ground, HANDED_AS_FILES, VERBS_BINARY, checkout_key, checkout_of_key,
  file_variable, hand_as_files, machine_code_root, node_herdr_ceiling, secret_file, token_or_file,
};
use self::locks::{agent_lock_path, try_hold};
use self::nodes::NodeList;
use crate::clock::{every, paced};
use crate::door::place_run::goes_on;
use crate::hooks::HookPoint;
use crate::lines::place::Place;
use crate::notice_settings::{self, BACKGROUND_MEMORY_PERCENT, BACKGROUND_PROCESSOR_PERCENT};
use crate::now_ms;
use crate::watches::links::{self, Systemd};
use crate::watches::processors::Binder;
use crate::watches::{disk, memory};
use policy::background_disk::BACKGROUND_DISK;
use policy::background_memory::BACKGROUND_MEMORY;
use policy::background_processors::BACKGROUND_PROCESSORS;

/// The point a room's title is asked at (docs/api.md, 「Hooks」): the consumer that owns the room answers
/// its title for its chat id. The default answers none.
pub struct RoomTitle;

impl HookPoint for RoomTitle {
  type Ask = i64;
  type Answer = Option<String>;
  const NAME: &'static str = "room-title";

  fn default_answer(_chat_id: i64) -> Option<String> {
    None
  }
}

crate::wired!(RoomTitle);

// How often the heads are stood again, a renamed checkout moved, and what an ended run left swept
// (docs/run-groups.md); and how often the node service's list is read for the nodes' workspaces and the
// links brought to the store.
const HEADS_PASS: Duration = Duration::from_secs(10 * 60);
// How often every idle base's main is brought up to its remote's, the remote fetched first
// (docs/worker-slots.md, 「The base checkout's main brought up to the remote's」).
const BASE_MAINS_PASS: Duration = Duration::from_secs(10 * 60);
const SERVERS_PASS: Duration = Duration::from_secs(10 * 60);
const NODES_PASS: Duration = Duration::from_secs(60);
const LINKS_PASS: Duration = Duration::from_secs(60);
/// How soon the links are settled again while an isolation node's setup is under way, so its link stands as its
/// workplace turns ready rather than at the next minute (docs/account-isolation.md, 「Standing it up」).
const LINKS_SOON: Duration = Duration::from_secs(5);

/// What the places keep across their passes for as long as the process stands: the node list as the
/// last pass saw it, the sends that keep two passes over one thing from running at once, the hold a
/// supervisor's sends keep what they came to under and its reset moves the reset point under, and the
/// places a gate's sends stand in.
#[derive(Default)]
pub struct Kept {
  pub nodes: NodeList,
  heads_send: tokio::sync::Mutex<()>,
  pub reset: crate::supervisor_run::overtaken::ResetHold,
  pub gate_places: Arc<gate_places::GatePlaces>,
}

/// The places as one server stands them: the ground, and what is kept between passes.
#[derive(Clone)]
pub struct Places {
  pub ground: Arc<Ground>,
  pub kept: Arc<Kept>,
}

impl Places {
  pub fn new(ground: Ground, kept: Arc<Kept>) -> Self {
    Self {
      ground: Arc::new(ground),
      kept,
    }
  }

  /// Every head, dev pane, workbench, server and checkout on its moment, for as long as the process runs:
  /// the workbenches made, the renamed checkouts moved, the renamed repositories renamed and the grown
  /// support checkouts settled as it starts and on the heads' clock; the dev panes of the workers a job
  /// holds, the heads as it attaches to herdr and after every drop; the heads and the checkouts again every
  /// ten minutes, with each pane a consumer claims and marks idle taken down; every idle base's main brought
  /// up to its remote's every ten minutes;
  /// every run whose program is gone
  /// taken down every ten minutes; and the nodes' workspaces and the links to the work nodes as it starts
  /// and every minute; and the prompt layers' settings declared on the account service's delegation chain as
  /// it starts; and the background work's units bound to their processors every few seconds. A process on a
  /// copy of the data root moves no checkout, sweeps no run, keeps no link, binds no unit and declares
  /// nothing: the machine is not the copy's.
  /// The places have stood once, for the readiness the health route answers, when the first pass over
  /// the heads is done.
  pub fn stand(self, watch: Option<herdr::picture::Watch>) {
    let own = self.ground.roots.own_data_root();

    self.settle_at_start(own);

    match watch {
      Some(watch) => self.follow_attachments(watch),
      // With no herdr to attach to there is no head to stand, so the places stand as they are.
      None => self.ground.readiness.stood(),
    }

    self.clock_heads(own);

    // The bases' mains brought up on a clock of their own, since each fetches its remote.
    if own {
      self.clock_base_mains();
    }

    self.clock_nodes();

    if own {
      self.declare_to_the_account_service();
      self.clock_links();

      // A test's server binds nothing: the units are the machine's, not its ground's.
      if !self.ground.testing() {
        self.clock_background_processors();
        self.clock_background_memory();
        self.clock_background_disk();
      }

      self.clock_run_groups();
    }
  }

  fn settle_at_start(&self, own: bool) {
    let starting = self.clone();

    tokio::spawn(async move {
      dev::workbenches(&starting.ground).await;

      if own {
        checkouts::move_renamed(&starting.ground).await;
        renames::rename_all(&starting.ground).await;
        settle_supports(&starting.ground).await;
      }
    });
  }

  fn follow_attachments(&self, watch: herdr::picture::Watch) {
    let attaching = self.clone();
    let mut attachments = watch.attachments();

    // An attachment made before this follower began is acted on at once, and every one after as it
    // comes.
    tokio::spawn(async move {
      loop {
        let attached = *attachments.borrow_and_update() > 0;

        if attached {
          attaching.on_attached().await;
        }

        if attachments.changed().await.is_err() {
          break;
        }
      }
    });
  }

  fn clock_heads(&self, own: bool) {
    let clocked = self.clone();

    tokio::spawn(every("heads' clock", HEADS_PASS, HEADS_PASS, move || {
      let places = clocked.clone();

      async move {
        if own {
          checkouts::move_renamed(&places.ground).await;
          renames::rename_all(&places.ground).await;
          settle_supports(&places.ground).await;
        }

        places.stand_heads().await;
        retire_idle(&places.ground).await;

        Ok(())
      }
    }));
  }

  fn clock_base_mains(&self) {
    let fetching = self.clone();

    tokio::spawn(every("bases' mains", BASE_MAINS_PASS, BASE_MAINS_PASS, move || {
      let places = fetching.clone();

      async move { base_mains::pass(&places.ground, base_mains::Remote::Fetched).await.map(drop) }
    }));
  }

  fn clock_nodes(&self) {
    let noding = self.clone();

    tokio::spawn(every("nodes' clock", Duration::ZERO, NODES_PASS, move || {
      let places = noding.clone();

      async move {
        places.settle_nodes().await;

        Ok(())
      }
    }));
  }

  fn declare_to_the_account_service(&self) {
    let declaring = self.clone();

    // The settings agency reads off the delegation chain, declared on the authority as the server stands
    // (docs/prompt-layers.md, 「The settings agency declares」); a resolution that finds a kind undeclared
    // declares them again.
    tokio::spawn(async move {
      if let Err(why) = crate::chain::declare(&crate::apps::service(&declaring.ground)).await {
        eprintln!("agency: the delegation chain's kinds were not declared: {why}");
      }
    });

    let designing = self.clone();

    // The relations the unit's design holds (relations.toml), declared under its own key as soon as the account
    // service answers.
    tokio::spawn(async move {
      crate::designed::declare(&crate::apps::service(&designing.ground), &designing.ground.roots.data)
        .await;
    });
  }

  fn clock_links(&self) {
    let linking = self.clone();

    tokio::spawn(paced("node links' clock", LINKS_PASS, move || {
      let places = linking.clone();

      async move { places.settle_links().await.map(|soon| if soon { LINKS_SOON } else { LINKS_PASS }) }
    }));
  }

  fn clock_background_processors(&self) {
    let binder = Arc::new(Binder::here(self.ground.machine()));
    let ground = self.ground.clone();
    let period = Duration::from_secs(BACKGROUND_PROCESSORS.pass_seconds);

    tokio::spawn(every("background processors' clock", Duration::ZERO, period, move || {
      let (binder, ground) = (binder.clone(), ground.clone());

      async move {
        let percent = BACKGROUND_PROCESSOR_PERCENT.in_force(&ground.db).await;
        let spared = notice_settings::BACKGROUND_SPARED_UNITS.in_force(&ground.db).await;

        for line in binder.pass(percent.unwrap_or(BACKGROUND_PROCESSORS.percent), &spared).await {
          println!("background processors: {line}");
        }

        Ok(())
      }
    }));
  }

  fn clock_background_memory(&self) {
    let pass = Arc::new(memory::Pass::here(self.ground.machine()));
    let ground = self.ground.clone();
    let period = Duration::from_secs(BACKGROUND_MEMORY.pass_seconds);

    tokio::spawn(every("background memory clock", Duration::ZERO, period, move || {
      let (pass, ground) = (pass.clone(), ground.clone());

      async move {
        // A list that cannot be read is no empty list: the pass is skipped rather than lifting what it names.
        let spared = notice_settings::BACKGROUND_SPARED_UNITS.read(&ground.db).await?;
        let unswapped = notice_settings::UNSWAPPED_UNITS.read(&ground.db).await?;
        let percent = BACKGROUND_MEMORY_PERCENT.in_force(&ground.db).await;
        let percent = percent.unwrap_or(BACKGROUND_MEMORY.percent);

        for line in pass.run(percent, &spared, &unswapped, Instant::now()).await {
          println!("background memory: {line}");
        }

        Ok(())
      }
    }));
  }

  fn clock_background_disk(&self) {
    let pass = Arc::new(disk::Pass::here(self.ground.machine(), self.ground.roots.data.clone()));
    let ground = self.ground.clone();
    let period = Duration::from_secs(BACKGROUND_DISK.pass_seconds);

    tokio::spawn(every("background disk clock", Duration::ZERO, period, move || {
      let (pass, ground) = (pass.clone(), ground.clone());

      async move {
        let spared = notice_settings::BACKGROUND_SPARED_UNITS.read(&ground.db).await?;

        for line in pass.run(&spared, Instant::now()).await {
          println!("background disk: {line}");
        }

        Ok(())
      }
    }));
  }

  fn clock_run_groups(&self) {
    let sweeping = self.clone();

    tokio::spawn(every("run group sweep", SERVERS_PASS, SERVERS_PASS, move || {
      let places = sweeping.clone();

      async move {
        for line in crate::run_groups::sweep(&places.ground.roots.data, None, goes_on).await {
          println!("{line}");
        }

        Ok(())
      }
    }));
  }

  /// What an attachment to herdr puts back: each dev server a job is at work for, then every head. The dev
  /// panes go first, since both make a workspace that is not there, and the two racing over one agent would
  /// leave it with two heads.
  pub async fn on_attached(&self) {
    dev::dev_panes(&self.ground).await;
    self.stand_heads().await;
  }

  /// Every head, one pass at a time; the places have stood once the first pass is done.
  pub async fn stand_heads(&self) {
    let _lock = self.kept.heads_send.lock().await;

    heads::stand_all(self).await;
    self.ground.readiness.stood();
  }

  /// The node workspaces stood after the node service's list as it now reads.
  pub async fn settle_nodes(&self) {
    nodes::settle(&self.ground, &self.kept.nodes).await;
  }

  /// The links to the work nodes brought to what the store says, each one started, stopped, being
  /// brought up or skipped said on the process's output; as it starts, every minute, every few seconds while an
  /// isolation node's setup is under way, and whenever the workers move. Whether the setup of an isolation node is
  /// under way, which brings the next pass soon. A process on a copy of the data root keeps none.
  pub async fn settle_links(&self) -> Result<bool, String> {
    let ground = &self.ground;

    if !ground.roots.own_data_root() {
      return Ok(false);
    }

    let settled =
      links::settle(&ground.db, ground.peers.machines.as_ref(), &Systemd(&ground.roots), &ground.roots)
        .await?;

    for node in &settled.started {
      println!("node link {node}: started");
    }

    for node in &settled.stopped {
      println!("node link {node}: stopped");
    }

    for node in &settled.syncing {
      println!("node link {node}: its copy is being brought up");
    }

    for node in &settled.checking {
      println!("node link {node}: its workplace is not ready, so it is checked again");
    }

    for skipped in &settled.skipped {
      println!("node link {}: skipped, {}", skipped.node, skipped.why);
    }

    Ok(!settled.preparing.is_empty())
  }
}

/// The support checkouts of the repositories set to `auto` settled (docs/worker-slots.md, 「An idle support
/// checkout」), what could not be said on the error stream.
async fn settle_supports(ground: &Ground) {
  if let Err(why) = idle_supports::pass(ground, crate::now_ms()).await {
    eprintln!("agency: the support checkouts were not settled: {why}");
  }
}

/// Every pane a consumer claims and marks idle taken down where nothing is running in its agent: its
/// program released from the place and its workspace closed. A claim whose agent's lock is held is at
/// work, and a place that holds no program was taken down already.
pub async fn retire_idle(ground: &Ground) {
  let data = &ground.roots.data;

  for claim in ground.hooks.ask::<PaneClaims>(()).await.into_iter().filter(|claim| claim.idle) {
    let Some(_held) = try_hold(&agent_lock_path(data, &claim.agent)) else { continue };

    if Place::of(data, &claim.agent).release().await.is_none() {
      continue;
    }

    if let Some(home) = ground.home_of(&claim.agent, &claim.label) {
      let _ = home.close().await;
    }

    println!("{}: claimed idle, taken down at {}", claim.agent, now_ms());
  }
}
