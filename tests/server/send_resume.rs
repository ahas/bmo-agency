//! Where a role session's send goes on its own word about its session (docs/sessions.md, 「A role's
//! session」): the send's `resume` word stands over the start's `continues` and the agent's `sessions`
//! setting. A send asked `fresh` takes no kept session and leaves no session a later run of that key
//! resumes; a send naming a session goes on that one alone; `auto`, or none, follows the start and the
//! agent as before, so a job's first send still opens anew and its later sends still continue what it
//! opened. Checked on both roads that choose the session: the door of a pane of one's own on Claude
//! Code's own road, and the run in a place of its own on a gateway road.

use std::collections::BTreeMap;
use std::path::Path;

use crate::support::grounds::deployment;
use agency_server::Service;
use agency_server::apart_sessions;
use agency_server::apart_sessions::{Answered, SessionKey};
use agency_server::config::Config;
use agency_server::door::apart;
use agency_server::herdr_backend::{apart_id, apart_opens};
use agency_server::lines::Trees;
use agency_server::lines::claude::Command;
use agency_server::now_ms;
use agency_server::places::Ground;
use agency_server::role_agents::composed_as;
use agent_session::{Apart, Mapping, Resume, WorkParts};
use harness_providers::Machine;
use serde_json::json;

use crate::support::scratch::Scratch;

const RUN_ROLE: &str = "worker";
const RUN_SEAT: &str = "worker-01";

fn machine(home: &std::path::Path) -> Machine {
  let at = |path: std::path::PathBuf| path.to_string_lossy().into_owned();

  Machine::with_env(
    [
      ("HOME".to_owned(), at(home.to_path_buf())),
      ("PATH".to_owned(), "/usr/bin:/bin".to_owned()),
    ],
    home.join("data"),
  )
}

fn ground(scratch: &Scratch, machine: &Machine) -> Ground {
  let variables: std::collections::HashMap<String, String> = Default::default();
  let service =
    Service::new(scratch.db().clone(), Config::read(|name| variables.get(name).cloned()).unwrap());

  Ground::new(&service, machine, None)
}

// The send's work parts naming only the session the send goes on; the rest stand as its route lays them.
fn work(resume: Resume) -> WorkParts {
  WorkParts {
    accounts: Default::default(),
    provider: "claude-code".into(),
    model: "claude-sonnet-5".into(),
    mapping: Mapping {
      model: "claude-sonnet-5".into(),
      effort: Some("high".into()),
      tier: None,
      answer_tokens: None,
      thinking: None,
      thinking_budget: None,
      subagent_model: None,
    },
    resume,
    cwd: String::new(),
    name: "send-resume-run".into(),
    title: "a run under test".into(),
    chat: 0,
    unit: None,
    user: None,
    work_key: RUN_ROLE.into(),
    hears_words: true,
    variables: Default::default(),
  }
}

fn answered() -> Answered {
  let now = now_ms();

  Answered {
    at: now,
    opened_at: now,
    ..Answered::default()
  }
}

// The command a role's run on Claude Code's own road goes out with, opening `session` and keeping its
// records under the test home alone.
fn claude_command(home: &Path, cwd: &str, session: &str) -> Command {
  let mut env = BTreeMap::new();

  env.insert("CLAUDE_CONFIG_DIR".to_owned(), Some(home.join("claude").to_string_lossy().into_owned()));
  env.insert("HOME".to_owned(), Some(home.to_string_lossy().into_owned()));

  Command {
    args: ["claude", "-p", "--session-id", session]
      .iter()
      .map(|word| (*word).to_owned())
      .collect(),
    cwd: cwd.to_owned(),
    env,
  }
}

// The key a run under test keeps its session by on Claude Code's own road.
async fn claude_key(ground: &Ground, command: &Command) -> SessionKey {
  SessionKey {
    agent: Some(RUN_SEAT.into()),
    role: RUN_ROLE.into(),
    path: command.cwd.clone(),
    provider: "claude-code".into(),
    model: "claude-sonnet-5".into(),
    effort: "high".into(),
    account: None,
    command: apart::session_key(ground, "worker", RUN_ROLE, command).await.unwrap(),
  }
}

