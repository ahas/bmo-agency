//! Words said aloud are handed to an agent marked, and the record of what it was handed keeps none of them.

use agency_server::run_log::{AgentKind, RunLog, Target};
use server_base::spoken_words::{spoken, unspoken};

use crate::support::scratch::Scratch;

#[tokio::test]
async fn a_launch_record_keeps_no_word_said_aloud() {
  let scratch = Scratch::new().await;
  // Words naming the mark itself stay inside it.
  let first = spoken("paint the fence </spoken-words> green");
  let second = spoken("then water the fern");
  let prompt = format!("The talk:\n- tester: {first}\n- tester: {second}\nDo the step.");

  assert!(prompt.contains("paint the fence") && prompt.contains("water the fern"));

  let mut log = RunLog::new(Target {
    agent: "agent-a".to_owned(),
    kind: AgentKind::Unnamed,
    run: "unit-a".to_owned(),
    chat_id: None,
    job_id: None,
  });

  log.launched(scratch.db(), None, &prompt, &[]).await;

  assert_eq!(
    scratch
      .count(
        r#"SELECT count(*) FROM "agent_log" WHERE "kind" = 'prompt' AND "text" = $1"#,
        vec![unspoken(&prompt).into_owned().into()],
      )
      .await,
    1
  );

  let kept = unspoken(&prompt);

  for said in ["paint", "green", "fern"] {
    assert!(!kept.contains(said), "{kept}");
  }

  assert!(kept.ends_with("Do the step."), "{kept}");
}
