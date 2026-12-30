//! This machine's pass over the temporary folders of ended sessions (`agency_server::session_temps`), each test
//! on a temporary folder of its own.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;

use agency_server::now_ms;
use agency_server::session_temps::{keep_list, pass, tell_large};
use harness_providers::claude_code::ClaudeCode;
use node_link::frame::Frame;
use session_temps::{Large, Report, Running, Why, folder_name};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::UnixListener;
use tokio::sync::mpsc;

use crate::support::grounds::{ground_of_own_data, ground_on};
use crate::support::rows::supervisor;
use crate::support::scratch::Scratch;

const ENDED: &str = "3a0c0a45-fe35-4730-b465-cbc5ac28f322";

async fn role_session(scratch: &Scratch, path: &Path, session: &str, answered: i64, held: i64) {
  scratch
    .run(
      r#"INSERT INTO "role_sessions" ("role", "path", "provider", "model", "command_key", "session", "opened_at",
           "answered_at", "held") VALUES ($1, $2, 'claude-code', 'claude-opus-5', $1, $1, 0, $3, $4)"#,
      vec![session.into(), path.to_str().unwrap().into(), answered.into(), held.into()],
    )
    .await;
}

#[tokio::test]
async fn each_standing_session_is_kept_and_a_failed_read_is_no_short_list() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let ground = ground_on(scratch.db().clone(), home.path());
  let now = now_ms();
  let since = now - 10_000;
  let (old, warm) = (now - 1_000_000_000, now - 60_000);

  scratch
    .run(
      r#"INSERT INTO "jobs" ("id", "item_id", "lease_id", "holder_name", "assignment_id", "worker_name",
           "run_name", "state", "started_at", "prompt", "review_session")
         VALUES (41, 1, 1, 'holder', 1, 'worker-a', 'job-41', 'reviewing', 1, 'work', '{"session":"reviewed"}'),
                (42, 2, 2, 'holder', 2, 'worker-b', 'job-42', 'ended', 1, 'work', '{"session":"gone-review"}')"#,
      vec![],
    )
    .await;

  for (run, session, ended) in [
    ("job-41", "of-a-live-job", Some(old)),
    ("job-42", "of-an-ended-job", Some(old)),
    ("chat-1", "open", None),
    ("chat-2", "just-ended", Some(now)),
  ] {
    scratch
      .run(
        r#"INSERT INTO "run_liveness" ("execution", "run", "line", "session", "phase", "opened_at", "written_at",
             "ended_at") VALUES ($2, $1, 'worker', $2, 'working', 1, 1, $3)"#,
        vec![run.into(), session.into(), ended.into()],
      )
      .await;
  }

  let cwd = home.path().join("checkout");

  fs::create_dir_all(&cwd).unwrap();

  let record =
    ClaudeCode::records_under(&ClaudeCode::machine_config_dir(&ground.machine()), &cwd, "resumable")
      .swap_remove(0);

  fs::create_dir_all(record.parent().unwrap()).unwrap();
  fs::write(&record, "").unwrap();
  role_session(&scratch, &cwd, "resumable", warm, 0).await;
  role_session(&scratch, &cwd, "record-gone", warm, 0).await;
  role_session(&scratch, &cwd, "only-held", old, 1).await;
  role_session(&scratch, &cwd, "answered-lately", now, 0).await;
  // A newer row of the same key that no run would take hides nothing.
  scratch
    .run(
      r#"INSERT INTO "role_sessions" ("role", "path", "provider", "model", "command_key", "session", "opened_at",
           "answered_at", "dropped")
         VALUES ('resumable', $1, 'claude-code', 'claude-opus-5', 'resumable', 'newer-dropped', 0, $2, 1)"#,
      vec![cwd.to_str().unwrap().into(), (now - 50_000).into()],
    )
    .await;
  scratch
    .run(
      r#"INSERT INTO "room_sessions" ("agent", "chat_id", "generation", "opened_at", "harness_session")
         VALUES ('pal', 1, 1, 1, 'room')"#,
      vec![],
    )
    .await;
  scratch
    .run(
      r#"INSERT INTO "own_room_sessions" ("session", "agent", "chat_id", "session_id")
         VALUES ('own', 'pal', 2, 'own-room')"#,
      vec![],
    )
    .await;
  supervisor(scratch.db(), "pal", &[("session_id", "supervisor".into())]).await;
  scratch
    .run(
      r#"INSERT INTO "settings" ("key", "value") VALUES ('agent_session:job-worker:w', '{"id":"held"}'),
           ('agent_session_shelf:job-worker:w', '{"m":{"id":"shelved"}}')"#,
      vec![],
    )
    .await;

  let kept: BTreeSet<String> = keep_list(&ground, since, now).await.unwrap().into_iter().collect();
  let expected = [
    "of-a-live-job",
    "reviewed",
    "open",
    "just-ended",
    "answered-lately",
    "resumable",
    "room",
    "own-room",
    "supervisor",
    "held",
    "shelved",
  ];

  assert_eq!(kept, expected.into_iter().map(str::to_owned).collect());

  scratch
    .run(
      r#"UPDATE "settings" SET "value" = 'torn' WHERE "key" = 'agent_session:job-worker:w'"#,
      vec![],
    )
    .await;
  assert!(keep_list(&ground, since, now).await.is_err());
}

