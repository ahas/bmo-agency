//! A string of the policy is short: one line of one sentence, at most `MOST` characters beside its marks, so a
//! fixed rule repeated on a notice fails here and goes into the receiver's system prompt instead. What is longer
//! by design is listed below with the rule it is let off and why.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use regex::Regex;
use toml::{Table, Value};

const MOST: usize = 120;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Rule {
  Long,
  Sentences,
  Lines,
}

use Rule::*;

struct Exempt {
  file: &'static str,
  // A key of its own, or a table and all under it, the empty one being the whole file.
  keys: &'static [&'static str],
  rules: &'static [Rule],
  why: &'static str,
}

// A file that never reaches a session is let off by table, and everything else key by key, so a notice added
// later is held to the rules until it is listed.
const EXEMPT: &[Exempt] = &[
  Exempt {
    file: "supply.toml",
    keys: &["test"],
    rules: &[Sentences],
    why: "the answer to a key's trial on the console",
  },
  Exempt {
    file: "account-isolation.toml",
    keys: &[""],
    rules: &[Long],
    why: "a firewall script the root helper loads",
  },
  Exempt {
    file: "control-words.toml",
    keys: &[""],
    rules: &[Long, Sentences],
    why: "a control route's refusal, read by the console",
  },
  Exempt {
    file: "organisation.toml",
    keys: &[""],
    rules: &[Long, Sentences],
    why: "a setting's description, read on the console",
  },
  Exempt {
    file: "providers/anthropic.toml",
    keys: &["presence"],
    rules: &[Long],
    why: "why a provider cannot be chosen, read on the console",
  },
  Exempt {
    file: "providers/deepseek.toml",
    keys: &["presence"],
    rules: &[Long],
    why: "why a provider cannot be chosen, read on the console",
  },
  Exempt {
    file: "providers/deepseek.toml",
    keys: &["top_up"],
    rules: &[Long, Sentences],
    why: "the top-up's own answers, each to one call of it",
  },
  Exempt {
    file: "providers/openrouter.toml",
    keys: &["presence"],
    rules: &[Long],
    why: "why a provider cannot be chosen, read on the console",
  },
  Exempt {
    file: "queue-words.toml",
    keys: &["workers"],
    rules: &[Long],
    why: "a route's refusal, read on the console",
  },
  Exempt {
    file: "roles.toml",
    keys: &["roles"],
    rules: &[Long],
    why: "a role's description, read on the console",
  },
  Exempt {
    file: "supply.toml",
    keys: &["words"],
    rules: &[Long, Sentences],
    why: "why a run has no supply, read by the person it closed on",
  },
  Exempt {
    file: "verb-words.toml",
    keys: &[""],
    rules: &[Long, Sentences, Lines],
    why: "a command's own answer and usage, read where it was typed",
  },
  Exempt {
    file: "door-words.toml",
    keys: &["screens"],
    rules: &[Sentences, Lines],
    why: "the heading a kept screen is filed under in the run's log",
  },
  Exempt {
    file: "door-words.toml",
    keys: &["agent_view"],
    rules: &[Long],
    why: "a note in the run's log",
  },
  Exempt {
    file: "prompt-layers.toml",
    keys: &["organisation"],
    rules: &[Long, Sentences],
    why: "a layer's header in a system prompt, or its description on the console",
  },
  Exempt {
    file: "prompt-layers.toml",
    keys: &["persona"],
    rules: &[Long],
    why: "a layer's description on the console",
  },
  Exempt {
    file: "prompt-layers.toml",
    keys: &["personal"],
    rules: &[Long, Sentences],
    why: "a layer's header in a system prompt, or its description on the console",
  },
  Exempt {
    file: "prompt-layers.toml",
    keys: &["project"],
    rules: &[Long, Sentences],
    why: "a layer's header in a system prompt",
  },
  Exempt {
    file: "chat-line.toml",
    keys: &["system"],
    rules: &[Long, Sentences],
    why: "a paragraph of a system prompt",
  },
  Exempt {
    file: "chat-line.toml",
    keys: &["tools"],
    rules: &[Long, Sentences],
    why: "a paragraph of a system prompt",
  },
  Exempt {
    file: "chat-line.toml",
    keys: &["persona"],
    rules: &[Long, Sentences],
    why: "a header of a system prompt",
  },
  Exempt {
    file: "chat-line.toml",
    keys: &["downgrade.fact"],
    rules: &[Long],
    why: "one fact of which model answered and where",
  },
  Exempt {
    file: "door-words.toml",
    keys: &["notes.quiet"],
    rules: &[Long, Sentences],
    why: "a note in the run's log",
  },
  Exempt {
    file: "job-checks.toml",
    keys: &["looping_order"],
    rules: &[Long],
    why: "the orderer's line of facts, each of them this mark's own",
  },
  Exempt {
    file: "job-checks.toml",
    keys: &["browser_middle", "browser_again", "browser_old_code"],
    rules: &[Long, Sentences],
    why: "the answer to a refused call, which says why and the way on where it is met",
  },
  Exempt {
    file: "job-checks.toml",
    keys: &["browser_unnamed"],
    rules: &[Long],
    why: "the answer to a refused call, which says why and the way on where it is met",
  },
  Exempt {
    file: "paid-calls.toml",
    keys: &["words"],
    rules: &[Long, Sentences, Lines],
    why: "a command's own answer and usage, read where it was typed, and the question it writes",
  },
  Exempt {
    file: "paid-calls.toml",
    keys: &["guard"],
    rules: &[Long, Sentences],
    why: "a rare answer to a refused call, which says why and the way on where it is met",
  },
  Exempt {
    file: "paid-calls.toml",
    keys: &["gateway.ended", "gateway.spent"],
    rules: &[Sentences],
    why: "the answer to a refused call, which says why and the way on where it is met",
  },
  Exempt {
    file: "job-handoff.toml",
    keys: &["instruction"],
    rules: &[Long, Sentences, Lines],
    why: "a rare long procedure, cheaper sent than kept in every prompt",
  },
  Exempt {
    file: "job-handoff.toml",
    keys: &["opened", "from_log"],
    rules: &[Long, Lines],
    why: "the handoff a session opens on: headed sections of its own content",
  },
  Exempt {
    file: "job-handoff.toml",
    keys: &["from_log_bare"],
    rules: &[Long],
    why: "the handoff a session opens on: headed sections of its own content",
  },
  Exempt {
    file: "job-handoff.toml",
    keys: &[
      "log.stood",
      "log.waited",
      "log.left",
      "log.kept",
      "log.report",
      "log.finding",
      "log.said",
    ],
    rules: &[Lines],
    why: "the handoff a session opens on: headed sections of its own content",
  },
  Exempt {
    file: "job-handoff.toml",
    keys: &["log.kept_run"],
    rules: &[Long, Sentences],
    why: "the handoff a session opens on: headed sections of its own content",
  },
  Exempt {
    file: "job-prompt.toml",
    keys: &["item"],
    rules: &[Long],
    why: "a job's first prompt, sent once, saying what this job's checkout is",
  },
  Exempt {
    file: "job-prompt.toml",
    keys: &[
      "lent.lead",
      "bench.support",
      "bench.support_shared",
      "bench.support_folder",
      "bench.not_checkout",
      "bench.workbench",
      "bench.dev",
    ],
    rules: &[Long, Sentences],
    why: "a job's first prompt, sent once, saying what this job's checkout is",
  },
  Exempt {
    file: "job-prompt.toml",
    keys: &["bench.git", "bench.branch"],
    rules: &[Sentences],
    why: "a job's first prompt, sent once, saying what this job's checkout is",
  },
  Exempt {
    file: "job-review.toml",
    keys: &[
      "question_text",
      "planned_finding",
      "one_stage",
      "orderer_said",
      "stage_diff_files",
      "last_verdict",
      "stage_since",
      "stage_since_files",
      "stage_since_none",
      "stage_checks",
      "run_on_ask",
      "verifier_ask",
      "plan_again",
      "part_ask",
      "part_done_ask",
      "question_ask",
      "correction_ask",
      "rejection_ask",
      "verifier_rejection",
      "blocked_question",
      "blocked_answered",
      "uncommitted_ask",
      "done_ask",
      "close_done_ask",
      "agent_unnamed",
      "no_candidate",
      "no_candidate_untaken",
    ],
    rules: &[Long, Sentences, Lines],
    why: "a stage's instruction, sent once and different from stage to stage",
  },
  Exempt {
    file: "job-review.toml",
    keys: &["take_it_why", "run_on_moved"],
    rules: &[Long],
    why: "a stage's instruction, sent once and different from stage to stage",
  },
  Exempt {
    file: "job-review.toml",
    keys: &[
      "opened",
      "resumed",
      "opened_on_plan",
      "stage_report",
      "plan_told",
      "stage_diff",
      "run_on_heading",
      "carried",
      "carried_checkout",
      "live_checks_told",
      "paid_calls_told",
      "stage_times_told",
    ],
    rules: &[Lines],
    why: "a stage's instruction, sent once and different from stage to stage",
  },
  Exempt {
    file: "job-review.toml",
    keys: &["next_stage", "part_work"],
    rules: &[Sentences],
    why: "a stage's instruction, sent once and different from stage to stage",
  },
  Exempt {
    file: "job-review.toml",
    keys: &[
      "resumed_stage",
      "close_ask",
      "close_repeated",
      "stood_still",
      "plan_missing",
      "plan_sent_back",
      "plan_unsettled",
      "next_part",
      "blocked_waiting",
      "self_question",
      "rewrite_owes",
      "pipeline.node.0.instruction",
      "pipeline.node.1.instruction",
      "pipeline.node.2.instruction",
      "pipeline.node.3.instruction",
      "pipeline.node.4.instruction",
      "pipeline.node.5.instruction",
    ],
    rules: &[Long, Sentences],
    why: "a stage's instruction, sent once and different from stage to stage",
  },
  Exempt {
    file: "job-review.toml",
    keys: &["plan_amended", "parts_planned", "carried_commits"],
    rules: &[Long, Lines],
    why: "a stage's instruction, sent once and different from stage to stage",
  },
  Exempt {
    file: "pool-warm.toml",
    keys: &["native.refusal"],
    rules: &[Long],
    why: "the answer to a refused call",
  },
  Exempt {
    file: "pull-requests.toml",
    keys: &["goal", "approval_goal"],
    rules: &[Long, Sentences, Lines],
    why: "an item's goal, a rare long procedure written once",
  },
  Exempt {
    file: "queue-idle.toml",
    keys: &["ask_question", "ask_stage_question"],
    rules: &[Long, Sentences, Lines],
    why: "a question of the job service, read by its number: the facts decided on",
  },
  Exempt {
    file: "resident-run.toml",
    keys: &["notice_lead", "joined_lead"],
    rules: &[Long],
    why: "the head that says whose the pasted words are",
  },
  Exempt {
    file: "resident-run.toml",
    keys: &["adopted_cut", "local_take_cut", "node_listen_cut"],
    rules: &[Long],
    why: "why a send ended, kept as its outcome",
  },
  Exempt {
    file: "rest.toml",
    keys: &["resting"],
    rules: &[Sentences],
    why: "what a resting supervisor says in the room",
  },
  Exempt {
    file: "role-trials.toml",
    keys: &["judgement.system", "judgement.scene", "tool.system"],
    rules: &[Long],
    why: "a trial's question put to a model, which is the role's kind of work whole",
  },
  Exempt {
    file: "role-trials.toml",
    keys: &["judgement.system", "judgement.scene"],
    rules: &[Sentences, Lines],
    why: "a trial's question put to a model, which is the role's kind of work whole",
  },
  Exempt {
    file: "role-trials.toml",
    keys: &["tool.system", "translation.system"],
    rules: &[Sentences],
    why: "a trial's question put to a model, which is the role's kind of work whole",
  },
  Exempt {
    file: "roads.toml",
    keys: &["job.continued"],
    rules: &[Long, Sentences],
    why: "a rare long procedure for a job moved to another road",
  },
  Exempt {
    file: "roads.toml",
    keys: &["job.fallback_blocked", "job.picked_up_waits"],
    rules: &[Long],
    why: "why a job's road failed it, kept in its log and told on to the run that goes on",
  },
  Exempt {
    file: "run-stop.toml",
    keys: &["instruction"],
    rules: &[Long, Sentences, Lines],
    why: "a rare long procedure, cheaper sent than kept in every prompt",
  },
  Exempt {
    file: "sleep.toml",
    keys: &["instruction"],
    rules: &[Long, Sentences, Lines],
    why: "a rare long procedure, cheaper sent than kept in every prompt",
  },
  Exempt {
    file: "handoff.toml",
    keys: &["lines.changed"],
    rules: &[Long],
    why: "a session is told that the difference outranks its instructions and how to read it",
  },
  Exempt {
    file: "stage-time.toml",
    keys: &["notice"],
    rules: &[Long],
    why: "one line of the stage's measured minutes",
  },
  Exempt {
    file: "supervisor-runner.toml",
    keys: &["cut.notice"],
    rules: &[Sentences],
    why: "the line the room is told",
  },
  Exempt {
    file: "tool-clock.toml",
    keys: &["call.in_process_grace_cut"],
    rules: &[Long],
    why: "why a job was stopped, kept on the job",
  },
  Exempt {
    file: "tool-clock.toml",
    keys: &["round.killed"],
    rules: &[Long, Sentences],
    why: "a note in the run's log",
  },
  Exempt {
    file: "tool-clock.toml",
    keys: &["round.woke"],
    rules: &[Long, Sentences],
    why: "a note in the run's log",
  },
  Exempt {
    file: "job-notices.toml",
    keys: &["after_work_order"],
    rules: &[Long],
    why: "ids alone reach a session that may hold no text of them, so the line says how each is read and closed",
  },
  Exempt {
    file: "work-checks.toml",
    keys: &["seed.0.words", "seed.1.words", "seed.4.words", "seed.5.words"],
    rules: &[Long, Sentences, Lines],
    why: "a check's refusal, which says what to mend where it is met, and the script it runs",
  },
  Exempt {
    file: "work-checks.toml",
    keys: &[
      "seed.0.command",
      "seed.1.command",
      "seed.2.command",
      "seed.3.command",
      "seed.4.command",
      "seed.5.command",
    ],
    rules: &[Long, Lines],
    why: "a check's refusal, which says what to mend where it is met, and the script it runs",
  },
  Exempt {
    file: "work-checks.toml",
    keys: &["seed.2.words", "seed.3.words"],
    rules: &[Sentences, Lines],
    why: "a check's refusal, which says what to mend where it is met, and the script it runs",
  },
  Exempt {
    file: "work-records.toml",
    keys: &["held"],
    rules: &[Long, Sentences],
    why: "the answer to a held turn, which says why and the way on where it is met",
  },
  Exempt {
    file: "worker-words.toml",
    keys: &["job.note", "job.note_planning"],
    rules: &[Lines],
    why: "the line, then the note's own words below it",
  },
  Exempt {
    file: "worker-words.toml",
    keys: &["job.kept"],
    rules: &[Long],
    why: "a line of the job's log under a word said to it, and the answer to that call",
  },
];

