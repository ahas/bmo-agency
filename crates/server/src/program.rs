//! Agency's server as a program: the store settled with the deployment's seeds and the ground stood on it, the places
//! stood in this machine's herdr, the clocks started, the usage windows' quota source on its loopback port, and the
//! control routes on the control port under the server's token, for as long as the process runs (docs/api.md). What
//! stands above the service, the job pipeline, runs in a process of its own: it is asked over its routes and stands
//! on a ground of its own (`apart_ground`). The program also takes it handed in (`Above`), in the server's process.

use std::future::Future;
use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::process::ExitCode;
use std::sync::Arc;
use std::time::{Duration, SystemTime};

use crate::clock::every;
use crate::config::Config;
use crate::control::claude_accounts::Judging;
use crate::places::{Ground, Places};
use crate::verbs::{CONTROL_PORT, CONTROL_TOKEN, DEFAULT_CONTROL_PORT};
use crate::watches::machine;
use crate::{Service, archive_place, control, now_ms};
use bmo_agency_client::AgencyClient;
use clap::Parser;
use harness_providers::Machine;
use policy::keepalive::KEEPALIVE;
use policy::machine_room::MACHINE_ROOM;
use policy::sleep::SLEEP;
use sea_orm::DatabaseConnection;
use url::Url;

/// The variable naming the quota source's loopback port, and the port it takes where none is named.
const QUOTA_PORT: &str = "AGENCY_QUOTA_PORT";
const DEFAULT_QUOTA_PORT: u16 = 9200;

/// The variable saying where the routes of what stands above are answered (docs/api.md, 「The control port」).
const JOB_ROUTES: &str = "AGENCY_JOB_ROUTES";

// How often the queue's executions are reconciled with what the machine runs.
const RECONCILE_PASS: Duration = Duration::from_secs(60);

// How long the pipeline run apart is waited on for one answer.
const APART_WAIT: Duration = Duration::from_secs(10);

/// Where the server stands.
#[derive(Parser)]
#[command(
  name = "agency-server",
  about = "Agency's server: sessions, places, the co-worker pool and the control routes."
)]
struct Args {
  /// The data root the server stands on.
  #[arg(long, env = "BMO_DATA_DIR")]
  data_root: Option<PathBuf>,
  /// The control port every caller speaks to.
  #[arg(long, env = CONTROL_PORT, default_value_t = DEFAULT_CONTROL_PORT)]
  control_port: u16,
  /// The token every caller carries; no front stands without it.
  #[arg(long, env = CONTROL_TOKEN, hide_env_values = true)]
  token: Option<String>,
  /// The usage windows' quota source, a loopback listener of its own beside the control port.
  #[arg(long, env = QUOTA_PORT, default_value_t = DEFAULT_QUOTA_PORT)]
  quota_port: u16,
}

/// What stands above the service in its process, such as the job pipeline: each of these is asked at its moment, and
/// does nothing where nothing stands.
pub trait Above: Send + Sync {
  /// Stands on the ground, before anything the last process left is taken up.
  fn stand(&self, _ground: &Arc<Ground>) {}

  /// Takes up what the last process left of its own, before the routes stand.
  fn take_up<'a>(&'a self, _ground: &'a Arc<Ground>, _front: &'a Arc<control::Front>) -> Asked<'a> {
    Box::pin(async {})
  }

  /// Starts its own clocks.
  fn keep(&self, _ground: &Arc<Ground>, _front: &Arc<control::Front>) {}

  /// Owes the notices it has yet to owe, and lets go those whose condition ended, before the due ones are sent.
  fn owe<'a>(&'a self, _ground: &'a Arc<Ground>) -> Asked<'a> {
    Box::pin(async {})
  }

  /// Ends what no process carries any more, once the executions stand reconciled with the machine.
  fn reconciled<'a>(&'a self, _ground: &'a Arc<Ground>) -> Asked<'a, Result<(), String>> {
    Box::pin(async { Ok(()) })
  }

  /// Whether it carries a send of this job now.
  fn carries<'a>(&'a self, _job: i64) -> Asked<'a, bool> {
    Box::pin(async { false })
  }

  /// The module its own routes are written in, where it has any.
  fn routes_of(&self) -> Option<&'static str> {
    None
  }
}

