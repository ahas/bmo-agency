//! This machine's room for the launcher: the machine's four limits over the standing the node service
//! reports, agency's job-count limits over the workers at work here, the launcher's notice of a held
//! launch kept, and the room's return told once nothing holds a launch.

use agency_server::events::Bus;
use agency_server::peers::machines::{
  KernelReading, Machines, NodeRow, Pressure as MemoryPressure, PressureLine, ScopeUse, Standing,
};
use agency_server::peers::{Asking, PeerFault};
use agency_server::watches::machine::{
  AtWork, LaunchHeld, MachineRoomReturned, ROOM_TOLD, at_work, keep_worker_job, launch_held, loan_room,
  room, tell_launch_held, urgent_room, watch_held, watch_room,
};
use agent_session::JobMark;
use serde_json::json;

use crate::support::peers::stand;
use crate::support::rows::{repository, supervisor};
use crate::support::scratch::Scratch;

/// A node service reporting the standing the test names, which cannot be asked at all where it is `down`.
struct Machine {
  standing: Standing,
  down: bool,
}

fn unreachable() -> PeerFault {
  PeerFault::Unreachable {
    peer: "node service",
    detail: "refused".into(),
  }
}

// A reading with every figure the four limits are judged on.
fn reading(
  memory_full: Option<f64>,
  mem_available_gb: f64,
  load1: f64,
  disk_free_gb: f64,
) -> KernelReading {
  let line = |avg60: f64| PressureLine {
    avg10: avg60,
    avg60,
    avg300: avg60,
  };

  KernelReading {
    at: 1_700_000_000_000,
    load1,
    threads: 24,
    mem_total_gb: 32.0,
    mem_available_gb,
    swap_total_gb: 16.0,
    swap_free_gb: 8.0,
    disk_free_gb: Some(disk_free_gb),
    memory: memory_full.map(|full| MemoryPressure {
      some: line(full),
      full: Some(line(full)),
    }),
    cpu: None,
  }
}

// The standing agency reads: a roomy reading, and the worker w1 running two browsers in its place.
fn standing(reading: KernelReading) -> Standing {
  Standing {
    reading: Some(reading),
    alerts: vec![],
    browsers: 3,
    scopes: vec![
      ScopeUse {
        scope: "w1".into(),
        megabytes: 800,
        browsers: 2,
      },
      ScopeUse {
        scope: "w2".into(),
        megabytes: 300,
        browsers: 0,
      },
      ScopeUse {
        scope: "chat".into(),
        megabytes: 200,
        browsers: 1,
      },
    ],
    largest: vec![],
  }
}

impl Machines for Machine {
  fn machine_standing(&self) -> Asking<'_, Standing> {
    let answer = if self.down { Err(unreachable()) } else { Ok(self.standing.clone()) };

    Box::pin(async move { answer })
  }

  fn link_up<'a>(&'a self, _node: &'a str) -> Asking<'a, bool> {
    Box::pin(async { Ok(false) })
  }

  fn node_rows(&self) -> Asking<'_, Vec<NodeRow>> {
    Box::pin(async { Ok(vec![]) })
  }

  fn ssh_login<'a>(&'a self, _node: &'a str) -> Asking<'a, Option<Vec<String>>> {
    Box::pin(async { Ok(None) })
  }
}

// Checkouts w1 and w2 at work here, w3 idle, a repository's checkout at work on a node, and a supervisor
// with a run open.
async fn workers(scratch: &Scratch) {
  for name in ["w1", "w2", "w3"] {
    repository(scratch.db(), name, &format!("/checkouts/{name}"), &[]).await;
  }

  repository(scratch.db(), "far", "/remote/far", &[("node", "n1".into())]).await;
  supervisor(scratch.db(), "chat", &[]).await;

  for (id, agent, ended) in [
    ("e1", "w1", None),
    ("e2", "w2", None),
    ("e3", "w3", Some(5)),
    ("e4", "far", None),
    ("e5", "chat", None),
  ] {
    scratch
      .run(
        r#"INSERT INTO "agent_executions" ("id", "body") VALUES ($1, $2)"#,
        vec![id.into(), json!({ "id": id, "agent": agent, "endedAt": ended }).to_string().into()],
      )
      .await;
  }
}

