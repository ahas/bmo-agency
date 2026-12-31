//! A room forgotten: every row of agency's own tables naming the room goes but a job's run-log lines and
//! the supervisors, which stay with their reason; a dry run writes nothing; and another room's rows are left. A room moved: what names it
//! takes the new number, its messages theirs, and nothing that names a person or a run does.

use agency_server::outbox::key_moved;
use agency_server::rooms::{MessageMove, forget, move_room, moves_with_a_room, names_a_room, one_per_room};
use agency_server::run_pickup;
use agency_server::run_pickup::InFlight;
use agency_server::supervisor_run::sessions::OF_A_ROOMS_SESSION;
use serde_json::{Value, json};

use crate::support::rows::room_settings;
use crate::support::scratch::Scratch;

async fn seed(scratch: &Scratch, room: i64) {
  for (job, text) in [(None::<i64>, "said"), (Some(5), "a job's send")] {
    scratch
      .run(
        r#"INSERT INTO "agent_log" ("agent", "run", "chat_id", "at", "kind", "text", "job_id")
           VALUES ('pal', 'r', $1, 1, 'text', $2, $3)"#,
        vec![room.into(), text.into(), job.into()],
      )
      .await;
  }

  scratch
    .run(
      r#"INSERT INTO "room_sessions" ("agent", "chat_id", "generation", "opened_at") VALUES ('pal', $1, 1, 1)"#,
      vec![room.into()],
    )
    .await;
}

#[test]
fn a_column_naming_a_room_is_told_by_its_name() {
  assert!(names_a_room("chat_id") && names_a_room("chat_title") && names_a_room("origin_chat"));
  assert!(!names_a_room("chatter") && !names_a_room("agent"));
}

#[tokio::test]
async fn a_room_forgotten_takes_its_rows_but_a_jobs_lines_and_leaves_another_rooms() {
  let scratch = Scratch::new().await;

  seed(&scratch, -7).await;
  seed(&scratch, -8).await;

  let rows = |room: i64| {
    scratch.count(
      r#"SELECT (SELECT COUNT(*) FROM "agent_log" WHERE "chat_id" = $1)
              + (SELECT COUNT(*) FROM "room_sessions" WHERE "chat_id" = $1)"#,
      vec![room.into()],
    )
  };
  let asked = forget(scratch.db(), -7, true).await.unwrap();

  assert_eq!(rows(-7).await, 3, "a dry run writes nothing");
  assert_eq!(asked.gone.get("agent_log"), Some(&1));
  assert_eq!(asked.gone.get("room_sessions"), Some(&1));
  assert_eq!(asked.stayed.len(), 1);
  assert_eq!((asked.stayed[0].table.as_str(), asked.stayed[0].rows), ("agent_log", 1));

  let forgotten = forget(scratch.db(), -7, false).await.unwrap();

  assert_eq!(forgotten, asked);
  assert_eq!(rows(-7).await, 1, "the job's line stays");
  assert_eq!(rows(-8).await, 3, "another room's rows are left");
}

#[tokio::test]
async fn a_room_forgotten_leaves_the_supervisor_whose_session_last_ran_there() {
  let scratch = Scratch::new().await;

  scratch
    .run(
      r#"INSERT INTO "supervisors" ("name", "label", "session_scope", "prompt_shape", "warming", "fold_ratio",
           "builtin", "chat_id", "runs", "created_at", "updated_at")
         VALUES ('pal', 'Pal', 'agent', 'window', '{}', 0.5, 1, -7, 0, 1, 1)"#,
      vec![],
    )
    .await;

  let asked = forget(scratch.db(), -7, true).await.unwrap();

  assert_eq!(asked.gone.get("supervisors"), None, "{asked:?}");
  assert!(
    asked.stayed.iter().any(|stayed| stayed.table == "supervisors" && stayed.rows == 1),
    "{asked:?}"
  );

  forget(scratch.db(), -7, false).await.unwrap();

  assert_eq!(
    scratch
      .count(r#"SELECT COUNT(*) FROM "supervisors" WHERE "name" = 'pal'"#, vec![])
      .await,
    1,
    "the supervisor stands after its room is forgotten"
  );
}

