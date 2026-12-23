//! The role slots (docs/role-slots.md): the grounds and the asks their tests stand on.

mod agents;
mod letting_in;
mod most_runs;
mod returning;
mod roads;

use agency_server::order_run::dispatch;
use agency_server::order_run::dispatch::{Asked, Wanted, acquire, enqueue, finish, used};
use agency_server::places::Ground;
use agency_server::role_agents::{ItemSeats, Taker, item_seats};

use crate::support::grounds::{deepseek_balance, openrouter_road, provider_balance, seeded};
use crate::support::scratch::Scratch;

fn asked<'a>(role: &'a str, key: &str) -> Asked<'a> {
  Asked {
    request_key: format!("test:{key}"),
    owner: format!("owner:{key}"),
    wanted: Wanted {
      role,
      path: Some("/checkouts/one"),
      fixed: None,
      agent: None,
    },
    place_key: None,
    ..Asked::default()
  }
}

async fn ask(ground: &Ground, role: &str, key: &str) -> dispatch::Request {
  enqueue(ground, &asked(role, key), "job", async |_, _| Ok(())).await.unwrap()
}

async fn admitted(ground: &Ground, held: &dispatch::Request) -> bool {
  let now = dispatch::request(&ground.db, &held.token).await.unwrap().unwrap();

  acquire(ground, &now).await.unwrap().is_some()
}

// A role a test declares itself, on the search line with two roads of its own and following no asker, with the agent
// its cap gives it laid on the first road.
async fn declare_own_road(scratch: &Scratch) {
  scratch
    .run(
      r#"INSERT INTO "roles" ("name", "label", "bundles", "max_concurrent", "position", "created_at", "updated_at",
           "line", "provider_order", "fold_ratio", "sessions", "follows_asker")
         VALUES ('own-road', 'Own road', '[]', 1, 99, 1, 1, 'search',
           '[{"provider":"claude-code","model":"claude-haiku-4-5-20251001","effort":"low"},
             {"provider":"deepseek","model":"deepseek-flash","effort":"low"}]', 0.5, 'fresh', 0)"#,
      vec![],
    )
    .await;
  crate::support::rows::reseated(scratch.db()).await;
}

// The seat one request was let in on, as the line now keeps it.
async fn the_seat(ground: &Ground, held: &dispatch::Request) -> Option<String> {
  dispatch::request(&ground.db, &held.token).await.unwrap().unwrap().seat
}
