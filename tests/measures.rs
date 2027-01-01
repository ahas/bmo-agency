//! How long the paths run most take, printed for two trees to be compared on one machine. Run by hand:
//! `bmo-testbed cargo test --release -p agency-checks --test main measures:: -- --ignored --nocapture
//! --test-threads 1`.

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use agency_server::door::resident::Ending;
use agency_server::door::tool_clock::{NoQuestion, ToolClock, Watch};
use agency_server::now_ms;
use agency_server::order_run::dispatch::{self, Asked, Wanted, enqueue};
use agency_testing::door::{answer, append, handed, send_end};
use policy::tool_clock::TOOL_CLOCK;
use serde_json::{Value, json};

use crate::server::door::stop_rest::{prompt_taken, put_unstopped, stage};
use crate::support::grounds::seeded;
use crate::support::scratch::Scratch;

const ROUNDS: usize = 5;

fn cpu() -> Duration {
  // SAFETY: getrusage writes the whole of the value it is handed.
  let used = unsafe {
    let mut used = std::mem::zeroed::<libc::rusage>();

    libc::getrusage(libc::RUSAGE_SELF, &mut used);
    used
  };
  let of = |time: libc::timeval| Duration::new(time.tv_sec as u64, time.tv_usec as u32 * 1_000);

  of(used.ru_utime) + of(used.ru_stime)
}

fn told(name: &str, mut walls: Vec<Duration>, mut cpus: Vec<Duration>) {
  let host = std::fs::read_to_string("/proc/sys/kernel/hostname").unwrap_or_default();
  let each = |times: &[Duration]| {
    times
      .iter()
      .map(|time| format!("{:.2}", time.as_secs_f64() * 1000.0))
      .collect::<Vec<_>>()
      .join(" ")
  };

  let runs = (each(&walls), each(&cpus));

  walls.sort();
  cpus.sort();
  println!(
    "MEASURE {name} host={} wall_median_ms={} cpu_median_ms={} wall_ms=[{}] cpu_ms=[{}]",
    host.trim(),
    each(&walls[walls.len() / 2..][..1]),
    each(&cpus[cpus.len() / 2..][..1]),
    runs.0,
    runs.1,
  );
}

// A record of a send that has made many calls, each answered but the last.
fn long_record(lines: usize) -> Vec<Value> {
  let at = chrono::Utc::now().to_rfc3339();

  (0..lines)
    .map(|line| {
      let call = format!("t{}", line / 2);

      if line % 2 == 0 {
        json!({ "type": "assistant", "timestamp": at, "message": { "id": format!("m{line}"),
          "model": "claude-sonnet-5", "role": "assistant", "content": [{ "type": "tool_use", "id": call,
          "name": "Bash", "input": { "command": format!("rg -n word{line} src") } }] } })
      } else {
        json!({ "type": "user", "timestamp": at, "message": { "content": [{ "type": "tool_result",
          "tool_use_id": call, "content": "src/lib.rs:1: word" }] } })
      }
    })
    .collect()
}

#[tokio::test]
#[ignore = "a measure, run by hand"]
async fn a_look_at_the_calls_of_a_long_record() {
  let records = long_record(4_999);
  let program = std::process::id() as i32;
  let (mut walls, mut cpus) = (Vec::new(), Vec::new());

  for _ in 0..ROUNDS {
    let mut watch = Watch::new(ToolClock::from(&TOOL_CLOCK.call));
    let start = now_ms();
    let (wall, used) = (Instant::now(), cpu());

    for look in 0..1_000 {
      watch.look("measured", &records, 0, program, start + look * 100, &mut NoQuestion).await;
    }

    walls.push(wall.elapsed());
    cpus.push(cpu() - used);
  }

  told("tool_clock_look_x1000", walls, cpus);
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "a measure, run by hand"]
async fn a_send_put_into_a_stand_in_pane() {
  let (mut walls, mut cpus) = (Vec::new(), Vec::new());

  for round in 0..ROUNDS {
    let stage = stage(&format!("measure-{round}")).await;
    let (herdr, record, command) = (stage.herdr.clone(), stage.record.clone(), stage.send.command.clone());
    let writing = tokio::spawn(async move {
      let pane = prompt_taken(&herdr, &command).await;

      herdr.agent_status(&pane, "working");
      append(&record, &[handed("the work"), answer("Done."), send_end()]);
      herdr.agent_status(&pane, "idle");
    });
    let notes = Arc::new(Mutex::new(Vec::new()));
    let (wall, used) = (Instant::now(), cpu());
    let (ended, ()) =
      put_unstopped(&stage.ground, &stage.send, &stage.herdr, &stage.record, &notes, writing).await;

    walls.push(wall.elapsed());
    cpus.push(cpu() - used);
    assert!(matches!(ended, Ending::Answered { .. }), "{ended:?}");
  }

  told("resident_put", walls, cpus);
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "a measure, run by hand"]
async fn the_seats_of_a_role_with_many_agents() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let ground = seeded(scratch.db(), home.path()).await;

  scratch
    .run(
      r#"INSERT INTO "roles" ("name", "label", "bundles", "max_concurrent", "position", "created_at", "updated_at",
           "line", "provider_order", "fold_ratio", "sessions", "follows_asker")
         VALUES ('crowd', 'Crowd', '[]', 50, 99, 1, 1, 'search',
           '[{"provider":"claude-code","model":"claude-haiku-4-5-20251001","effort":"low"}]', 0.5, 'fresh', 0)"#,
      vec![],
    )
    .await;
  crate::support::rows::reseated(scratch.db()).await;
  crate::support::rows::taking_work(scratch.db()).await;

  let asked = Asked {
    request_key: "measure:seats".to_owned(),
    owner: "measure:seats".to_owned(),
    wanted: Wanted {
      role: "crowd",
      path: Some("/checkouts/one"),
      fixed: None,
      agent: None,
    },
    ..Asked::default()
  };
  let held = enqueue(&ground, &asked, "job", async |_, _| Ok(())).await.unwrap();
  let role = agency_server::agent_roles::named(&ground.db, "crowd").await.unwrap().unwrap();
  let (mut walls, mut cpus) = (Vec::new(), Vec::new());

  for _ in 0..ROUNDS {
    let (wall, used) = (Instant::now(), cpu());

    for _ in 0..200 {
      let seats = dispatch::seats_for(&ground, &held, &role).await.unwrap();

      assert_eq!(seats.len(), 50);
    }

    walls.push(wall.elapsed());
    cpus.push(cpu() - used);
  }

  told("seats_for_50_agents_x200", walls, cpus);
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "a measure, run by hand"]
async fn a_chat_request_through_the_model_gateway() {
  let (walls, cpus) = crate::llm_gateway::contract::timed_requests(ROUNDS, 500).await;

  told("gateway_chat_request_x500", walls, cpus);
}