/// An ask of what stands above, answered.
pub type Asked<'a, T = ()> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

/// Nothing above: the service alone.
pub struct Alone;

impl Above for Alone {}

// The pipeline run in a process of its own: asked only what that process alone knows, its clocks being its own.
struct PipelineApart {
  pipeline: AgencyClient,
}

impl Above for PipelineApart {
  fn carries<'a>(&'a self, job: i64) -> Asked<'a, bool> {
    Box::pin(async move {
      let why = match tokio::time::timeout(APART_WAIT, self.pipeline.get_job_carried(job)).await {
        Ok(Ok(told)) => return told.carried,
        Ok(Err(why)) => why.to_string(),
        Err(late) => late.to_string(),
      };

      // A run cut under a send that still goes is not taken back, while the next pass asks again.
      eprintln!("agency: job {job} is read as carried, the job pipeline not saying: {why}");
      true
    })
  }
}

// The store a data root names, and the machine this process reads under it.
async fn stored(data_root: &Path) -> Result<(DatabaseConnection, Machine), String> {
  let place = archive_place(data_root).ok_or_else(|| {
    format!(
      "no store is named for {}: set BMO_ARCHIVE_URL, or name it in env/agency.env or env/archive-url",
      data_root.display()
    )
  })?;
  let db = store::connect(&place, store::pool(crate::STORE_CONNECTIONS))
    .await
    .map_err(|why| format!("the store: {why}"))?;

  let machine = Machine::of_process(data_root);

  // The server's places, its programs' homes and its providers' files stand under the home, so a server whose
  // environment names none stops here.
  machine.named_home()?;

  crate::door::record_secrets::install(data_root);

  Ok((db, machine))
}

// The service over that store, as the environment and the data root configure it.
fn service_over(db: DatabaseConnection, data_root: &Path) -> Result<Service, String> {
  let config = Config::read(|name| std::env::var(name).ok())?
    .under_key(tool_call::account_service::identity_key(data_root).as_deref());
  let mut service = Service::new(db, config);

  service.peers.machines = crate::peers::machines::of_machine(data_root);
  service.peers.cards = harness_machine::card_master::Cards::of_machine(data_root);
  service.peers.voices = crate::peers::voices::of_machine(data_root);

  // A hook's consumer on this machine is asked under agency's key, its registered token behind it.
  service.hooks.under_key(data_root);

  Ok(service)
}

/// The ground of a process beside the server on its machine and data root, such as the job pipeline run apart: the
/// store, the machine and the service's configuration, with no places of its own and nothing of the server's
/// settled or taken up.
pub async fn apart_ground(data_root: &Path) -> Result<Arc<Ground>, String> {
  let (db, machine) = stored(data_root).await?;
  let service = service_over(db, data_root)?;

  Ok(Arc::new(Ground::new(&service, &machine, None)))
}

/// The program itself, with what stands above the service in it.
pub async fn run(above: Arc<dyn Above>) -> ExitCode {
  match serve(Args::parse(), above).await {
    // Drained: the process ends now, with nothing left of it waited on (docs/sessions.md, 「A restart hands
    // the session over」); the sends it carried stay kept in flight for the next server.
    Ok(()) => {
      println!("agency: drained");
      std::process::exit(0)
    }
    Err(why) => {
      eprintln!("agency: {why}");
      ExitCode::FAILURE
    }
  }
}

