//! An item's workspace (docs/worker-slots.md, 「An item's workspace」): its job branch read off git with the
//! commits it stands ahead of the main and the files it changes, the files two items at work change alike with
//! those git cannot merge, and the clean refused while a job of the item is at work and, once none is, deleting a
//! branch the main already holds.

use std::collections::HashMap;
use std::sync::Arc;

use agency_server::Service;
use agency_server::config::Config;
use agency_server::control::{Front, router};
use agency_server::now_ms;
use agency_server::places::Ground;
use harness_providers::Machine;
use serde_json::{Value, json};
use tokio::net::TcpListener;

use crate::support::git::{at, git};
use crate::support::peers::{self, Peers, stand};
use crate::support::requests::call;
use crate::support::rows::repository;
use crate::support::scratch::Scratch;

const TOKEN: &str = "secret";

async fn front(scratch: &Scratch, home: &std::path::Path) -> u16 {
  let variables: HashMap<String, String> = HashMap::new();
  let service =
    Service::new(scratch.db().clone(), Config::read(|name| variables.get(name).cloned()).unwrap());
  let machine = Machine::with_env(
    [
      ("HOME".to_owned(), home.to_string_lossy().into_owned()),
      ("PATH".to_owned(), "/usr/bin:/bin".to_owned()),
    ],
    home.join("data"),
  );
  let ground = Arc::new(Ground::new(&service, &machine, None));
  let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
  let port = listener.local_addr().unwrap().port();
  let app = router(Arc::new(Front::new(TOKEN.to_owned(), ground).unwrap()));

  tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });

  port
}

async fn ask(port: u16, method: reqwest::Method, path: &str) -> (u16, Value) {
  call(method, port, TOKEN, path, None).await
}

// A branch cut from main in the base that writes `text` into the one shared file.
fn branch_writing(base: &str, branch: &str, text: &str) {
  git(&["-C", base, "switch", "-q", "-c", branch, "main"]);
  std::fs::write(std::path::Path::new(base).join("file.txt"), text).unwrap();
  git(&["-C", base, "commit", "-q", "-am", text.trim()]);
  git(&["-C", base, "switch", "-q", "main"]);
}

async fn job(scratch: &Scratch, id: i64, item: i64, state: &str) {
  scratch
    .run(
      r#"INSERT INTO "jobs" ("id", "item_id", "lease_id", "holder_name", "assignment_id", "worker_name", "state",
           "started_at", "prompt")
         VALUES ($1, $2, 0, 'harness', $1, 'repo', $3, $4, 'work')"#,
      vec![id.into(), item.into(), state.into(), now_ms().into()],
    )
    .await;
}

