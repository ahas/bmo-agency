//! The job guard as the shell hook asks it: what it refuses of a job's shell command and of a file tool's
//! write, read with a ground that stands in for the testbed, the store and the job service, and what it lets
//! through to the shell guard.

use std::sync::Mutex;

use agency_server::places::checkouts::git_at;
use agency_server::queue::job_browser::{BrowserMark, Counts, GivenBack};
use agency_server::verbs::agent_status::{CLOSED_INPUT, Refuses, shell_hook};
use agency_server::verbs::job_guard::{through_trees, with_main_copies};
use command_reading::browser::given_back;
use command_reading::job_guard::JobGround;
use command_reading::paid_keys::PaidKey;
use command_reading::reviewed::Review;
use command_reading::testbed::{Call, CallRun, CallRuns, CallState, Classified, every_call};
use command_reading::writes::{Checkouts, DeployTree, ForeignCheckout, SealedTree};
use policy::job_checks::JOB_CHECKS;
use serde_json::{Value, json};

use crate::support::git::{at, git};

const HOME: &str = "/home/tester";

// The testbed's answer, the accounts' directories, the job's opening and the other workers' checkouts, as a test
// sets them, and what the guard asked of the store and recorded.
#[derive(Default)]
struct Stand {
  heavy: Option<Classified>,
  dirs: Vec<String>,
  opening: Option<i64>,
  checkouts: Checkouts,
  trees: Vec<DeployTree>,
  asked_dirs: Mutex<usize>,
  keys: Vec<PaidKey>,
  asked_keys: Mutex<usize>,
  asked_checkouts: Mutex<usize>,
  recorded: Mutex<Vec<(i64, String)>>,
  mark: Mutex<Option<BrowserMark>>,
  call_runs: Mutex<CallRuns>,
  review: Option<Review>,
}

impl JobGround for Stand {
  async fn classify(&self, _line: &str) -> Option<Classified> {
    Some(self.heavy.clone().unwrap_or_default())
  }

  async fn config_dirs(&self) -> Vec<String> {
    *self.asked_dirs.lock().unwrap() += 1;

    self.dirs.clone()
  }

  async fn opening(&self) -> Option<i64> {
    self.opening
  }

  async fn record(&self, opening: i64, what: &str) {
    self.recorded.lock().unwrap().push((opening, what.to_owned()));
  }

  async fn checkouts(&self) -> Checkouts {
    *self.asked_checkouts.lock().unwrap() += 1;

    self.checkouts.clone()
  }

  async fn paid_keys(&self) -> Vec<PaidKey> {
    *self.asked_keys.lock().unwrap() += 1;

    self.keys.clone()
  }

  fn git(&self, folder: &str, args: &[&str]) -> Result<String, String> {
    git_at(folder, args)
  }

  async fn review(&self) -> Option<Review> {
    self.review.clone()
  }

  async fn browser_mark(&self) -> Option<BrowserMark> {
    self.mark.lock().unwrap().as_ref().map(|mark| mark.less(&self.back(mark)))
  }

  async fn take_browser(&self, call: Option<&str>, ran: &[String]) -> Option<String> {
    let mut held = self.mark.lock().unwrap();
    let mark = held.as_mut()?;
    let back = self.back(mark);

    mark.take(call, ran, &back, JOB_CHECKS.browser_runs)
  }

  async fn deploy_trees(&self) -> Vec<DeployTree> {
    self.trees.clone()
  }
}

impl Stand {
  fn back(&self, mark: &BrowserMark) -> GivenBack {
    given_back(mark, &self.call_runs.lock().unwrap(), HOME)
  }
}

fn web() -> Checkouts {
  Checkouts {
    own: vec!["/home/tester/repos/agency".into()],
    foreign: vec![ForeignCheckout {
      worker: "web-w2".into(),
      repository: "web".into(),
      cwd: "/home/tester/repos/web-w2".into(),
    }],
    sealed: vec![],
  }
}

fn file_call(tool: &str, path: &str) -> String {
  json!({ "tool_name": tool, "tool_input": { "file_path": path, "content": "x" } }).to_string()
}

// A file tool's call is refused with a reason, or let through with nothing said.
async fn file_answer(tool: &str, path: &str, stand: &Stand) -> Option<String> {
  let answer = shell_hook(&file_call(tool, path), JOB, HOME, stand).await?;
  let answer: Value = serde_json::from_str(&answer).unwrap();

  assert_eq!(answer["hookSpecificOutput"]["permissionDecision"], "deny");

  Some(answer["hookSpecificOutput"]["permissionDecisionReason"].as_str().unwrap().to_owned())
}

fn edit_call(tool: &str, path: &str, edits: Value) -> String {
  let mut input = json!({ "file_path": path });

  if let Some(edits) = edits.as_array() {
    input["edits"] = json!(edits);
  } else if let Some(edit) = edits.as_object() {
    for (key, value) in edit {
      input[key] = value.clone();
    }
  }

  json!({ "tool_name": tool, "tool_input": input }).to_string()
}

// The hook's answer to a file tool's call: the reason where it refused, nothing where it let it through.
async fn edit_answer(call: String, stand: &Stand) -> Option<String> {
  let answer = shell_hook(&call, JOB, HOME, stand).await?;
  let answer: Value = serde_json::from_str(&answer).unwrap();

  assert_eq!(answer["hookSpecificOutput"]["permissionDecision"], "deny");

  Some(answer["hookSpecificOutput"]["permissionDecisionReason"].as_str().unwrap().to_owned())
}