#[tokio::test]
async fn a_pass_waits_its_span_and_removes_nothing_on_a_copy_or_a_failed_read() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let base = tempfile::tempdir().unwrap();
  let uid = std::os::unix::fs::MetadataExt::uid(&fs::metadata(base.path()).unwrap());
  let folder = base.path().join(format!("claude-{uid}/s/{}", folder_name(ENDED)));
  let later = now_ms() + 73 * 3_600_000;
  let own = ground_of_own_data(scratch.db().clone(), home.path(), &BTreeMap::new());
  let copy = ground_on(scratch.db().clone(), home.path());

  fs::create_dir_all(&folder).unwrap();

  assert_eq!(pass(&copy, base.path(), later, Running::default).await, Ok(None));

  scratch
    .run(
      r#"INSERT INTO "settings" ("key", "value") VALUES ('agent_session:job-worker:w', 'torn')"#,
      vec![],
    )
    .await;
  assert!(pass(&own, base.path(), later, Running::default).await.is_err());
  assert!(folder.exists());

  scratch.run(r#"DELETE FROM "settings" WHERE "key" LIKE 'agent_session%'"#, vec![]).await;

  let report = pass(&own, base.path(), later, Running::default).await.unwrap().unwrap();

  assert_eq!(report.removed.folders, 1);
  assert!(!folder.exists());
  assert_eq!(pass(&own, base.path(), later + 1_000, Running::default).await, Ok(None));
  assert!(pass(&own, base.path(), later + 3_600_000, Running::default).await.unwrap().is_some());
}

#[tokio::test]
async fn a_large_folder_is_told_once_while_it_stands() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let vars = BTreeMap::from([
    ("BMO_RECEIVER_URL".to_owned(), "http://127.0.0.1:9".to_owned()),
    ("BMO_RECEIVER_TOKEN".to_owned(), "token".to_owned()),
  ]);
  let ground = ground_of_own_data(scratch.db().clone(), home.path(), &vars);
  let folder = home.path().join("s").join(folder_name(ENDED));
  let large = [Large {
    path: folder.to_str().unwrap().to_owned(),
    bytes: 11_000_000_000,
    kept: Some(Why::Recent),
  }];
  let told = r#"SELECT COUNT(*) FROM "notices" WHERE "key" LIKE 'session-temp-large:%'"#;
  let marked = r#"SELECT COUNT(*) FROM "settings" WHERE "key" = 'session_temps_told:this-machine'"#;

  fs::create_dir_all(&folder).unwrap();
  tell_large(&ground, None, &large).await.unwrap();
  assert_eq!(scratch.count(told, vec![]).await, 1);

  // Its notice sent and gone, it is not owed again.
  scratch.run(r#"DELETE FROM "notices""#, vec![]).await;
  tell_large(&ground, None, &large).await.unwrap();
  assert_eq!(scratch.count(told, vec![]).await, 0);
  assert_eq!(scratch.count(marked, vec![]).await, 1);

  // Removed by a later pass, it was told already.
  fs::remove_dir(&folder).unwrap();
  tell_large(
    &ground,
    None,
    &[Large {
      kept: None,
      ..large[0].clone()
    }],
  )
  .await
  .unwrap();
  assert_eq!(scratch.count(told, vec![]).await, 0);
  assert_eq!(scratch.count(marked, vec![]).await, 0);
}

