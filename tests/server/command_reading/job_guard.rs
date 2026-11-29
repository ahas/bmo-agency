//! The job guard as the shell hook asks it: what it refuses of a job's shell command and of a file tool's
//! write, read with a ground that stands in for the testbed, the store and the job service, and what it lets
//! through to the shell guard.

use std::sync::Mutex;

use agency_server::command_reading::job_guard::JobGround;
use agency_server::command_reading::machine_change::asked_text;
use agency_server::command_reading::testbed::Classified;
use agency_server::command_reading::writes::{Checkouts, DeployTree, ForeignCheckout, SealedTree};
use agency_server::verbs::agent_status::{CLOSED_INPUT, Refuses, shell_hook};
use serde_json::{Value, json};

const HOME: &str = "/home/tester";

// The testbed's answer, the accounts' directories, the job's opening, the other workers' checkouts and
// whether the job's item opens the statement document, as a test sets them, and what the guard asked of the
// store and recorded.
#[derive(Default)]
struct Stand {
  heavy: Option<Classified>,
  dirs: Vec<String>,
  opening: Option<i64>,
  checkouts: Checkouts,
  trees: Vec<DeployTree>,
  opens_structure: bool,
  asked_dirs: Mutex<usize>,
  asked_checkouts: Mutex<usize>,
  recorded: Mutex<Vec<(i64, String)>>,
  questions: Mutex<Vec<String>>,
  approved: Option<i64>,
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

  async fn opens_structure(&self) -> bool {
    self.opens_structure
  }

  async fn code_checkouts(&self) -> Checkouts {
    self.checkouts.clone()
  }

  async fn deploy_trees(&self) -> Vec<DeployTree> {
    self.trees.clone()
  }

  async fn ask_owner(&self, _asker: &str, text: &str) -> Result<i64, String> {
    let mut questions = self.questions.lock().unwrap();

    questions.push(text.to_owned());

    Ok(questions.len() as i64)
  }

  async fn owner_approves(&self, id: i64, text: &str) -> Result<bool, String> {
    let asked = self.questions.lock().unwrap().get(id as usize - 1).cloned();

    Ok(self.approved == Some(id) && asked.as_deref() == Some(text))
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
    }),
    ..Stand::default()
  };
  let reason = refused(answered("cargo test", JOB, &stand).await);

  assert!(reason.contains("cargo test (cargo) is a heavy command"), "{reason}");
  assert!(reason.contains("bmo-testbed run -- cargo test"), "{reason}");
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

#[tokio::test]
async fn the_statement_document_changes_only_where_the_job_s_item_opens_it() {
  let closed = Stand::default();
  let reason = refused(answered("echo x >> STRUCTURE.md", JOB, &closed).await);

  assert!(reason.contains("owner's statement of the system"), "{reason}");
  assert!(file_answer("Edit", "/home/tester/repos/agency/STRUCTURE.md", &closed).await.is_some());

  let opened = Stand {
    opens_structure: true,
    ..Stand::default()
  };

  assert!(matches!(answered("echo x >> STRUCTURE.md", JOB, &opened).await, Answered::Sent(_)));
  assert_eq!(file_answer("Edit", "/home/tester/repos/agency/STRUCTURE.md", &opened).await, None);
}

const SUPERVISOR: Refuses = Refuses {
  claude: true,
  job: false,
};

#[tokio::test]
async fn a_supervisor_writes_in_no_code_checkout_and_reads_and_writes_elsewhere() {
  let stand = Stand {
    checkouts: web(),
    ..Stand::default()
  };

  for command in [
    "echo x > /home/tester/repos/web-w2/notes.md",
    "cd /home/tester/repos/web-w2 && git commit -am fix",
    "git -C /home/tester/repos/web-w2 push origin HEAD",
  ] {
    match answered(command, SUPERVISOR, &stand).await {
      Answered::Refused(why) => assert!(why.contains("a supervisor writes in no code repository"), "{why}"),
      Answered::Sent(sent) => panic!("{command} went through as {sent}"),
    }
  }

  for command in [
    "cat /home/tester/repos/web-w2/README.md",
    "git -C /home/tester/repos/web-w2 log -3",
    "echo x > /home/tester/notes/today.md",
  ] {
    assert!(matches!(answered(command, SUPERVISOR, &stand).await, Answered::Sent(_)), "{command}");
  }

  let refused =
    shell_hook(&file_call("Edit", "/home/tester/repos/web-w2/src/a.rs"), SUPERVISOR, HOME, &stand)
      .await
      .unwrap();

  assert!(refused.contains("a supervisor writes in no code repository"), "{refused}");
  assert_eq!(
    shell_hook(&file_call("Write", "/home/tester/notes/a.md"), SUPERVISOR, HOME, &stand).await,
    None
  );
}

// A supervisor deploys only through the hosted tool: a shell command or a file tool's call that writes into a
// repository's deploy tree, by any spelling of its root, is refused, whether or not any code checkout stands; a
// read of the tree and a write into the data root beside it go through.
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
        assert!(why.contains("deploys only through the testbed's hosted deploy tool"), "{why}")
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

#[tokio::test]
async fn a_supervisors_kill_or_install_waits_for_the_owners_approval() {
  let stand = Stand::default();

  for command in ["pkill -f bmo-web", "sudo apt-get install -y ffmpeg", "zsh -c 'kill 4242'"] {
    match answered(command, SUPERVISOR, &stand).await {
      Answered::Refused(why) => assert!(why.contains("BMO_APPROVAL="), "{command}: {why}"),
      Answered::Sent(_) => panic!("{command} ran unapproved"),
    }
  }

  assert_eq!(
    stand.questions.lock().unwrap()[0],
    asked_text("pkill -f bmo-web"),
    "the question asks of the very command"
  );

  // A job's own shell, and a supervisor's reading commands, are not asked about.
  assert!(matches!(answered("ps -ef", SUPERVISOR, &stand).await, Answered::Sent(_)));
  assert!(matches!(answered("bmo job stop 7", SUPERVISOR, &stand).await, Answered::Sent(_)));
  assert_eq!(stand.questions.lock().unwrap().len(), 3);
}

#[tokio::test]
async fn a_supervisors_kill_runs_once_the_owner_approved_that_very_command() {
  let stand = Stand {
    approved: Some(1),
    ..Stand::default()
  };

  assert!(matches!(answered("pkill -f bmo-web", SUPERVISOR, &stand).await, Answered::Refused(_)));
  assert!(matches!(
    answered("BMO_APPROVAL=1 pkill -f bmo-web", SUPERVISOR, &stand).await,
    Answered::Sent(_)
  ));

  // Another command never rides on the approval, and an unanswered question approves nothing.
  assert!(matches!(
    answered("BMO_APPROVAL=1 pkill -f bmo-agency", SUPERVISOR, &stand).await,
    Answered::Refused(_)
  ));
  assert!(matches!(
    answered("BMO_APPROVAL=2 kill 9", SUPERVISOR, &Stand::default()).await,
    Answered::Refused(_)
  ));
}