#[tokio::test]
async fn an_edit_is_prechecked_before_it_runs() {
  let folder = tempfile::tempdir().unwrap();
  let file = folder.path().join("screen.ts");

  std::fs::write(&file, "one\ntwo\n").unwrap();
  let path = file.to_string_lossy().to_string();
  let stand = Stand::default();

  // Arguments the call cannot work with are refused on the call alone.
  let reason = edit_answer(edit_call("Edit", &path, json!({})), &stand).await.unwrap();

  assert!(reason.contains("no passage to take"), "{reason}");

  let reason =
    edit_answer(edit_call("Edit", &path, json!({ "old_string": "", "new_string": "x" })), &stand)
      .await
      .unwrap();

  assert!(reason.contains("no passage to take"), "{reason}");

  let reason =
    edit_answer(edit_call("Edit", &path, json!({ "old_string": "one", "new_string": "one" })), &stand)
      .await
      .unwrap();

  assert!(reason.contains("would change nothing"), "{reason}");

  // The file as it stands says the rest.
  let reason =
    edit_answer(edit_call("Edit", &path, json!({ "old_string": "three", "new_string": "x" })), &stand)
      .await
      .unwrap();

  assert!(reason.contains("holds no"), "{reason}");

  let reason =
    edit_answer(edit_call("Edit", &path, json!({ "old_string": "\n", "new_string": "x" })), &stand)
      .await
      .unwrap();

  assert!(reason.contains("names no replace_all"), "{reason}");

  // The same call that sets replace_all goes on, as does one whose passage stands once.
  assert_eq!(
    edit_answer(
      edit_call("Edit", &path, json!({ "old_string": "\n", "new_string": "x", "replace_all": true })),
      &stand,
    )
    .await,
    None
  );
  assert_eq!(
    edit_answer(edit_call("Edit", &path, json!({ "old_string": "two", "new_string": "three" })), &stand)
      .await,
    None
  );

  // A MultiEdit is read edit by edit; a file that cannot be read is passed; a Write of a fresh file is
  // the tool's own business.
  let reason = edit_answer(
    edit_call(
      "MultiEdit",
      &path,
      json!([
        { "old_string": "one", "new_string": "first" },
        { "old_string": "gone" },
      ]),
    ),
    &stand,
  )
  .await
  .unwrap();

  assert!(reason.contains("no passage"), "{reason}");

  // A file whose text the precheck cannot read says nothing to it: none there, and none readable at
  // all, are left to the tool's own answer, and a fresh file is a Write's business anyway.
  let missing = folder.path().join("nothing.ts");

  assert_eq!(
    edit_answer(
      edit_call("Edit", &missing.to_string_lossy(), json!({ "old_string": "one", "new_string": "two" })),
      &stand,
    )
    .await,
    None
  );

  let directory = folder.path().to_string_lossy().to_string();

  assert_eq!(
    edit_answer(
      edit_call("Edit", &directory, json!({ "old_string": "one", "new_string": "two" })),
      &stand
    )
    .await,
    None
  );
  assert_eq!(file_answer("Write", &missing.to_string_lossy(), &stand).await, None);
}

const JOB: Refuses = Refuses {
  claude: false,
  job: true,
};

fn call(command: &str, timeout: Option<u64>) -> String {
  let mut input = json!({ "command": command });

  if let Some(timeout) = timeout {
    input["timeout"] = json!(timeout);
  }

  json!({ "tool_name": "Bash", "tool_input": input }).to_string()
}

// The hook's answer read: the reason where it refused, or the command it sends on.
enum Answered {
  Refused(String),
  Sent(String),
}

async fn answered(command: &str, refuses: Refuses, stand: &Stand) -> Answered {
  let answer: Value =
    serde_json::from_str(&shell_hook(&call(command, None), refuses, HOME, stand).await.unwrap()).unwrap();
  let out = &answer["hookSpecificOutput"];

  match out["permissionDecision"].as_str() {
    Some("deny") => Answered::Refused(out["permissionDecisionReason"].as_str().unwrap().to_owned()),
    _ => Answered::Sent(out["updatedInput"]["command"].as_str().unwrap().to_owned()),
  }
}

fn refused(answer: Answered) -> String {
  match answer {
    Answered::Refused(reason) => reason,
    Answered::Sent(command) => panic!("let through: {command}"),
  }
}

#[tokio::test]
async fn a_job_s_sleeping_wait_on_a_full_match_is_refused_and_another_line_s_is_only_closed() {
  let stand = Stand::default();
  let waits = "until ! pgrep -f 'cargo test' > /dev/null; do sleep 10; done";

  assert!(refused(answered(waits, JOB, &stand).await).contains("pgrep -f"));
  assert!(refused(answered("ls", JOB, &stand).await).contains("standard input"));

  match answered(waits, Refuses::default(), &stand).await {
    Answered::Sent(command) => assert_eq!(command, format!("{CLOSED_INPUT}\n{waits}")),
    Answered::Refused(reason) => panic!("a line with no job guard refused: {reason}"),
  }

  match answered("ls -la .", JOB, &stand).await {
    Answered::Sent(command) => assert_eq!(command, format!("{CLOSED_INPUT}\nls -la .")),
    Answered::Refused(reason) => panic!("refused: {reason}"),
  }
}