// Every store column and key a room's move rewrites, as one text, so a move is compared row by row.
async fn picture(scratch: &Scratch) -> String {
  let mut picture = String::new();

  for table in [
    "agent_log",
    "jobs",
    "notices",
    "relays",
    "room_sessions",
    "runs",
    "session_loads",
    "session_resets",
    "settings",
    "supervisors",
  ] {
    let rows = store::all(
      scratch.db(),
      &format!(r#"SELECT to_jsonb("row")::text AS "row" FROM "{table}" AS "row" ORDER BY 1"#),
      vec![],
    )
    .await
    .unwrap();

    for row in rows {
      picture.push_str(&format!("{table} {}\n", row.try_get::<String>("", "row").unwrap()));
    }
  }

  picture
}

async fn texts(scratch: &Scratch, sql: &str) -> Vec<String> {
  store::all(scratch.db(), sql, vec![])
    .await
    .unwrap()
    .iter()
    .map(|row| row.try_get::<String>("", "text").unwrap())
    .collect()
}

// A room 7 of the agent `pal`, the same number naming a person, with one row of each kind that names a room.
async fn furnish(scratch: &Scratch) {
  for sql in [
    r#"INSERT INTO "room_sessions" ("agent", "chat_id", "generation", "opened_at", "last_message_id")
       VALUES ('pal', 7, 2, 1, 11), ('pal', 77, 1, 1, 11)"#,
    r#"INSERT INTO "session_resets" ("agent", "chat_id", "asked_by", "asked_at", "reason")
       VALUES ('pal', 7, '7', 1, 'asked')"#,
    r#"INSERT INTO "runs" ("agent", "chat_id", "work_unit", "depth", "started_at", "message_id", "round")
       VALUES ('pal', 7, 'chat:7:1', 0, 1, 10, 'round:7:1'), ('pal', 7, 'chat:7:2', 0, 2, 11, NULL),
              ('pal', 7, 'chat:7:3', 0, 3, 99, NULL), ('pal', 8, 'chat:8:1', 0, 4, 10, NULL)"#,
    r#"INSERT INTO "relays" ("from_agent", "to_agent", "chat_id", "kind", "line", "state", "created_at")
       VALUES ('pal', 'mate', 7, 'line', 'for 7', 'answered', 1)"#,
    r#"INSERT INTO "jobs" ("item_id", "lease_id", "holder_name", "assignment_id", "worker_name", "room_id", "state",
         "started_at", "prompt")
       VALUES (7, 7, 'h', 7, 'w', 7, 'ended', 1, 'for 7')"#,
    r#"INSERT INTO "agent_log" ("agent", "run", "chat_id", "at", "kind", "text") VALUES ('pal', 'r', 7, 1, 'text', 'x')"#,
    r#"INSERT INTO "session_loads" ("session_id", "documents", "changed_at")
       VALUES ('pal@7', '[{"path":"rooms/7/people/7/sheet.md"}]', 1), ('pal@77', '[]', 1), ('pal@run:7', '[]', 1)"#,
    r#"INSERT INTO "settings" ("key", "value") VALUES
       ('room_handoff_owed:pal:7', '{}'), ('handoff_asked:pal:7', '1'), ('handoff_asked:pal:77', '1'),
       ('handoff_lost:pal@7', '1'), ('session_holder:pal@7', '{}'), ('queue_room_told:7', '7'),
       ('send_end:pal@7:round:7:1',
        '{"session":"pal@7","key":"round:7:1","end":{"delivery":"taken","run":"run-7","outcome":"answered","ending":"answered","answer":"to 7","answers":[],"reason":null,"engineError":null,"went_out":null,"reply":null,"failure":null,"spans":[],"compacted":false,"continues":null},"at":1}')"#,
    r#"INSERT INTO "notices" ("key", "route", "body", "keep", "mark", "owed_at") VALUES
       ('agent-idle:a@7', 'instruction', '{"room":7,"kind":"agent-idle:a@7","said":{"order":"room 7"}}', 'kept', '', 1),
       ('session-tools:s@pal:7', 'instruction', '{"room":7,"kind":"session-tools:s"}', 'once', '', 1),
       ('job-end:7', 'instruction', '{"room":7,"kind":"job-end:7"}', 'once', '', 1),
       ('job-end:8', 'instruction', '{"room":8,"kind":"job-end:8"}', 'once', '', 1)"#,
    r#"INSERT INTO "supervisors" ("name", "label", "session_scope", "prompt_shape", "warming", "fold_ratio", "builtin",
         "chat_id", "owner_account", "runs", "created_at", "updated_at", "bound_room_id")
       VALUES ('pal', 'Pal', 'agent', 'window', '{}', 0.5, 1, 7, 7, 0, 1, 1, 7)"#,
  ] {
    scratch.run(sql, vec![]).await;
  }
}

