use std::collections::BTreeMap;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use agency_server::door::endpoint::*;
use agency_server::door::execution::Identity;
use agency_server::door::liveness::{door_ending, found_of, keeping_endings, left_open, place_found};
use agency_server::door::local_take::LocalTake;
use agency_server::door::record::Reply;
use agency_server::door::resident::{Ending, ResidentRun, Seat, Timings, Watch, put};
use agency_server::door::stall::{StallChange, StallClock};
use agency_server::door::stand::Interrupt;
use agency_server::door::surface::{Clocks, Run, SurfaceEnding, SurfaceSend, send};
use agency_server::door::tool_clock::ToolClock;
use agency_server::lines::place::Place as LinePlace;
use agency_server::places::Ground;
use agency_server::places::home::is_head;
use agent_host::identity::ProcessIdentity;
use agent_host::place::{Place, ResidentCommand};
use harness_providers::Machine;
use harness_providers::claude_code::ClaudeCode;
use policy::door_words::DOOR_WORDS;
use policy::fill_marks;
use policy::resident_run::RESIDENT_RUN;
use policy::tool_clock::TOOL_CLOCK;
use serde_json::{Value, json};
use tokio::sync::Notify;
use tokio::task::AbortHandle;

use super::stop_rest::Program;
use crate::server::lines::token::issuing_host;
use crate::support::common;
use crate::support::common::Scratch;
use crate::support::common::herdr::HerdrModel;

const AGENT: &str = "tester-road";

// The notes the door told the watches of a stage's sends, in order.
type Heard = Arc<Mutex<Vec<String>>>;

fn hear(heard: &Heard, text: &str) {
  heard.lock().unwrap().push(text.to_owned());
}

struct Quiet(Heard);

impl Watch for Quiet {
  async fn note(&mut self, text: &str) {
    hear(&self.0, text);
  }
}

// Signals once the door has noted that the send's session was compacted.
struct Clocked(Arc<Notify>, Heard);

impl Watch for Clocked {
  async fn note(&mut self, text: &str) {
    hear(&self.1, text);

    if text.contains("was compacted") {
      self.0.notify_one();
    }
  }

  fn tool_clock(&self) -> Option<ToolClock> {
    Some(ToolClock::from(&TOOL_CLOCK.call))
  }
}

// A send's watch on a stall clock short enough to pass in the test: ended on standing still where `ends`, as a
// role session's is, and only told otherwise, as a job's is.
struct Still {
  ends: bool,
  told: Arc<Notify>,
  heard: Heard,
}

impl Watch for Still {
  async fn note(&mut self, text: &str) {
    hear(&self.heard, text);
  }

  fn ends_stalled(&self) -> bool {
    self.ends
  }

  fn tool_clock(&self) -> Option<ToolClock> {
    Some(ToolClock::from(&TOOL_CLOCK.call))
  }

  fn stall_clock(&self) -> StallClock {
    StallClock {
      after_ms: 1_000,
      end_at_rest_ms: 1_000,
      end_working_ms: 1_000,
      ..StallClock::policy()
    }
  }

  async fn stalled(&mut self, _change: &StallChange) {
    self.told.notify_one();
  }
}

// Signals as the door notes that it stands the program up again over words not taken, and first closes the
// pane the program stands in where `closes` names one. `bound` shortens the program's take bound.
struct Restanding {
  noted: Arc<Notify>,
  closes: Option<HerdrModel>,
  bound: Option<Duration>,
  heard: Heard,
}

impl Watch for Restanding {
  async fn note(&mut self, text: &str) {
    hear(&self.heard, text);

    let why = &DOOR_WORDS.notes.not_taken;

    if text != fill_marks(&DOOR_WORDS.notes.stand_again, &[("why", why)]) {
      return;
    }

    if let Some(herdr) = &self.closes {
      herdr.call("pane.close", json!({ "pane_id": head_pane(herdr).expect("the program's pane stands") }));
    }

    self.noted.notify_one();
  }