#[tokio::test]
async fn a_heavy_command_is_refused_with_the_testbed_s_line() {
  let stand = Stand {
    heavy: Some(Classified {
      heavy: true,
      language: Some("cargo".into()),
      command: Some(vec!["cargo".into(), "test".into()]),
      instead: Some("bmo-testbed run -- cargo test".into()),
      ..Classified::default()
    }),
    ..Stand::default()
  };
  let reason = refused(answered("cargo test", JOB, &stand).await);

  assert!(reason.contains("cargo test (cargo) is a heavy command"), "{reason}");
  assert!(reason.contains("bmo-testbed run -- cargo test"), "{reason}");
}

#[tokio::test]
async fn why_a_run_would_stay_here_is_told_beside_the_command_it_lets_through() {
  let command = "bmo-testbed cargo test --no-run 2>&1 | tail -5";
  let why = "stays on this machine";

  for stays in [Some(why), None] {
    let stand = Stand {
      heavy: Some(Classified {
        stays: stays.map(str::to_owned),
        ..Classified::default()
      }),
      ..Stand::default()
    };
    let answer = shell_hook(&call(command, None), JOB, HOME, &stand).await.unwrap();
    let answer: Value = serde_json::from_str(&answer).unwrap();
    let out = &answer["hookSpecificOutput"];

    assert_eq!(out["updatedInput"]["command"], format!("{CLOSED_INPUT}\n{command}"));
    assert_eq!(out.get("permissionDecision"), None);
    assert_eq!(out.get("additionalContext").and_then(Value::as_str), stays);
  }
}

#[tokio::test]
async fn a_live_claude_session_is_refused_until_the_job_opens_it_and_then_recorded() {
  let closed = Stand::default();
  let reason = refused(answered("claude --model x", JOB, &closed).await);

  assert!(reason.contains("bmo live-claude --purpose"), "{reason}");
  assert_eq!(*closed.asked_dirs.lock().unwrap(), 0, "a command naming no records asks no store");

  let opened = Stand {
    opening: Some(7),
    ..Stand::default()
  };

  assert!(matches!(answered("claude --model x", JOB, &opened).await, Answered::Sent(_)));
  assert_eq!(*opened.recorded.lock().unwrap(), vec![(7, "shell: claude --model x".to_owned())]);
  assert!(
    refused(answered("claude -p hi", JOB, &opened).await).contains("print mode"),
    "print mode stays refused whatever the job opened"
  );
}

#[tokio::test]
async fn a_write_into_an_account_s_records_is_read_against_the_store_s_directories() {
  let stand = Stand {
    dirs: vec!["/srv/accounts/second".into()],
    ..Stand::default()
  };
  let reason = refused(answered("cp a.jsonl /srv/accounts/second/projects/x/", JOB, &stand).await);

  assert!(reason.contains("refused before this job has said what for"), "{reason}");
  assert_eq!(*stand.asked_dirs.lock().unwrap(), 1);
}

#[tokio::test]
async fn a_paid_key_is_refused_with_no_opening_that_lets_it_through() {
  let stand = Stand {
    opening: Some(3),
    keys: vec![PaidKey {
      file: "maker-key".to_owned(),
      models: vec!["maker-fast".to_owned()],
    }],
    ..Stand::default()
  };

  answered("cargo --version", JOB, &stand).await;
  assert_eq!(*stand.asked_keys.lock().unwrap(), 0, "a run that could spend on nothing asks no store");

  let asked = "curl --variable k@$BMO_DATA_DIR/env/maker-key https://api.example.com";
  let reason = refused(answered(asked, JOB, &stand).await);

  assert!(reason.contains("bmo paid-calls --ask --model maker-fast"), "{reason}");
  assert!(stand.recorded.lock().unwrap().is_empty());
}

#[tokio::test]
async fn a_write_into_another_worker_s_checkout_is_refused_with_the_verb_that_borrows_one() {
  let stand = Stand {
    checkouts: web(),
    ..Stand::default()
  };
  let reason = refused(answered("echo x > /home/tester/repos/web-w2/a.md", JOB, &stand).await);

  assert!(reason.contains("web-w2's checkout"), "{reason}");
  assert!(reason.contains("bmo job borrow web"), "{reason}");

  let reason = file_answer("Edit", "/home/tester/repos/web-w2/src/a.ts", &stand).await.unwrap();

  assert!(reason.contains("it edits a file there"), "{reason}");
  assert_eq!(file_answer("Write", "/home/tester/repos/agency/src/a.rs", &stand).await, None);
  assert_eq!(file_answer("Read", "/home/tester/repos/web-w2/src/a.ts", &stand).await, None);
}