#[tokio::test]
async fn the_jobs_at_work_are_the_workers_here_with_a_run_open_each_with_the_job_its_send_named() {
  let scratch = Scratch::new().await;
  let db = scratch.db();

  workers(&scratch).await;
  keep_worker_job(
    db,
    "w1",
    Some(JobMark {
      job: 41,
      item: Some(1802),
    }),
  )
  .await;
  keep_worker_job(
    db,
    "w2",
    Some(JobMark {
      job: 42,
      item: None,
    }),
  )
  .await;
  keep_worker_job(db, "w2", None).await;

  assert_eq!(
    at_work(db).await.unwrap(),
    vec![
      AtWork {
        worker: "w1".into(),
        job: Some(JobMark {
          job: 41,
          item: Some(1802)
        })
      },
      AtWork {
        worker: "w2".into(),
        job: None
      },
    ]
  );
}

// A job row at work in `worker`, as the queue's launch writes it.
async fn job_at(scratch: &Scratch, id: i64, item: i64, worker: &str, state: &str) {
  scratch
    .run(
      r#"INSERT INTO "jobs" ("id", "item_id", "lease_id", "holder_name", "assignment_id", "worker_name",
           "item_agent", "run_name", "session_id", "room_id", "state", "started_at", "prompt")
         VALUES ($1, $2, 9, 'harness', 10, $3, 'coder-01', $4, 'session', 5, $5, 0, 'work')"#,
      vec![id.into(), item.into(), worker.into(), format!("job-{id}").into(), state.into()],
    )
    .await;
}

// An open execution naming its own place rather than a checkout, as a job's thrown-away send, its native
// child, a room's daemon or a role's run write it.
async fn apart_run(scratch: &Scratch, id: &str, place: &str, line: &str) {
  scratch
    .run(
      r#"INSERT INTO "agent_executions" ("id", "body") VALUES ($1, $2)"#,
      vec![
        id.into(),
        json!({ "id": id, "agent": place, "line": line, "endedAt": null }).to_string().into(),
      ],
    )
    .await;
}

/// a job the queue launched is at work in its checkout by its own row, though its execution names no agent
#[tokio::test]
async fn a_job_the_queue_launched_is_at_work_by_its_own_row() {
  let scratch = Scratch::new().await;
  let db = scratch.db();

  workers(&scratch).await;
  job_at(&scratch, 43, 1803, "w3", "running").await;
  job_at(&scratch, 44, 1804, "w3", "done").await;
  job_at(&scratch, 45, 1805, "far", "running").await;

  let working = at_work(db).await.unwrap();

  assert_eq!(
    working
      .iter()
      .map(|one| (one.worker.as_str(), one.job.as_ref().map(|job| job.job)))
      .collect::<Vec<_>>(),
    vec![("w1", None), ("w2", None), ("w3", Some(43))],
    "a job's row counts its checkout here, an ended job counts nothing, and a checkout on a work node is not here"
  );
}

/// a job's thrown-away send and its native child name the job's place, not its checkout: the job's own row
/// counts that checkout once, and the machine counts one job, not two
#[tokio::test]
async fn a_job_s_apart_send_and_its_native_child_count_its_checkout_once() {
  let scratch = Scratch::new().await;
  let db = scratch.db();

  repository(db, "w1", "/checkouts/w1", &[]).await;
  job_at(&scratch, 61, 1911, "w1", "running").await;
  apart_run(&scratch, "a1", "apart-w1-run-61", "worker").await;
  apart_run(&scratch, "a2", "apart-w1-run-61", "native-child").await;

  assert_eq!(
    at_work(db).await.unwrap(),
    vec![AtWork {
      worker: "w1".into(),
      job: Some(JobMark {
        job: 61,
        item: Some(1911)
      })
    }],
    "the thrown-away place names no checkout, so only the job's row counts its checkout, once"
  );

  let roomy = Machine {
    standing: standing(reading(Some(1.0), 12.0, 10.0, 100.0)),
    down: false,
  };

  assert_eq!(room(db, &roomy).await.unwrap().jobs, 1, "the job is counted once, not twice");
}