  fn local_take(&self) -> LocalTake {
    self.bound.map_or_else(LocalTake::of_policy, LocalTake::new)
  }
}

// The pane of the agent's head loop, the one its program stands in; a workspace's first pane is a shell until
// the head is laid out in its place.
fn head_pane(herdr: &HerdrModel) -> Option<String> {
  herdr
    .panes()
    .into_iter()
    .find(|pane| pane.command.as_deref().is_some_and(is_head))
    .map(|pane| pane.id)
}

struct Stage {
  _scratch: Scratch,
  home: tempfile::TempDir,
  ground: Ground,
  herdr: HerdrModel,
  heard: Heard,
  player: OnceLock<AbortHandle>,
}

async fn stage() -> Stage {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let config = home.path().join("config");

  std::fs::create_dir_all(config.join("herdr")).unwrap();
  std::fs::create_dir_all(home.path().join("work")).unwrap();

  let herdr = HerdrModel::stand(config.join("herdr").join("herdr.sock"));
  let host = home.path().join("mcp-host.sock");

  // A program written into a place is handed its session token first.
  issuing_host(
    &host,
    axum::http::StatusCode::CREATED,
    json!({ "token": "token", "holderName": AGENT, "namespaces": [], "capabilities": [], "grants": [], "shown": [],
            "variables": {}, "variablesFile": null, "labels": {}, "expiresAt": null, "createdAt": 1 }),
  );
  let at = |path: &Path| path.to_string_lossy().into_owned();
  let machine = Machine::with_env(
    [
      ("HOME".to_owned(), at(home.path())),
      ("PATH".to_owned(), "/usr/bin:/bin".to_owned()),
      ("XDG_CONFIG_HOME".to_owned(), at(&config)),
      ("BMO_MCP_HOST_SOCKET".to_owned(), at(&host)),
      ("BMO_MCP_HOST_ISSUER_TOKEN".to_owned(), "issuer".to_owned()),
      ("BMO_DEPLOY_DIR".to_owned(), env!("CARGO_MANIFEST_DIR").to_owned()),
    ],
    home.path().join("data"),
  );
  let service = common::service(&scratch, &[("AGENCY_SOURCE_DIR", at(&home.path().join("source")))]);
  let ground = Ground::new(&service, &machine, Some(herdr::Herdr::there(herdr.socket.clone())));

  Stage {
    _scratch: scratch,
    home,
    ground,
    herdr,
    heard: Heard::default(),
    player: OnceLock::new(),
  }
}

fn append(path: &Path, lines: &[Value]) {
  std::fs::create_dir_all(path.parent().unwrap()).unwrap();

  let mut file = std::fs::OpenOptions::new().create(true).append(true).open(path).unwrap();

  for line in lines {
    writeln!(file, "{line}").unwrap();
  }
}

// One record of the program's status line on its session, which the door reads it is drawn and done by.
fn draw(place: &Place, session: &str) {
  let record = json!({ "at": agency_server::now_ms(), "payload": { "session_id": session } });

  append(&place.0.join("status.jsonl"), &[record]);
}

impl Stage {
  fn config(&self) -> PathBuf {
    self.home.path().join("road-home")
  }

  // The agent's program as its pane's loop and the CLI in it would play it: each program written into the
  // place is started, and every words put into it are written into its session's record with `answer`.
  fn played(&self, answer: Value) -> tokio::task::JoinHandle<()> {
    self.playing(answer, None)
  }