async fn park(scratch: &Scratch, item: i64) {
  scratch
    .run(r#"UPDATE "jobs" SET "review_parked" = true WHERE "item_id" = $1"#, vec![item.into()])
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn an_item_s_branch_is_read_its_overlap_named_and_its_landed_branch_cleaned_once_no_job_works() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let base = home.path().join("repo");

  git(&["init", "-q", "-b", "main", &at(&base)]);
  std::fs::write(base.join("file.txt"), "one\n").unwrap();
  git(&["-C", &at(&base), "add", "file.txt"]);
  git(&["-C", &at(&base), "commit", "-q", "-m", "start"]);
  branch_writing(&at(&base), "work/7", "seven\n");
  branch_writing(&at(&base), "work/8", "eight\n");
  git(&["-C", &at(&base), "branch", "work/9", "main"]);
  // Item 6's branch clashes with a main that moved on after it, and its job is parked under review.
  git(&["-C", &at(&base), "switch", "-q", "-c", "work/6", "main"]);
  commit_file(&at(&base), "other.txt", "six\n");
  git(&["-C", &at(&base), "switch", "-q", "main"]);
  commit_file(&at(&base), "other.txt", "main\n");
  repository(scratch.db(), "repo", &at(&base), &[]).await;
  job(&scratch, 1, 7, "running").await;
  job(&scratch, 2, 8, "running").await;
  job(&scratch, 3, 6, "reviewing").await;
  park(&scratch, 6).await;

  let port = front(&scratch, home.path()).await;
  let (status, workspace) = ask(port, reqwest::Method::GET, "/items/7/workspace").await;

  assert_eq!(status, 200, "{workspace}");
  assert_eq!(
    (&workspace["branch"], &workspace["atWork"]),
    (&"work/7".into(), &true.into()),
    "{workspace}"
  );
  assert_eq!(
    (&workspace["jobs"][0]["id"], &workspace["jobs"][0]["lastStage"]),
    (&1.into(), &false.into())
  );

  let branch = &workspace["branches"][0];

  assert_eq!(
    (&branch["repository"], &branch["ahead"], &branch["behind"]),
    (&"repo".into(), &1.into(), &1.into())
  );
  assert_eq!(branch["files"][0]["path"], "file.txt", "{branch}");
  assert!(branch["patch"].as_str().unwrap().contains("+seven"), "{branch}");
  assert_eq!(workspace["overlaps"][0]["items"], serde_json::json!([7, 8]), "{workspace}");
  assert_eq!(workspace["overlaps"][0]["clash"], serde_json::json!(["file.txt"]), "{workspace}");

  let (status, overlaps) = ask(port, reqwest::Method::GET, "/workspace-overlaps").await;

  assert_eq!((status, overlaps["overlaps"].as_array().map(Vec::len)), (200, Some(1)), "{overlaps}");
  assert_eq!(overlaps["overlaps"][0]["files"], serde_json::json!(["file.txt"]), "{overlaps}");

  let main_clash = serde_json::json!([{ "repository": "repo", "item": 6, "files": ["other.txt"] }]);

  assert_eq!(overlaps["mainClashes"], main_clash, "{overlaps}");

  let (status, six) = ask(port, reqwest::Method::GET, "/items/6/workspace").await;

  assert_eq!((status, &six["mainClashes"]), (200, &main_clash), "{six}");
  assert_eq!(six["overlaps"], serde_json::json!([]), "{six}");

  let (status, refused) = ask(port, reqwest::Method::POST, "/items/7/workspace/clean").await;

  assert_eq!((status, refused["code"].as_str()), (409, Some("job-at-work")), "{refused}");

  // Item 9's branch holds nothing main lacks and no job of it works: the clean deletes it, and an open branch is
  // kept.
  let (status, cleaned) = ask(port, reqwest::Method::POST, "/items/9/workspace/clean").await;

  assert_eq!(status, 200, "{cleaned}");
  assert_eq!(cleaned["lines"].as_array().map(Vec::len), Some(1), "{cleaned}");
  assert!(git(&["-C", &at(&base), "branch", "--list", "work/9"]).is_empty());

  scratch.run(r#"UPDATE "jobs" SET "state" = 'ended'"#, vec![]).await;

  let (status, cleaned) = ask(port, reqwest::Method::POST, "/items/7/workspace/clean").await;

  assert_eq!(status, 200, "{cleaned}");
  assert_eq!(
    git(&["-C", &at(&base), "branch", "--list", "work/7"]),
    "work/7",
    "work main lacks is kept"
  );
}

// A base whose main holds `file.txt` and `other.txt`, the stand-in job service and receiver, and a ground telling
// them.
struct Told {
  scratch: Scratch,
  _home: tempfile::TempDir,
  base: String,
  peers: Peers,
  ground: Ground,
  jobs: i64,
}

impl Told {
  async fn new(main: &str) -> Self {
    let scratch = Scratch::new().await;
    let home = tempfile::tempdir().unwrap();
    let base = at(&home.path().join("repo"));
    let (peers, vars) = stand().await;
    let service = Service::new(scratch.db().clone(), Config::read(|_| None).unwrap());
    let env = [
      ("HOME".to_owned(), home.path().to_string_lossy().into_owned()),
      ("PATH".to_owned(), "/usr/bin:/bin".to_owned()),
    ]
    .into_iter()
    .chain(vars);
    let ground = Ground::new(&service, &Machine::with_env(env, home.path().join("data")), None);

    git(&["init", "-q", "-b", "main", &base]);
    commit_file(&base, "file.txt", main);
    commit_file(&base, "other.txt", main);
    repository(scratch.db(), "repo", &base, &[]).await;

    Self {
      scratch,
      _home: home,
      base,
      peers,
      ground,
      jobs: 0,
    }
  }

  // `work/<item>` holding one more commit of `file`, cut from main where it is new, with a job of the item in
  // `state`.
  async fn work(&mut self, item: i64, state: &str, file: &str, text: &str) {
    let branch = format!("work/{item}");

    if git(&["-C", &self.base, "branch", "--list", &branch]).is_empty() {
      git(&["-C", &self.base, "branch", &branch, "main"]);
      self.jobs += 1;
      job(&self.scratch, self.jobs, item, state).await;
    }

    self.commit(&branch, file, text);
  }

  fn commit(&self, branch: &str, file: &str, text: &str) {
    git(&["-C", &self.base, "switch", "-q", branch]);
    commit_file(&self.base, file, text);
    git(&["-C", &self.base, "switch", "-q", "main"]);
  }

  fn label(&self, item: i64, label: Option<&str>) {
    let labels = label.map_or_else(|| json!({}), |label| json!({ "merge-after": label }));
    let labelled = peers::item(item, "open", json!({ "labels": labels }));

    self.peers.lock().unwrap().items.insert(item, labelled);
  }

  // The orders queued by one more look over the overlaps.
  async fn look(&self) -> Vec<String> {
    let before = self.peers.lock().unwrap().instructed().len();

    agency_server::places::workspace::tell_overlaps(&self.ground).await.unwrap();

    let queued = self.peers.lock().unwrap().instructed();

    queued[before..]
      .iter()
      .map(|body| body["said"]["order"].as_str().unwrap().to_owned())
      .collect()
  }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_clash_between_two_items_is_told_once_and_again_only_for_a_new_clashing_file() {
  let mut told = Told::new("one\n").await;

  told.work(7, "running", "file.txt", "seven\n").await;
  told.work(8, "running", "file.txt", "eight\n").await;

  assert_eq!(told.look().await, ["Job#7 and Job#8 clash in repo: file.txt"]);
  assert!(told.look().await.is_empty());

  told.work(7, "running", "new.txt", "seven\n").await;
  told.work(8, "running", "apart.txt", "eight\n").await;
  assert!(told.look().await.is_empty(), "a new file of one side alone");

  told.work(7, "running", "shared.txt", "same\n").await;
  told.work(8, "running", "shared.txt", "same\n").await;
  assert!(told.look().await.is_empty(), "a new shared file that merges cleanly");

  told.work(8, "running", "new.txt", "eight\n").await;
  assert_eq!(told.look().await, ["Job#7 and Job#8 clash in repo: file.txt, new.txt"]);
}

#[tokio::test(flavor = "multi_thread")]
async fn two_items_that_merge_cleanly_are_told_to_no_one() {
  let lines = |first: &str, last: &str| format!("{first}\n2\n3\n4\n5\n6\n7\n8\n{last}\n");
  let mut told = Told::new(&lines("1", "9")).await;

  told.work(7, "running", "file.txt", &lines("seven", "9")).await;
  told.work(8, "running", "file.txt", &lines("1", "eight")).await;

  assert!(told.look().await.is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_branch_clashing_with_main_is_told_once_however_many_items_share_the_file() {
  let mut told = Told::new("one\n").await;

  told.work(6, "reviewing", "other.txt", "six\n").await;
  park(&told.scratch, 6).await;
  told.commit("main", "other.txt", "main\n");

  for item in [7, 8, 9] {
    told.work(item, "running", "other.txt", "same\n").await;
  }

  assert_eq!(told.look().await, ["Job#6 clashes with main in repo: other.txt"]);
  assert!(told.look().await.is_empty());

  // Clean against main and then clashing again is told again.
  told.commit("work/6", "other.txt", "main\n");
  assert!(told.look().await.is_empty());
  told.commit("work/6", "other.txt", "six again\n");
  assert_eq!(told.look().await, ["Job#6 clashes with main in repo: other.txt"]);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_set_merge_order_silences_a_pair_until_its_label_is_taken_off() {
  let mut told = Told::new("one\n").await;

  told.work(7, "running", "file.txt", "seven\n").await;
  told.work(8, "running", "file.txt", "eight\n").await;
  told.label(8, Some("#7"));

  assert!(told.look().await.is_empty());

  told.label(8, None);
  assert_eq!(told.look().await, ["Job#7 and Job#8 clash in repo: file.txt"]);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_told_file_hidden_by_a_clash_with_main_is_not_told_again() {
  let mut told = Told::new("one\n").await;

  told.work(7, "running", "file.txt", "seven\n").await;
  told.work(8, "running", "file.txt", "eight\n").await;
  assert_eq!(told.look().await.len(), 1);

  told.commit("main", "file.txt", "main\n");
  assert_eq!(told.look().await.len(), 2, "each clashes with main");

  told.commit("main", "file.txt", "one\n");
  assert!(told.look().await.is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_pair_clashing_in_two_repositories_is_told_of_each() {
  let mut told = Told::new("one\n").await;

  told.work(7, "running", "file.txt", "seven\n").await;
  told.work(8, "running", "file.txt", "eight\n").await;

  let second = format!("{}-second", told.base);

  git(&["clone", "-q", &told.base, &second]);
  for item in [7, 8] {
    git(&["-C", &second, "branch", &format!("work/{item}"), &format!("origin/work/{item}")]);
  }
  repository(told.scratch.db(), "second", &second, &[]).await;

  assert_eq!(told.look().await.len(), 2);

  let queued = told.peers.lock().unwrap().instructed();
  let kinds: Vec<&str> = queued.iter().filter_map(|body| body["kind"].as_str()).collect();

  assert_eq!(kinds, ["workspace-overlap-7:8:repo", "workspace-overlap-7:8:second"]);
}

// What the same-file order reads of an item: the paths its branch changes, committed or open, both ends of a
// rename, and none once main holds them.
#[tokio::test(flavor = "multi_thread")]
async fn an_item_s_changed_files_are_its_committed_and_open_paths_and_none_once_landed() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let base = home.path().join("repo");
  let standing = home.path().join("repo-w2");
  let service = Service::new(scratch.db().clone(), Config::read(|_| None).unwrap());
  let ground = ground_over(home.path(), &service);
  let files = || async {
    let mut read = agency_server::places::workspace::item_files(&ground, &[7].into()).await.unwrap();

    read.remove(&7).unwrap_or_default()
  };

  git(&["init", "-q", "-b", "main", &at(&base)]);
  std::fs::write(base.join("file.txt"), "one\n").unwrap();
  git(&["-C", &at(&base), "add", "file.txt"]);
  git(&["-C", &at(&base), "commit", "-q", "-m", "start"]);
  repository(scratch.db(), "repo", &at(&base), &[]).await;
  git(&["-C", &at(&base), "worktree", "add", "-q", "-b", "work/7", &at(&standing), "main"]);

  assert!(files().await.is_empty(), "a branch just cut changes nothing");

  std::fs::write(standing.join("café.txt"), "new\n").unwrap();

  assert_eq!(files().await["repo"], ["café.txt"], "an untracked file is a change");

  git(&["-C", &at(&standing), "mv", "file.txt", "moved.txt"]);
  git(&["-C", &at(&standing), "add", "-A"]);
  git(&["-C", &at(&standing), "commit", "-q", "-m", "seven"]);

  assert_eq!(files().await["repo"], ["café.txt", "file.txt", "moved.txt"]);

  git(&["-C", &at(&base), "merge", "-q", "--ff-only", "work/7"]);

  assert!(files().await.is_empty(), "main holds it all");
}

fn ground_over(home: &std::path::Path, service: &Service) -> Ground {
  Ground::new(
    service,
    &Machine::with_env(
      [
        ("HOME".to_owned(), home.to_string_lossy().into_owned()),
        ("PATH".to_owned(), "/usr/bin:/bin".to_owned()),
      ],
      home.join("data"),
    ),
    None,
  )
}

fn commit_file(base: &str, file: &str, text: &str) {
  std::fs::write(std::path::Path::new(base).join(file), text).unwrap();
  git(&["-C", base, "add", file]);
  git(&["-C", base, "commit", "-q", "-m", &format!("{file}: {}", text.trim())]);
}

// A base with main holding `a.txt` and `b.txt`, and work/5 cut from it that changes `a.txt` and is left standing
// on main, with the commit it holds.
fn judged_base(home: &std::path::Path) -> (String, String) {
  let base = at(&home.join("repo"));

  git(&["init", "-q", "-b", "main", &base]);
  commit_file(&base, "a.txt", "one\ntwo\nthree\n");
  commit_file(&base, "b.txt", "bee\n");
  git(&["-C", &base, "switch", "-q", "-c", "work/5"]);
  commit_file(&base, "a.txt", "one\nTWO\nthree\n");

  let judged = git(&["-C", &base, "rev-parse", "HEAD"]);

  (base, judged)
}

async fn since(
  ground: &Ground,
  judged: &[(&str, &str)],
) -> Vec<agency_server::places::workspace::BranchSince> {
  let judged = judged.iter().map(|(name, commit)| ((*name).to_owned(), (*commit).to_owned())).collect();

  agency_server::places::workspace::changes_since(ground, 5, &judged).await.unwrap()
}

#[tokio::test(flavor = "multi_thread")]
async fn a_change_since_the_judged_commit_holds_what_was_added_after_it_and_not_what_was_judged() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let (base, judged) = judged_base(home.path());
  let service = Service::new(scratch.db().clone(), Config::read(|_| None).unwrap());
  let ground = ground_over(home.path(), &service);

  repository(scratch.db(), "repo", &base, &[]).await;
  commit_file(&base, "b.txt", "bee\nsting\n");
  // A file the branch holds but no commit does is part of the change since, as it is of the whole one.
  std::fs::write(std::path::Path::new(&base).join("a.txt"), "one\nTWO\nthree\nfour\n").unwrap();

  let read = since(&ground, &[("repo", &judged)]).await;
  let diff = read[0].since.as_ref().unwrap();

  assert!(!diff.fresh && diff.conflicted.is_empty());
  assert!(diff.diff.contains("+sting") && diff.diff.contains("+four"), "{}", diff.diff);
  assert!(!diff.diff.contains("+TWO"), "{}", diff.diff);
  assert_eq!(read[0].repository, "repo");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_rebase_onto_a_moved_main_shows_only_the_work_s_own_change_since() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let (base, judged) = judged_base(home.path());
  let service = Service::new(scratch.db().clone(), Config::read(|_| None).unwrap());
  let ground = ground_over(home.path(), &service);

  repository(scratch.db(), "repo", &base, &[]).await;
  git(&["-C", &base, "switch", "-q", "main"]);
  commit_file(&base, "m.txt", "from main\n");
  commit_file(&base, "b.txt", "bee\nmain too\n");
  git(&["-C", &base, "switch", "-q", "work/5"]);
  git(&["-C", &base, "rebase", "-q", "main"]);
  commit_file(&base, "c.txt", "after\n");
  git(&["-C", &base, "switch", "-q", "main"]);

  let read = since(&ground, &[("repo", &judged)]).await;
  let diff = read[0].since.as_ref().unwrap();

  assert!(diff.diff.contains("+after") && diff.diff.contains("c.txt"), "{}", diff.diff);
  assert!(!diff.diff.contains("m.txt") && !diff.diff.contains("main too"), "{}", diff.diff);
  assert!(!diff.diff.contains("a.txt"), "{}", diff.diff);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_file_the_rebase_conflicted_on_is_given_whole_without_conflict_markers() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let (base, judged) = judged_base(home.path());
  let service = Service::new(scratch.db().clone(), Config::read(|_| None).unwrap());
  let ground = ground_over(home.path(), &service);

  repository(scratch.db(), "repo", &base, &[]).await;
  git(&["-C", &base, "switch", "-q", "main"]);
  commit_file(&base, "a.txt", "one\nmain two\nthree\n");
  commit_file(&base, "m.txt", "from main\n");
  git(&["-C", &base, "switch", "-q", "work/5"]);

  let rebased = std::process::Command::new("git")
    .args(["-C", &base, "rebase", "main"])
    .output()
    .unwrap();

  assert!(!rebased.status.success(), "the rebase conflicts");
  std::fs::write(std::path::Path::new(&base).join("a.txt"), "one\nresolved\nthree\n").unwrap();
  git(&["-C", &base, "add", "a.txt"]);
  git(&["-C", &base, "-c", "core.editor=true", "rebase", "--continue"]);
  commit_file(&base, "b.txt", "bee\nlater\n");
  git(&["-C", &base, "switch", "-q", "main"]);

  let read = since(&ground, &[("repo", &judged)]).await;
  let diff = read[0].since.as_ref().unwrap();

  assert_eq!(diff.conflicted, ["a.txt"]);
  assert!(diff.diff.contains("+resolved") && diff.diff.contains("-main two"), "{}", diff.diff);
  assert!(diff.diff.contains("+later"), "{}", diff.diff);
  assert!(!diff.diff.contains("<<<<<<<") && !diff.diff.contains(">>>>>>>"), "{}", diff.diff);
  assert!(!diff.diff.contains("m.txt"), "{}", diff.diff);
}

#[tokio::test(flavor = "multi_thread")]
async fn undoing_a_judged_change_shows_in_the_change_since() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let (base, judged) = judged_base(home.path());
  let service = Service::new(scratch.db().clone(), Config::read(|_| None).unwrap());
  let ground = ground_over(home.path(), &service);

  repository(scratch.db(), "repo", &base, &[]).await;
  commit_file(&base, "a.txt", "one\ntwo\nthree\n");
  git(&["-C", &base, "switch", "-q", "main"]);

  let read = since(&ground, &[("repo", &judged)]).await;
  let diff = read[0].since.as_ref().unwrap();

  assert!(diff.diff.contains("-TWO") && diff.diff.contains("+two"), "{}", diff.diff);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_repository_the_judgement_did_not_name_is_new_and_a_declared_name_finds_its_commit() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let (base, judged) = judged_base(home.path());
  let service = Service::new(scratch.db().clone(), Config::read(|_| None).unwrap());
  let ground = ground_over(home.path(), &service);

  repository(scratch.db(), "repo", &base, &[]).await;
  git(&["-C", &base, "switch", "-q", "main"]);

  let read = since(&ground, &[]).await;
  let diff = read[0].since.as_ref().unwrap();

  assert!(diff.fresh && diff.diff.contains("+TWO"), "{}", diff.diff);

  std::fs::write(std::path::Path::new(&base).join("testbed.toml"), "name = \"declared\"\n").unwrap();

  let read = since(&ground, &[("declared", &judged)]).await;
  let diff = read[0].since.as_ref().unwrap();

  assert!(!diff.fresh && diff.diff.is_empty(), "{}", diff.diff);
  assert!(since(&ground, &[("repo", &judged)]).await[0].since.as_ref().unwrap().fresh);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_judged_commit_git_cannot_read_leaves_the_repository_without_a_change_since() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let (base, _) = judged_base(home.path());
  let service = Service::new(scratch.db().clone(), Config::read(|_| None).unwrap());
  let ground = ground_over(home.path(), &service);

  repository(scratch.db(), "repo", &base, &[]).await;
  git(&["-C", &base, "switch", "-q", "main"]);

  let read = since(&ground, &[("repo", "0123456789abcdef0123456789abcdef01234567")]).await;

  assert!(read[0].since.is_none());
}