/// the same job resting on a seat wait or a review counts no room: with only checkout names standing, the
/// resting filter reaches the job however its send runs
#[tokio::test]
async fn a_resting_job_under_an_apart_name_counts_no_room() {
  let scratch = Scratch::new().await;
  let db = scratch.db();

  repository(db, "w1", "/checkouts/w1", &[]).await;
  job_at(&scratch, 62, 1912, "w1", "running").await;
  apart_run(&scratch, "a1", "apart-w1-run-62", "worker").await;

  let roomy = Machine {
    standing: standing(reading(Some(1.0), 12.0, 10.0, 100.0)),
    down: false,
  };

  assert_eq!(room(db, &roomy).await.unwrap().jobs, 1, "a job going on counts");

  scratch
    .run(
      r#"UPDATE "jobs" SET "held_kind" = 'seat', "held_for" = 'it waits for the seat' WHERE "id" = 62"#,
      vec![],
    )
    .await;

  assert_eq!(
    room(db, &roomy).await.unwrap().jobs,
    0,
    "a job waiting for a seat holds no room, thrown-away send or not"
  );

  scratch
    .run(
      r#"UPDATE "jobs" SET "held_kind" = NULL, "held_for" = NULL, "state" = 'reviewing' WHERE "id" = 62"#,
      vec![],
    )
    .await;

  assert_eq!(room(db, &roomy).await.unwrap().jobs, 0, "a job under review holds no room");
}

/// a room's daemon and a role's thrown-away run are no jobs at work: with only their executions open, the
/// machine counts none
#[tokio::test]
async fn a_room_daemon_and_a_role_apart_run_count_no_jobs() {
  let scratch = Scratch::new().await;
  let db = scratch.db();

  repository(db, "w1", "/checkouts/w1", &[]).await;
  apart_run(&scratch, "d1", "own--tester_bmo", "chat").await;
  apart_run(&scratch, "d2", "apart-reader-run-16487", "search").await;

  assert_eq!(at_work(db).await.unwrap(), vec![], "a run naming its own place is no worker here");

  let roomy = Machine {
    standing: standing(reading(Some(1.0), 12.0, 10.0, 100.0)),
    down: false,
  };

  assert_eq!(room(db, &roomy).await.unwrap().jobs, 0, "no job runs, so the machine counts none");
}

