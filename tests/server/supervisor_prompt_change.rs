//! A supervisor's session when the documents its prompt is composed from move (docs/supervisors.md, 「A changed
//! system prompt」): its next send tells it what differs, a replacement is owed only where that cannot be told,
//! and no handoff is asked of a session no send has opened.

use harness_machine::app_guidance::Guidance;
use std::collections::HashMap;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::Router;
use axum::extract::Request;
use axum::response::IntoResponse;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use tokio::net::TcpListener;

use crate::server::agent_fold::{AGENT, Stand};
use crate::support::grounds::deployment;
use crate::support::rows::supervisor;
use crate::support::scratch::Scratch;
use crate::support::standing;
use crate::support::waits::within;
use agency_server::Service;
use agency_server::config::Config;
use agency_server::herdr_backend::{HerdrSessions, SystemPromptChanged, agent_session};
use agency_server::lines::Trees;
use agency_server::lines::chat::{ChatDocuments, chat_system};
use agency_server::places::{Ground, Places};
use agency_server::supervisor_run::prompt_change::{self, Change, judge};
use agency_server::supervisor_run::sessions;
use agent_session::{Outcome, RoomBlock, Scope, Send, SendContext, SessionId, Sessions};
use harness_providers::Machine;
use policy::chat_line::TalkDuty;

fn hash(text: &str) -> String {
  format!("{:x}", Sha256::digest(text.as_bytes()))
}

// A tree of the chat role's documents, each one line, over which the window's prompt is composed.
fn trees(dir: &std::path::Path) -> Trees {
  let write = |path: &str, text: &str| {
    let at = dir.join(path);
    std::fs::create_dir_all(at.parent().unwrap()).unwrap();
    std::fs::write(at, format!("{text}\n")).unwrap();
  };

  write("prompts/agents/chat/system.md", "the supervisor's page");
  write("prompts/agents/pieces/frame.md", "the frame\n\n{{tools}}");
  write("prompts/agents/pieces/tools.md", "tools for the send");
  write("prompts/rules/absolute-rules.md", "the absolute rules");
  for name in [
    "answer-content",
    "answer-shape",
    "plain-writing",
    "document-writing",
    "agent-words",
    "self-preservation",
    "own-node",
  ] {
    write(&format!("prompts/rules/{name}.md"), &format!("the {name} rulebook"));
  }

  Trees {
    code: dir.to_path_buf(),
    agents: dir.join("agents"),
    source: dir.to_path_buf(),
    data: dir.join("data"),
    home: dir.to_path_buf(),
  }
}

#[test]
fn the_next_send_is_composed_from_the_document_that_moved() {
  let dir = tempfile::tempdir().unwrap();
  let trees = trees(dir.path());
  let compose = || {
    chat_system(
      &trees,
      &ChatDocuments::default(),
      None,
      &Guidance::default(),
      None,
      None,
      TalkDuty::Beside,
    )
    .unwrap()
  };
  let before = compose();

  assert!(before.contains("the supervisor's page"), "{before}");

  std::fs::write(
    dir.path().join("prompts/agents/chat/system.md"),
    "the supervisor's page, with the moved line\n",
  )
  .unwrap();

  let after = compose();

  assert!(after.contains("with the moved line"), "{after}");
  assert_ne!(hash(&before), hash(&after), "the composed prompt's hash follows the document");
}

#[test]
fn a_supervisor_whose_documents_did_not_move_keeps_its_prompt() {
  use harness_machine::supervisor_prompt::{Composition, Layers, Roots, Supervisor, system};

  let dir = tempfile::tempdir().unwrap();
  let _ = trees(dir.path());
  let roots = Roots {
    assets: dir.path().to_path_buf(),
    data: dir.path().join("data"),
  };
  // The pieces role reads the rulebooks, its own documents and the chat's one page, and no other document of
  // the chat's.
  let compose = || {
    system(
      &roots,
      Supervisor {
        name: "pieces-agent",
        label: None,
        call_names: &[],
        prompts: None,
      },
      &Composition::default(),
      None,
      false,
      &Layers::default(),
    )
    .unwrap()
  };
  let before = compose();

  std::fs::write(
    dir.path().join("prompts/agents/chat/persona.md"),
    "a chat document the pieces role never reads\n",
  )
  .unwrap();

  let unread = compose();

  assert_eq!(
    hash(&before),
    hash(&unread),
    "a chat document beside the page is not part of the pieces supervisor's prompt"
  );

  std::fs::write(dir.path().join("prompts/agents/chat/system.md"), "the chat's page, moved\n").unwrap();

  let after = compose();

  assert_ne!(
    hash(&before),
    hash(&after),
    "the page the pieces role shares with the chat moves its prompt"
  );
  assert!(after.contains("the chat's page, moved"), "{after}");
}

