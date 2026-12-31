//! The browser mark of a job's send in the store: written, counted by commands judged side by side, written anew
//! by the next send and gone with the job.

use agency_server::queue::job_browser::{Counts, GivenBack, begin, forget, read, take};

use crate::support::scratch::Scratch;

#[tokio::test]
async fn a_send_counts_its_looks_and_the_next_send_begins_with_none() {
  let scratch = Scratch::new().await;
  let db = scratch.db();
  let file = vec!["tests/browser/sign-in.test.ts".to_owned()];

  let none = GivenBack::new();
  let count = || take(db, 7, None, &file, &none, 2);

  count().await.unwrap();
  assert_eq!(read(db, 7).await.unwrap(), None);

  begin(db, 7, Some((2, 3))).await.unwrap();
  let (first, second) = tokio::join!(count(), count());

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

#[tokio::test]
async fn looks_judged_side_by_side_never_pass_the_limit_and_one_given_back_lets_one_more_through() {
  let scratch = Scratch::new().await;
  let db = scratch.db();
  let file = vec!["tests/browser/sign-in.test.ts".to_owned()];
  let none = GivenBack::new();

  begin(db, 8, None).await.unwrap();
  let taken = tokio::join!(
    take(db, 8, Some("a"), &file, &none, 2),
    take(db, 8, Some("b"), &file, &none, 2),
    take(db, 8, Some("c"), &file, &none, 2),
  );
  let refused = [taken.0, taken.1, taken.2].into_iter().filter_map(|past| past.unwrap()).count();

  assert_eq!(refused, 1);

  // Whichever two were let through, one of them never started.
  let mark = read(db, 8).await.unwrap().unwrap();
  let unrun = mark.calls.keys().next().unwrap().clone();
  let back = GivenBack::from([(unrun, Counts::from([(file[0].clone(), 1)]))]);

  assert_eq!(take(db, 8, Some("d"), &file, &back, 2).await.unwrap(), None);
  assert_eq!(take(db, 8, Some("e"), &file, &back, 2).await.unwrap(), Some(file[0].clone()));

  begin(db, 8, None).await.unwrap();
  let mark = read(db, 8).await.unwrap().unwrap();

  assert!(mark.calls.is_empty());
  assert_eq!(mark.run_count(&file[0]), 0);
}