  // The same, where `compacts` has the program answer the first words with a compaction of its session and one
  // call made again and again, and write its answer on the next words put in.
  fn playing(&self, answer: Value, compacts: Option<Arc<Notify>>) -> tokio::task::JoinHandle<()> {
    let (herdr, config, cwd) = (self.herdr.clone(), self.config(), self.home.path().join("work"));
    let place = Place::named(&self.ground.roots.data, AGENT);

    let playing = tokio::spawn(async move {
      let mut programs: Vec<Program> = Vec::new();
      let mut stood = None;
      let mut session = String::new();
      let mut taken = 0;

      loop {
        programs.iter_mut().for_each(Program::reap);

        if let Some(program) = place.program()
          && stood.as_ref() != Some(&program.identity)
          && let Some(pane) = head_pane(&herdr)
        {
          session = session_named(&program.command.args).unwrap().to_owned();

          let child =
            Program::spawn_args(&["bash", "-c", "while :; do sleep 0.05; done", "--session-id", &session]);
          let identity = ProcessIdentity::of(child.pid).unwrap();

          std::fs::write(
            place.0.join("running.json"),
            json!({ "identity": program.identity, "pid": identity.pid, "birth": identity.birth, "loop": identity,
                    "starts": 1, "startedAt": 1, "paneId": pane, "recent": [] })
            .to_string(),
          )
          .unwrap();
          herdr.agent_status(&pane, "idle");
          programs.push(child);
          stood = Some(program.identity);
        }

        let prompts = herdr.prompts();

        if let Some((pane, words)) = prompts.get(taken) {
          let record = ClaudeCode::records_under(&config, &cwd, &session).swap_remove(0);
          let typed = herdr.typed().get(taken).map(|(_, lead)| lead.clone()).unwrap_or_default();
          let said =
            json!({ "type": "user", "message": { "role": "user", "content": format!("{typed}{words}") } });

          herdr.agent_status(pane, "working");

          if let Some(open) = answer.get("open") {
            // Answered and at rest, with no line that closes the send.
            append(&record, &[said, open.clone()]);
            herdr.agent_status(pane, "idle");
          } else if let Some(unrested) = answer.get("unrested") {
            // Answered with no closing line, the pane still read as at work.
            append(&record, &[said, unrested.clone()]);
          } else if answer.is_null() {
            // The words are taken and nothing is ever written after them.
            append(&record, &[said]);
          } else if let Some(noted) = compacts.as_ref().filter(|_| taken == 0) {
            append(&record, &[said, json!({ "type": "system", "subtype": "compact_boundary" })]);
            // The call clock's first read only learns the calls it finds, so these come once the door has read.
            tokio::time::timeout(Duration::from_secs(60), noted.notified())
              .await
              .expect("the boundary is noted");
            append(&record, &alike_calls(TOOL_CLOCK.stall.repeat_say));
          } else {
            append(
              &record,
              &[said, answer.clone(), json!({ "type": "system", "subtype": "turn_duration" })],
            );
            herdr.agent_status(pane, "idle");
          }
          taken += 1;
        }

        // A program up runs its status line over and over, so one comes after each send however late its end is read.
        if stood.is_some() {
          draw(&place, &session);
        }

        tokio::time::sleep(Duration::from_millis(50)).await;
      }
    });

    self.player.set(playing.abort_handle()).expect("one program is played on a stage");
    playing
  }

  // What `sending` comes to. Past its bound the test fails on where the send stands, read while it still does.
  async fn bounded<T>(&self, sending: impl Future<Output = T>) -> T {
    let mut sending = Box::pin(sending);

    match tokio::time::timeout(Duration::from_secs(120), &mut sending).await {
      Ok(ended) => ended,
      Err(_) => panic!("the send did not end within its bound\n{}", self.standing().await),
    }
  }

  async fn standing(&self) -> String {
    let left = left_open(&self.ground.db)
      .await
      .map(|rows| rows.iter().map(found_of).collect::<Vec<_>>());
    let place = place_found(&LinePlace::of(&self.ground.roots.data, AGENT));

    format!(
      "notes: {:#?}\nsends left open: {left:#?}\nplace: {place}\npanes: {:#?}\nwords put in: {:?}\n\
       keys pressed: {:?}\nfake program over: {:?}",
      self.heard.lock().unwrap(),
      self.herdr.panes(),
      self.herdr.prompts(),
      self.herdr.keys(),
      self.player.get().map(AbortHandle::is_finished),
    )
  }