// A `{name}` a string is filled by, which counts for nothing of its length.
static MARK: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\{\w*\}").unwrap());
static SECOND_SENTENCE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[.!?:;]\s+[A-Z]").unwrap());

fn broken(text: &str) -> Vec<Rule> {
  let said = MARK.replace_all(text, "");

  [
    (Long, said.chars().count() > MOST),
    (Sentences, SECOND_SENTENCE.is_match(&said)),
    (Lines, said.contains('\n')),
  ]
  .into_iter()
  .filter_map(|(rule, breaks)| breaks.then_some(rule))
  .collect()
}

fn strings(at: String, value: &Value, out: &mut Vec<(String, String)>) {
  let under = |name: &str| if at.is_empty() { name.to_owned() } else { format!("{at}.{name}") };

  match value {
    Value::String(text) => out.push((at, text.clone())),
    Value::Table(table) => {
      for (name, value) in table {
        strings(under(name), value, out);
      }
    }
    Value::Array(array) => {
      for (index, value) in array.iter().enumerate() {
        strings(under(&index.to_string()), value, out);
      }
    }
    _ => {}
  }
}

fn files(dir: &Path, out: &mut Vec<PathBuf>) {
  for entry in std::fs::read_dir(dir).unwrap() {
    let path = entry.unwrap().path();

    if path.is_dir() {
      files(&path, out);
    } else if path.extension().is_some_and(|extension| extension == "toml") {
      out.push(path);
    }
  }
}