// A job's worktree in its job tree reaches the sibling repositories through the tree's links (docs/worker-slots.md,
// 「Names and places」): a write through a link is a write in the checkout it names, refused as one, while the job's
// own worktree, standing in the tree where its base's link would, stays its own.
#[tokio::test]
async fn a_write_through_a_job_tree_s_link_is_a_write_in_the_checkout_it_names() {
  let tree = "/home/tester/data/workbench/agency-w2/tree";
  let checkouts = Checkouts {
    own: vec![format!("{tree}/agency")],
    foreign: vec![
      ForeignCheckout {
        worker: "web".into(),
        repository: "web".into(),
        cwd: "/home/tester/repos/web".into(),
      },
      ForeignCheckout {
        worker: "agency".into(),
        repository: "agency".into(),
        cwd: "/home/tester/repos/agency".into(),
      },
    ],
    sealed: vec![],
  };
  let stand = Stand {
    checkouts: through_trees(checkouts, &[(tree.into(), "/home/tester/repos".into())]),
    ..Stand::default()
  };
  let reason = refused(answered(&format!("echo x > {tree}/web/a.md"), JOB, &stand).await);

  assert!(reason.contains("web's checkout"), "{reason}");

  let reason = file_answer("Edit", &format!("{tree}/web/src/a.ts"), &stand).await.unwrap();

  assert!(reason.contains("it edits a file there"), "{reason}");
  assert_eq!(file_answer("Write", &format!("{tree}/agency/src/a.rs"), &stand).await, None);
  assert!(
    refused(answered("echo x > /home/tester/repos/web/a.md", JOB, &stand).await).contains("web's checkout")
  );
}

// The main copies a job tree links its sibling repositories to are another worker's checkouts by their own spelling
// too (docs/worker-slots.md, 「The main copies」): a write there is refused, naming the repository to borrow, while the
// job's own worktree stays its own.
#[tokio::test]
async fn a_write_in_a_main_copy_is_a_write_in_another_worker_s_checkout() {
  let tree = "/home/tester/data/workbench/agency-w2/tree";
  let checkouts = Checkouts {
    own: vec![format!("{tree}/agency")],
    foreign: vec![],
    sealed: vec![],
  };
  let trees = [(tree.into(), "/home/tester/repos".into())];
  let bases = [
    ("web".to_owned(), "/home/tester/repos/web".to_owned()),
    ("agency".to_owned(), "/home/tester/repos/agency".to_owned()),
  ];
  let stand = Stand {
    checkouts: through_trees(with_main_copies(checkouts, &trees, &bases), &trees),
    ..Stand::default()
  };
  let reason = refused(answered("echo x > /home/tester/data/workbench/mains/web/a.md", JOB, &stand).await);

  assert!(reason.contains("web (main copy)'s checkout"), "{reason}");
  assert!(reason.contains("bmo job borrow web"), "{reason}");

  let reason = file_answer("Edit", "/home/tester/data/workbench/mains/web/src/a.ts", &stand)
    .await
    .unwrap();

  assert!(reason.contains("it edits a file there"), "{reason}");
  assert_eq!(file_answer("Write", &format!("{tree}/agency/src/a.rs"), &stand).await, None);
}

#[tokio::test]
async fn an_umbrella_job_s_relative_write_into_its_folder_is_read_from_where_the_hook_says_the_shell_stands()
 {
  let stand = Stand {
    checkouts: Checkouts {
      own: vec!["/home/tester/repos".into(), "/home/tester/repos/agency".into()],
      foreign: vec![],
      sealed: vec![SealedTree {
        repository: "tree".into(),
        cwd: "/home/tester/repos".into(),
        tracked: vec!["README.md".into()],
      }],
    },
    ..Stand::default()
  };
  let standing_in = |command: &str| {
    json!({ "tool_name": "Bash", "cwd": "/home/tester/repos", "tool_input": { "command": command } })
      .to_string()
  };
  let decision = |answer: Option<String>| {
    let answer: Value = serde_json::from_str(&answer.unwrap()).unwrap();

    (
      answer["hookSpecificOutput"]["permissionDecision"].as_str().map(str::to_owned),
      answer["hookSpecificOutput"]["permissionDecisionReason"]
        .as_str()
        .unwrap_or_default()
        .to_owned(),
    )
  };
  let (refused, reason) = decision(shell_hook(&standing_in("echo x > README.md"), JOB, HOME, &stand).await);

  assert_eq!(refused.as_deref(), Some("deny"), "{reason}");
  assert!(reason.contains("the umbrella tree's own folder"), "{reason}");

  let (sent, _) = decision(shell_hook(&standing_in("echo x > agency/README.md"), JOB, HOME, &stand).await);

  assert_ne!(sent.as_deref(), Some("deny"), "a write in the checkout lent to the job goes through");

  let reason = file_answer("Write", "/home/tester/repos/README.md", &stand).await.unwrap();

  assert!(reason.contains("umbrella tree"), "{reason}");
  assert_eq!(file_answer("Write", "/home/tester/repos/agency/README.md", &stand).await, None);
}

#[tokio::test]
async fn a_command_naming_no_path_asks_the_store_for_no_checkout() {
  let stand = Stand {
    checkouts: web(),
    ..Stand::default()
  };

  assert!(matches!(answered("git status", JOB, &stand).await, Answered::Sent(_)));
  assert_eq!(*stand.asked_checkouts.lock().unwrap(), 0);
}

/// any job may mend the statement document: the guard asks no owner's word for it
#[tokio::test]
async fn the_statement_document_is_any_job_s_to_mend() {
  let stand = Stand::default();

  assert!(matches!(answered("echo x >> STRUCTURE.md", JOB, &stand).await, Answered::Sent(_)));
  assert_eq!(file_answer("Edit", "/home/tester/repos/agency/STRUCTURE.md", &stand).await, None);
}

const SUPERVISOR: Refuses = Refuses {
  claude: true,
  job: false,
};