  // A job's send into the agent's standing program, on a new session.
  fn resident(&self, session: &str) -> ResidentRun {
    ResidentRun {
      name: "bmo-job-1".into(),
      title: "a job".into(),
      seat: Seat::Standing(self.ground.home_of(AGENT, AGENT).unwrap()),
      cwd: self.home.path().join("work").to_string_lossy().into_owned(),
      command: ["claude-program", "--session-id", session].map(str::to_owned).to_vec(),
      env: BTreeMap::from([
        ("CLAUDE_CONFIG_DIR".to_owned(), self.config().to_string_lossy().into_owned()),
        ("HOME".to_owned(), self.home.path().to_string_lossy().into_owned()),
      ]),
      prompt: "the work".into(),
      session: session.to_owned(),
      identity: Identity {
        agent: None,
        root: None,
        parent: None,
        role: None,
        model: None,
        effort: None,
      },
      line: "worker".into(),
      provider: "claude-code".into(),
      lead: RESIDENT_RUN.pasted_lead.clone(),
      trusts_folder: true,
      ends_what_it_starts: false,
      clock: None,
      interrupt: Interrupt::Keys(vec!["escape".into()]),
      timings: Timings {
        settle: Duration::ZERO,
        poll: Duration::from_millis(30),
        ..Timings::default()
      },
    }
  }

  // One send through the gateway's surface, on a command opening or resuming the session named.
  async fn send(&self, name: &str, flag: &str, session: &str) -> SurfaceEnding {
    self.watched(name, flag, session, &mut Quiet(self.heard.clone())).await
  }

  async fn watched<W: Watch>(&self, name: &str, flag: &str, session: &str, watch: &mut W) -> SurfaceEnding {
    let cwd = self.home.path().join("work").to_string_lossy().into_owned();
    let env = BTreeMap::from([
      ("CLAUDE_CONFIG_DIR".to_owned(), self.config().to_string_lossy().into_owned()),
      ("HOME".to_owned(), self.home.path().to_string_lossy().into_owned()),
    ]);
    let asked = SurfaceSend {
      run: Run {
        line: "worker".into(),
        model: "qwen-test".into(),
        effort: "high".into(),
        tier: None,
        prompt: format!("the work of {name}"),
        cwd: cwd.clone(),
        env: env.clone(),
        resume_session_id: (flag == "--resume").then(|| session.to_owned()),
      },
      given: json!({}),
      home: self.ground.home_of(AGENT, AGENT).unwrap(),
      name: name.into(),
      title: "a talk".into(),
      root: None,
      parent: None,
      command: ResidentCommand {
        args: ["claude-program", flag, session].map(str::to_owned).to_vec(),
        cwd: cwd.into(),
        env,
        login_file: None,
      },
      clocks: Clocks {
        poll: Some(Duration::from_millis(30)),
      },
    };

    self
      .bounded(send(&self.ground, "registered", &asked, watch))
      .await
      .expect("the send is put in and ended")
  }
}

// The lines of one call made `times` over, each answered the same.
fn alike_calls(times: usize) -> Vec<Value> {
  (0..times)
    .flat_map(|at| {
      let id = format!("call-{at}");

      [
        json!({ "type": "assistant", "message": { "id": id, "model": "qwen-test", "role": "assistant",
          "content": [{ "type": "tool_use", "id": id, "name": "Read", "input": { "file_path": "/nowhere" } }] } }),
        json!({ "type": "user", "message": { "role": "user",
          "content": [{ "type": "tool_result", "tool_use_id": id, "content": "nothing" }] } }),
      ]
    })
    .collect()
}

fn answered(words: &str) -> Value {
  json!({ "type": "assistant", "message": {
    "id": "m-1", "model": "qwen-test", "role": "assistant",
    "content": [{ "type": "text", "text": words }],
    "usage": { "input_tokens": 5, "output_tokens": 2 },
    "stop_reason": "end_turn",
  }})
}

