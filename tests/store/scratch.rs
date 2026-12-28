//! The scratch store's own harness (crates/testing/src/scratch.rs): every binary stands apart on the test server by a
//! claim it holds there, its databases carry that claim in their names, and the sweep before a binary's first
//! database drops what a binary that is gone left by whether its claim is still held, never by a process id read
//! against this machine's process table.

use agency_testing::connections::seats_in;
use sqlx::{Connection as _, Executor as _};

use crate::support::scratch::{CLAIM_CLASS, COPY, Owner, Scratch, claim, name_of, owner_of, server, sweep};

#[test]
fn a_binary_holds_a_seat_even_where_no_connection_is_free_and_more_as_more_are() {
  let one = 2 * (agency_server::STORE_CONNECTIONS + 2);

  assert_eq!(seats_in(0), 1);
  assert_eq!(seats_in(3 * one), 3);
}

#[test]
fn a_name_says_whose_it_is_by_its_claim_and_one_from_before_claims_by_its_process() {
  assert_eq!(owner_of(&name_of(COPY, 0x00ab_cdef, 7)), Some(Owner::Claim(0x00ab_cdef)));
  assert_eq!(owner_of("agency_rs_tmpl_x0000002a_0"), Some(Owner::Claim(42)));
  assert_eq!(owner_of("agency_rs_copy_3415329_514"), Some(Owner::Process(3_415_329)));
  assert_eq!(owner_of("agency_rs_tmpl_3415329"), Some(Owner::Process(3_415_329)));

  for foreign in [
    "agency_ts_copy_1_ab_0",
    "agency_rs_missing_9",
    "agency_rs_copy_xabc_1",
    "agency_rs_copy_x0000002a_y",
  ] {
    assert_eq!(owner_of(foreign), None, "{foreign} is no name of this harness");
  }
}

#[tokio::test]
async fn a_test_s_copy_carries_its_binary_s_claim_which_the_server_sees_held() {
  let scratch = Scratch::new().await;
  let database = scratch.address();
  let name = database.split('?').next().unwrap().rsplit('/').next().unwrap();

  assert_eq!(owner_of(name), Some(Owner::Claim(claim())));
  assert!(held(claim()).await, "the binary's claim is not held on the server");
}

// What another binary left stays while that binary holds its claim, whatever process ids either carries, and goes
// with the next sweep once the claim is let go.
#[tokio::test]
async fn the_sweep_keeps_a_database_while_its_claim_is_held_and_drops_it_once_let_go() {
  claim();

  let mut other = server().await.unwrap();
  let key = loop {
    let key = drawn_key();
    let taken: bool = sqlx::query_scalar("SELECT pg_try_advisory_lock($1, $2)")
      .bind(CLAIM_CLASS)
      .bind(key as i32)
      .fetch_one(&mut other)
      .await
      .unwrap();

    if taken {
      break key;
    }
  };
  let left = name_of(COPY, key, 0);
  let mut admin = server().await.unwrap();

  admin
    .execute(format!("CREATE DATABASE \"{left}\" TEMPLATE template0").as_str())
    .await
    .unwrap();

  sweep().await;
  assert!(
    stands(&mut admin, &left).await,
    "a database of a binary that holds its claim was dropped"
  );

  other.close().await.unwrap();
  until_let_go(key).await;

  // A sweep leaves a database any session is on, a server's own worker visiting it among them, so the next
  // sweep is waited for as a binary's next start would be.
  for _ in 0..400 {
    sweep().await;

    if !stands(&mut admin, &left).await {
      return admin.close().await.unwrap();
    }

    tokio::time::sleep(std::time::Duration::from_millis(25)).await;
  }

  panic!("a database whose claim was let go was left");
}

// A key drawn from the operating system's own seed, as a binary draws its claim.
fn drawn_key() -> u32 {
  use std::hash::{BuildHasher, Hasher};

  std::collections::hash_map::RandomState::new().build_hasher().finish() as u32
}

async fn held(key: u32) -> bool {
  let mut admin = server().await.unwrap();
  let held: bool = sqlx::query_scalar(
    "SELECT EXISTS (SELECT 1 FROM pg_locks WHERE locktype = 'advisory' AND classid::bigint = $1 \
     AND objid::bigint = $2 AND objsubid = 2 AND granted)",
  )
  .bind(i64::from(CLAIM_CLASS))
  .bind(i64::from(key))
  .fetch_one(&mut admin)
  .await
  .unwrap();

  admin.close().await.unwrap();
  held
}

// Waited out until the server has let the closed connection's claim go, as it does once that session's backend
// has ended.
async fn until_let_go(key: u32) {
  for _ in 0..400 {
    if !held(key).await {
      return;
    }

    tokio::time::sleep(std::time::Duration::from_millis(25)).await;
  }

  panic!("the closed connection's claim was never let go");
}

async fn stands(admin: &mut sqlx::PgConnection, database: &str) -> bool {
  sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM pg_database WHERE datname = $1)")
    .bind(database)
    .fetch_one(admin)
    .await
    .unwrap()
}