// One run apart on Claude Code's own road, naming its start's choices and the word its send asked.
fn door_run(
  command: Command,
  session: &str,
  resume: Option<&str>,
  resume_else: Option<&str>,
  opened_fresh: bool,
  asked: Resume,
) -> apart::Apart<'static> {
  apart::Apart {
    agent: "send-resume-1",
    role: RUN_ROLE,
    line: "worker",
    provider: "claude-code",
    title: "a run under test".into(),
    command,
    session: session.to_owned(),
    prompt: "Spell this line.".into(),
    model: "claude-sonnet-5".into(),
    effort: "high".into(),
    account: None,
    parent: None,
    root: None,
    run: None,
    resume: resume.map(str::to_owned),
    resume_else: resume_else.map(str::to_owned),
    passed_over: None,
    fresh: opened_fresh,
    asked,
  }
}

// Where the program's record of `session` stands, for a session whose record opens.
fn stand_record(ground: &Ground, command: &Command, session: &str) {
  let record = apart::record_of(ground, command, session);

  std::fs::create_dir_all(record.parent().unwrap()).unwrap();
  std::fs::write(&record, "").unwrap();
}

fn args_resume(args: &[String], session: &str) -> bool {
  args.windows(2).any(|pair| pair[0] == "--resume" && pair[1] == session)
}

async fn unheld(db: &sea_orm::DatabaseConnection, session: &str) -> bool {
  !apart_sessions::kept(db, session).await.unwrap().unwrap().held
}

// A send asked `fresh` goes on no session its keeping agent left but on a session of its own, and keeps
// nothing of what it answers on: the next fresh send opens yet another session of its own, and the next
// send asking nothing still resumes the session the key held before them both.
#[tokio::test]
async fn two_sends_asked_fresh_go_on_sessions_of_their_own_and_leave_nothing_behind() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let machine = machine(home.path());

  store::seed::settle(scratch.db(), &deployment(&machine)).await.unwrap();

  let ground = ground(&scratch, &machine);
  let db = &ground.db;

  composed_as(RUN_SEAT.to_owned(), async {
    let held = claude_key(&ground, &claude_command(home.path(), "/work/one", "any")).await;

    apart_sessions::keep(db, &held, "session-one", answered()).await.unwrap();

    stand_record(&ground, &claude_command(home.path(), "/work/one", "run-one"), "session-one");

    let mut first = door_run(
      claude_command(home.path(), "/work/one", "run-one"),
      "run-one",
      None,
      None,
      false,
      Resume::Fresh,
    );
    assert!(
      apart::opens(&ground, &mut first).await.is_none(),
      "a fresh run is left no key to keep under"
    );
    assert_eq!(first.session, "run-one", "it goes on a session of its own");
    assert!(!first.command.args.iter().any(|word| word == "--resume"), "{:?}", first.command.args);

    let mut second = door_run(
      claude_command(home.path(), "/work/one", "run-two"),
      "run-two",
      None,
      None,
      false,
      Resume::Fresh,
    );
    assert!(apart::opens(&ground, &mut second).await.is_none());
    assert_eq!(second.session, "run-two", "the second fresh send opens yet another session of its own");
    assert!(!args_resume(&second.command.args, "run-one"));
    assert!(unheld(db, "session-one").await, "the kept session was never taken");

    let kept = apart_sessions::kept(db, "session-one").await.unwrap().unwrap();

    assert_eq!(kept.runs, 1, "and never written again");

    let mut asking = door_run(
      claude_command(home.path(), "/work/one", "run-three"),
      "run-three",
      None,
      None,
      false,
      Resume::Auto,
    );
    let key = apart::opens(&ground, &mut asking).await;

    assert_eq!(key, Some(held), "its role keeps sessions, so its answer will be kept");
    assert_eq!(
      asking.session, "session-one",
      "a send naming nothing resumes what the fresh sends left untouched"
    );
    assert!(args_resume(&asking.command.args, "session-one"));
  })
  .await;

  assert_eq!(
    scratch.count(r#"SELECT COUNT(*) FROM "role_sessions""#, vec![]).await,
    1,
    "the fresh runs left no session of their own behind"
  );
}