#[tokio::test]
async fn a_supervisor_writes_commits_and_pushes_in_a_code_checkout() {
  let stand = Stand {
    checkouts: web(),
    ..Stand::default()
  };

  for command in [
    "echo x > /home/tester/repos/web-w2/notes.md",
    "cd /home/tester/repos/web-w2 && git commit -am fix",
    "git -C /home/tester/repos/web-w2 push origin HEAD",
  ] {
    assert!(matches!(answered(command, SUPERVISOR, &stand).await, Answered::Sent(_)), "{command}");
  }

  assert_eq!(
    shell_hook(&file_call("Edit", "/home/tester/repos/web-w2/src/a.rs"), SUPERVISOR, HOME, &stand).await,
    None
  );
}

// A supervisor deploys only through the hosted tool: a shell command or a file tool's call that writes into a
// repository's deploy tree, by any spelling of its root, is refused; a read of the tree and a write into the data root beside it go through.
#[tokio::test]
async fn a_supervisor_writes_into_no_deploy_tree() {
  let stand = Stand {
    trees: vec![DeployTree {
      repository: "web".to_owned(),
      root: "/home/tester/.local/share/bmo-web".to_owned(),
    }],
    ..Stand::default()
  };

  for command in [
    "cp target/release/web /home/tester/.local/share/bmo-web/deploy/bin/web",
    "ln -sfn /home/tester/.local/share/bmo-web/deploy-releases/abc ~/.local/share/bmo-web/deploy",
    "cd $HOME/.local/share/bmo-web/deploy && git checkout main",
  ] {
    match answered(command, SUPERVISOR, &stand).await {
      Answered::Refused(why) => {
        assert!(why.contains("a supervisor never writes into a deploy tree"), "{why}")
      }
      Answered::Sent(sent) => panic!("{command} went through as {sent}"),
    }
  }

  for command in [
    "ls /home/tester/.local/share/bmo-web/deploy",
    "echo x > /home/tester/.local/share/bmo/data/notes.md",
  ] {
    assert!(matches!(answered(command, SUPERVISOR, &stand).await, Answered::Sent(_)), "{command}");
  }

  let refused = shell_hook(
    &file_call("Write", "/home/tester/.local/share/bmo-web/deploy/settings.toml"),
    SUPERVISOR,
    HOME,
    &stand,
  )
  .await
  .unwrap();

  assert!(
    refused.contains("web's deploy tree") || refused.contains("where web stands live"),
    "{refused}"
  );
}

// A supervisor's pane has nobody to press a confirmation either, so what would raise one is refused first.
#[tokio::test]
async fn a_supervisors_command_that_would_stop_on_a_confirmation_is_refused_with_the_rewrite() {
  let stand = Stand::default();

  for (command, rewrite) in
    [("rm -f $S/*", "${S:?}"), ("for f in ${(f)x}; do echo $f; done", "while IFS= read -r")]
  {
    let why = refused(answered(command, SUPERVISOR, &stand).await);

    assert!(why.contains(rewrite), "{why}");
  }

  for command in [r#"rm -f "${S:?}"/*.md"#, "cat notes.md | head -5"] {
    assert!(matches!(answered(command, SUPERVISOR, &stand).await, Answered::Sent(_)), "{command}");
  }
}

#[tokio::test]
async fn a_supervisors_kill_or_install_runs() {
  let stand = Stand::default();

  for command in [
    "pkill -x bmo-web",
    "systemctl --user stop x",
    "sudo apt-get install -y ffmpeg",
    "zsh -c 'kill 4242'",
  ] {
    assert!(matches!(answered(command, SUPERVISOR, &stand).await, Answered::Sent(_)), "{command}");
  }

  assert!(matches!(answered("claude -p hi", SUPERVISOR, &stand).await, Answered::Refused(_)));
}

#[tokio::test]
async fn a_command_that_would_print_a_saved_value_is_refused_without_asking_the_store() {
  let stand = Stand::default();
  let refused = refused(answered("cat $BMO_DATA_DIR/env/receiver.toml", JOB, &stand).await);

  assert!(refused.contains("saved secrets"), "{refused}");
  assert_eq!(*stand.asked_checkouts.lock().unwrap(), 0, "the rule is a reading of the command's text");
  assert_eq!(
    *stand.asked_dirs.lock().unwrap(),
    0,
    "and it is judged before the records are asked about"
  );
}

#[tokio::test]
async fn a_search_over_the_whole_machine_is_refused_to_a_job_and_a_supervisor() {
  for refuses in [JOB, SUPERVISOR] {
    let why = refused(answered("grep -rn x ~/", refuses, &Stand::default()).await);

    assert!(why.contains("rg --files"), "{why}");
  }
}

// A job working in one checkout of `web`, its send carrying out the given part.
fn looking(part: Option<(u32, u32)>) -> Stand {
  Stand {
    checkouts: Checkouts {
      own: vec!["/home/tester/repos/web".into()],
      ..Checkouts::default()
    },
    mark: Mutex::new(Some(BrowserMark {
      part,
      ..BrowserMark::default()
    })),
    ..Stand::default()
  }
}

