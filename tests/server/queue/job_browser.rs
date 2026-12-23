//! The browser mark of a job's send in the store: written, counted by commands judged side by side, written anew
//! by the next send and gone with the job.

use agency_server::queue::job_browser::{begin, count, forget, read};

use crate::support::scratch::Scratch;

#[tokio::test]
async fn a_send_counts_its_looks_and_the_next_send_begins_with_none() {
  let scratch = Scratch::new().await;
  let db = scratch.db();
  let file = vec!["tests/browser/sign-in.test.ts".to_owned()];

  count(db, 7, &file).await.unwrap();
  assert_eq!(read(db, 7).await.unwrap(), None);

  begin(db, 7, Some((2, 3))).await.unwrap();
  let (first, second) = tokio::join!(count(db, 7, &file), count(db, 7, &file));

  first.unwrap();
  second.unwrap();

  let mark = read(db, 7).await.unwrap().unwrap();

  assert!(mark.middle());
  assert_eq!(mark.run_count(&file[0]), 2);

  begin(db, 7, Some((3, 3))).await.unwrap();
  let mark = read(db, 7).await.unwrap().unwrap();

  assert!(!mark.middle());
  assert_eq!(mark.run_count(&file[0]), 0);

  forget(db, 7).await.unwrap();
  assert_eq!(read(db, 7).await.unwrap(), None);
}