fn judged(held: bool, opened: Option<&str>, told: Option<&str>, system: &str) -> Change {
  judge(held, opened, told, system, &hash(system), 0)
}

fn note(change: Change) -> (String, bool) {
  match change {
    Change::Tell { note, owe } => (note, owe),
    other => panic!("nothing is told: {other:?}"),
  }
}

#[test]
fn a_moved_prompt_is_told_to_a_held_session_and_owes_a_replacement_only_where_it_cannot_be() {
  let lines = &policy::handoff::HANDOFF.lines;

  assert_eq!(judged(false, None, None, "new"), Change::Nothing, "no session held");
  assert_eq!(judged(true, Some("old"), Some(&hash("new")), "new"), Change::Nothing, "told already");
  assert_eq!(judged(true, Some("same"), None, "same"), Change::Nothing, "it opened on this one");
  assert_eq!(
    judged(true, None, Some(&hash("old")), "new"),
    Change::Owe,
    "the opening prompt is unknown"
  );

  let (told, owe) = note(judged(true, Some("old line\n"), None, "new line\n"));

  assert!(told.contains("-old line") && told.contains("+new line") && !owe, "{told}");

  let long = "x".repeat(policy::handoff::HANDOFF.told_chars);

  assert!(note(judged(true, Some("old"), None, &long)).1, "too long to stand in for a new session");

  let (back, owe) = note(judged(true, Some("opening"), Some(&hash("changed")), "opening"));

  assert!(back.contains(&lines.restored) && !owe, "{back}");
}

#[test]
fn moves_made_while_a_session_was_quiet_are_all_told_at_once() {
  let opening = "one\ntwo\nthree\n";
  // The first move was told; a second follows it before the next send.
  let told = hash("ONE\ntwo\nthree\n");
  let (note, _) = note(judged(true, Some(opening), Some(&told), "ONE\ntwo\nTHREE\n"));

  assert!(note.contains("+ONE") && note.contains("+THREE"), "{note}");
}

async fn column(stand: &Stand, sql: &str) -> Option<String> {
  store::all(stand.scratch.db(), sql, vec![])
    .await
    .unwrap()
    .first()
    .and_then(|row| row.try_get::<Option<String>>("", "value").ok().flatten())
}

const TOLD: &str = r#"SELECT "system_hash" AS "value" FROM "supervisors""#;
const OPENED: &str = r#"SELECT "system" AS "value" FROM "session_prompts""#;

const OPENED_BEFORE: &str =
  r#"UPDATE "session_prompts" SET "system" = "system" || E'\na line since withdrawn\n'"#;

