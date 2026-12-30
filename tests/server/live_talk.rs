//! The session that answers a room's live talk apart from the supervisor's own (docs/supervisors.md, 「The live
//! talk's own session」): what a start keeps and what it opens anew, what a send touches and what clears it.

use std::time::Duration;

use agency_server::door::place_run::{BackgroundLine, Launch, background_file};
use agency_server::lines::place::Place;
use agency_server::places::locks::{agent_lock_path, try_hold};
use agency_server::rooms::forget;
use agency_server::supervisor_run::own_rooms::Lane;
use agent_session::{FaultKind, Outcome, RoomBlock, Scope, Send, SendContext, SessionId, Sessions, Start};

use crate::server::own_rooms::{AGENT, CHAT, OwnProgram, Stand, stand};
use crate::support::rows::room_settings;

fn lane() -> Lane<'static> {
  Lane::Live {
    agent: AGENT,
    chat_id: CHAT,
  }
}

async fn started(stand: &Stand) -> bool {
  started_reading(stand, None).await
}

async fn started_reading(stand: &Stand, settings_room: Option<i64>) -> bool {
  let start = Start {
    agent: AGENT.into(),
    scope: Scope::LiveTalk(CHAT.to_string()),
  };
  let (session, resumed) = stand.sessions.start_told(start, settings_room).await.unwrap();

  assert_eq!(session.id, SessionId(lane().session()));

  resumed.expect("a live talk's start says whether it went on")
}

fn said(prompt: &str) -> Send {
  Send {
    session: SessionId(lane().session()),
    prompt: prompt.into(),
    context: SendContext {
      room: Some(RoomBlock {
        chat_id: CHAT,
        text: "the room's block".into(),
        mark: "[a]".into(),
      }),
      ..SendContext::default()
    },
  }
}

fn played(stand: &Stand) {
  tokio::spawn(
    OwnProgram {
      herdr: stand.herdr.clone(),
      place: Place::of(&stand.ground.roots.data, &lane().place()),
      pane: stand.pane.clone(),
    }
    .run(),
  );
}

async fn answered(stand: &Stand) {
  let ended = tokio::time::timeout(Duration::from_secs(90), stand.sessions.send(said("hello")))
    .await
    .expect("the send ends")
    .unwrap();

  assert_eq!(ended.outcome, Outcome::Answered, "{ended:?}");
}

async fn held(stand: &Stand) -> Option<String> {
  lane().held(stand.scratch.db()).await.unwrap()
}

// The supervisor's own row and its rooms' rows, which no send of a talk's session writes.
async fn working(stand: &Stand) -> String {
  let row = store::one(
    stand.scratch.db(),
    r#"SELECT CONCAT_WS('|', (SELECT CONCAT_WS(',', "session_id", "last_mode", "last_model", "system_hash",
                                                "answered_at") FROM "supervisors" WHERE "name" = $1),
                        (SELECT string_agg(CONCAT_WS(',', "chat_id", "generation", "harness_session", "system_hash",
                                                     "spent_calls"), ';') FROM "room_sessions")) AS "row""#,
    vec![AGENT.into()],
  )
  .await
  .unwrap()
  .unwrap();

  row.try_get("", "row").unwrap()
}