async fn serve(args: Args, above: Arc<dyn Above>) -> Result<(), String> {
  let token = args
    .token
    .filter(|token| !token.is_empty())
    .ok_or(format!("{CONTROL_TOKEN} is not set"))?;
  let data_root = match args.data_root {
    Some(data_root) => data_root,
    None => crate::verbs::data_root()?,
  };
  let (db, machine) = opened_store(&data_root).await?;
  let service = service_over(db.clone(), &data_root)?;

  // The stream's events are kept in the store and numbered above every number a process before this one
  // gave, before anything publishes one (docs/api.md, 「events」).
  service
    .events
    .durable(&db, crate::events::STORED)
    .await
    .map_err(|fault| format!("the event stream's store: {fault}"))?;

  let herdr = herdr::socket_path(machine.var("XDG_CONFIG_HOME"), machine.var("HOME"))
    .map(|socket| herdr::Herdr::here(socket, herdr::silences_path(machine.var("BMO_HERDR_SILENCES"))));
  let watch = herdr.clone().map(herdr::picture::Watch::start);
  let places = Places::new(Ground::new(&service, &machine, herdr), Arc::default());
  let ground = places.ground.clone();

  // Where the routes of what stands above are answered. Where it stands in a process of its own, nothing of it
  // stands here.
  let routes_of = above.routes_of();
  let (above, away) = match job_routes(ground.vars().get(JOB_ROUTES).map(String::as_str)) {
    JobRoutes::Here => (above, None),
    JobRoutes::Apart(to) => {
      let pipeline = AgencyClient::new(to.as_str(), token.clone())?;

      (Arc::new(PipelineApart { pipeline }) as Arc<dyn Above>, Some(to))
    }
  };

  // What stands above answers its points before any send is taken up, so no moment of one goes unheard.
  above.stand(&ground);

  // A stop drains the server rather than ending it where it stands.
  crate::drain::on_stop(ground.drain.clone()).map_err(|why| format!("the stop signals: {why}"))?;
  // The stop is bounded and a stalled runtime reported by a guard outside the runtime (docs/sessions.md, 「A
  // restart hands the session over」).
  stand_stop_guard().map_err(|why| format!("the stop's guard: {why}"))?;

  places.clone().stand(watch.clone());
  // The gate's kinds read before the routes stand, so an agent's switches list its gates from the
  // gate's own declaration and not from a copy agency would keep.
  crate::gate_kinds::refresh(&ground).await;

  close_left_by_the_last(&ground).await;

  // Bound before anything is taken up, so what stands above knows the address the routes will answer on; a
  // connection made meanwhile waits until they are served.
  let listener = control::bind(args.control_port)
    .await
    .map_err(|why| format!("the control port: {why}"))?;
  let address = listener.local_addr().map_err(|why| why.to_string())?;

  // The session contract over the places stands before any job is launched again, its sessions numbered past
  // every number a process before this one gave (docs/sessions.md, 「A restart hands the session over」).
  let mut front = control::Front::new(token, ground.clone())?
    .with_address(address)
    .with_places(places, watch.clone());

  if let Some(to) = away {
    println!("agency: the jobs' routes are forwarded to {}", to.origin().ascii_serialization());
    front = front.sending_away(routes_of, to)?;
  }

  let front = Arc::new(front);

  take_over(&ground, &front, above.as_ref()).await;
  clocks(&ground, &above, address);
  above.keep(&ground, &front);
  tokio::spawn(crate::order_run::clocks::keep_bound(
    ground.db.clone(),
    ground.events.clone(),
    crate::queue::running::Running::new(ground.db.clone(), &ground.machine(), watch.clone()),
  ));

  // What the sends long over left in the prompts folder goes with each start.
  let (agents, data) = (ground.roots.agents.clone(), ground.roots.data.clone());

  tokio::task::spawn_blocking(move || crate::lines::sweep_prompts(&agents, &data, SystemTime::now()));

  let quota = ground.clone();

  tokio::spawn(async move {
    if let Err(why) = control::quota::stand(args.quota_port, quota).await {
      eprintln!("agency: the quota source: {why}");
    }
  });

  if let Some(sessions) = front.sessions() {
    session_clocks(&ground, sessions);
  }

  println!("agency: control routes on http://{address}");
  control::serve(listener, front).await.map_err(|why| format!("the control port: {why}"))
}

// The store opened and settled to what the deployment's machine says, the supervisors' homes carried over.
async fn opened_store(data_root: &Path) -> Result<(DatabaseConnection, Machine), String> {
  let (db, machine) = stored(data_root).await?;

  store::seed::settle(&db, &crate::seeds::deployment(&machine))
    .await
    .map_err(|fault| format!("the store: {fault}"))?;

  // The supervisors' homes stand in their own folder before any program is stood on one.
  let machine_config = harness_providers::claude_code::ClaudeCode::machine_config_dir(&machine);

  for line in crate::supervisor_homes::carried(data_root, &machine_config) {
    println!("agency: the supervisors' homes: {line}");
  }

  Ok((db, machine))
}

