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
use serde_json::Value;
use tokio::net::TcpListener;

use crate::support::git::{at, git};
use crate::support::peers::stand;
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

async fn call(port: u16, method: reqwest::Method, path: &str) -> (u16, Value) {
  let answer = reqwest::Client::new()
    .request(method, format!("http://127.0.0.1:{port}{path}"))
    .bearer_auth(TOKEN)
    .send()
    .await
    .unwrap();

  (answer.status().as_u16(), answer.json().await.unwrap_or(Value::Null))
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
  repository(scratch.db(), "repo", &at(&base), &[]).await;
  job(&scratch, 1, 7, "running").await;
  job(&scratch, 2, 8, "running").await;

  let port = front(&scratch, home.path()).await;
  let (status, workspace) = call(port, reqwest::Method::GET, "/items/7/workspace").await;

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
    (&"repo".into(), &1.into(), &0.into())
  );
  assert_eq!(branch["files"][0]["path"], "file.txt", "{branch}");
  assert!(branch["patch"].as_str().unwrap().contains("+seven"), "{branch}");
  assert_eq!(workspace["overlaps"][0]["items"], serde_json::json!([7, 8]), "{workspace}");
  assert_eq!(workspace["overlaps"][0]["clash"], serde_json::json!(["file.txt"]), "{workspace}");

  let (status, overlaps) = call(port, reqwest::Method::GET, "/workspace-overlaps").await;

  assert_eq!((status, overlaps["overlaps"].as_array().map(Vec::len)), (200, Some(1)), "{overlaps}");

  let (status, refused) = call(port, reqwest::Method::POST, "/items/7/workspace/clean").await;

  assert_eq!((status, refused["code"].as_str()), (409, Some("job-at-work")), "{refused}");

  // Item 9's branch holds nothing main lacks and no job of it works: the clean deletes it, and an open branch is
  // kept.
  let (status, cleaned) = call(port, reqwest::Method::POST, "/items/9/workspace/clean").await;

  assert_eq!(status, 200, "{cleaned}");
  assert_eq!(cleaned["lines"].as_array().map(Vec::len), Some(1), "{cleaned}");
  assert!(git(&["-C", &at(&base), "branch", "--list", "work/9"]).is_empty());

  scratch.run(r#"UPDATE "jobs" SET "state" = 'ended'"#, vec![]).await;

  let (status, cleaned) = call(port, reqwest::Method::POST, "/items/7/workspace/clean").await;

  assert_eq!(status, 200, "{cleaned}");
  assert_eq!(
    git(&["-C", &at(&base), "branch", "--list", "work/7"]),
    "work/7",
    "work main lacks is kept"
  );
}

// Two items at work whose changes to one file git cannot merge are told to the later one's orderer once for that
// file.
#[tokio::test(flavor = "multi_thread")]
async fn a_clashing_overlap_is_told_to_the_orderer_once_for_each_set_of_files() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let base = home.path().join("repo");
  let (_peers, vars) = stand().await;
  let service = Service::new(scratch.db().clone(), Config::read(|_| None).unwrap());
  let env = [
    ("HOME".to_owned(), home.path().to_string_lossy().into_owned()),
    ("PATH".to_owned(), "/usr/bin:/bin".to_owned()),
  ]
  .into_iter()
  .chain(vars);
  let ground = Ground::new(&service, &Machine::with_env(env, home.path().join("data")), None);

  git(&["init", "-q", "-b", "main", &at(&base)]);
  std::fs::write(base.join("file.txt"), "one\n").unwrap();
  git(&["-C", &at(&base), "add", "file.txt"]);
  git(&["-C", &at(&base), "commit", "-q", "-m", "start"]);
  branch_writing(&at(&base), "work/7", "seven\n");
  branch_writing(&at(&base), "work/8", "eight\n");
  repository(scratch.db(), "repo", &at(&base), &[]).await;
  job(&scratch, 1, 7, "running").await;
  job(&scratch, 2, 8, "running").await;

  agency_server::places::workspace::tell_overlaps(&ground).await.unwrap();
  agency_server::places::workspace::tell_overlaps(&ground).await.unwrap();

  let owed = agency_server::outbox::owed(scratch.db(), "workspace-overlap-").await.unwrap();

  assert_eq!(owed.keys().collect::<Vec<_>>(), ["7:8"], "told once");
}

// Two items at work changing different parts of one file merge cleanly and are told to no one.
#[tokio::test(flavor = "multi_thread")]
async fn a_cleanly_merging_overlap_is_told_to_no_one() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let base = home.path().join("repo");
  let (_peers, vars) = stand().await;
  let service = Service::new(scratch.db().clone(), Config::read(|_| None).unwrap());
  let env = [
    ("HOME".to_owned(), home.path().to_string_lossy().into_owned()),
    ("PATH".to_owned(), "/usr/bin:/bin".to_owned()),
  ]
  .into_iter()
  .chain(vars);
  let ground = Ground::new(&service, &Machine::with_env(env, home.path().join("data")), None);

  git(&["init", "-q", "-b", "main", &at(&base)]);
  let lines = |first: &str, last: &str| format!("{first}\n2\n3\n4\n5\n6\n7\n8\n{last}\n");

  std::fs::write(base.join("file.txt"), lines("1", "9")).unwrap();
  git(&["-C", &at(&base), "add", "file.txt"]);
  git(&["-C", &at(&base), "commit", "-q", "-m", "start"]);
  branch_writing(&at(&base), "work/7", &lines("seven", "9"));
  branch_writing(&at(&base), "work/8", &lines("1", "eight"));
  repository(scratch.db(), "repo", &at(&base), &[]).await;
  job(&scratch, 1, 7, "running").await;
  job(&scratch, 2, 8, "running").await;

  agency_server::places::workspace::tell_overlaps(&ground).await.unwrap();
  agency_server::places::workspace::tell_overlaps(&ground).await.unwrap();

  let owed = agency_server::outbox::owed(scratch.db(), "workspace-overlap-").await.unwrap();

  assert!(owed.is_empty(), "{owed:?}");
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