#[tokio::test]
async fn the_room_holds_on_the_machines_limits_and_then_on_agency_s_job_counts() {
  let scratch = Scratch::new().await;
  let db = scratch.db();

  workers(&scratch).await;

  let roomy = Machine {
    standing: standing(reading(Some(1.0), 12.0, 10.0, 100.0)),
    down: false,
  };

  assert_eq!(
    room(db, &roomy).await.unwrap().held,
    Vec::<String>::new(),
    "a roomy machine holds nothing"
  );

  let (jobs, browser_jobs, browsers) = {
    let room = room(db, &roomy).await.unwrap();

    (room.jobs, room.browser_jobs, room.browsers)
  };

  assert_eq!((jobs, browser_jobs, browsers), (2, 1, 3));

  // 8GB available is room, whatever the jobs at work may grow to: only the memory the machine lacks now holds a
  // launch, and a share reckoned ahead, a row an older deployment may still hold, holds nothing.
  let growing = Machine {
    standing: standing(reading(Some(1.0), 8.0, 10.0, 100.0)),
    down: false,
  };

  scratch
    .run(
      r#"INSERT INTO "settings" ("key", "value") VALUES ('machine_limit:launch_job_memory_gb', '2')"#,
      vec![],
    )
    .await;

  assert_eq!(
    room(db, &growing).await.unwrap().held,
    Vec::<String>::new(),
    "no growth is reckoned ahead: the machine is not short"
  );

  let short = Machine {
    standing: standing(reading(Some(5.04), 3.5, 50.0, 12.0)),
    down: false,
  };

  assert_eq!(
    room(db, &short).await.unwrap().held,
    vec![
      "memory pressure 5% >= 5%".to_owned(),
      "available memory 3.5GB < 4GB".to_owned(),
      "load 50 >= 24 threads x 2".to_owned(),
      "disk free 12GB < 20GB".to_owned(),
    ]
  );

  scratch
    .run(
      r#"INSERT INTO "settings" ("key", "value") VALUES
         ('machine_limit:launch_jobs', '2'), ('machine_limit:launch_browser_jobs', 'none'),
         ('machine_limit:launch_disk_free_gb', '10')"#,
      vec![],
    )
    .await;

  assert_eq!(
    room(db, &short).await.unwrap().held,
    vec![
      "memory pressure 5% >= 5%".to_owned(),
      "available memory 3.5GB < 4GB".to_owned(),
      "load 50 >= 24 threads x 2".to_owned(),
      "jobs in progress 2 >= 2".to_owned(),
    ],
    "a settings row replaces a limit, and a machine that is only short of room within it holds nothing"
  );

  let unread = room(
    db,
    &Machine {
      standing: Standing::unread(),
      down: true,
    },
  )
  .await
  .unwrap();

  assert_eq!(
    unread.held,
    vec!["jobs in progress 2 >= 2".to_owned()],
    "a standing that cannot be read holds nothing of the machine's part"
  );
  assert_eq!((unread.browser_jobs, unread.browsers), (0, 0));
}