// What the last process left open or in flight, closed or taken up before the routes stand.
async fn close_left_by_the_last(ground: &Arc<Ground>) {
  // Every send's liveness row the last process left open is closed with what is found of its program now,
  // and the same written to the log, before anything that process left is picked up or taken down
  // (docs/agent-control.md, 「Telling that a send's program is gone」).
  if let Err(why) = crate::door::liveness::close_left_open(&ground.db).await {
    eprintln!("agency: the sends' liveness rows the last process left open: {why:?}");
  }

  // A send the last process left in flight is handed back where its program's record holds its end, and
  // waited on where the program goes on with it, before anything else reads what that process left.
  if let Err(why) = crate::run_pickup::at_start(ground).await {
    eprintln!("agency: the sends left in flight: {}", why.detail);
  }

  // A thrown-away session does not outlive the process that started it, so the places such sessions on a
  // road carrying its own sends left are ended, but for one carrying a send just picked up, which ends with
  // that send.
  let ended = crate::apart_places::sweep(ground).await;

  if ended > 0 {
    println!("agency: {ended} places of thrown-away sessions the last process left ended");
  }

  // Execution rows the last process left open are closed on what they left, and a job whose process
  // went away with the last one is ended before the routes stand. The same pass runs on its clock.
  if let Err(why) = crate::queue::reconcile::pass(&ground.db, &ground.roots.data).await {
    eprintln!("agency: the executions: {}", why.detail);
  }
}

// What the process before left of its sessions and notices, settled once the routes' front stands.
async fn take_over(ground: &Arc<Ground>, front: &Arc<control::Front>, above: &dyn Above) {
  if let Some(sessions) = front.sessions() {
    sessions.number_past_kept().await;
  }

  // What stands above takes up what the last process left of its own before the routes stand.
  above.take_up(ground, front).await;

  // A run whose send ended without closing it is closed as cut; the same pass runs on the executions' clock.
  match crate::run_sweep::pass(ground, above).await {
    Ok(0) => {}
    Ok(closed) => println!("agency: {closed} runs left open by sends that had ended closed as cut"),
    Err(why) => eprintln!("agency: the runs left open: {}", why.detail),
  }

  // The demands a process before this one asked on the card master and left behind, given back:
  // no run of this process holds any yet (docs/own-llm.md, 「An engine the card master stands」).
  if let Some(master) = crate::cards::master_of(ground).await {
    match crate::cards::give_back_left(&ground.db, &master).await {
      Ok(0) => {}
      Ok(given) => println!("agency: {given} demands left on the card master given back"),
      Err(why) => eprintln!("agency: the demands left on the card master: {}", why.detail),
    }
  }

  // A role session is held in memory from its start to its end, so none of the process before stands: every
  // lease bound to one is given back as ended with it (docs/role-slots.md, 「The line」).
  match crate::order_run::dispatch::release_every_session(&ground.db, &ground.events).await {
    Ok(0) => {}
    Ok(released) => {
      println!("agency: {released} slot leases bound to the role sessions of the process before given back")
    }
    Err(why) => eprintln!("agency: the slot leases bound to role sessions: {why}"),
  }

  // Every notice owed to an orderer or the owner stands in the outbox: each standing one is told again as the
  // server starts, and each one still owed is tried at once (docs/agent-control.md, 「An item's change is told to
  // its orderer」).
  // A registration a consumer made at a point that outlives a restart stands again before any run asks it
  // (docs/api.md, 「hooks」).
  match crate::hooks::restore(&ground.hooks, &ground.db).await {
    Ok(0) => {}
    Ok(restored) => println!("agency: {restored} kept hook registrations stand again"),
    Err(why) => eprintln!("agency: the kept hook registrations: {why}"),
  }

  // What a person's runs owe the supply hook is sent until it is taken, the reservations that expired while the
  // server was down captured first (docs/supply.md, 「Reservations」).
  tokio::spawn(crate::supply::reservations::keep(ground.clone()));

  match crate::outbox::restarted(&ground.db).await {
    Ok(0) => {}
    Ok(due) => println!("agency: {due} notices owed to orderers are due again with this start"),
    Err(why) => eprintln!("agency: the notices owed: {why}"),
  }
}