// The session made to have opened on another prompt than the one composed now.
async fn moved(stand: &Stand) {
  stand.scratch.run(OPENED_BEFORE, vec![]).await;
  stand
    .scratch
    .run(r#"UPDATE "supervisors" SET "system_hash" = 'the old hash'"#, vec![])
    .await;
}

// One send ended, and the words that went into the program.
async fn sent(stand: &Stand) -> (Outcome, String) {
  let ended = tokio::time::timeout(Duration::from_secs(60), stand.sessions.send(stand.send()))
    .await
    .expect("the send ends")
    .unwrap();

  (ended.outcome, stand.herdr.prompts().last().expect("words went in").1.clone())
}

fn owed_of(stand: &Stand) -> impl Future<Output = Option<String>> {
  let db = stand.scratch.db().clone();

  async move { agency_server::supervisor_run::replacement::owed(&db, AGENT).await.unwrap() }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_moved_prompt_goes_into_the_next_send_until_one_answers_and_owes_nothing() {
  let stand = Stand::up_with(Scope::Agent, vec![]).await;

  assert_eq!(sent(&stand).await.0, Outcome::Answered);

  assert!(column(&stand, OPENED).await.is_some(), "the opening prompt is written down");

  let told = column(&stand, TOLD).await;

  moved(&stand).await;
  *stand.fails.lock().unwrap() = true;

  let (outcome, words) = sent(&stand).await;

  assert_eq!(outcome, Outcome::Failed);
  assert!(words.starts_with("[session]") && words.contains("-a line since withdrawn"), "{words}");
  assert_eq!(
    column(&stand, TOLD).await.as_deref(),
    Some("the old hash"),
    "a failed send told nothing"
  );
  *stand.fails.lock().unwrap() = false;

  let (outcome, words) = sent(&stand).await;

  assert_eq!(outcome, Outcome::Answered);
  assert!(words.starts_with("[session]"), "{words}");
  assert_eq!(column(&stand, TOLD).await, told, "it has been told the prompt it opened on again");
  assert_eq!(owed_of(&stand).await, None);
  assert!(!sent(&stand).await.1.contains("[session]"), "told once");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_session_whose_opening_prompt_is_unknown_is_replaced_once() {
  let stand = Stand::up_with(Scope::Agent, vec![]).await;

  sent(&stand).await;
  stand.scratch.run(r#"DELETE FROM "session_prompts""#, vec![]).await;
  stand
    .scratch
    .run(r#"UPDATE "supervisors" SET "system_hash" = 'the old hash'"#, vec![])
    .await;

  assert!(!sent(&stand).await.1.contains("[session]"), "nothing to tell against");
  within("the owed replacement", async {
    while agent_session(stand.scratch.db(), AGENT).await.unwrap().is_some() {
      tokio::time::sleep(Duration::from_millis(20)).await;
    }
  })
  .await;
  sent(&stand).await;
  assert_eq!(owed_of(&stand).await, None);
  assert!(column(&stand, OPENED).await.is_some(), "the new session's opening prompt is known");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_rooms_session_is_told_of_a_moved_prompt_in_its_next_send() {
  let stand = Stand::up_with(Scope::Room("-5".into()), vec![]).await;

  assert_eq!(sent(&stand).await.0, Outcome::Answered);
  stand.scratch.run(OPENED_BEFORE, vec![]).await;
  stand
    .scratch
    .run(r#"UPDATE "room_sessions" SET "system_hash" = 'the old hash'"#, vec![])
    .await;

  let mut changed = stand.ground.events.subscribe::<SystemPromptChanged>();
  let (outcome, words) = sent(&stand).await;

  assert_eq!(outcome, Outcome::Answered);
  assert!(words.starts_with("[session]"), "{words}");
  // The receiver reads this event as a new session.
  assert!(tokio::time::timeout(Duration::ZERO, changed.next()).await.is_err());
  assert_eq!(
    agency_server::supervisor_run::replacement::room_owed(stand.scratch.db(), AGENT, -5)
      .await
      .unwrap(),
    None
  );
  assert!(!sent(&stand).await.1.contains("[session]"), "told once");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_send_that_finds_its_program_standing_with_no_session_asks_no_handoff() {
  let (asked, port) = handoffs().await;
  let stand = Stand::up_with(
    Scope::Agent,
    vec![
      ("BMO_RECEIVER_URL".into(), format!("http://127.0.0.1:{port}")),
      ("BMO_RECEIVER_TOKEN".into(), "receiver-token".into()),
    ],
  )
  .await;

  sent(&stand).await;
  assert!(stand.place.program_alive().is_some());
  agency_server::herdr_backend::keep_agent_session(stand.scratch.db(), AGENT, None)
    .await
    .unwrap();
  sent(&stand).await;
  assert_eq!(asked.load(Ordering::SeqCst), 0);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_compaction_takes_back_the_telling_only_where_the_opening_prompt_is_known() {
  let scratch = Scratch::new().await;
  let db = scratch.db();
  let lane = agency_server::supervisor_run::own_rooms::Lane::Main("chat-agent");

  supervisor(db, "chat-agent", &[("system_hash", "told".into())]).await;
  assert!(!prompt_change::compacted(db, lane, "s-1").await.unwrap());
  assert_eq!(sessions::agent_system_hash(db, "chat-agent").await.unwrap().as_deref(), Some("told"));

  prompt_change::keep_opened(db, "chat-agent", "chat-agent", "s-1", "opening")
    .await
    .unwrap();
  assert!(prompt_change::compacted(db, lane, "s-1").await.unwrap());
  assert_eq!(sessions::agent_system_hash(db, "chat-agent").await.unwrap(), None);
}

// A receiver counting the handoffs it is asked for.
async fn handoffs() -> (Arc<AtomicUsize>, u16) {
  let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
  let port = listener.local_addr().unwrap().port();
  let asked = Arc::new(AtomicUsize::new(0));
  let kept = asked.clone();
  let app = Router::new().fallback(move |request: Request| {
    let kept = kept.clone();

    async move {
      if request.uri().path().starts_with("/handoffs/") {
        kept.fetch_add(1, Ordering::SeqCst);
      }

      axum::Json(json!({ "sender": 7, "senders": [7] }))
    }
  });

  tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });

  (asked, port)
}

#[tokio::test(flavor = "multi_thread")]
async fn a_road_moved_under_sessions_no_send_has_opened_asks_nothing_and_keeps_the_note() {
  let (asked, port) = handoffs().await;
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let machine = Machine::with_env(
    [
      ("HOME".to_owned(), home.path().to_string_lossy().into_owned()),
      ("PATH".to_owned(), "/nowhere".to_owned()),
      ("BMO_RECEIVER_URL".to_owned(), format!("http://127.0.0.1:{port}")),
      ("BMO_RECEIVER_TOKEN".to_owned(), "receiver-token".to_owned()),
    ],
    home.path().join("data"),
  );

  store::seed::settle(scratch.db(), &deployment(&machine)).await.unwrap();
  supervisor(scratch.db(), "across", &[]).await;
  supervisor(scratch.db(), "rooms", &[("session_scope", "room".into())]).await;
  scratch
    .run(
      r#"INSERT INTO "room_sessions" ("agent", "chat_id", "generation", "opened_at", "handoff_note")
         VALUES ('rooms', -7, 2, 1, 'the note waiting')"#,
      vec![],
    )
    .await;

  let variables: HashMap<String, String> = HashMap::new();
  let service =
    Service::new(scratch.db().clone(), Config::read(|name| variables.get(name).cloned()).unwrap());
  let held = HerdrSessions::new(Places::new(Ground::new(&service, &machine, None), Arc::default()));

  held.replaced_road("across").await;
  held.road_moved("rooms").await;

  assert_eq!(asked.load(Ordering::SeqCst), 0);

  let room = sessions::session(scratch.db(), "rooms", -7).await.unwrap().unwrap();

  assert_eq!((room.generation, room.handoff.as_deref()), (2, Some("the note waiting")));
}

#[tokio::test]
async fn a_hand_over_keeps_the_rooms_conversation_and_logs_whole() {
  let scratch = Scratch::new().await;
  let agent = "kiki-chat";
  let chat = -9_000_000_000_002;

  supervisor(
    scratch.db(),
    agent,
    &[("session_scope", "room".into()), ("prompt_shape", "pieces".into())],
  )
  .await;
  scratch
    .run(
      r#"INSERT INTO "room_sessions" ("agent", "chat_id", "generation", "opened_at", "harness_session", "harness_road", "system_hash")
         VALUES ($1, $2, 1, 1, 's-1', 'registered::m', 'old')"#,
      vec![agent.into(), chat.into()],
    )
    .await;
  scratch
    .run(
      r#"INSERT INTO "agent_log" ("agent", "run", "chat_id", "at", "kind", "text")
         VALUES ($1, 'chat:1:1', $2, 1, 'text', 'a line the room keeps')"#,
      vec![agent.into(), chat.into()],
    )
    .await;

  let handed = sessions::hand_over(scratch.db(), agent, chat, "the note the old session wrote")
    .await
    .unwrap();

  assert_eq!(handed.generation, 2);
  assert!(handed.harness.is_none(), "a new generation holds no harness session yet");
  assert_eq!(handed.handoff.as_deref(), Some("the note the old session wrote"));

  // Nothing of the room's logs was taken with it.
  let logs = scratch
    .count(
      r#"SELECT COUNT(*) FROM "agent_log" WHERE "agent" = $1 AND "chat_id" = $2"#,
      vec![agent.into(), chat.into()],
    )
    .await;

  assert_eq!(logs, 1);
}

#[tokio::test]
async fn a_prompt_that_moved_lets_an_agents_one_session_go_and_keeps_its_logs() {
  use agency_server::herdr_backend::{agent_session, keep_agent_session};

  let scratch = Scratch::new().await;
  let agent = "chat-agent";

  supervisor(scratch.db(), agent, &[("session_id", "s-1".into())]).await;
  scratch
    .run(
      r#"INSERT INTO "agent_log" ("agent", "run", "chat_id", "at", "kind", "text")
         VALUES ($1, 'chat:1:1', -5, 1, 'text', 'a line the room keeps')"#,
      vec![agent.into()],
    )
    .await;

  // What a send whose prompt moved does to the session: it lets it go and records the prompt it will be
  // sent with, leaving the room's logs where they stand.
  keep_agent_session(scratch.db(), agent, None).await.unwrap();
  sessions::mark_agent_system(scratch.db(), agent, "the new prompt").await.unwrap();

  assert_eq!(agent_session(scratch.db(), agent).await.unwrap(), None);
  assert_eq!(
    sessions::agent_system_hash(scratch.db(), agent).await.unwrap().as_deref(),
    Some("the new prompt")
  );
  assert_eq!(
    scratch
      .count(r#"SELECT COUNT(*) FROM "agent_log" WHERE "agent" = $1"#, vec![agent.into()])
      .await,
    1
  );
}

#[tokio::test]
async fn a_supervisors_one_session_keeps_the_hash_its_prompt_was_sent_with() {
  let scratch = Scratch::new().await;
  let agent = "chat-agent";

  supervisor(scratch.db(), agent, &[]).await;
  assert_eq!(sessions::agent_system_hash(scratch.db(), agent).await.unwrap(), None);

  sessions::mark_agent_system(scratch.db(), agent, "a hash").await.unwrap();

  assert_eq!(
    sessions::agent_system_hash(scratch.db(), agent).await.unwrap().as_deref(),
    Some("a hash")
  );
}

// What the stand-in saw of one asking: whether the agency still named the session, whether every send of the
// handoff was let in, and why one was not.
type Seen = Arc<Mutex<Vec<(bool, bool, Option<String>)>>>;

// The receiver's ask, in the agency's own terms: it reads the state the agency answers for the agent's
// session and then puts the handoff's sends into that same session, the note it owes and the handoff. What the stand-in records is what the
// receiver would find at the moment it is asked. Like the receiver, it lines asks for one agent up one behind
// another, so a send of the handoff that asked for a handoff of its own would wait on the very ask it answers
// (docs/sessions.md, 「A restart hands the session over」).
#[tokio::test(flavor = "multi_thread")]
async fn a_quiet_pass_leaves_a_moved_prompt_alone_and_makes_an_owed_replacement_letting_the_handoff_send_in()
 {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let agent = "chat-agent";

  let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
  let port = listener.local_addr().unwrap().port();
  let machine = Machine::with_env(
    [
      ("HOME".to_owned(), home.path().to_string_lossy().into_owned()),
      ("PATH".to_owned(), "/nowhere".to_owned()),
      ("BMO_RECEIVER_URL".to_owned(), format!("http://127.0.0.1:{port}")),
      ("BMO_RECEIVER_TOKEN".to_owned(), "receiver-token".to_owned()),
    ],
    home.path().join("data"),
  );
  store::seed::settle(scratch.db(), &deployment(&machine)).await.unwrap();
  supervisor(
    scratch.db(),
    agent,
    &[("session_id", "s-1".into()), ("system_hash", "the old prompt".into())],
  )
  .await;

  let variables: HashMap<String, String> = HashMap::new();
  let service =
    Service::new(scratch.db().clone(), Config::read(|name| variables.get(name).cloned()).unwrap());
  let ground = Ground::new(&service, &machine, None);
  let sessions = Arc::new(HerdrSessions::new(Places::new(ground, Arc::default())));

  // What the stand-in saw: whether the agency still named the session when it was asked, and whether the
  // handoff send the receiver sends into that session was let in.
  let seen: Seen = Arc::default();
  let kept = seen.clone();
  let asking = sessions.clone();
  let db = scratch.db().clone();
  let line = Arc::new(tokio::sync::Mutex::new(()));
  let app = Router::new().fallback(move |request: Request| {
    let kept = kept.clone();
    let sessions = asking.clone();
    let db = db.clone();
    let line = line.clone();

    async move {
      // The prompt's composing asks who the owner is; that is not the handoff the stand-in counts.
      if request.uri().path() == "/owner" {
        return axum::Json(json!({ "sender": 7, "senders": [7] })).into_response();
      }

      let _in_line = line.lock_owned().await;
      let agent = request.uri().path().rsplit('/').next().unwrap_or_default().to_owned();
      let named = agent_session(&db, &agent).await.unwrap().is_some();
      // The receiver sends the note the session owes and then the handoff, one after the other.
      let mut refused = None;

      for prompt in ["THE NOTE OWED.", "HANDOFF ASK."] {
        let sent = sessions
          .send(Send {
            session: SessionId(agent.clone()),
            prompt: prompt.into(),
            context: SendContext {
              room: Some(RoomBlock {
                chat_id: -5,
                text: "the room's block".into(),
                mark: "[a]".into(),
              }),
              handoff: true,
              ..SendContext::default()
            },
          })
          .await;

        if let Err(why) = sent {
          refused.get_or_insert(format!("{prompt} {}", why.message));
        }
      }

      let (let_in, why) = (refused.is_none(), refused);

      kept.lock().unwrap().push((named, let_in, why));

      axum::Json(json!({ "path": "/handoffs/chat-agent.md", "bytes": 12 })).into_response()
    }
  });

  tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });

  // The prompt the session was sent with has moved, which alone replaces nothing.
  sessions.settle_pass().await;
  assert!(seen.lock().unwrap().is_empty());
  assert_eq!(agent_session(scratch.db(), agent).await.unwrap().as_deref(), Some("s-1"));

  // One owed is made while the agent is quiet, the receiver asked while agency still names the session
  // (docs/sessions.md, 「Session replacement」).
  agency_server::supervisor_run::replacement::owe(scratch.db(), agent, "the documents moved")
    .await
    .unwrap();
  tokio::time::timeout(Duration::from_secs(30), sessions.settle_pass())
    .await
    .expect("no send of the handoff asks for a handoff of its own, so the replacement ends");

  let seen = seen.lock().unwrap().clone();

  assert_eq!(seen.len(), 1, "the receiver was asked once: {seen:?}");
  assert!(seen[0].0, "the agency still names the session when the receiver asks for its handoff");
  assert!(seen[0].1, "every send of the handoff is let into the session: {:?}", seen[0].2);
  assert!(agent_session(scratch.db(), agent).await.unwrap().is_none(), "the old session is let go");
  assert_eq!(
    agency_server::supervisor_run::replacement::owed(scratch.db(), agent).await.unwrap(),
    None,
    "the debt is settled"
  );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_replacement_owed_is_kept_with_its_first_reason_until_it_is_settled() {
  use agency_server::supervisor_run::replacement::{owe, owed, settle};

  let scratch = Scratch::new().await;
  let db = scratch.db();

  assert_eq!(owed(db, "chat-agent").await.unwrap(), None);
  owe(db, "chat-agent", "the documents moved").await.unwrap();
  owe(db, "chat-agent", "a later reason").await.unwrap();
  assert_eq!(owed(db, "chat-agent").await.unwrap().as_deref(), Some("the documents moved"));
  settle(db, "chat-agent").await.unwrap();
  assert_eq!(owed(db, "chat-agent").await.unwrap(), None);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_session_s_state_names_the_replacement_agency_owes_until_it_is_settled() {
  use agency_server::supervisor_run::replacement::{owe, settle};

  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let data = home.path().join("data");
  let token = "secret";

  std::fs::create_dir_all(&data).unwrap();
  crate::support::rows::repository(scratch.db(), "helper", "/checkouts/helper", &[]).await;

  let server = standing::stand_server(home.path(), &data, &scratch.address(), token);
  let base = format!("http://127.0.0.1:{}", server.port);
  let client = reqwest::Client::new();
  let post = |path: &str, body: Value| client.post(format!("{base}{path}")).bearer_auth(token).json(&body);
  let added = post(
    "/supervisors",
    json!({
      "name": "supervisor-a",
      "label": "Supervisor A",
      "provider": "claude-code",
      "model": "opus",
      "repository": "helper",
      "ownerAccount": 1,
    }),
  )
  .send()
  .await
  .unwrap();

  assert_eq!(added.status().as_u16(), 201);
  scratch
    .run(r#"UPDATE "supervisors" SET "session_scope" = 'agent', "session_id" = 's-1' WHERE "name" = 'supervisor-a'"#, vec![])
    .await;

  let started: Value = post("/sessions", json!({ "agentName": "supervisor-a", "scope": "agent" }))
    .send()
    .await
    .unwrap()
    .json()
    .await
    .unwrap();
  let id = started["id"].as_str().unwrap_or_else(|| panic!("no session: {started}")).to_owned();
  let owed = async || {
    let state: Value = client
      .get(format!("{base}/sessions/{id}"))
      .bearer_auth(token)
      .send()
      .await
      .unwrap()
      .json()
      .await
      .unwrap();

    state
      .get("replacementOwed")
      .cloned()
      .unwrap_or_else(|| panic!("no replacementOwed: {state}"))
  };

  assert_eq!(owed().await, Value::Null);

  // A room's session is readable before any send has opened it.
  let room: Value =
    post("/sessions", json!({ "agentName": "supervisor-a", "scope": "own-room", "roomId": -7 }))
      .send()
      .await
      .unwrap()
      .json()
      .await
      .unwrap();
  let room_id = room["id"].as_str().unwrap_or_else(|| panic!("no session: {room}")).to_owned();

  assert_eq!(room["unopened"], json!(true), "{room}");
  scratch
    .run(
      r#"INSERT INTO "own_room_sessions" ("session", "agent", "chat_id", "session_id") VALUES ($1, 'supervisor-a', -7, 's-7')"#,
      vec![room_id.clone().into()],
    )
    .await;

  let state: Value = client
    .get(format!("{base}/sessions/{room_id}"))
    .bearer_auth(token)
    .send()
    .await
    .unwrap()
    .json()
    .await
    .unwrap();

  assert_eq!(state["unopened"], json!(false), "{state}");

  owe(scratch.db(), &id, "the documents moved").await.unwrap();
  assert_eq!(owed().await, json!("the documents moved"));
  settle(scratch.db(), &id).await.unwrap();
  assert_eq!(owed().await, Value::Null);

  // A cold session owing its replacement says ahead that it will open without a handoff, on purpose.
  let told = async || {
    let state: Value = client
      .get(format!("{base}/sessions/{id}"))
      .bearer_auth(token)
      .send()
      .await
      .unwrap()
      .json()
      .await
      .unwrap();

    (state["handoffLost"].clone(), state["handoffSkipped"].clone())
  };
  let answered = async |at: i64| {
    scratch
      .run(
        r#"UPDATE "supervisors" SET "last_mode" = 'claude-code', "last_model" = 'claude-sonnet-5', "answered_at" = $1
           WHERE "name" = 'supervisor-a'"#,
        vec![at.into()],
      )
      .await
  };

  owe(scratch.db(), &id, "the documents moved").await.unwrap();
  answered(agency_server::now_ms()).await;
  assert_eq!(told().await, (json!(false), json!(false)), "a warm session is asked");
  answered(1).await;
  assert_eq!(told().await, (json!(true), json!(true)), "a cold one is not");
  settle(scratch.db(), &id).await.unwrap();

  let at = agency_server::now_ms();

  agency_server::supervisor_run::replacement::skip(scratch.db(), &id, at).await.unwrap();
  assert_eq!(told().await, (json!(true), json!(true)));
  agency_server::supervisor_run::replacement::answered_since(scratch.db(), &id, at + 1)
    .await
    .unwrap();
  assert_eq!(told().await, (json!(false), json!(false)), "a later answer lets both go");

  agency_server::supervisor_run::replacement::lose(scratch.db(), &id).await.unwrap();
  assert_eq!(told().await, (json!(true), json!(false)), "a handoff truly lost is not one skipped");
}

// A room's handover owed as a send that found its room session's prompt moved writes it down.
fn room_owed(session: &str, system: &str) -> agency_server::supervisor_run::replacement::RoomOwed {
  agency_server::supervisor_run::replacement::RoomOwed {
    supervisor: "chat-agent".into(),
    label: Some("the chat agent".into()),
    pinned_model: None,
    provider: "claude-code".into(),
    model: "claude-sonnet-5".into(),
    system: system.into(),
    generation: indexmap::IndexMap::from([("effort".to_owned(), json!("high"))]),
    session: session.into(),
    placement: None,
    why: agency_server::supervisor_run::handoff::Why::Documents,
  }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_room_s_handover_owed_is_written_down_read_back_whole_and_kept_until_it_is_settled() {
  use agency_server::supervisor_run::replacement::{owe_room, room_owed as read, rooms_owing, settle_room};

  let scratch = Scratch::new().await;
  let db = scratch.db();

  assert_eq!(read(db, "chat-agent", 5).await.unwrap(), None);
  owe_room(db, "chat-agent", 5, &room_owed("s-1", "the first prompt")).await.unwrap();
  owe_room(db, "chat-agent", 5, &room_owed("s-1", "the prompt last sent")).await.unwrap();
  owe_room(db, "chat-agent", -9, &room_owed("s-2", "another room")).await.unwrap();

  // A later finding writes over the first, so the handoff send goes out on the prompt last sent.
  let owed = read(db, "chat-agent", 5).await.unwrap().expect("owed");

  assert_eq!(owed, room_owed("s-1", "the prompt last sent"));

  let (speaker, due) = owed.due().expect("its provider is one this build holds");

  assert_eq!(speaker.shown(), "the chat agent");
  assert_eq!((due.provider.name(), due.session.as_str()), ("claude-code", "s-1"));

  let mut owing = rooms_owing(db).await.unwrap();

  owing.sort();
  assert_eq!(owing, vec![("chat-agent".to_owned(), -9), ("chat-agent".to_owned(), 5)]);

  settle_room(db, "chat-agent", 5).await.unwrap();
  assert_eq!(read(db, "chat-agent", 5).await.unwrap(), None);
  assert_eq!(rooms_owing(db).await.unwrap(), vec![("chat-agent".to_owned(), -9)]);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_room_s_handover_owed_before_a_restart_is_read_by_the_next_process_and_let_go_once_its_session_is_gone()
 {
  use agency_server::supervisor_run::replacement::{owe_room, room_owed as read};

  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let machine = Machine::with_env(
    [
      ("HOME".to_owned(), home.path().to_string_lossy().into_owned()),
      ("PATH".to_owned(), "/nowhere".to_owned()),
    ],
    home.path().join("data"),
  );

  store::seed::settle(scratch.db(), &deployment(&machine)).await.unwrap();

  // The process before wrote the debt down and went away; the room no longer holds the session it was owed on.
  owe_room(scratch.db(), "chat-agent", 5, &room_owed("s-gone", "the prompt last sent"))
    .await
    .unwrap();

  let variables: HashMap<String, String> = HashMap::new();
  let service =
    Service::new(scratch.db().clone(), Config::read(|name| variables.get(name).cloned()).unwrap());
  let sessions = HerdrSessions::new(Places::new(Ground::new(&service, &machine, None), Arc::default()));

  // The next process's pass while the room is quiet reads what the last one wrote, and lets it go.
  sessions.settle_pass().await;

  assert_eq!(read(scratch.db(), "chat-agent", 5).await.unwrap(), None);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_room_s_handover_owed_before_a_restart_is_made_by_the_next_process_while_the_room_is_quiet() {
  use agency_server::supervisor_run::replacement::{owe_room, room_owed as read};

  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let agent = "chat-agent";
  let chat = -9_000_000_000_003;
  let machine = Machine::with_env(
    [
      ("HOME".to_owned(), home.path().to_string_lossy().into_owned()),
      ("PATH".to_owned(), "/nowhere".to_owned()),
    ],
    home.path().join("data"),
  );

  store::seed::settle(scratch.db(), &deployment(&machine)).await.unwrap();
  supervisor(
    scratch.db(),
    agent,
    &[("session_scope", "room".into()), ("prompt_shape", "pieces".into())],
  )
  .await;
  scratch
    .run(
      r#"INSERT INTO "room_sessions" ("agent", "chat_id", "generation", "opened_at", "harness_session", "harness_road", "system_hash")
         VALUES ($1, $2, 1, 1, 's-1', 'claude-code::claude-sonnet-5', 'the new prompt')"#,
      vec![agent.into(), chat.into()],
    )
    .await;

  // The send that found the room's prompt moved wrote the handover down on the session it went on, and the
  // process went away before the send's end could make it.
  owe_room(scratch.db(), agent, chat, &room_owed("s-1", "the prompt last sent"))
    .await
    .unwrap();

  let variables: HashMap<String, String> = HashMap::new();
  let service =
    Service::new(scratch.db().clone(), Config::read(|name| variables.get(name).cloned()).unwrap());
  let sessions = HerdrSessions::new(Places::new(Ground::new(&service, &machine, None), Arc::default()));

  // The next process's pass makes it while the room carries no send: the old session is asked for its note,
  // and with no program here to write one, the next generation opens all the same, holding no harness session.
  sessions.settle_pass().await;

  let held = sessions::session(scratch.db(), agent, chat).await.unwrap().expect("the room's session");

  assert_eq!(held.generation, 2, "the next generation opened");
  assert!(held.harness.is_none(), "the next generation opens a fresh harness session");
  assert_eq!(read(scratch.db(), agent, chat).await.unwrap(), None, "the debt is settled");
}