/// A stand-in for a link's control socket, answering every request with `answer` and handing on what it was
/// asked.
fn link(folder: &Path, answer: &'static str) -> mpsc::UnboundedReceiver<Frame> {
  let (asked, asking) = mpsc::unbounded_channel();

  fs::create_dir_all(folder).unwrap();

  let listener = UnixListener::bind(folder.join("control.sock")).unwrap();

  tokio::spawn(async move {
    while let Ok((stream, _)) = listener.accept().await {
      let (reading, mut writing) = stream.into_split();
      let mut line = String::new();

      BufReader::new(reading).read_line(&mut line).await.unwrap();
      let _ = asked.send(Frame::read(&line).expect("a frame"));
      writing.write_all(format!("{answer}\n").as_bytes()).await.unwrap();
    }
  });

  asking
}

#[tokio::test]
async fn every_ready_node_is_asked_and_its_answer_is_told_once() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let vars = BTreeMap::from([
    ("BMO_RECEIVER_URL".to_owned(), "http://127.0.0.1:9".to_owned()),
    ("BMO_RECEIVER_TOKEN".to_owned(), "token".to_owned()),
  ]);
  let ground = ground_of_own_data(scratch.db().clone(), home.path(), &vars);
  let nodes = ground.roots.data.join("nodes");
  let base = home.path().join("tmp");
  let hour = 3_600_000;
  let now = now_ms();

  supervisor(scratch.db(), "watcher", &[]).await;
  scratch.run(r#"UPDATE "supervisors" SET "session_id" = 'standing'"#, vec![]).await;
  scratch
    .run(
      r#"INSERT INTO "node_workplaces" ("node", "root", "home", "state", "created_at", "updated_at")
         VALUES ('down', '~/w', '/home/tester', 'ready', 0, 0), ('old', '~/w', '/home/tester', 'ready', 0, 0),
                ('up', '~/w', '/home/tester', 'ready', 0, 0), ('unset', '~/w', NULL, 'missing', 0, 0)"#,
      vec![],
    )
    .await;

  let mut up = link(&nodes.join("up"), r#"{"ok":true}"#);
  let mut old = link(&nodes.join("old"), r#"{"state":"connected"}"#);
  let mut unset = link(&nodes.join("unset"), r#"{"ok":true}"#);

  assert!(pass(&ground, &base, now, Running::default).await.unwrap().is_some());

  let Frame::SweepTemps { asked, rules } = up.try_recv().expect("the node asked") else {
    panic!("another frame")
  };

  assert_eq!(asked, now);
  assert_eq!(rules.keep, ["standing"]);
  assert!(old.try_recv().is_ok(), "one node's refusal stops no other's request");
  assert!(unset.try_recv().is_err(), "a node that is not ready is left alone");

  // The node's answer, as its link writes it: its folder stands on no path of this machine's.
  let report = Report {
    large: vec![Large {
      path: "/nowhere/claude-1000/s/000000000001".to_owned(),
      bytes: 11_000_000_000,
      kept: Some(Why::Recent),
    }],
    ..Report::default()
  };
  let answer = |at: i64| serde_json::json!({ "at": at, "report": report }).to_string();
  let told = r#"SELECT COUNT(*) FROM "notices" WHERE "key" LIKE 'session-temp-large:%on node up'"#;
  let kept = r#"SELECT COUNT(*) FROM "settings" WHERE "key" = 'session_temps:up' AND "value" LIKE $1"#;

  fs::write(nodes.join("up").join("session-temps.json"), answer(now)).unwrap();
  pass(&ground, &base, now + hour, Running::default).await.unwrap();
  assert_eq!(scratch.count(told, vec![]).await, 1);
  assert_eq!(scratch.count(kept, vec![format!("%{now}%").into()]).await, 1);

  // Neither the same answer again nor a later one naming the same folder tells it twice.
  scratch.run(r#"DELETE FROM "notices""#, vec![]).await;
  pass(&ground, &base, now + 2 * hour, Running::default).await.unwrap();
  fs::write(nodes.join("up").join("session-temps.json"), answer(now + hour)).unwrap();
  pass(&ground, &base, now + 3 * hour, Running::default).await.unwrap();
  assert_eq!(scratch.count(told, vec![]).await, 0);
  assert_eq!(scratch.count(kept, vec![format!("%{}%", now + hour).into()]).await, 1);
}