// The guard's refusal of a shell command run from the client folder of that checkout, or nothing.
async fn look(command: &str, stand: &Stand) -> Option<String> {
  let call = json!({
    "tool_name": "Bash",
    "cwd": "/home/tester/repos/web/client",
    "tool_input": { "command": command },
  });
  let answer = shell_hook(&call.to_string(), JOB, HOME, stand).await?;
  let answer: Value = serde_json::from_str(&answer).unwrap();
  let out = &answer["hookSpecificOutput"];

  (out["permissionDecision"] == "deny")
    .then(|| out["permissionDecisionReason"].as_str().unwrap().to_owned())
}

#[tokio::test]
async fn the_runs_that_repeated_a_screen_are_refused() {
  let script = tempfile::NamedTempFile::new().unwrap();

  std::fs::write(
    script.path(),
    r#"set -u
repo=/home/tester/repos/web
cd "$repo" || exit 1
git checkout -q 6d9c5ec4c -- client/apps client/tests || exit 1
cd client
bun tests/support/browser-console.ts > console.log 2>&1 &
bmo-testbed run -- bun test tests/browser/organization-group.test.ts > baseline.log 2>&1
"#,
  )
  .unwrap();

  let baseline = format!("bash {}", script.path().display());

  for (command, said) in [
    (
      "BMO_CONSOLE_TEST_URL=http://127.0.0.1:1/console /home/tester/bin/bmo-testbed run -- bun test tests/browser/{own-roles,provider-usage}.test.ts > rerun.log 2>&1",
      "names no browser file",
    ),
    (
      "for f in own-agents app-catalogue; do bmo-testbed run -- bun test tests/browser/$f.test.ts; done",
      "names no browser file",
    ),
    ("bun test tests/browser", "names no browser file"),
    (
      "git checkout -q HEAD~1 -- client/apps/web/app client/apps/web/i18n && cd client && for f in settings; do bmo-testbed run -- bun test tests/browser/$f.test.ts; done",
      "old code",
    ),
    (baseline.as_str(), "old code"),
    ("git archive HEAD~1 client | tar -x -C /tmp/base", "old code"),
    ("git worktree add /tmp/base HEAD~1", "old code"),
    ("cd /tmp/base/client && bun tests/support/browser-console.ts", "old code"),
    (
      "cat > /tmp/absent/run.sh <<'END'\nbun test tests/browser/\nEND\nbash /tmp/absent/run.sh",
      "names no browser file",
    ),
  ] {
    let reason = look(command, &looking(None)).await.expect(command);

    assert!(reason.contains(said), "{command}: {reason}");
  }
}

#[tokio::test]
async fn a_send_looks_once_and_once_more_after_a_mend() {
  let stand = looking(Some((3, 3)));

  for command in [
    "bun tests/support/browser-console.ts > console.log 2>&1",
    "bmo-testbed run -- bun test tests/browser/sign-in.test.ts",
    "timeout -k 10 100 bun tests/browser/sign-in.test.ts",
    "playwright-cli open http://127.0.0.1:1/console",
    "playwright-cli click e3",
    "playwright-cli click e4",
    "playwright-cli screenshot",
    "bun tests/support/browser-console.ts",
    "git checkout -q HEAD -- tests/support/browser-console.ts",
    "bmo check --checkout /home/tester/repos/web",
  ] {
    assert_eq!(look(command, &stand).await, None, "{command}");
  }

  for command in [
    "bun test ./tests/browser/sign-in.test.ts",
    "cd .. && bun test client/tests/browser/sign-in.test.ts",
    "bash -c 'bun tests/support/browser-console.ts'",
  ] {
    let reason = look(command, &stand).await.expect(command);

    assert!(reason.contains("already run 2 times"), "{command}: {reason}");
  }

  // A command refused for something else is no run of its file.
  let heavy = Stand {
    heavy: Some(Classified {
      heavy: true,
      ..Classified::default()
    }),
    ..looking(None)
  };

  assert!(look("bun test tests/browser/sign-in.test.ts", &heavy).await.is_some());
  assert!(heavy.mark.lock().unwrap().as_ref().unwrap().runs.is_empty());
}

#[tokio::test]
async fn a_middle_part_takes_no_look_and_a_job_with_no_mark_is_held_to_none() {
  let middle = looking(Some((1, 3)));

  for command in [
    "bun test tests/browser/sign-in.test.ts",
    "bun tests/support/browser-console.ts",
    "playwright-cli open",
    "bunx playwright test",
    "bmo check --checkout /home/tester/repos/web",
    "bmo-testbed check",
  ] {
    let reason = look(command, &middle).await.expect(command);

    assert!(reason.contains("others follow"), "{command}: {reason}");
  }

  for command in [
    "bun test tests/unit/words.test.ts",
    "cat tests/browser/sign-in.test.ts",
    "rg -n 'bun test tests/browser' docs",
    "git add tests/browser/sign-in.test.ts && git commit -m 'Run tests/browser once'",
    "bmo check --leave-browser --checkout /home/tester/repos/web",
    "bmo check quick",
  ] {
    assert_eq!(look(command, &middle).await, None, "{command}");
  }

  let unmarked = Stand::default();

  assert_eq!(look("bun test tests/browser", &unmarked).await, None);
  assert_eq!(look("git archive HEAD~1 | tar -x -C /tmp/base", &unmarked).await, None);
}