// The supervisors' sessions on their clocks: the replacements owed, the cooled opened anew, the nightly sleep.
fn session_clocks(ground: &Arc<Ground>, sessions: crate::herdr_backend::Shared) {
  let at_start = sessions.clone();

  tokio::spawn(async move {
    every(
      "sessions' owed replacements",
      Duration::from_secs(5),
      Duration::from_secs(KEEPALIVE.tick_seconds),
      move || {
        let sessions = at_start.clone();

        async move {
          sessions.settle_pass().await;

          Ok::<(), String>(())
        }
      },
    )
    .await
  });

  let cooling = sessions.clone();

  tokio::spawn(async move {
    every(
      "supervisors' cooled sessions",
      Duration::from_secs(KEEPALIVE.tick_seconds),
      Duration::from_secs(KEEPALIVE.tick_seconds),
      move || {
        let sessions = cooling.clone();

        async move {
          sessions.reopen_cooled().await;

          Ok::<(), String>(())
        }
      },
    )
    .await
  });

  let night = Arc::new(crate::sleep::Nightly {
    ground: ground.clone(),
    sessions,
  });

  let underway = Arc::new(crate::sleep::Underway::default());

  tokio::spawn(async move {
    every(
      "supervisors' sleep",
      Duration::from_secs(SLEEP.start_delay_seconds),
      Duration::from_secs(SLEEP.tick_seconds),
      move || {
        let (night, underway) = (night.clone(), underway.clone());

        async move {
          tokio::spawn(async move {
            let came =
              crate::sleep::pass(&night.ground.db, night.as_ref(), &SLEEP, &underway, now_ms()).await;

            if let Err(fault) = came {
              eprintln!("agency: the supervisors' sleep: {}", fault.detail);
            }
          });

          Ok(())
        }
      },
    )
    .await
  });
}

// Where the routes of what stands above are answered.
enum JobRoutes {
  // By agency's own front.
  Here,
  // By the process at this address.
  Apart(Url),
}

fn job_routes(said: Option<&str>) -> JobRoutes {
  let apart = |said: &str| {
    Url::parse(said).ok().filter(|url| {
      url.scheme() == "http"
        && url.has_host()
        && url.path() == "/"
        && url.query().is_none()
        && url.fragment().is_none()
        && url.username().is_empty()
        && url.password().is_none()
    })
  };

  match said {
    None | Some("") => JobRoutes::Here,
    Some(other) => apart(other).map(JobRoutes::Apart).unwrap_or_else(|| {
      eprintln!(
        "agency: {JOB_ROUTES} reads an http://host:port address or nothing: the jobs' routes stay in process"
      );
      JobRoutes::Here
    }),
  }
}

// The service's own clocks: the run log pruned, the pool's admissions and leftovers, the demands of ended leases
// given back, the pool's warming, the accounts' usage windows read, the notices owed sent, the queue's
// reconciliation, the logins' watch on the keepalive pass, the held launch's watch and the node service's pressures
// listened to.
fn clocks(ground: &Arc<Ground>, above: &Arc<dyn Above>, address: std::net::SocketAddr) {
  tokio::spawn(crate::run_log::prune::keep(ground.db.clone()));
  keep_gate_kinds(ground);
  give_first_roads(ground);
  tokio::spawn(crate::order_run::clocks::keep_pool(ground.db.clone(), ground.events.clone()));
  tokio::spawn(crate::order_run::clocks::keep_card_demands(ground.clone()));
  tokio::spawn(crate::order_run::clocks::keep_leftovers(ground.clone()));
  tokio::spawn(crate::order_run::clocks::keep_usage_windows(ground.clone()));
  tokio::spawn(crate::usage_sources::keep(ground.clone()));
  tokio::spawn(crate::rest::keep_watching(ground.clone()));
  tokio::spawn(crate::door::session_secrets::keep(ground.clone()));
  let reviewing = ground.clone();

  tokio::spawn(async move { crate::live_review::carry_until_held(&reviewing).await });

  keep_owner_relations(ground);
  keep_run_rights(ground);
  watch_pull_requests(ground);
  keep_background_work(ground);
  crate::pocket_catalogue::stand(ground, address);
  send_notices(ground, above);
  reconcile_queues(ground, above);
  watch_logins(ground);
  watch_held_launches(ground);
  watch_recalls(ground);
  tokio::spawn(crate::watches::pressure::relay(ground.clone()));
}