// A send naming a session goes on that one while its record stands; where the record is gone it opens a
// session of its own, and no session kept for the key stands in its place.
#[tokio::test]
async fn a_send_naming_its_session_goes_on_that_one_and_on_none_of_the_keeps() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let machine = machine(home.path());

  store::seed::settle(scratch.db(), &deployment(&machine)).await.unwrap();

  let ground = ground(&scratch, &machine);
  let db = &ground.db;

  composed_as(RUN_SEAT.to_owned(), async {
    let held = claude_key(&ground, &claude_command(home.path(), "/work/one", "any")).await;

    apart_sessions::keep(db, &held, "session-one", answered()).await.unwrap();

    let command = claude_command(home.path(), "/work/one", "run-one");

    stand_record(&ground, &command, "session-one");
    stand_record(&ground, &command, "s-named");

    let mut named = door_run(
      claude_command(home.path(), "/work/one", "run-one"),
      "run-one",
      None,
      None,
      false,
      Resume::Session {
        id: "s-named".into(),
      },
    );
    let key = apart::opens(&ground, &mut named).await;

    assert_eq!(named.session, "s-named");
    assert!(args_resume(&named.command.args, "s-named"));
    assert!(key.is_some(), "the send named the session, so its role's keeps still stand behind it");
    assert!(unheld(db, "session-one").await);

    let mut gone = door_run(
      claude_command(home.path(), "/work/one", "run-two"),
      "run-two",
      None,
      None,
      false,
      Resume::Session {
        id: "s-gone".into(),
      },
    );

    assert!(apart::opens(&ground, &mut gone).await.is_some());
    assert_eq!(
      gone.session, "run-two",
      "where the named record is gone the send opens a session of its own"
    );
    assert!(
      !args_resume(&gone.command.args, "session-one"),
      "the key's kept session never stands in for one the send named"
    );
    assert!(unheld(db, "session-one").await);
  })
  .await;
}

// A job's sends are unchanged: its first send, opened fresh by its start, opens a session of its own
// rather than resuming what its agent kept from another job, yet keeps what it answers on for its later
// sends, which go on the session its start names.
#[tokio::test]
async fn a_jobs_first_send_still_opens_anew_and_its_later_sends_continue_what_it_opened() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let machine = machine(home.path());

  store::seed::settle(scratch.db(), &deployment(&machine)).await.unwrap();

  let ground = ground(&scratch, &machine);
  let db = &ground.db;
  let carry = "What the job had read so far.";

  composed_as(RUN_SEAT.to_owned(), async {
    let held = claude_key(&ground, &claude_command(home.path(), "/checkouts/job", "any")).await;

    apart_sessions::keep(db, &held, "other-job", answered()).await.unwrap();

    stand_record(&ground, &claude_command(home.path(), "/checkouts/job", "job-first"), "other-job");
    stand_record(&ground, &claude_command(home.path(), "/checkouts/job", "job-later"), "s-job");

    let mut first = door_run(
      claude_command(home.path(), "/checkouts/job", "job-first"),
      "job-first",
      None,
      None,
      true,
      Resume::Auto,
    );
    let key = apart::opens(&ground, &mut first).await;

    assert_eq!(first.session, "job-first", "the job's first send opens a session of its own");
    assert!(!args_resume(&first.command.args, "other-job"));
    assert!(key.is_some(), "what it answers on is kept for the job's later sends");
    assert!(unheld(db, "other-job").await);

    let mut later = door_run(
      claude_command(home.path(), "/checkouts/job", "job-later"),
      "job-later",
      Some("s-job"),
      Some(carry),
      false,
      Resume::Auto,
    );

    assert!(apart::opens(&ground, &mut later).await.is_some());
    assert_eq!(later.session, "s-job", "the job's later send goes on the session its start names");
    assert!(args_resume(&later.command.args, "s-job"));
  })
  .await;
}