#[tokio::test]
async fn a_run_cannot_be_repeated_around_the_count() {
  let repository = tempfile::tempdir().unwrap();
  let root = repository.path().to_string_lossy().into_owned();
  let client = format!("{root}/client");

  std::fs::create_dir_all(format!("{client}/tests/browser")).unwrap();
  std::fs::create_dir_all(format!("{root}/plain/tests")).unwrap();
  std::fs::write(format!("{client}/tests/browser/sign-in.test.ts"), "").unwrap();

  let answer = async |command: &str, at: &str, part: (u32, u32)| {
    let stand = looking(Some(part));

    let stand = Stand {
      checkouts: Checkouts {
        own: vec![root.clone()],
        ..Checkouts::default()
      },
      ..stand
    };
    let call = json!({ "tool_name": "Bash", "cwd": at, "tool_input": { "command": command } });

    shell_hook(&call.to_string(), JOB, HOME, &stand)
      .await
      .filter(|answer| answer.contains("\"deny\""))
  };

  for command in [
    "for i in 1 2 3; do bun test tests/browser/sign-in.test.ts; done",
    "until bun test tests/browser/sign-in.test.ts; do echo again; done",
    "bun test",
    "bun test tests",
    "bun test sign-in",
    "bunx playwright test e2e/*.spec.ts",
  ] {
    let refused = answer(command, &client, (3, 3)).await.expect(command);

    assert!(refused.contains("names no browser file"), "{command}: {refused}");
  }

  for command in [
    "bun run test tests/browser/sign-in.test.ts",
    "npm test -- tests/browser/sign-in.test.ts",
    "bunx playwright test e2e/login.spec.ts",
    "bmo test suite sign-in",
  ] {
    assert!(answer(command, &client, (1, 3)).await.is_some(), "{command}");
  }

  let plain = format!("{root}/plain");

  assert_eq!(answer("bun test", &plain, (1, 3)).await, None);
  assert_eq!(answer("bun test tests/unit/words.test.ts", &client, (1, 3)).await, None);
}

#[tokio::test]
async fn a_review_job_stands_the_reviewed_code_up_and_looks_at_it_there_and_no_other_job_does() {
  let folder = tempfile::tempdir().unwrap();
  let root = at(folder.path());
  let (checkout, beside) = (format!("{root}/web"), format!("{root}/reviewed"));
  let run = |args: &[&str]| git(&[&["-C", checkout.as_str()], args].concat());
  let commit = |subject: &str| {
    run(&["commit", "--quiet", "--allow-empty", "-m", subject]);
    run(&["rev-parse", "HEAD"])
  };

  git(&["init", "--quiet", "--initial-branch=main", &checkout]);
  let main = commit("main");

  run(&["update-ref", "refs/remotes/origin/main", &main]);
  run(&["switch", "--quiet", "-c", "pull"]);
  let head = commit("head");

  run(&["switch", "--quiet", "main"]);
  run(&["worktree", "add", "--quiet", "--detach", &beside, &head]);
  std::fs::create_dir_all(format!("{beside}/tests/browser")).unwrap();
  std::fs::write(format!("{beside}/tests/browser/sign-in.test.ts"), "").unwrap();

  let job = |review: Option<Review>| Stand {
    checkouts: Checkouts {
      own: vec![checkout.clone()],
      ..Checkouts::default()
    },
    review,
    ..looking(None)
  };
  let refusal = async |command: &str, stand: &Stand| {
    let call = json!({ "tool_name": "Bash", "cwd": checkout, "tool_input": { "command": command } });

    shell_hook(&call.to_string(), JOB, HOME, stand)
      .await
      .filter(|answer| answer.contains("\"deny\""))
  };
  let review = Some(Review {
    head: Some(head.clone()),
  });

  for command in [
    format!("git worktree add --detach ../next {head}"),
    format!("git -C {root} -C web worktree add -b look \"../next\" '{head}'"),
    "cd ../reviewed && bun test tests/browser/sign-in.test.ts".to_owned(),
  ] {
    assert_eq!(refusal(&command, &job(review.clone())).await, None, "{command}");
    let reason = refusal(&command, &job(None)).await.expect(&command);

    assert!(reason.contains("old code"), "no review: {command}: {reason}");
  }

  for command in [
    "git worktree add --detach ../next origin/main".to_owned(),
    "git worktree add --detach ../next".to_owned(),
    format!("git archive {head} | tar -x -C ../next"),
    format!("git worktree add -fb {head} ../next origin/main"),
    format!("git --git-dir=../other/.git worktree add --detach ../next {head}"),
    format!("git -C $ELSEWHERE worktree add --detach ../next {head}"),
    format!("git restore --source {head} -- . && bun test tests/unit/words.test.ts"),
    "cd .. && bun test web/tests/browser/sign-in.test.ts && bun /tmp/tests/browser/sign-in.test.ts"
      .to_owned(),
  ] {
    let reason = refusal(&command, &job(review.clone())).await.expect(&command);

    assert!(reason.contains("old code"), "{command}: {reason}");
  }
}

// A session's record holding these calls, each answered `ago` seconds before now after taking `took` seconds.
fn record(folder: &std::path::Path, calls: &[(&str, i64, i64)]) -> String {
  let stamp = |ago: i64| (chrono::Utc::now() - chrono::Duration::seconds(ago)).to_rfc3339();
  let lines: String = calls
    .iter()
    .enumerate()
    .map(|(at, (command, ago, took))| {
      let used = json!({ "type": "tool_use", "id": format!("call-{at}"), "name": "Bash", "input": { "command": command } });
      let result = json!({ "type": "tool_result", "tool_use_id": format!("call-{at}") });

      format!(
        "{}\n{}\n",
        json!({ "type": "assistant", "timestamp": stamp(ago + took), "message": { "content": [used] } }),
        json!({ "type": "user", "timestamp": stamp(*ago), "message": { "content": [result] } }),
      )
    })
    .collect();
  let path = folder.join("session.jsonl");

  std::fs::write(&path, lines).unwrap();
  path.to_string_lossy().into_owned()
}