async fn kept_rows(stand: &Stand) -> i64 {
  stand.scratch.count(r#"SELECT COUNT(*) FROM "own_room_sessions""#, vec![]).await
}

async fn aged(stand: &Stand) {
  stand.scratch.run(r#"UPDATE "own_room_sessions" SET "answered_at" = 1"#, vec![]).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_talk_goes_on_in_its_session_while_warm_and_opens_anew_once_cooled_or_moved() {
  let stand = stand(None).await;

  played(&stand);
  stand
    .scratch
    .run(
      r#"INSERT INTO "session_resets" ("agent", "chat_id", "asked_by", "asked_at", "reason")
         VALUES ($1, NULL, 'owner', 1, 'asked'), ($1, $2, 'owner', 1, 'asked')"#,
      vec![AGENT.into(), CHAT.into()],
    )
    .await;
  let before = working(&stand).await;

  let refused = stand.sessions.send(said("hello")).await.unwrap_err();

  assert_eq!(refused.kind, FaultKind::Refused, "a send no start made ready: {}", refused.message);
  assert!(!started(&stand).await, "nothing was kept yet");
  answered(&stand).await;

  let first = held(&stand).await.expect("the answered send keeps its session");

  assert!(started(&stand).await, "a second talk inside the lifetime goes on");
  // The working session is at a send of its own: the talk's waits on none of it.
  let _working =
    try_hold(&agent_lock_path(&stand.ground.roots.data, AGENT)).expect("the main lock is free");
  answered(&stand).await;
  assert_eq!(held(&stand).await, Some(first.clone()));

  for changed in [r#""context_share" = 1"#, r#""launch_key" = 'another prompt'"#] {
    stand.scratch.run(&format!(r#"UPDATE "own_room_sessions" SET {changed}"#), vec![]).await;
    assert!(!started(&stand).await, "{changed} opens anew");
    answered(&stand).await;
  }

  aged(&stand).await;
  assert!(!started(&stand).await, "a cooled session is not gone on in");
  assert_eq!(held(&stand).await, None);
  answered(&stand).await;

  stand
    .scratch
    .run(
      r#"INSERT INTO "supervisor_settings" ("agent", "live_road")
         VALUES ($1, '{"provider": "claude-code", "model": "claude-sonnet-5"}')"#,
      vec![AGENT.into()],
    )
    .await;
  assert!(!started(&stand).await, "another model opens anew");
  answered(&stand).await;

  let args = Place::of(&stand.ground.roots.data, &lane().place())
    .program()
    .expect("the talk's program stands")
    .command
    .args;

  assert!(
    args.iter().any(|arg| arg == "claude-sonnet-5"),
    "it goes out on the chosen model: {args:?}"
  );
  assert!(
    Place::of(&stand.ground.roots.data, AGENT).program().is_none(),
    "no program of the main place"
  );
  assert_eq!(working(&stand).await, before, "the supervisor's and the rooms' rows stand as they were");
  assert_eq!(
    stand
      .scratch
      .count(r#"SELECT COUNT(*) FROM "session_resets" WHERE "done_at" IS NULL"#, vec![])
      .await,
    2,
    "a waiting reset is left for the working session"
  );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_session_lost_in_the_middle_of_a_talk_fails_the_send_and_is_not_replaced_by_it() {
  let stand = stand(None).await;

  played(&stand);
  started(&stand).await;
  answered(&stand).await;
  // The program goes, and its record with it: nothing is left to resume.
  Place::of(&stand.ground.roots.data, &lane().place()).release_now().await;
  lane().keep(stand.scratch.db(), Some(("harness-nobody-holds", CHAT))).await.unwrap();

  let ended = tokio::time::timeout(Duration::from_secs(90), stand.sessions.send(said("again")))
    .await
    .expect("the send ends")
    .unwrap();

  assert_eq!(ended.outcome, Outcome::Failed, "{ended:?}");
  assert_eq!(held(&stand).await, None, "the next start opens another");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_talk_s_session_is_cleared_by_its_end_and_by_cooling_and_the_working_one_stands() {
  let stand = stand(None).await;
  played(&stand);
  started(&stand).await;
  answered(&stand).await;

  let before = working(&stand).await;

  stand.sessions.clear_cooled_live().await;
  assert!(held(&stand).await.is_some(), "a warm session stays");

  stand.sessions.end(&SessionId(lane().session())).await.unwrap();
  assert_eq!(kept_rows(&stand).await, 0);

  started(&stand).await;
  answered(&stand).await;
  aged(&stand).await;
  stand.sessions.clear_cooled_live().await;
  assert_eq!(kept_rows(&stand).await, 0, "a cooled one nobody took up again goes");
  assert_eq!(working(&stand).await, before);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_talk_s_session_stands_while_its_background_work_runs() {
  let stand = stand(None).await;
  played(&stand);
  started(&stand).await;
  answered(&stand).await;
  aged(&stand).await;

  let place = Place::of(&stand.ground.roots.data, &lane().place());
  let launch = BackgroundLine::Launched(Launch {
    // Later than any start, so the program standing is the one that launched it.
    at: i64::MAX,
    task: "a80".into(),
    kind: "subagent".into(),
    ..Launch::default()
  });
  let recorded = |lines: &[&BackgroundLine]| {
    let text: String =
      lines.iter().map(|line| format!("{}\n", serde_json::to_string(line).unwrap())).collect();

    std::fs::write(background_file(&place.path), text).unwrap();
  };

  recorded(&[&launch]);
  stand.sessions.clear_cooled_live().await;
  stand.sessions.release_own_idle_for(Duration::ZERO).await;
  assert!(held(&stand).await.is_some(), "the cooled session stays");
  assert!(place.program_alive().is_some(), "the idle program stays");

  recorded(&[
    &launch,
    &BackgroundLine::Stopped {
      at: i64::MAX,
      task: "a80".into(),
    },
  ]);
  stand.sessions.release_own_idle_for(Duration::ZERO).await;
  // The program is only asked to end, so it may outlive the call.
  for _ in 0..500 {
    if place.program_alive().is_none() {
      break;
    }

    tokio::time::sleep(Duration::from_millis(20)).await;
  }
  assert!(place.program_alive().is_none(), "its program goes once the work ended");
  stand.sessions.clear_cooled_live().await;
  assert_eq!(held(&stand).await, None);
}

// A road no program answers: a provider this deployment holds no login or key of.
async fn moved_off(stand: &Stand) {
  stand
    .scratch
    .run(
      r#"UPDATE "own_room_sessions" SET "road" = '{"road": {"provider": "codex", "model": "model-a",
           "account": null}, "placement": null}'"#,
      vec![],
    )
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_chosen_road_gives_way_to_the_supervisor_s_only_as_the_session_opens() {
  let stand = stand(None).await;

  played(&stand);
  started(&stand).await;
  moved_off(&stand).await;
  answered(&stand).await;

  let kept = held(&stand).await;

  moved_off(&stand).await;

  let ended = tokio::time::timeout(Duration::from_secs(90), stand.sessions.send(said("again")))
    .await
    .expect("the send ends")
    .unwrap();

  assert_eq!(ended.outcome, Outcome::Failed, "{ended:?}");
  assert_eq!(held(&stand).await, kept, "the session stands on its own road still");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_talk_of_a_supervisor_with_a_session_in_each_room_leaves_the_room_s_session_alone() {
  let stand = stand(None).await;

  stand
    .scratch
    .run(
      r#"UPDATE "supervisors" SET "session_scope" = 'room', "prompt_shape" = 'pieces' WHERE "name" = $1"#,
      vec![AGENT.into()],
    )
    .await;
  played(&stand);
  started(&stand).await;

  let before = working(&stand).await;

  answered(&stand).await;
  assert!(held(&stand).await.is_some());
  assert_eq!(working(&stand).await, before);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_room_s_settings_changed_in_a_talk_leave_it_in_its_session_and_reach_the_next_one() {
  let stand = stand(None).await;

  played(&stand);
  assert!(!started(&stand).await);
  answered(&stand).await;

  let first = held(&stand).await.expect("the answered send keeps its session");

  assert!(started(&stand).await, "unchanged settings go on in the session");
  room_settings(stand.scratch.db(), AGENT, CHAT, &[("instructions", "Speak of the release.".into())]).await;
  answered(&stand).await;
  answered(&stand).await;
  assert_eq!(held(&stand).await, Some(first), "the talk under way is not handed over");
  assert!(!started(&stand).await, "the next talk opens on the new settings");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_tool_limit_set_mid_talk_reaches_the_program_by_the_second_send_after_it() {
  let stand = stand(None).await;

  played(&stand);
  started(&stand).await;
  answered(&stand).await;
  stand
    .scratch
    .run(
      r#"INSERT INTO "supervisor_settings" ("agent", "tools_allowed") VALUES ($1, '["room.chat"]')"#,
      vec![AGENT.into()],
    )
    .await;
  answered(&stand).await;
  answered(&stand).await;

  let args = Place::of(&stand.ground.roots.data, &lane().place())
    .program()
    .expect("the talk's program stands")
    .command
    .args;
  let denied = args.windows(2).find(|pair| pair[0] == "--disallowedTools").map(|pair| &pair[1]);

  assert!(denied.is_some_and(|denied| denied.split(',').any(|tool| tool == "Bash")), "{args:?}");
}

// A talk in a linked room is told the room it is linked to, and reads that room's model and instructions until a
// start names it no more.
#[tokio::test(flavor = "multi_thread")]
async fn a_talk_reads_the_settings_of_the_room_its_start_names() {
  const HOME: i64 = 8;

  let stand = stand(None).await;

  played(&stand);
  room_settings(
    stand.scratch.db(),
    AGENT,
    HOME,
    &[
      ("provider", "claude-code".into()),
      ("model", "claude-sonnet-5".into()),
      ("instructions", "Speak of the release.".into()),
    ],
  )
  .await;

  let launched = || {
    let args = Place::of(&stand.ground.roots.data, &lane().place())
      .program()
      .expect("the talk's program stands")
      .command
      .args;
    let after = |flag: &str| {
      args
        .windows(2)
        .find(|pair| pair[0] == flag)
        .map(|pair| pair[1].clone())
        .unwrap_or_default()
    };
    let prompt = std::fs::read_to_string(after("--system-prompt-file")).unwrap();

    (after("--model"), prompt.contains("Speak of the release."))
  };

  assert!(!started_reading(&stand, Some(HOME)).await);
  answered(&stand).await;
  assert_eq!(launched(), ("claude-sonnet-5".to_owned(), true));

  assert!(!started(&stand).await, "its own settings open anew");
  answered(&stand).await;
  assert_eq!(launched(), ("claude-opus-5".to_owned(), false));

  let pointers =
    async || stand.scratch.count(r#"SELECT COUNT(*) FROM "live_talk_settings_rooms""#, vec![]).await;

  assert_eq!(pointers().await, 0);
  started_reading(&stand, Some(HOME)).await;
  aged(&stand).await;
  stand.sessions.clear_cooled_live().await;
  assert_eq!(pointers().await, 1, "clearing the session keeps what it reads");

  forget(stand.scratch.db(), HOME, false).await.unwrap();
  assert_eq!(pointers().await, 0, "a forgotten room is read by no talk");
}

// The talk's standing program: the advisor and effort it was launched with, and its thinking budget.
fn launched_on(stand: &Stand) -> (Option<String>, Option<String>, Option<String>) {
  let command = Place::of(&stand.ground.roots.data, &lane().place())
    .program()
    .expect("the talk's program stands")
    .command;
  let after = |flag: &str| command.args.windows(2).find(|pair| pair[0] == flag).map(|pair| pair[1].clone());

  (after("--advisor"), after("--effort"), command.env.get("MAX_THINKING_TOKENS").cloned())
}

#[tokio::test(flavor = "multi_thread")]
async fn a_talk_goes_out_on_its_own_settings_and_not_the_supervisor_s_road_in_both_prompt_shapes() {
  let fastest = (None, Some("low".to_owned()), Some("0".to_owned()));

  for (scope, shape) in [("agent", "window"), ("room", "pieces")] {
    let stand = stand(None).await;

    stand
      .scratch
      .run(
        r#"UPDATE "supervisors" SET "session_scope" = $2, "prompt_shape" = $3, "model" = 'claude-sonnet-4-6',
                                    "effort" = 'high', "thinking" = 'on', "advisor" = 'claude-opus-5-5'
           WHERE "name" = $1"#,
        vec![AGENT.into(), scope.into(), shape.into()],
      )
      .await;
    played(&stand);
    started(&stand).await;
    answered(&stand).await;
    assert_eq!(launched_on(&stand), fastest, "{shape}");
    assert!(started(&stand).await, "{shape}: unchanged settings go on in the session");

    stand
      .scratch
      .run(
        r#"INSERT INTO "supervisor_settings" ("agent", "live_advisor") VALUES ($1, 'claude-opus-5-5')"#,
        vec![AGENT.into()],
      )
      .await;
    answered(&stand).await;
    answered(&stand).await;
    assert_eq!(launched_on(&stand), fastest, "{shape}: the talk under way keeps what it opened on");

    assert!(!started(&stand).await, "{shape}: the next talk opens anew");
    answered(&stand).await;
    assert_eq!(
      launched_on(&stand),
      (Some("claude-opus-5-5".to_owned()), Some("low".to_owned()), Some("0".to_owned())),
      "{shape}: the chosen advisor is the talk's"
    );
  }
}