/// the job-count limit counts only the jobs going on now: one waiting for a road, one waiting for a seat, one
/// under review, one on its close send and one whose close merged hold no room, and the reason names the count of
/// those going on
#[tokio::test]
async fn the_job_count_leaves_out_the_jobs_waiting_on_a_road_a_seat_a_review_or_their_close() {
  let scratch = Scratch::new().await;
  let db = scratch.db();
  let roomy = Machine {
    standing: standing(reading(Some(1.0), 12.0, 10.0, 100.0)),
    down: false,
  };

  workers(&scratch).await;
  repository(db, "w4", "/checkouts/w4", &[]).await;
  repository(db, "w5", "/checkouts/w5", &[]).await;
  job_at(&scratch, 51, 1901, "w1", "running").await;
  job_at(&scratch, 52, 1902, "w2", "running").await;
  job_at(&scratch, 53, 1903, "w3", "running").await;
  job_at(&scratch, 54, 1904, "w4", "starting").await;
  job_at(&scratch, 55, 1905, "w5", "running").await;
  scratch
    .run(
      r#"INSERT INTO "settings" ("key", "value") VALUES ('machine_limit:launch_jobs', '3')"#,
      vec![],
    )
    .await;

  let all_going = room(db, &roomy).await.unwrap();

  assert_eq!(
    (all_going.jobs, all_going.held.clone()),
    (5, vec!["jobs in progress 5 >= 3".to_owned()])
  );

  for sql in [
    r#"UPDATE "jobs" SET "held_kind" = 'road', "held_for" = 'no road answers' WHERE "id" = 51"#,
    r#"UPDATE "jobs" SET "state" = 'reviewing' WHERE "id" = 52"#,
    r#"UPDATE "jobs" SET "review_step" = 'close' WHERE "id" = 53"#,
  ] {
    scratch.run(sql, vec![]).await;
  }

  let resting = room(db, &roomy).await.unwrap();

  assert_eq!(
    (resting.jobs, resting.held.clone(), resting.browser_jobs),
    (2, vec![], 1),
    "a road's wait, a review and a close send hold no room, though a resting job's browser still counts"
  );

  scratch.run(r#"UPDATE "jobs" SET "close_merged" = true WHERE "id" = 54"#, vec![]).await;
  scratch
    .run(
      r#"UPDATE "settings" SET "value" = '1' WHERE "key" = 'machine_limit:launch_jobs'"#,
      vec![],
    )
    .await;

  assert_eq!(
    room(db, &roomy).await.unwrap().held,
    vec!["jobs in progress 1 >= 1".to_owned()],
    "a job whose close merged holds no room, and the reason names the jobs going on"
  );

  scratch.run(r#"UPDATE "jobs" SET "held_kind" = 'card' WHERE "id" = 55"#, vec![]).await;

  assert_eq!(room(db, &roomy).await.unwrap().jobs, 1, "a wait of another kind still counts the job");

  // A job waiting for a seat of its stage's role rests too: a checkout whose only open job waits for a seat holds
  // no room, whether its first send or a later stage waits for it.
  repository(db, "w6", "/checkouts/w6", &[]).await;
  repository(db, "w7", "/checkouts/w7", &[]).await;
  job_at(&scratch, 56, 1906, "w6", "starting").await;
  job_at(&scratch, 57, 1907, "w7", "running").await;

  for id in [56_i64, 57] {
    scratch
      .run(
        r#"UPDATE "jobs" SET "held_kind" = 'seat', "held_for" = 'it waits for the seat' WHERE "id" = $1"#,
        vec![id.into()],
      )
      .await;
  }

  assert_eq!(
    room(db, &roomy).await.unwrap().jobs,
    1,
    "a wait for a stage seat holds no room, at the first send or a later stage"
  );

  // A checkout with any job going on counts again: the one waiting for a seat in it is counted with it.
  job_at(&scratch, 58, 1908, "w6", "running").await;

  assert_eq!(
    room(db, &roomy).await.unwrap().jobs,
    2,
    "a checkout with a job going on counts, though a job in it waits for a seat"
  );
}

#[tokio::test]
async fn a_job_to_start_now_is_held_by_memory_and_disk_alone() {
  let scratch = Scratch::new().await;
  let db = scratch.db();
  let machine = |reading| Machine {
    standing: standing(reading),
    down: false,
  };

  workers(&scratch).await;
  scratch
    .run(
      r#"INSERT INTO "settings" ("key", "value") VALUES ('machine_limit:launch_jobs', '1')"#,
      vec![],
    )
    .await;

  let busy = machine(reading(Some(1.0), 12.0, 50.0, 100.0));

  assert_eq!(room(db, &busy).await.unwrap().held.len(), 2, "the load and the job count");
  assert_eq!(loan_room(db, &busy).await.unwrap().reasons, ["load 50 >= 24 threads x 2"]);
  assert!(!urgent_room(db, &busy).await.unwrap().held, "neither load nor job count holds it");

  for (short, reason) in [
    (reading(Some(6.0), 12.0, 50.0, 100.0), "memory pressure 6% >= 5%"),
    (reading(Some(1.0), 3.0, 50.0, 100.0), "available memory 3GB < 4GB"),
    (reading(Some(1.0), 12.0, 50.0, 12.0), "disk free 12GB < 20GB"),
  ] {
    assert_eq!(urgent_room(db, &machine(short)).await.unwrap().reasons, [reason]);
  }
}

#[tokio::test]
async fn a_held_launch_is_let_go_and_its_return_told_once_nothing_holds_and_a_withdrawal_tells_nothing() {
  let scratch = Scratch::new().await;
  let db = scratch.db();
  let bus = Bus::default();
  let mut returned = bus.subscribe::<MachineRoomReturned>();
  let notice = LaunchHeld {
    at: 1_000,
    held: vec!["memory pressure 6% >= 5%".into()],
  };
  let roomy = || Machine {
    standing: standing(reading(Some(1.0), 8.0, 10.0, 100.0)),
    down: false,
  };
  let held_by_memory = Machine {
    standing: standing(reading(Some(6.0), 8.0, 10.0, 100.0)),
    down: false,
  };

  assert!(!watch_held(db, &roomy(), &bus).await.unwrap(), "no notice, nothing to tell");

  tell_launch_held(db, &notice).await.unwrap();
  assert_eq!(launch_held(db).await.unwrap(), Some(notice.clone()));
  assert!(!watch_held(db, &held_by_memory, &bus).await.unwrap());
  assert_eq!(launch_held(db).await.unwrap(), Some(notice.clone()), "still held, the notice stands");
  assert!(returned.ready().is_none());

  assert!(watch_held(db, &roomy(), &bus).await.unwrap());
  assert_eq!(
    returned.ready(),
    Some(MachineRoomReturned {
      at: 1_000,
      held: vec!["memory pressure 6% >= 5%".into()]
    })
  );
  assert_eq!(launch_held(db).await.unwrap(), None);

  tell_launch_held(db, &notice).await.unwrap();
  tell_launch_held(
    db,
    &LaunchHeld {
      at: 2_000,
      held: vec![],
    },
  )
  .await
  .unwrap();
  assert_eq!(launch_held(db).await.unwrap(), None);
  assert!(!watch_held(db, &roomy(), &bus).await.unwrap());
  assert!(returned.ready().is_none(), "a withdrawn notice is let go without a word");
}

// The machine short of room, and the room's own state kept as the watch last left it.
async fn watching(
  scratch: &Scratch,
  short: bool,
  kept: Option<String>,
) -> (Vec<serde_json::Value>, Option<String>) {
  let (peers, vars) = stand().await;
  let machine = Machine {
    standing: standing(if short {
      reading(Some(1.0), 1.0, 10.0, 100.0)
    } else {
      reading(Some(1.0), 12.0, 10.0, 100.0)
    }),
    down: false,
  };

  if let Some(kept) = kept {
    agency_server::queue::settings::set(scratch.db(), ROOM_TOLD, &kept).await.unwrap();
  }

  watch_room(scratch.db(), &machine, &vars).await.unwrap();

  let said = peers.lock().unwrap().instructed();

  (said, agency_server::queue::settings::get(scratch.db(), ROOM_TOLD).await.unwrap())
}

#[tokio::test(flavor = "multi_thread")]
async fn a_shortage_of_room_is_told_to_no_one_before_it_has_lasted() {
  let scratch = Scratch::new().await;
  let (said, kept) = watching(&scratch, true, None).await;

  assert!(said.is_empty(), "{said:?}");
  assert!(kept.as_deref().is_some_and(|kept| kept.starts_with("short:")), "{kept:?}");

  let recent = format!("short:{}", agency_server::now_ms() - 60_000);
  let (said, kept) = watching(&scratch, true, Some(recent.clone())).await;

  assert!(said.is_empty(), "{said:?}");
  assert_eq!(kept, Some(recent), "the moment it began stands");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_shortage_that_ends_before_it_is_told_is_told_to_no_one() {
  let scratch = Scratch::new().await;
  let began = format!("short:{}", agency_server::now_ms() - 60_000);
  let (said, kept) = watching(&scratch, false, Some(began)).await;

  assert!(said.is_empty(), "no hold and no return: {said:?}");
  assert_eq!(kept.as_deref(), Some("free"));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_shortage_that_lasted_is_told_once_and_its_end_after_it() {
  let scratch = Scratch::new().await;
  let began = format!("short:{}", agency_server::now_ms() - 3_600_000);
  let (said, kept) = watching(&scratch, true, Some(began)).await;

  assert_eq!(said.len(), 1, "{said:?}");
  assert_eq!(said[0]["kind"], "machine-room-held");
  assert!(said[0].get("ridesForGood").is_none(), "the hold opens a round: {said:?}");
  assert_eq!(kept.as_deref(), Some("held"));

  let (said, kept) = watching(&scratch, false, None).await;

  assert_eq!(
    (said.len(), kept.as_deref()),
    (1, Some("free")),
    "the return is told once the hold was told: {said:?}"
  );
  assert_eq!(said[0]["kind"], "machine-room-returned");
  assert_eq!(said[0]["ridesForGood"], true, "the return rides the next round: {said:?}");
}
