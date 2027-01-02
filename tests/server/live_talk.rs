//! The session that answers a room's live talk apart from the supervisor's own (docs/supervisors.md, 「The live
//! talk's own session」): what a start keeps and what it opens anew, what a send touches and what clears it.

use std::sync::Arc;
use std::time::Duration;

use agency_server::door::place_run::{BackgroundLine, Launch, background_file};
use agency_server::herdr_backend::{Missed, Said};
use agency_server::lines::place::Place;
use agency_server::now_ms;
use agency_server::person_nodes::supervisor_node;
use agency_server::places::locks::{agent_lock_path, try_hold};
use agency_server::rooms::forget;
use agency_server::supervisor_run::own_rooms::{Lane, first_place_key};
use agency_server::watches::links::place_node;
use agent_session::{
  Aside, FaultKind, Outcome, RoomBlock, Scope, Send, SendContext, SessionId, Sessions, Start,
};

use crate::server::own_rooms::{AGENT, CHAT, OwnProgram, Played, Stand, stand};
use crate::support::common::herdr::HerdrModel;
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
async fn words_pushed_while_a_talk_s_program_comes_up_go_in_with_its_first_prompt() {
  let stand = stand(None).await;

  started(&stand).await;

  let sessions = stand.sessions.clone();
  let send = tokio::spawn(async move { sessions.send(said("hello")).await });
  let session = SessionId(lane().session());

  // No program stands until it is played below, so the prompt cannot have gone in.
  tokio::time::timeout(Duration::from_secs(30), async {
    while !matches!(
      stand.sessions.push(&session, "said meanwhile", &[], &[7], false).await,
      Ok(Aside::Delivered)
    ) {
      tokio::time::sleep(Duration::from_millis(20)).await;
    }
  })
  .await
  .expect("the send takes the words");
  played(&stand);
  send.await.unwrap().unwrap();

  let prompts = stand.herdr.prompts();
  let (_, first) = prompts.first().expect("the prompt went in");

  assert!(first.contains("hello") && first.contains("said meanwhile"), "{prompts:?}");
  assert_eq!(prompts.len(), 1, "{prompts:?}");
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
  stand.sessions.rest_session(&SessionId(lane().session())).await.unwrap();
  stand.sessions.clear_cooled_live().await;
  stand.sessions.release_own_after(Duration::ZERO, Duration::ZERO).await;
  assert!(held(&stand).await.is_some(), "the cooled session stays");
  assert!(place.program_alive().is_some(), "the idle program stays");

  recorded(&[
    &launch,
    &BackgroundLine::Stopped {
      at: i64::MAX,
      task: "a80".into(),
    },
  ]);
  stand.sessions.release_own_after(Duration::ZERO, Duration::ZERO).await;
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

// The node of the supervisor's account, with a herdr of its own, after the supervisor moved off the platform's.
struct Isolated {
  node: String,
  herdr: HerdrModel,
  pane: String,
}

async fn isolated(stand: &Stand) -> Isolated {
  stand
    .scratch
    .run(
      r#"UPDATE "supervisors" SET "serves_platform" = 0 WHERE "name" = $1"#,
      vec![AGENT.into()],
    )
    .await;

  let node = supervisor_node(stand.scratch.db(), AGENT).await.unwrap().expect("an account's node");
  let folder = stand.ground.roots.data.join("nodes").join(&node);

  std::fs::create_dir_all(&folder).unwrap();

  let herdr = HerdrModel::stand(folder.join("herdr.sock"));
  let (_, pane) = herdr.workspace("own", serde_json::Value::Null, None);

  herdr.agent_status(&pane, "idle");

  Isolated { node, herdr, pane }
}

// The node's workplace ready, as its setup left it, and its link heard just now.
async fn workplace(stand: &Stand, node: &str) {
  let folder = stand.ground.roots.data.join("nodes").join(node);

  stand
    .scratch
    .run(
      r#"INSERT INTO "node_workplaces" ("node", "root", "home", "state", "created_at", "updated_at")
         VALUES ($1, '~/node-root', '/home/tester', 'ready', 0, 0)"#,
      vec![node.into()],
    )
    .await;
  std::fs::write(folder.join("setup.json"), r#"{"herdrSession":"s","herdrSocket":"/run/herdr.sock"}"#)
    .unwrap();
  std::fs::write(
    folder.join("link-state.json"),
    serde_json::json!({ "state": "connected", "heard": now_ms(), "pid": std::process::id() }).to_string(),
  )
  .unwrap();
}

// The place is marked on the node, its program's hooks go home through the node's link, and the link's spec
// names it.
fn assert_stands_on(stand: &Stand, node: &str, key: &str) {
  let data = &stand.ground.roots.data;
  let place = Place::of(data, key);

  assert_eq!(place_node(&place.path).as_deref(), Some(node));

  let args = place.program().expect("the program stands").command.args;
  let settings = args.iter().position(|arg| arg == "--settings").map(|at| &args[at + 1]).unwrap();
  let settings = std::fs::read_to_string(settings).unwrap();

  assert!(settings.contains("'node-link' 'home'"), "{settings}");

  let spec = std::fs::read_to_string(data.join("nodes").join(node).join("link-spec.json")).unwrap();

  assert!(spec.contains(key), "{spec}");
}

// A supervisor on its node, its workplace ready, with a program played in the place a key names.
async fn played_on_its_node(stand: &Stand, key: &str) -> Isolated {
  let on = isolated(stand).await;

  workplace(stand, &on.node).await;
  tokio::spawn(
    OwnProgram {
      herdr: on.herdr.clone(),
      place: Place::of(&stand.ground.roots.data, key),
      pane: on.pane.clone(),
    }
    .run(),
  );

  on
}

#[tokio::test(flavor = "multi_thread")]
async fn an_isolated_supervisor_s_talk_starts_and_answers_on_its_node() {
  let stand = stand(None).await;
  let on = played_on_its_node(&stand, &lane().place()).await;

  started(&stand).await;
  answered(&stand).await;
  assert_stands_on(&stand, &on.node, &lane().place());
}

#[tokio::test(flavor = "multi_thread")]
async fn an_isolated_supervisor_s_own_room_answers_on_its_node() {
  let stand = stand(None).await;
  let own = Lane::Own {
    agent: AGENT,
    chat_id: CHAT,
  };
  let on = played_on_its_node(&stand, &own.place()).await;
  let mut send = said("hello");

  send.session = SessionId(own.session());

  let ended = tokio::time::timeout(Duration::from_secs(90), stand.sessions.send(send))
    .await
    .expect("the send ends")
    .unwrap();

  assert_eq!(ended.outcome, Outcome::Answered, "{ended:?}");
  assert_stands_on(&stand, &on.node, &own.place());
  assert_eq!(screens(&on.herdr, &own.place()), 1);

  // Idle past its span, its workspace on the node closes.
  stand.sessions.release_own_after(Duration::ZERO, AN_HOUR).await;
  assert_eq!(screens(&on.herdr, &own.place()), 0);
}

const AN_HOUR: Duration = Duration::from_secs(3600);

// How many workspaces stand for a place in a herdr, told by the token they carry.
fn screens(herdr: &HerdrModel, key: &str) -> usize {
  herdr
    .workspaces()
    .iter()
    .filter(|workspace| {
      workspace
        .tokens
        .as_ref()
        .is_some_and(|tokens| tokens.get("agent").is_some_and(|agent| agent == key))
    })
    .count()
}

// The node's herdr out of reach, and back in it.
fn reach(stand: &Stand, node: &str, reached: bool) {
  let folder = stand.ground.roots.data.join("nodes").join(node);
  let (socket, away) = (folder.join("herdr.sock"), folder.join("away.sock"));
  let (from, to) = if reached { (away, socket) } else { (socket, away) };

  std::fs::rename(from, to).unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn an_isolated_talk_s_end_takes_its_screen_and_mark_off_the_node_once_the_node_is_reached() {
  let stand = stand(None).await;
  let key = lane().place();
  let on = played_on_its_node(&stand, &key).await;
  let place = Place::of(&stand.ground.roots.data, &key);
  let spec = stand.ground.roots.data.join("nodes").join(&on.node).join("link-spec.json");

  started(&stand).await;
  // A pass between a talk's start and its first words leaves it standing.
  stand.sessions.clear_cooled_live().await;
  assert_eq!(place_node(&place.path).as_deref(), Some(on.node.as_str()));
  answered(&stand).await;
  assert_eq!(screens(&on.herdr, &key), 1);

  reach(&stand, &on.node, false);
  stand.sessions.end(&SessionId(lane().session())).await.unwrap();
  assert_eq!(place_node(&place.path).as_deref(), Some(on.node.as_str()), "the end is still owed");

  reach(&stand, &on.node, true);
  stand.sessions.clear_cooled_live().await;
  assert_eq!(screens(&on.herdr, &key), 0);
  assert_eq!(place_node(&place.path), None);
  assert!(
    !std::fs::read_to_string(&spec).unwrap().contains(&key),
    "the link names the place no more"
  );
}

#[tokio::test(flavor = "multi_thread")]
async fn an_isolated_talk_s_end_takes_its_first_words_screen_and_mark_off_the_node() {
  let stand = stand(None).await;
  let key = first_place_key(AGENT, &CHAT.to_string());
  let on = played_on_its_node(&stand, &key).await;

  started(&stand).await;
  assert!(asked(&stand, Duration::from_secs(60)).await.text.is_some());
  assert_stands_on(&stand, &on.node, &key);
  stand.sessions.end(&SessionId(lane().session())).await.unwrap();

  assert_eq!(screens(&on.herdr, &key), 0);
  assert_eq!(place_node(&first_place(&stand).path), None);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_rested_talk_s_program_and_screen_go_once_the_rest_is_due_and_its_session_goes_on() {
  let stand = stand(None).await;
  let key = lane().place();
  let on = played_on_its_node(&stand, &key).await;
  let place = Place::of(&stand.ground.roots.data, &key);
  let session = SessionId(lane().session());

  started(&stand).await;
  answered(&stand).await;

  let kept = held(&stand).await;

  stand.sessions.rest_session(&session).await.unwrap();
  stand.sessions.release_own_idle_for(AN_HOUR).await;
  assert!(place.program().is_some(), "the rest is not due yet");

  // A talk standing again takes the rest back.
  assert!(started(&stand).await);
  stand.sessions.release_own_after(AN_HOUR, Duration::ZERO).await;
  assert!(place.program().is_some());

  // A workspace that would not close is closed on a later pass.
  stand.sessions.rest_session(&session).await.unwrap();
  reach(&stand, &on.node, false);
  stand.sessions.release_own_after(AN_HOUR, Duration::ZERO).await;
  reach(&stand, &on.node, true);
  assert_eq!(screens(&on.herdr, &key), 1);
  stand.sessions.release_own_after(AN_HOUR, Duration::ZERO).await;

  assert!(place.program().is_none());
  assert_eq!(screens(&on.herdr, &key), 0);
  assert_eq!(held(&stand).await, kept);
  assert!(started(&stand).await, "the next talk goes on in the same session");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_live_talk_s_session_alone_rests() {
  let stand = stand(None).await;
  let own = SessionId(format!("{AGENT}@own-{CHAT}"));
  let refused = stand.sessions.rest_session(&own).await.unwrap_err();

  assert_eq!(refused.kind, FaultKind::Refused, "{}", refused.message);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_node_that_cannot_be_told_of_a_place_refuses_with_why_and_is_told_again_at_the_next_ask() {
  let stand = stand(None).await;
  let on = isolated(&stand).await;
  let own = Lane::Own {
    agent: AGENT,
    chat_id: CHAT,
  };
  let start = || {
    stand.sessions.start_told(
      Start {
        agent: AGENT.into(),
        scope: Scope::LiveTalk(CHAT.to_string()),
      },
      None,
    )
  };

  for _ in 0..2 {
    let refused = start().await.unwrap_err();

    assert!(refused.message.contains("no workplace"), "{}", refused.message);

    let mut send = said("hello");

    send.session = SessionId(own.session());

    let refused = stand.sessions.send(send).await.unwrap_err();

    assert_eq!(refused.kind, FaultKind::Refused, "{}", refused.message);
    assert!(refused.message.contains("no workplace"), "{}", refused.message);
  }

  for key in [lane().place(), own.place()] {
    assert_eq!(
      place_node(&Place::of(&stand.ground.roots.data, &key).path),
      None,
      "{key} is not left marked"
    );
  }

  workplace(&stand, &on.node).await;
  start().await.unwrap();
}

fn first_place(stand: &Stand) -> Place {
  Place::of(&stand.ground.roots.data, &first_place_key(AGENT, &CHAT.to_string()))
}

fn played_first(stand: &Stand, played: Played) {
  let program = OwnProgram {
    herdr: stand.herdr.clone(),
    place: first_place(stand),
    pane: stand.pane.clone(),
  };

  tokio::spawn(program.run_as(played));
}

async fn asked(stand: &Stand, within: Duration) -> Said {
  let session = SessionId(lane().session());
  let asking = stand.sessions.first_words(&session, "first system".into(), "hello".into(), within);

  tokio::time::timeout(Duration::from_secs(90), asking)
    .await
    .expect("the ask answers")
    .unwrap()
}

// The answer of the first ask the program is free for.
async fn next_asked(stand: &Stand) -> Said {
  tokio::time::timeout(Duration::from_secs(90), async {
    loop {
      let said = asked(stand, Duration::from_secs(60)).await;

      if said.why != Some(Missed::Busy) {
        return said;
      }

      tokio::time::sleep(Duration::from_millis(20)).await;
    }
  })
  .await
  .expect("the program comes free")
}

async fn talk_row(stand: &Stand) -> String {
  let row = store::one(
    stand.scratch.db(),
    r#"SELECT CONCAT_WS('|', "session_id", "answered_at", "road", "last_mode", "last_model") AS "row"
         FROM "own_room_sessions""#,
    vec![],
  )
  .await
  .unwrap()
  .unwrap();

  row.try_get("", "row").unwrap()
}

#[tokio::test(flavor = "multi_thread")]
async fn first_words_come_from_a_program_of_their_own_and_leave_the_talk_and_the_supervisor_as_they_were() {
  let stand = stand(None).await;

  assert_eq!(asked(&stand, Duration::from_secs(1)).await.why, Some(Missed::NotStanding));
  started(&stand).await;
  played_first(&stand, Played::default());

  let before = (working(&stand).await, talk_row(&stand).await);
  let said = asked(&stand, Duration::from_secs(60)).await;

  assert_eq!(said.text.as_deref(), Some("the room's answer"), "{said:?}");

  let program = first_place(&stand).program().expect("its program stands in its own place");
  let args = &program.command.args;
  let system = args.iter().position(|arg| arg == "--system-prompt-file").map(|at| &args[at + 1]);

  assert!(std::fs::read_to_string(system.unwrap()).unwrap().starts_with("first system"));
  assert!(args.windows(2).any(|pair| pair[0] == "--effort" && pair[1] == "low"), "{args:?}");
  assert!(!args.iter().any(|arg| arg == "--advisor"), "{args:?}");

  assert_eq!(next_asked(&stand).await.text.as_deref(), Some("the room's answer"));
  assert_eq!(
    first_place(&stand).program().unwrap().identity,
    program.identity,
    "the next ask goes on in the same session"
  );
  assert!(Place::of(&stand.ground.roots.data, &lane().place()).program().is_none());
  assert_eq!((working(&stand).await, talk_row(&stand).await), before);
}

#[tokio::test(flavor = "multi_thread")]
async fn first_words_are_handed_back_as_written_and_an_ask_meanwhile_is_late_or_busy() {
  let stand = stand(None).await;
  let release = Arc::new(tokio::sync::Notify::new());

  started(&stand).await;
  // Nothing plays the program yet, so its send stays under way.
  assert_eq!(asked(&stand, Duration::from_millis(50)).await.why, Some(Missed::Late));
  assert_eq!(asked(&stand, Duration::from_secs(60)).await.why, Some(Missed::Busy));

  played_first(
    &stand,
    Played {
      release: Some(release.clone()),
      ..Played::default()
    },
  );
  release.notify_one();

  let said = next_asked(&stand).await;

  assert_eq!(said.text.as_deref(), Some("the room's answer"), "before its send ended: {said:?}");
  assert_eq!(asked(&stand, Duration::from_secs(60)).await.why, Some(Missed::Busy));
  release.notify_one();
}

#[tokio::test(flavor = "multi_thread")]
async fn a_first_words_session_past_its_bound_is_let_go_after_the_answer() {
  let stand = stand(None).await;

  let release = Arc::new(tokio::sync::Notify::new());

  started(&stand).await;
  // Each send waits to end until it is let, so the program is read while it still stands.
  played_first(
    &stand,
    Played {
      input_tokens: 50_000,
      release: Some(release.clone()),
    },
  );
  assert!(asked(&stand, Duration::from_secs(60)).await.text.is_some());

  let first = first_place(&stand).program().expect("the program stands").identity;

  release.notify_one();
  assert!(next_asked(&stand).await.text.is_some());
  assert_ne!(first_place(&stand).program().unwrap().identity, first, "a fresh session");
  release.notify_one();
}

#[tokio::test(flavor = "multi_thread")]
async fn a_talk_s_rest_and_end_take_its_first_words_program_down_too() {
  let stand = stand(None).await;
  let session = SessionId(lane().session());

  started(&stand).await;
  played_first(&stand, Played::default());
  assert!(asked(&stand, Duration::from_secs(60)).await.text.is_some());
  stand.sessions.rest_session(&session).await.unwrap();

  // The rest waits on the send that is still ending.
  tokio::time::timeout(Duration::from_secs(60), async {
    while first_place(&stand).program().is_some() {
      stand.sessions.release_own_after(AN_HOUR, Duration::ZERO).await;
      tokio::time::sleep(Duration::from_millis(20)).await;
    }
  })
  .await
  .expect("a rested talk's first words program goes");

  assert!(next_asked(&stand).await.text.is_some());
  assert!(first_place(&stand).program().is_some());
  stand.sessions.end(&session).await.unwrap();
  assert!(first_place(&stand).program().is_none());
}