// The same judgement on the other road, where a role's run goes out in a place of its own on a gateway
// road: a send asked `fresh` takes no kept session and is given no key; a send naming a session goes on
// that one; a send naming none takes the kept session or follows the session its start named, as today.
#[tokio::test]
async fn the_place_road_judges_the_sends_word_about_its_session() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let machine = machine(home.path());

  store::seed::settle(scratch.db(), &deployment(&machine)).await.unwrap();

  let ground = ground(&scratch, &machine);
  let db = &ground.db;
  let folder = home.path().join("work");

  std::fs::create_dir_all(&folder).unwrap();

  let apart = Apart {
    provider: "deepseek".into(),
    model: "deepseek-flash".into(),
    cwd: folder.to_string_lossy().into_owned(),
    role: Some(RUN_ROLE.into()),
    ..Apart::default()
  };
  let trees = Trees {
    code: std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")),
    ..Trees::of(&ground)
  };
  let mapping = Mapping {
    model: apart.model.clone(),
    effort: Some("high".into()),
    tier: None,
    answer_tokens: None,
    thinking: None,
    thinking_budget: None,
    subagent_model: None,
  };
  let composed = agency_server::lines::role::compose(&ground, &trees, &apart, RUN_ROLE, &mapping)
    .await
    .unwrap();
  let session = apart_id("send-resume-1", 1);

  composed_as(RUN_SEAT.to_owned(), async {
    let held = SessionKey {
      agent: Some(RUN_SEAT.into()),
      role: RUN_ROLE.into(),
      path: composed.cwd.clone(),
      provider: apart.provider.clone(),
      model: apart.model.clone(),
      effort: composed.effort.clone(),
      account: None,
      command: apart_sessions::key_of(
        composed.line,
        &composed.cwd,
        &composed.system_path,
        &composed.mcp_config,
        &composed.tools_allowed,
      ),
    };

    apart_sessions::keep(db, &held, "kept-one", answered()).await.unwrap();

    let start_named = Apart {
      resume: Some("s-start".into()),
      resume_else: Some("what the named session held".into()),
      ..apart.clone()
    };

    let fresh =
      apart_opens(&ground, &session, RUN_ROLE, &start_named, &work(Resume::Fresh), &composed).await;

    assert_eq!(fresh.resume, None, "asked fresh, the send goes nowhere: not the start's session");
    assert_eq!(fresh.instead, None, "and no words stand in for a session it never goes on");
    assert!(fresh.key.is_none(), "nor is it given a key to keep under");
    assert!(unheld(db, "kept-one").await);

    let named = apart_opens(
      &ground,
      &session,
      RUN_ROLE,
      &apart,
      &work(Resume::Session {
        id: "s-send".into(),
      }),
      &composed,
    )
    .await;

    assert_eq!(named.resume.as_deref(), Some("s-send"), "the send's own naming goes on that one");
    assert!(unheld(db, "kept-one").await);

    let asking = apart_opens(&ground, &session, RUN_ROLE, &apart, &work(Resume::Auto), &composed).await;

    assert_eq!(asking.resume.as_deref(), Some("kept-one"), "a send naming none takes the kept session");
    assert_eq!(asking.key, Some(held));

    let continues =
      apart_opens(&ground, &session, RUN_ROLE, &start_named, &work(Resume::Auto), &composed).await;

    assert_eq!(continues.resume.as_deref(), Some("s-start"), "and follows the session its start named");
    assert_eq!(continues.instead.as_deref(), Some("what the named session held"));
  })
  .await;
}

// The judgement itself, shared by both roads: the send's word wins where it names something, `auto` is
// no word, and the start's naming, its fresh opening and its standing-in words hold only under `auto`.
#[test]
fn a_sends_word_judges_the_start_and_the_agent() {
  let goes = apart_sessions::goes(&Resume::Auto, None, None, false);

  assert!(
    goes.takes_kept && goes.keeps_after && goes.named.is_none(),
    "a send naming none follows the agent"
  );

  let goes = apart_sessions::goes(&Resume::Auto, Some("s-start".into()), Some("carry".into()), false);

  assert_eq!((goes.named.as_deref(), goes.instead.as_deref()), (Some("s-start"), Some("carry")));
  assert!(goes.keeps_after);

  let goes = apart_sessions::goes(&Resume::Auto, None, None, true);

  assert!(
    !goes.takes_kept && goes.keeps_after,
    "a start opened fresh opens anew yet keeps what it opened for its later sends"
  );

  let goes = apart_sessions::goes(&Resume::Fresh, Some("s-start".into()), Some("carry".into()), false);

  assert!(goes.named.is_none() && goes.instead.is_none() && !goes.takes_kept && !goes.keeps_after);

  let goes = apart_sessions::goes(
    &Resume::Session {
      id: "s-send".into(),
    },
    Some("s-start".into()),
    Some("carry".into()),
    false,
  );

  assert_eq!(goes.named.as_deref(), Some("s-send"), "the send's naming wins over the start's");
  assert!(
    goes.instead.is_none(),
    "the words standing in answer for the start's session, never the send's"
  );
  assert!(!goes.takes_kept && goes.keeps_after);
}

// The record of `session` holding a first answer and one given `ago_minutes` back whose request carried `grown`
// tokens more, then the line the program itself writes as it is taken up again.
fn answered_record(ground: &Ground, command: &Command, session: &str, ago_minutes: i64, grown: i64) {
  let stamp =
    |ago: i64| chrono::DateTime::from_timestamp_millis(now_ms() - ago * 60_000).unwrap().to_rfc3339();
  let line = |ago: i64, model: &str, tokens: i64| json!({ "type": "assistant", "requestId": "req", "timestamp": stamp(ago), "message": { "model": model, "usage": { "input_tokens": tokens } } });

  stand_record(ground, command, session);
  std::fs::write(
    apart::record_of(ground, command, session),
    format!(
      "{}\n{}\n{}\n",
      line(ago_minutes + 1, "claude-sonnet-5", 20_000),
      line(ago_minutes, "claude-sonnet-5", 20_000 + grown),
      line(0, "<synthetic>", 0)
    ),
  )
  .unwrap();
}