fn keep_gate_kinds(ground: &Arc<Ground>) {
  let gated = ground.clone();

  tokio::spawn(async move {
    every("gate kinds", Duration::from_secs(60), Duration::from_secs(60), move || {
      let ground = gated.clone();

      async move {
        crate::gate_kinds::refresh(&ground).await;

        Ok(())
      }
    })
    .await
  });
}

fn give_first_roads(ground: &Arc<Ground>) {
  let roaded = ground.clone();

  tokio::spawn(async move {
    every("the roles' first roads", Duration::from_secs(60), Duration::from_secs(60), move || {
      let ground = roaded.clone();

      async move { crate::role_roads::give(&ground).await }
    })
    .await
  });
}

fn keep_owner_relations(ground: &Arc<Ground>) {
  let related = ground.clone();

  // The owner relations of every owned row, written at start for the rows that stood before them and set right
  // on a beat (docs/account-isolation.md, 「Relations」).
  tokio::spawn(async move {
    let period = Duration::from_secs(policy::organisation::ORGANISATION.relations.reconcile_seconds);

    every("owner relations", Duration::ZERO, period, move || {
      let ground = related.clone();

      async move { crate::relations::reconcile(&ground).await.map(drop) }
    })
    .await
  });
}

fn keep_run_rights(ground: &Arc<Ground>) {
  let acting = ground.clone();

  // The right of each open run to act for its owner, written while the run is open and taken away when it ends.
  tokio::spawn(async move {
    let period = Duration::from_secs(policy::organisation::ORGANISATION.relations.run_seconds);

    every("runs' rights to act for their owners", Duration::ZERO, period, move || {
      let ground = acting.clone();

      async move { crate::relations::reconcile_runs(&ground).await.map(drop) }
    })
    .await
  });
}

fn watch_pull_requests(ground: &Arc<Ground>) {
  let watched = ground.clone();

  tokio::spawn(async move {
    let period = Duration::from_secs(policy::pull_requests::PULL_REQUESTS.fallback_seconds);

    every("pull requests' fallback", period, period, move || {
      let ground = watched.clone();

      async move { crate::watches::pull_requests::fallback(&ground.db, ground.vars()).await }
    })
    .await
  });
}

fn keep_background_work(ground: &Arc<Ground>) {
  let background = ground.clone();
  let background_watch =
    Arc::new(tokio::sync::Mutex::new(crate::watches::background_work::Watch::default()));

  // Every supervisor's background work after the send that launched it: told to its room as it ends or is lost,
  // and held to the call clock while it runs.
  tokio::spawn(async move {
    let period = Duration::from_secs(policy::background_work::BACKGROUND_WORK.look_seconds);

    every("background work", Duration::ZERO, period, move || {
      let ground = background.clone();
      let watch = background_watch.clone();

      async move {
        let mut watch = watch.lock().await;

        crate::watches::background_work::pass(
          &ground.db,
          ground.vars(),
          &ground.events,
          &ground.roots.data,
          &mut watch,
        )
        .await;

        Ok(())
      }
    })
    .await
  });
}

fn send_notices(ground: &Arc<Ground>, above: &Arc<dyn Above>) {
  let (owed, owing) = (ground.clone(), above.clone());

  // The outbox's sender: what stands above owes its notices and lets go those whose condition ended, then every row
  // due is sent.
  tokio::spawn(async move {
    let period = Duration::from_secs(policy::job_notices::JOB_NOTICES.send_seconds);

    every("notices owed", Duration::ZERO, period, move || {
      let (ground, above) = (owed.clone(), owing.clone());

      async move {
        above.owe(&ground).await;

        crate::outbox::send_due(&ground.db, ground.vars()).await.map(drop)
      }
    })
    .await
  });
}