#[tokio::test]
async fn short_waits_repeated_are_refused_once_their_total_passes_the_limit() {
  let folder = tempfile::tempdir().unwrap();
  let stand = Stand::default();
  let ask = async |calls: &[(&str, i64, i64)], subagent: bool| {
    let mut input = json!({
      "tool_name": "Bash",
      "tool_input": { "command": "sleep 9" },
      "transcript_path": record(folder.path(), calls),
    });

    if subagent {
      input["agent_id"] = json!("a1");
    }

    let answer: Value =
      serde_json::from_str(&shell_hook(&input.to_string(), JOB, HOME, &stand).await.unwrap()).unwrap();

    answer["hookSpecificOutput"]["permissionDecisionReason"].as_str().map(str::to_owned)
  };
  let slept = ("sleep 9", 20, 9);
  // A loop that may wait 30 s and ended after 1 s.
  let early = ("for i in {1..10}; do test -f x && break; sleep 3; done", 20, 1);

  assert_eq!(ask(&[slept; 5], false).await, None);

  let reason = ask(&[slept; 6], false).await.expect("54 s waited and 9 s more");

  assert!(reason.contains("waited about 54 s"), "{reason}");
  assert_eq!(ask(&[("sleep 9", 400, 9); 6], false).await, None);
  assert_eq!(ask(&[early; 20], false).await, None);
  assert_eq!(ask(&[slept; 6], true).await, None);
}

const FILE: &str = "tests/browser/sign-in.test.ts";

// One run of the browser file through the testbed, as its `call` verb answers it.
fn testbed_run(state: CallState) -> CallRun {
  CallRun {
    words: ["bmo-testbed", "run", "--", "bun", "test", FILE].map(str::to_owned).into(),
    cwd: "/home/tester/repos/web/client".into(),
    state,
  }
}

#[test]
fn a_look_is_given_back_only_where_its_run_never_started() {
  use CallState::{NeverStarted, Started, Waiting};

  // How often the call counted the file, the states of its recorded runs, and what comes back.
  for (counted, states, given) in [
    (1, vec![NeverStarted], 1),
    (1, vec![Started], 0),
    (1, vec![Waiting], 0),
    (1, vec![], 0),
    // A run nested in the call's own stands under the same id.
    (1, vec![Started, NeverStarted], 0),
    (2, vec![Started, NeverStarted], 1),
    (2, vec![NeverStarted, NeverStarted], 2),
  ] {
    let mark = BrowserMark {
      calls: [("a".to_owned(), Counts::from([(FILE.to_owned(), counted)]))].into(),
      ..BrowserMark::default()
    };
    let answer = CallRuns {
      calls: vec![Call {
        id: "a".into(),
        runs: states.iter().copied().map(testbed_run).collect(),
      }],
    };
    let back = given_back(&mark, &answer, HOME);

    assert_eq!(mark.less(&back).run_count(FILE), counted - given, "{counted} {states:?}");
    assert_eq!(given_back(&mark, &CallRuns::default(), HOME).len(), 0);
  }
}

#[tokio::test]
async fn a_run_that_never_started_is_looked_at_again_and_two_that_started_are_not() {
  for (first, third_passes) in [(CallState::NeverStarted, true), (CallState::Started, false)] {
    let stand = looking(None);
    let run = async |id: &str| {
      let call = json!({
        "tool_name": "Bash",
        "cwd": "/home/tester/repos/web/client",
        "transcript_path": "/home/tester/sessions/s1.jsonl",
        "tool_use_id": id,
        "tool_input": { "command": format!("bmo-testbed run -- bun test {FILE}") },
      });
      let answer = shell_hook(&call.to_string(), JOB, HOME, &stand).await.unwrap();

      !answer.contains("already run 2 times")
    };

    assert!(run("toolu_1").await);
    *stand.call_runs.lock().unwrap() = CallRuns {
      calls: vec![Call {
        id: "s1-toolu_1".into(),
        runs: vec![testbed_run(first)],
      }],
    };
    assert!(run("toolu_2").await);
    assert_eq!(run("toolu_3").await, third_passes, "{first:?}");
  }
}

#[tokio::test]
async fn an_answer_cut_at_the_testbed_s_ceiling_is_asked_on_for_the_rest() {
  let ids: Vec<String> = ["a", "b", "huge", "c", "d"].map(str::to_owned).into();
  // Two calls fit one answer, and the one too large to be answered alone cuts it to nothing.
  let answer = every_call(&ids, async |asked: &[String]| {
    let calls = asked
      .iter()
      .take_while(|id| *id != "huge")
      .take(2)
      .map(|id| Call {
        id: id.clone(),
        runs: vec![],
      })
      .collect();

    Some(CallRuns { calls })
  })
  .await;
  let answered: Vec<&str> = answer.calls.iter().map(|call| call.id.as_str()).collect();

  assert_eq!(answered, ["a", "b", "c", "d"]);
}