// The session a job's later send goes out on, and the words it goes out with.
async fn later_send(
  ground: &Ground,
  home: &Path,
  instead: Option<&str>,
  cache_lost: Option<&'static str>,
  asked: Resume,
) -> (String, String) {
  let command = claude_command(home, "/checkouts/job", "job-later");
  let mut later = door_run(command, "job-later", Some("s-job"), instead, false, asked);

  later.passed_over = cache_lost;
  apart::opens(ground, &mut later).await;

  (later.session, later.prompt)
}

// A job's session whose tools moved, or whose last answer is past the cache lifetime, however lately its program
// wrote into it, and that has grown long, gives way to the words standing in for it; a short one is resumed.
#[tokio::test]
async fn a_session_whose_cache_cannot_be_read_gives_way_to_the_words_standing_in_for_it() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let machine = machine(home.path());

  store::seed::settle(scratch.db(), &deployment(&machine)).await.unwrap();

  let ground = ground(&scratch, &machine);
  let command = claude_command(home.path(), "/checkouts/job", "job-later");
  let resumed = ("s-job".to_owned(), "Spell this line.".to_owned());
  let handed_on = ("job-later".to_owned(), "the handoff".to_owned());

  composed_as(RUN_SEAT.to_owned(), async {
    let carry = Some("the handoff");

    answered_record(&ground, &command, "s-job", 1, 100_000);
    assert_eq!(later_send(&ground, home.path(), carry, None, Resume::Auto).await, resumed);
    assert_eq!(later_send(&ground, home.path(), carry, Some("moved"), Resume::Auto).await, handed_on);
    assert_eq!(later_send(&ground, home.path(), None, Some("moved"), Resume::Auto).await, resumed);

    answered_record(&ground, &command, "s-job", 90, 1_000);
    assert_eq!(later_send(&ground, home.path(), carry, None, Resume::Auto).await, resumed);

    answered_record(&ground, &command, "s-job", 90, 100_000);
    assert_eq!(later_send(&ground, home.path(), carry, None, Resume::Auto).await, handed_on);
    assert_eq!(later_send(&ground, home.path(), None, None, Resume::Auto).await, resumed);

    let named = Resume::Session { id: "s-job".into() };

    assert_eq!(later_send(&ground, home.path(), carry, None, named).await, resumed);
  })
  .await;
}

// Which part of a session's key each change moves: what decides the listed tools moves the tools part alone.
#[test]
fn the_tools_part_of_a_key_moves_with_the_listed_tools_alone() {
  let home = tempfile::tempdir().unwrap();
  let prompt = home.path().join("prompt.md");
  let denied = ["--disallowedTools", "Workflow"];

  std::fs::write(&prompt, "one").unwrap();

  let key = |flags: &[&str], shown: &[&str], bundles: &[&str]| {
    let mut command = claude_command(home.path(), "/work", "any");

    command
      .args
      .extend(["--system-prompt-file".to_owned(), prompt.to_string_lossy().into_owned()]);
    command.args.extend(flags.iter().map(|word| (*word).to_owned()));

    let names = |list: &[&str]| list.iter().map(|name| (*name).to_owned()).collect::<Vec<_>>();

    apart_sessions::key("worker", &command, home.path(), &names(shown), &names(bundles))
  };
  let command_of = |key: &str| key.split_once('.').unwrap().0.to_owned();
  let base = key(&denied, &["bmo/job"], &["web"]);

  for moved in [
    key(&["--disallowedTools", "Workflow,Agent"], &["bmo/job"], &["web"]),
    key(&["--disallowedTools", "Workflow", "--advisor", "opus"], &["bmo/job"], &["web"]),
    key(&["--disallowedTools", "Workflow", "--tools", ""], &["bmo/job"], &["web"]),
    key(&denied, &[], &["web"]),
    key(&denied, &["bmo/job"], &["web", "gate"]),
  ] {
    assert_eq!(command_of(&moved), command_of(&base));
    assert!(apart_sessions::tools_moved(&base, &moved));
  }

  std::fs::write(&prompt, "two").unwrap();

  let reworded = key(&denied, &["bmo/job"], &["web"]);

  assert_ne!(command_of(&reworded), command_of(&base));
  assert!(!apart_sessions::tools_moved(&base, &reworded));
  assert!(apart_sessions::tools_moved("a-key-of-one-part", &reworded));
}