// Message 10 becomes 11 and 11 becomes 12, so a number mapped twice would show.
const MESSAGES: [MessageMove; 2] = [MessageMove { from: 10, to: 11 }, MessageMove { from: 11, to: 12 }];

#[tokio::test]
async fn a_room_moved_takes_all_that_names_it_once_and_its_inverse_puts_every_row_back() {
  let scratch = Scratch::new().await;

  furnish(&scratch).await;

  let before = picture(&scratch).await;
  let moved = move_room(scratch.db(), 7, -9, &MESSAGES).await.unwrap();
  let changed: Vec<(&str, u64)> = moved
    .iter()
    .filter(|(_, rows)| **rows > 0)
    .map(|(table, rows)| (table.as_str(), *rows))
    .collect();

  assert_eq!(
    changed,
    [
      ("jobs", 1),
      ("notices", 3),
      ("relays", 1),
      ("room_sessions", 1),
      ("runs", 3),
      ("session_loads", 1),
      ("session_resets", 1),
      ("settings", 5),
      ("supervisors", 2),
    ]
  );
  assert_eq!(
    texts(
      &scratch,
      r#"SELECT concat_ws(' ', "chat_id", "message_id", "work_unit", "round") AS "text" FROM "runs" ORDER BY "id""#
    )
    .await,
    ["-9 11 chat:7:1 round:7:1", "-9 12 chat:7:2", "-9 99 chat:7:3", "8 10 chat:8:1"]
  );
  assert_eq!(
    texts(
      &scratch,
      r#"SELECT concat_ws(' ', "chat_id", "last_message_id") AS "text" FROM "room_sessions" ORDER BY "chat_id""#
    )
    .await,
    ["-9 12", "77 11"]
  );
  assert_eq!(
    texts(
      &scratch,
      r#"SELECT "key" AS "text" FROM "settings" WHERE "key" ~ '(pal|told)' ORDER BY "key" COLLATE "C""#
    )
    .await,
    [
      "handoff_asked:pal:-9",
      "handoff_asked:pal:77",
      "handoff_lost:pal@-9",
      "queue_room_told:7",
      "room_handoff_owed:pal:-9",
      "send_end:pal@-9:round:7:1",
      "session_holder:pal@-9",
    ]
  );
  assert_eq!(
    texts(
      &scratch,
      r#"SELECT "key" || ' ' || "body" AS "text" FROM "notices" ORDER BY "key" COLLATE "C""#
    )
    .await,
    [
      r#"agent-idle:a@-9 {"room":-9,"kind":"agent-idle:a@-9","said":{"order":"room 7"}}"#,
      r#"job-end:7 {"room":-9,"kind":"job-end:7"}"#,
      r#"job-end:8 {"room":8,"kind":"job-end:8"}"#,
      r#"session-tools:s@pal:-9 {"room":-9,"kind":"session-tools:s"}"#,
    ]
  );
  assert_eq!(
    texts(
      &scratch,
      r#"SELECT "session_id" || ' ' || "documents" AS "text" FROM "session_loads" ORDER BY "session_id" COLLATE "C""#
    )
    .await,
    [r#"pal@-9 [{"path":"rooms/7/people/7/sheet.md"}]"#, "pal@77 []", "pal@run:7 []"]
  );
  assert!(
    send_keys_kept(&scratch, "pal@-9").await,
    "the moved session's kept end reads under its new id"
  );

  let there = picture(&scratch).await;
  let again = move_room(scratch.db(), 7, -9, &MESSAGES).await.unwrap();

  assert!(again.keys().eq(moved.keys()) && again.values().all(|rows| *rows == 0), "{again:?}");
  assert_eq!(picture(&scratch).await, there, "a move made again changes nothing");

  let inverse = MESSAGES.map(|pair| MessageMove {
    from: pair.to,
    to: pair.from,
  });

  move_room(scratch.db(), -9, 7, &inverse).await.unwrap();

  assert_eq!(picture(&scratch).await, before, "the inverse puts every row back");
}

async fn send_keys_kept(scratch: &Scratch, session: &str) -> bool {
  scratch
    .count(
      r#"SELECT COUNT(*) FROM "settings" WHERE "key" = 'send_end:' || $1 || ':round:7:1'
           AND "value"::jsonb ->> 'session' = $1
           AND "value"::jsonb -> 'end' ->> 'outcome' = 'answered'"#,
      vec![session.into()],
    )
    .await
    == 1
}

#[tokio::test]
async fn an_agent_with_a_session_in_the_new_room_keeps_both_and_a_taken_key_stays() {
  let scratch = Scratch::new().await;

  furnish(&scratch).await;

  for sql in [
    r#"INSERT INTO "room_sessions" ("agent", "chat_id", "generation", "opened_at") VALUES ('pal', -9, 1, 1), ('mate', 7, 1, 1)"#,
    r#"INSERT INTO "notices" ("key", "route", "body", "keep", "mark", "owed_at")
       VALUES ('agent-idle:a@-9', 'instruction', '{"room":-9,"kind":"agent-idle:a@-9"}', 'kept', '', 1)"#,
  ] {
    scratch.run(sql, vec![]).await;
  }

  let moved = move_room(scratch.db(), 7, -9, &MESSAGES).await.unwrap();
  let rows = |table: &str| moved[table];

  assert_eq!(
    ["room_sessions", "session_resets", "session_loads", "settings"].map(rows),
    [1, 0, 0, 0],
    "the other agent's session alone moved"
  );
  assert_eq!(
    texts(
      &scratch,
      r#"SELECT concat_ws(' ', "agent", "chat_id", "last_message_id") AS "text" FROM "room_sessions"
         ORDER BY "agent", "chat_id""#
    )
    .await,
    ["mate -9", "pal -9", "pal 7 11", "pal 77 11"]
  );
  assert_eq!(rows("runs"), 3, "what is no session's moves all the same");
  assert_eq!(
    texts(&scratch, r#"SELECT "body" AS "text" FROM "notices" WHERE "key" = 'agent-idle:a@7'"#).await,
    [r#"{"room":-9,"kind":"agent-idle:a@7","said":{"order":"room 7"}}"#]
  );

  let again = move_room(scratch.db(), 7, -9, &MESSAGES).await.unwrap();

  assert!(again.values().all(|rows| *rows == 0), "{again:?}");
}

// A column added to the store that names a room by another name, or a key on one no rule keeps apart, is seen here
// before a move meets it.
#[tokio::test]
async fn every_room_column_of_the_store_moves_and_only_a_sessions_tables_are_unique_by_room() {
  let scratch = Scratch::new().await;
  let columns = texts(
    &scratch,
    r#"SELECT "column_name" || ' ' || "data_type" AS "text" FROM information_schema.columns
       WHERE "table_schema" = current_schema() AND "column_name" ~ '(room|chat)'"#,
  )
  .await;

  assert!(
    columns
      .iter()
      .all(|column| column.strip_suffix(" bigint").is_some_and(moves_with_a_room)),
    "{columns:?}"
  );

  let unique = texts(
    &scratch,
    r#"SELECT DISTINCT "c"."relname"::text || '.' || "a"."attname"::text AS "text" FROM pg_index "i"
       JOIN pg_class "c" ON "c"."oid" = "i"."indrelid"
       JOIN pg_namespace "n" ON "n"."oid" = "c"."relnamespace" AND "n"."nspname" = current_schema()
       JOIN pg_attribute "a" ON "a"."attrelid" = "c"."oid" AND "a"."attnum" = ANY ("i"."indkey")
       WHERE "i"."indisunique""#,
  )
  .await;

  for (table, column) in unique.iter().filter_map(|named| named.split_once('.')) {
    assert!(
      !moves_with_a_room(column)
        || OF_A_ROOMS_SESSION.contains(&table)
        || one_per_room().any(|one| one == table),
      "{table} is unique by {column}, so a room's move can clash there"
    );
  }
}

// A room's settings follow it to its new number; where that number holds the supervisor's settings already, those
// stand and the move still goes through.
#[tokio::test]
async fn a_rooms_settings_move_with_it_unless_the_new_number_holds_the_supervisors_own() {
  let scratch = Scratch::new().await;

  for (agent, chat_id) in [("pal", 7), ("mate", 7), ("mate", -9)] {
    room_settings(scratch.db(), agent, chat_id, &[]).await;
  }

  move_room(scratch.db(), 7, -9, &[]).await.unwrap();

  assert_eq!(
    texts(
      &scratch,
      r#"SELECT "agent" || ' ' || "chat_id" AS "text" FROM "room_session_settings" ORDER BY "agent", "chat_id""#
    )
    .await,
    ["mate -9", "mate 7", "pal -9"]
  );
}

#[test]
fn a_notices_key_moves_only_where_it_names_the_room_after_whom_it_is_told() {
  let moved = |key: &str| key_moved(key, 7, -9);

  assert_eq!(moved("agent-idle:w@node@7").as_deref(), Some("agent-idle:w@node@-9"));
  assert_eq!(moved("session-apps@pal:7:a|b@c").as_deref(), Some("session-apps@pal:-9:a|b@c"));

  for key in [
    "job-end:7",
    "agent-idle:a@77",
    "agent-idle:a@-7",
    "session-apps@pal:77:a|b",
    "job-failed:7@owner",
  ] {
    assert_eq!(moved(key), None, "{key}");
  }
}

#[tokio::test(flavor = "multi_thread")]
async fn the_route_refuses_a_move_under_a_send_and_one_of_no_two_rooms_and_answers_what_moved() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let data = home.path().join("data");
  let token = "secret";

  std::fs::create_dir_all(&data).unwrap();

  let server = crate::support::standing::stand_server(home.path(), &data, &scratch.address(), token);
  let client = reqwest::Client::new();
  let asked = async |body: Value| {
    let answer = client
      .post(format!("http://127.0.0.1:{}/room-moves", server.port))
      .bearer_auth(token)
      .json(&body)
      .send()
      .await
      .unwrap();

    (answer.status().as_u16(), answer.json::<Value>().await.unwrap())
  };
  let pair = |from: i64, to: i64| json!({ "from": from, "to": to });

  for body in [
    json!({ "fromRoomId": 7, "toRoomId": 7, "messages": [] }),
    json!({ "fromRoomId": 0, "toRoomId": 7, "messages": [] }),
    json!({ "fromRoomId": 7, "toRoomId": -9 }),
    json!({ "fromRoomId": 7, "toRoomId": -9, "messages": [pair(1, 2), pair(1, 3)] }),
  ] {
    let (status, refused) = asked(body.clone()).await;

    assert_eq!((status, refused["code"].as_str()), (400, Some("bad-request")), "{body}: {refused}");
  }

  seed(&scratch, 7).await;

  let send = InFlight {
    session: "pal".into(),
    run: "chat:7:1".into(),
    key: None,
    agent: "pal".into(),
    chat_id: Some(7),
    ledger: None,
    job: None,
    seat: None,
    handoff: None,
    started_at: agency_server::now_ms(),
  };
  let body = json!({ "fromRoomId": 7, "toRoomId": -9, "messages": [pair(1, 2)] });

  run_pickup::keep(scratch.db(), &send).await;

  let (status, refused) = asked(body.clone()).await;

  assert_eq!((status, refused["code"].as_str()), (409, Some("conflict")), "{refused}");

  run_pickup::forget(scratch.db(), &send.run, "the send ended").await;

  let (status, moved) = asked(body).await;

  assert_eq!((status, &moved["moved"]["room_sessions"]), (200, &json!(1)), "{moved}");
  assert_eq!(moved["moved"].get("agent_log"), None, "the run log does not move: {moved}");
}