fn covers(key: &str, listed: &str) -> bool {
  listed.is_empty() || key.strip_prefix(listed).is_some_and(|rest| rest.is_empty() || rest.starts_with('.'))
}

#[test]
fn every_policy_string_is_one_short_sentence_unless_listed_with_why() {
  let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("policy");
  let mut paths = Vec::new();
  let mut used = HashSet::new();
  let mut failed = Vec::new();

  files(&root, &mut paths);
  assert!(!paths.is_empty());
  for path in paths {
    let file = path.strip_prefix(&root).unwrap().to_string_lossy().into_owned();
    let table: Table = toml::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    let mut said = Vec::new();

    strings(String::new(), &Value::Table(table), &mut said);
    for (key, text) in said {
      for rule in broken(&text) {
        let listed = EXEMPT.iter().enumerate().find(|(_, exempt)| {
          exempt.file == file
            && exempt.rules.contains(&rule)
            && exempt.keys.iter().any(|listed| covers(&key, listed))
        });

        match listed {
          Some((at, _)) => {
            used.insert((at, rule as u8));
          }
          None => failed.push(format!("{file} {key}: {rule:?}")),
        }
      }
    }
  }

  assert!(
    failed.is_empty(),
    "a fixed rule belongs in the receiver's system prompt, not on the line; where the text is long by design, list it with why:\n{}",
    failed.join("\n")
  );
  for (at, exempt) in EXEMPT.iter().enumerate() {
    for rule in exempt.rules {
      assert!(
        used.contains(&(at, *rule as u8)),
        "{} {:?} is let off {rule:?} and needs it no more",
        exempt.file,
        exempt.keys
      );
    }
    assert!(!exempt.why.is_empty());
  }
}