fn reconcile_queues(ground: &Arc<Ground>, above: &Arc<dyn Above>) {
  let (reconciled, above) = (ground.clone(), above.clone());

  tokio::spawn(async move {
    every("queue reconciliation", RECONCILE_PASS, RECONCILE_PASS, move || {
      let (ground, above) = (reconciled.clone(), above.clone());

      async move { reconcile_pass(&ground, above.as_ref()).await }
    })
    .await
  });
}

async fn reconcile_pass(ground: &Arc<Ground>, above: &dyn Above) -> Result<(), String> {
  crate::queue::reconcile::pass(&ground.db, &ground.roots.data)
    .await
    .map_err(|refusal| refusal.detail)?;
  if let Err(refusal) = crate::queue::cancels::swept(&ground.db, crate::now_ms()).await {
    eprintln!(
      "queue reconciliation: the cancellations past their grace were not swept: {}",
      refusal.detail
    );
  }
  match crate::role_agents::settle_copies(ground).await {
    Ok(0) => {}
    Ok(_) => {
      ground.hooks.ask::<crate::job_listener::AgentsChanged>(()).await;
    }
    Err(why) => eprintln!("queue reconciliation: the agent copies were not settled: {why}"),
  }
  crate::run_pickup::reap_dead(ground).await;
  crate::send_keys::prune(&ground.db).await;
  above.reconciled(ground).await?;
  crate::run_sweep::pass(ground, above).await.map(drop).map_err(|refusal| refusal.detail)
}

fn watch_logins(ground: &Arc<Ground>) {
  let watched = ground.clone();
  let first = Duration::from_secs(KEEPALIVE.start_delay_seconds);
  let period = Duration::from_secs(KEEPALIVE.tick_seconds);

  tokio::spawn(async move {
    every("logins' watch", first, period, move || {
      let ground = watched.clone();

      async move {
        crate::keepalive::logins::watch(Judging::of(&ground), &ground.events, &ground.roots, now_ms())
          .await
          .map_err(|refusal| refusal.detail)
      }
    })
    .await
  });

  // The warming of the agents' kept sessions, on the keepalive pass's own clock, one ping at a time.
  let warmed = ground.clone();

  tokio::spawn(async move {
    every("agents' warming", first, period, move || {
      let ground = warmed.clone();

      async move { crate::keepalive::agents::pass(&ground, now_ms).await.map(|_| ()) }
    })
    .await
  });
}

fn watch_held_launches(ground: &Arc<Ground>) {
  let held = ground.clone();
  let period = Duration::from_secs(MACHINE_ROOM.clocks.held_watch_seconds);

  tokio::spawn(async move {
    every("held launch's watch", period, period, move || {
      let ground = held.clone();

      async move {
        if let Err(why) =
          machine::watch_room(&ground.db, ground.peers.machines.as_ref(), ground.vars()).await
        {
          eprintln!("machine: the room was not told: {why}");
        }

        machine::watch_held(&ground.db, ground.peers.machines.as_ref(), &ground.events)
          .await
          .map(|_| ())
          .map_err(|refusal| refusal.detail)
      }
    })
    .await
  });
}

fn watch_recalls(ground: &Arc<Ground>) {
  let recalled = ground.clone();
  let period = Duration::from_secs(policy::job_notices::JOB_NOTICES.recall_watch_seconds);

  tokio::spawn(async move {
    every("recall's watch", period, period, move || {
      let ground = recalled.clone();

      async move {
        crate::watches::recall::watch(
          &ground.db,
          ground.peers.brain.as_ref(),
          ground.vars(),
          &ground.roots.data,
        )
        .await
      }
    })
    .await
  });
}

fn stand_stop_guard() -> std::io::Result<()> {
  use crate::stop_guard::{BEAT, Beat, Bell, Spans, act, start};

  let beat = Beat::default();
  let bell = Bell::new()?;

  beat.keep(BEAT);
  bell.on_stop_signals()?;
  start(Spans::of_policy(), beat, bell, act)?;

  Ok(())
}
