//! The shells jobs left running past their ends, asked of the front by a caller outside its process.

use agency_server::run_groups::{KeptShell, keep};
use agent_host::identity::ProcessIdentity;
use bmo_agency_client::{AgencyClient, KeptRun, ListKeptRunsQuery};

use crate::support::access::{self, TOKEN};
use crate::support::scratch::Scratch;

fn shell(run: &str, task: &str, kept_at: i64, process: ProcessIdentity) -> KeptShell {
  KeptShell {
    job: 12,
    run: run.into(),
    task: task.into(),
    command: "make all".into(),
    description: Some("the build".into()),
    backgrounded_at: 500,
    kept_at,
    processes: vec![process],
    output: format!("/scratch/tasks/{task}.output"),
    log: None,
    cwd: "/scratch".into(),
    group: None,
  }
}

#[tokio::test(flavor = "multi_thread")]
async fn each_kept_shell_is_told_with_whether_it_still_runs_and_one_run_s_alone_where_named() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let (ground, _stub) = access::ground(&scratch, home.path()).await;
  let data = ground.roots.data.clone();
  let port = access::front(ground).await;
  let client = AgencyClient::new(&format!("http://127.0.0.1:{port}"), TOKEN).unwrap();
  let running = ProcessIdentity::of(std::process::id() as i32).unwrap();
  let ended = ProcessIdentity {
    birth: "0".into(),
    ..running.clone()
  };

  keep(&data, "later", &[shell("second", "t2", 900, ended)]).unwrap();
  keep(&data, "earlier", &[shell("first", "t1", 800, running.clone())]).unwrap();

  let all = client.list_kept_runs(&ListKeptRunsQuery::default()).await.unwrap().items;

  assert_eq!(
    all.iter().map(|run| (run.run.as_str(), run.running)).collect::<Vec<_>>(),
    [("first", true), ("second", false)]
  );
  assert_eq!(
    all[0],
    KeptRun {
      run: "first".into(),
      job: 12,
      task: "t1".into(),
      command: "make all".into(),
      description: Some("the build".into()),
      backgrounded_at: 500,
      kept_at: 800,
      pid: Some(running.pid),
      running: true,
      output: "/scratch/tasks/t1.output".into(),
      log: None,
    }
  );

  let named = ListKeptRunsQuery {
    run: Some("second".into()),
  };

  assert_eq!(client.list_kept_runs(&named).await.unwrap().items, all[1..]);
}
