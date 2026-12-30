//! A supervisor's send on a road that cannot answer, sent as the receiver sends one (docs/supervisors.md, 「Where
//! a supervisor's send runs」): the send ends failed with the sentence that says why, at once; nothing goes out,
//! no program is stood in the supervisor's place, and Claude Code, though it is on and could answer, does not
//! stand in for the road.

use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

use crate::support::grounds::deployment;
use crate::support::rows::supervisor;
use crate::support::scratch::Scratch;
use agency_server::Service;
use agency_server::config::Config;
use agency_server::herdr_backend::{HerdrSessions, SessionChanged};
use agency_server::lines::place::Place;
use agency_server::places::{Ground, Places};
use agent_session::{Outcome, RoomBlock, Send, SendContext, SessionId, Sessions};
use harness_providers::Machine;

struct Rig {
  scratch: Scratch,
  _home: tempfile::TempDir,
  service: Service,
  sessions: Arc<HerdrSessions>,
  data: std::path::PathBuf,
  send: Send,
}

const AGENT: &str = "room-chat";

async fn rig() -> Rig {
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
  // The deployment's own supervisor, whose send takes no supply, so what refuses it is its road alone.
  supervisor(
    scratch.db(),
    AGENT,
    &[
      ("session_scope", "room".into()),
      ("prompt_shape", "pieces".into()),
      ("provider", "codex".into()),
      ("model", "gpt-5.6-sol".into()),
      ("owner_account", Option::<i64>::None.into()),
    ],
  )
  .await;
  // Its road's provider is off; Claude Code stays on, as every other provider does.
  scratch
    .run(
      r#"INSERT INTO "settings" ("key", "value") VALUES ('provider_switch:codex', 'off'),
           ('provider_switch:claude-code', 'on')
         ON CONFLICT ("key") DO UPDATE SET "value" = EXCLUDED."value""#,
      vec![],
    )
    .await;

  let variables: HashMap<String, String> = HashMap::new();
  let service =
    Service::new(scratch.db().clone(), Config::read(|name| variables.get(name).cloned()).unwrap());
  crate::support::grounds::standalone(&home.path().join("data"));
  let ground = Ground::new(&service, &machine, None);
  let data = ground.roots.data.clone();
  let sessions = Arc::new(HerdrSessions::new(Places::new(ground, Arc::default())));
  let send = Send {
    session: SessionId(format!("{AGENT}@-5")),
    prompt: "Say something.".into(),
    context: SendContext {
      room: Some(RoomBlock {
        chat_id: -5,
        text: "the room's block".into(),
        mark: "[a]".into(),
      }),
      ..SendContext::default()
    },
  };
  Rig {
    scratch,
    _home: home,
    service,
    sessions,
    data,
    send,
  }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_room_send_on_a_road_that_cannot_answer_fails_with_why_and_nothing_stands_in() {
  let Rig {
    scratch,
    service: _service,
    sessions,
    data,
    send,
    ..
  } = rig().await;
  let ended = tokio::time::timeout(Duration::from_secs(30), sessions.send(send))
    .await
    .expect("a send on a road that cannot answer ends at once rather than waiting")
    .unwrap();

  assert_eq!(ended.outcome, Outcome::Failed, "{ended:?}");

  let reason = ended.reason.clone().unwrap_or_default();

  assert!(reason.to_lowercase().contains("codex"), "the reason names the road: {reason}");
  assert_eq!(ended.went_out, None, "nothing went out: {ended:?}");
  assert!(Place::of(&data, AGENT).program().is_none(), "no program was stood in its place");
  assert_eq!(
    scratch
      .count(
        r#"SELECT count(*) FROM "supervisors" WHERE "name" = $1 AND "last_mode" IS NULL"#,
        vec![AGENT.into()],
      )
      .await,
    1,
    "no provider answered for it"
  );
}

#[tokio::test(flavor = "multi_thread")]
async fn the_output_read_answers_ended_only_once_the_runs_end_is_published() {
  let rig = rig().await;
  let session = rig.send.session.clone();
  let mut ends = rig.service.events.subscribe::<SessionChanged>();
  let sending = tokio::spawn({
    let sessions = rig.sessions.clone();
    let send = rig.send.clone();

    async move { sessions.send(send).await }
  });
  let seen = tokio::time::timeout(Duration::from_secs(30), async {
    loop {
      if let Ok(output) = rig.sessions.output(&session).await
        && !output.running
      {
        let mut published = Vec::new();

        while let Some(event) = ends.ready() {
          published.push(event);
        }

        return (output.run, published);
      }

      tokio::task::yield_now().await;
    }
  })
  .await
  .expect("the output read answers ended");

  sending.await.unwrap().unwrap();

  let (run, published) = seen;

  assert!(
    published.iter().any(|event| event.run == run && event.end.is_some()),
    "the end of {run} was published before the output read answered ended: {published:?}"
  );
}