#[tokio::test(flavor = "multi_thread")]
async fn a_send_on_the_gateway_opens_a_session_of_its_own_and_a_later_one_goes_on_in_the_session_named() {
  let stage = stage().await;
  let playing = stage.played(answered("done"));

  for (name, flag, session) in [
    ("worker-word:1", "--session-id", "road-new"),
    ("worker-word:2", "--resume", "road-kept"),
  ] {
    let session = format!("{session}-{}", std::process::id());
    let ended = stage.send(name, flag, &session).await;
    let SurfaceEnding::Reply(reply) = ended else {
      panic!("{name} is answered: {ended:?}\n{}", stage.standing().await);
    };

    assert_eq!((reply.mode.as_str(), reply.text.as_str()), ("registered", "done"));
    assert_eq!(reply.session_id.as_deref(), Some(session.as_str()));
  }

  playing.abort();
  let _ = playing.await;
}

// A login the run names no directory for is the home's own, and its program would stop on its first-run screens.
#[tokio::test(flavor = "multi_thread")]
async fn the_home_s_login_has_its_first_run_screens_marked_before_the_program_comes_up() {
  let stage = stage().await;
  let file = stage.home.path().join(".claude.json");

  std::fs::write(&file, r#"{"theme":"light"}"#).unwrap();

  let mut send = stage.resident("first-run");

  send.env.remove("CLAUDE_CONFIG_DIR");
  send.trusts_folder = false;

  let place = Place::named(&stage.ground.roots.data, AGENT);
  let mut watch = Quiet(stage.heard.clone());
  let up = async {
    while place.program().is_none() {
      tokio::time::sleep(Duration::from_millis(10)).await;
    }
  };

  stage
    .bounded(async {
      tokio::select! {
        ending = put(&stage.ground, &send, &mut watch) => panic!("no program answers: {ending:?}"),
        () = up => {}
      }
    })
    .await;

  let config: Value = serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();

  assert_eq!((&config["hasCompletedOnboarding"], &config["theme"]), (&json!(true), &json!("light")));
}

// A send that runs the call clock, as a job's does, on a place whose start hook hands a compaction's words to
// the program: the door types none, and what it does type, the alike-call telling, goes in as a notice.
#[tokio::test(flavor = "multi_thread")]
async fn a_compaction_types_nothing_where_a_hook_hands_its_words_and_a_notice_goes_in_as_one() {
  let noted = Arc::new(Notify::new());
  let stage = stage().await;
  let playing = stage.playing(answered("done"), Some(noted.clone()));
  let session = format!("road-compacted-{}", std::process::id());
  let send = stage.resident(&session);

  let mut watch = Clocked(noted.clone(), stage.heard.clone());
  let ending = stage
    .bounded(put(&stage.ground, &send, &mut watch))
    .await
    .expect("the send is put in and ended");
  let Ending::Answered { reply, .. } = ending else {
    panic!("the send is answered: {ending:?}\n{}", stage.standing().await)
  };

  assert_eq!(reply.text, "done");
  let told = TOOL_CLOCK
    .stall
    .repeat_words
    .replace("{count}", &TOOL_CLOCK.stall.repeat_say.to_string());
  let put: Vec<String> = stage.herdr.prompts().into_iter().skip(1).map(|(_, words)| words).collect();

  assert_eq!(put, [told], "no words go in beside the boundary");
  assert_eq!(stage.herdr.typed()[1].1, format!("{} ", RESIDENT_RUN.notice_lead));
  playing.abort();
  let _ = playing.await;
}

#[tokio::test(flavor = "multi_thread")]
async fn the_error_the_program_wrote_is_the_send_s_error() {
  let stage = stage().await;
  let playing = stage.played(json!({ "type": "assistant", "isApiErrorMessage": true, "message": {
    "id": "e", "model": "<synthetic>", "content": [{ "type": "text", "text": "API Error: 529 Overloaded" }] } }));
  let session = format!("road-errored-{}", std::process::id());

  let ended = stage.send("worker-word:3", "--session-id", &session).await;

  playing.abort();
  let _ = playing.await;

  assert!(
    matches!(&ended, SurfaceEnding::Errored { error, .. } if error == "API Error: 529 Overloaded"),
    "{ended:?}\n{}",
    stage.standing().await
  );
}

#[test]
fn the_session_is_the_one_the_command_opens_or_resumes() {
  let words = |args: &[&str]| args.iter().map(|one| (*one).to_owned()).collect::<Vec<_>>();

  assert_eq!(session_named(&words(&["claude", "--session-id", "s1"])), Some("s1"));
  assert_eq!(session_named(&words(&["claude", "--resume", "s2", "--model", "m"])), Some("s2"));
  assert_eq!(session_named(&words(&["claude", "--model", "m"])), None);
}

#[test]
fn a_road_reply_is_the_roads_with_no_money_and_no_login() {
  let reply = Reply {
    mode: "claude-code".into(),
    model: Some("m".into()),
    effort: None,
    text: "done".into(),
    session_id: None,
    context_ratio: None,
    context_tokens: None,
    session_usage: None,
    windows: vec![],
    spend: vec![agency_server::door::record::ModelSpend {
      mode: "claude-code".into(),
      model: "m".into(),
      tokens: 3,
      input_tokens: Some(2),
      output_tokens: Some(1),
      cache_read_tokens: Some(0),
      cache_write_tokens: Some(0),
      cost: 0.5,
    }],
    live_tasks: vec![],
    workflows: vec![],
    account: Some("first".into()),
    last_request_usage: None,
    request_usages: None,
    answers: Vec::new(),
    compacted: false,
  };
  let road = road_reply("registered", reply);

  assert_eq!((road.mode.as_str(), road.account), ("registered", None));
  assert_eq!(
    road.spend.iter().map(|one| (one.mode.as_str(), one.cost)).collect::<Vec<_>>(),
    vec![("registered", 0.0)]
  );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_role_s_send_that_stands_still_ends_stalled_and_a_job_s_is_only_told() {
  let stage = stage().await;
  let playing = stage.played(Value::Null);
  let session = format!("road-still-{}", std::process::id());
  let mut role = Still {
    ends: true,
    told: Arc::default(),
    heard: stage.heard.clone(),
  };

  let (ended, kept) = keeping_endings(async {
    let ended = stage.watched("worker-word:still", "--session-id", &session, &mut role).await;

    (ended, door_ending())
  })
  .await;

  assert!(matches!(ended, SurfaceEnding::Stalled(_)), "{ended:?}\n{}", stage.standing().await);
  assert_eq!(kept, Some("stalled"));
  assert!(stage.herdr.keys().iter().any(|(_, keys)| keys.iter().any(|key| key == "escape")));

  let told = Arc::new(Notify::new());
  let mut job = Still {
    ends: false,
    told: told.clone(),
    heard: stage.heard.clone(),
  };
  let job_session = format!("road-held-{}", std::process::id());
  let going = stage.watched("worker-word:held", "--resume", &job_session, &mut job);
  let mut going = std::pin::pin!(going);

  tokio::select! {
    ended = &mut going => panic!("the job's send goes on: {ended:?}\n{}", stage.standing().await),
    () = told.notified() => {}
  }

  // Twice the span a role's send is ended at, and it still goes.
  let early = tokio::time::timeout(Duration::from_secs(2), &mut going).await;
  assert!(early.is_err(), "the job's send goes on: {early:?}\n{}", stage.standing().await);

  playing.abort();
  let _ = playing.await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_role_s_send_answered_with_no_closing_line_keeps_its_answer() {
  let stage = stage().await;
  let playing = stage.played(json!({ "open": answered("found it") }));
  let session = format!("road-open-{}", std::process::id());
  let mut role = Still {
    ends: true,
    told: Arc::default(),
    heard: stage.heard.clone(),
  };

  let ended = stage.watched("worker-word:open", "--session-id", &session, &mut role).await;
  let SurfaceEnding::Reply(reply) = ended else {
    panic!("the answer is handed back: {ended:?}\n{}", stage.standing().await);
  };

  assert_eq!(reply.text, "found it");

  playing.abort();
  let _ = playing.await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_role_s_send_whose_pane_reads_working_past_its_answer_keeps_the_answer() {
  let stage = stage().await;
  let playing = stage.played(json!({ "unrested": answered("found it") }));
  let session = format!("road-unrested-{}", std::process::id());
  let mut role = Still {
    ends: true,
    told: Arc::default(),
    heard: stage.heard.clone(),
  };

  let ended = stage.watched("worker-word:unrested", "--session-id", &session, &mut role).await;
  let SurfaceEnding::Reply(reply) = ended else {
    panic!("the answer is handed back: {ended:?}\n{}", stage.standing().await);
  };

  assert_eq!(reply.text, "found it");

  playing.abort();
  let _ = playing.await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_role_s_send_whose_pane_reads_working_past_words_of_an_open_turn_ends_stalled() {
  let stage = stage().await;
  let mut said = answered("let me look");
  said["message"]["stop_reason"] = json!("tool_use");
  let playing = stage.played(json!({ "unrested": said }));
  let session = format!("road-midturn-{}", std::process::id());
  let mut role = Still {
    ends: true,
    told: Arc::default(),
    heard: stage.heard.clone(),
  };

  let ended = stage.watched("worker-word:midturn", "--session-id", &session, &mut role).await;

  assert!(matches!(ended, SurfaceEnding::Stalled(_)), "{ended:?}\n{}", stage.standing().await);
  assert!(stage.herdr.keys().iter().any(|(_, keys)| keys.iter().any(|key| key == "escape")));

  playing.abort();
  let _ = playing.await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_pane_gone_while_the_program_is_stood_again_ends_the_send_vanished() {
  let stage = stage().await;
  let playing = stage.played(answered("done"));
  let send = stage.resident(&format!("road-gone-{}", std::process::id()));
  let mut watch = Restanding {
    noted: Arc::default(),
    closes: Some(stage.herdr.clone()),
    bound: None,
    heard: stage.heard.clone(),
  };

  stage.herdr.refuses_prompts();

  let ending = stage
    .bounded(put(&stage.ground, &send, &mut watch))
    .await
    .expect("the send is put in and ended");

  assert!(
    matches!(ending, Ending::Vanished { unready: true, .. }),
    "{ending:?}\n{}",
    stage.standing().await
  );
  playing.abort();
  let _ = playing.await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_program_that_does_not_stand_again_ends_the_send_unsubmitted_on_its_bound() {
  let stage = stage().await;
  let playing = stage.played(answered("done"));
  let session = format!("road-unstood-{}", std::process::id());
  let send = stage.resident(&session);
  let noted = Arc::new(Notify::new());
  let mut watch = Restanding {
    noted: noted.clone(),
    closes: None,
    bound: Some(Duration::from_secs(3)),
    heard: stage.heard.clone(),
  };
  let cwd = stage.home.path().join("work");
  let record = ClaudeCode::records_under(&stage.config(), &cwd, &session).swap_remove(0);

  stage.herdr.refuses_prompts();

  // The record gains lines until the program is stood again, so the bound cannot pass before that wait.
  let writing = async {
    loop {
      append(&record, &[json!({ "type": "system", "subtype": "informational" })]);

      tokio::select! {
        () = noted.notified() => break,
        () = tokio::time::sleep(Duration::from_millis(100)) => {}
      }
    }

    std::future::pending().await
  };
  let sending = async {
    tokio::select! {
      ending = put(&stage.ground, &send, &mut watch) => ending,
      never = writing => never,
    }
  };
  let ending = stage.bounded(sending).await.expect("the send is put in and ended");
  let Ending::Unsubmitted { why, .. } = ending else {
    panic!("the send is unsubmitted: {ending:?}\n{}", stage.standing().await)
  };
  let (before, after) = RESIDENT_RUN.local_take_cut.split_once("{seconds}").unwrap();

  assert!(why.starts_with(before) && why.ends_with(after), "{why}\n{}", stage.standing().await);
  playing.abort();
  let _ = playing.await;
}
