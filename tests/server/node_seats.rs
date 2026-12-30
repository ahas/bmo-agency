//! A job's seat on a work node (docs/person-nodes.md, 「Who reaches a node」): its run is told by the shadow this machine keeps of
//! the node's checkout, and acts for its seat's account alone.

use std::path::Path;

use agency_server::person_nodes;
use agency_server::person_nodes::{Caller, Marks};
use agency_server::watches::links::checkout_shadow;

use crate::support::relations::Stub;
use crate::support::rows;
use crate::support::scratch::Scratch;

const DATA: &str = "/data";

struct Fixture {
  scratch: Scratch,
  relations: Stub,
}

impl Fixture {
  // Accounts 7 and 9, each with a PC of its own and a coder's seat, and the repositories `app`, this machine's,
  // and `tool`, which stands on node-a.
  async fn new() -> Self {
    let scratch = Scratch::new().await;
    let db = scratch.db();

    for (account, pc, seat) in [(7i64, "pc-7", "coder-07"), (9, "pc-9", "coder-09")] {
      let marks = Marks {
        co_owned: false,
        own: true,
        default: false,
      };

      person_nodes::set(db, &account.to_string(), pc, marks).await.unwrap().unwrap();
      scratch
        .run(
          r#"INSERT INTO "role_agents" ("name", "role", "owner_account") VALUES ($1, 'coder', $2)"#,
          vec![seat.into(), account.into()],
        )
        .await;
    }
    rows::repository(db, "app", "/work/app", &[]).await;
    rows::repository(db, "tool", "/work/tool", &[("node", "node-a".into())]).await;

    Self {
      scratch,
      relations: Stub::new().await,
    }
  }

  // The job `id` at work in the checkout `worker` at `path`, let in on `seat`.
  async fn job(&self, id: i64, worker: &str, path: &str, seat: &str) {
    self
      .scratch
      .run(
        r#"INSERT INTO "jobs" ("id", "item_id", "lease_id", "holder_name", "assignment_id", "worker_name",
             "state", "started_at", "prompt")
           VALUES ($1, $1, $1, 'tester', $1, $2, 'running', 1, 'the item')"#,
        vec![id.into(), worker.into()],
      )
      .await;
    self
      .scratch
      .run(
        r#"INSERT INTO "role_slot_requests" ("token", "request_key", "owner", "source", "role", "path",
             "provider", "model", "effort", "capacity", "state", "enqueued_at", "class", "seat")
           VALUES ($1, $1, $1, 'job', 'coder', $2, 'p', 'm', '', 1, 'active', 0, 'foreground', $3)"#,
        vec![format!("job-{id}").into(), path.into(), seat.into()],
      )
      .await;
  }

  // The account a coder's run acts for whose record names `node`'s shadow of `path`, and which of the PCs it
  // reaches.
  async fn acts(&self, node: &str, path: &str) -> (Option<String>, Vec<&'static str>) {
    self.acts_as("coder", node, path).await
  }

  async fn acts_as(&self, role: &str, node: &str, path: &str) -> (Option<String>, Vec<&'static str>) {
    let shadow = checkout_shadow(Path::new(DATA), node, path);
    let mut account = None;
    let mut reached = Vec::new();

    for pc in ["pc-7", "pc-9"] {
      let access = person_nodes::access(
        self.scratch.db(),
        Path::new(DATA),
        pc,
        Caller {
          agent: "run",
          role: Some(role),
          checkout: shadow.to_str(),
        },
        &self.relations.relations(),
      )
      .await
      .unwrap();

      account = access.account;
      reached.extend(access.reaches.then_some(pc));
    }

    (account, reached)
  }
}

fn seven() -> (Option<String>, Vec<&'static str>) {
  (Some("7".to_owned()), vec!["pc-7"])
}

fn nine() -> (Option<String>, Vec<&'static str>) {
  (Some("9".to_owned()), vec!["pc-9"])
}

fn nobody() -> (Option<String>, Vec<&'static str>) {
  (None, Vec::new())
}

#[tokio::test]
async fn a_job_on_a_node_acts_for_its_seat_s_account_and_reaches_that_account_s_pc_alone() {
  let fixture = Fixture::new().await;

  fixture.job(1, "app@node-a", "/work/app/", "coder-07").await;
  fixture.job(2, "tool", "/work/tool", "coder-09").await;

  assert_eq!(fixture.acts("node-a", "/work/app/").await, seven());
  assert_eq!(fixture.acts("node-a", "/work/app").await, seven());
  assert_eq!(fixture.acts("node-a", "/work/tool").await, nine(), "the repository's own node");
}

#[tokio::test]
async fn jobs_at_one_path_of_two_nodes_each_act_for_their_own_account() {
  let fixture = Fixture::new().await;

  fixture.job(1, "app@node-a", "/work/app", "coder-07").await;
  fixture.job(2, "app@node-b", "/work/app", "coder-09").await;

  assert_eq!(fixture.acts("node-a", "/work/app").await, seven());
  assert_eq!(fixture.acts("node-b", "/work/app").await, nine());
}

#[tokio::test]
async fn a_run_no_seat_of_an_account_stands_for_acts_for_none() {
  let fixture = Fixture::new().await;

  fixture.job(1, "app@node-a", "/work/app", "coder-07").await;

  assert_eq!(fixture.acts("node-a", "/work/app").await, seven());
  assert_eq!(fixture.acts_as("writer", "node-a", "/work/app").await, nobody(), "another role");
  assert_eq!(fixture.acts("node-b", "/work/app").await, nobody(), "no job on that node");
  assert_eq!(fixture.acts("node-a", "/work/other").await, nobody(), "no job in that checkout");

  for (broken, mended) in [
    (
      r#"UPDATE "role_slot_requests" SET "state" = 'waiting'"#,
      r#"UPDATE "role_slot_requests" SET "state" = 'active'"#,
    ),
    (
      r#"UPDATE "role_slot_requests" SET "owner" = 'u7'"#,
      r#"UPDATE "role_slot_requests" SET "owner" = 'job-1'"#,
    ),
    (
      r#"UPDATE "role_agents" SET "owner_account" = NULL"#,
      r#"UPDATE "role_agents" SET "owner_account" = 7 WHERE "name" = 'coder-07'"#,
    ),
  ] {
    fixture.scratch.run(broken, vec![]).await;
    assert_eq!(fixture.acts("node-a", "/work/app").await, nobody(), "{broken}");
    fixture.scratch.run(mended, vec![]).await;
    assert_eq!(fixture.acts("node-a", "/work/app").await, seven(), "{mended}");
  }
}

#[tokio::test]
async fn checkouts_of_one_node_sharing_a_shadow_s_name_are_told_for_neither() {
  let fixture = Fixture::new().await;

  fixture.job(1, "app@node-a", "/work/a-b", "coder-07").await;

  assert_eq!(fixture.acts("node-a", "/work/a-b").await, seven());

  fixture.job(2, "tool", "/work/a/b", "coder-09").await;

  assert_eq!(fixture.acts("node-a", "/work/a-b").await, nobody());
  assert_eq!(fixture.acts("node-a", "/work/a/b").await, nobody());
}
