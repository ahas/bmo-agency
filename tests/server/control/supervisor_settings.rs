use agency_server::control::supervisor_settings::*;
use policy::supervisors::GENERATION;
use serde_json::json;
use std::path::Path;

use crate::support::rows::{OWNER, supervisor};
use crate::support::scratch::Scratch;

#[tokio::test]
async fn the_live_talk_starts_off_and_a_save_takes_an_offered_registration_alone() {
  let scratch = Scratch::new().await;

  supervisor(scratch.db(), "supervisor-a", &[]).await;
  scratch
    .run(
      r#"INSERT INTO "registered_models" ("name", "label", "model", "context_tokens", "answer_tokens",
           "thinking", "walked", "added_at", "keeps_research")
         VALUES ('talker', 'Talker', 'talker-model', 8192, 512, 0, 0, 1, 0)"#,
      vec![],
    )
    .await;
  scratch
    .run(
      r#"INSERT INTO "registered_model_addresses" ("registration", "node", "url", "position")
         VALUES ('talker', 'node-a', 'http://model.invalid/v1', 0)"#,
      vec![],
    )
    .await;

  let held = Settings::of(scratch.db(), "supervisor-a").await.unwrap();

  assert!(!held.live_on);
  assert_eq!(held.live_model, None);
  assert!(!held.live_recent_on);

  let alone = json!({ "agent": "supervisor-a", "liveOn": true, "liveModel": null });

  saved(scratch.db(), Path::new("/nonexistent"), &alone, "tester").await.unwrap();

  let held = Settings::of(scratch.db(), "supervisor-a").await.unwrap();

  assert!(held.live_on, "on with no model of its own");
  assert_eq!(held.live_model, None);

  let change = json!({ "agent": "supervisor-a", "liveModel": "talker", "liveRecentOn": true });
  let resets = saved(scratch.db(), Path::new("/nonexistent"), &change, "tester").await.unwrap();
  let held = Settings::of(scratch.db(), "supervisor-a").await.unwrap();

  assert!(!resets, "no session starts afresh over the live talk");
  assert_eq!(held.live_model.as_deref(), Some("talker"));
  assert!(held.live_recent_on);

  for (change, refusal) in [
    (
      json!({ "agent": "supervisor-a", "liveModel": "nobody" }),
      "The live talk model is null, an offered registration or a model of the supervisor's provider.",
    ),
    (json!({ "agent": "supervisor-a", "liveOn": 1 }), "The live talk switch is on or off."),
    (
      json!({ "agent": "supervisor-a", "liveRecentOn": "yes" }),
      "The live talk's recent messages switch is on or off.",
    ),
  ] {
    assert_eq!(
      saved(scratch.db(), Path::new("/nonexistent"), &change, "tester").await.unwrap_err(),
      refusal
    );
  }

  saved(
    scratch.db(),
    Path::new("/nonexistent"),
    &json!({ "agent": "supervisor-a", "brainOn": false }),
    "tester",
  )
  .await
  .unwrap();
  assert_eq!(
    Settings::of(scratch.db(), "supervisor-a").await.unwrap().live_model.as_deref(),
    Some("talker"),
    "a save naming other settings leaves this one"
  );

  saved(
    scratch.db(),
    Path::new("/nonexistent"),
    &json!({ "agent": "supervisor-a", "liveModel": null }),
    "tester",
  )
  .await
  .unwrap();
  assert_eq!(Settings::of(scratch.db(), "supervisor-a").await.unwrap().live_model, None);
}

#[tokio::test]
async fn a_member_of_the_supervisor_s_provider_is_taken_only_where_its_owner_holds_it() {
  let scratch = Scratch::new().await;
  let data = tempfile::tempdir().unwrap();

  supervisor(scratch.db(), "supervisor-a", &[]).await;
  crate::support::members::write(
    data.path(),
    &[
      ("claude-a", "anthropic", Some(OWNER)),
      ("claude-b", "anthropic", Some(OWNER + 1)),
      ("ds-a", "deepseek", Some(OWNER)),
    ],
  );

  let take = |model: &str| json!({ "agent": "supervisor-a", "liveModel": model });

  saved(scratch.db(), data.path(), &take("claude-a"), "tester").await.unwrap();
  assert_eq!(
    Settings::of(scratch.db(), "supervisor-a").await.unwrap().live_model.as_deref(),
    Some("claude-a")
  );

  for refused in ["claude-b", "ds-a"] {
    assert!(saved(scratch.db(), data.path(), &take(refused), "tester").await.is_err(), "{refused}");
  }

  let pinned = json!({ "agent": "supervisor-a", "registration": "claude-a" });

  assert!(saved(scratch.db(), data.path(), &pinned, "tester").await.is_err(), "a member is no pin");
}

#[tokio::test]
async fn the_live_talk_s_registrations_and_waits_are_kept_as_saved_and_cleared_by_null() {
  let scratch = Scratch::new().await;

  supervisor(scratch.db(), "supervisor-a", &[]).await;

  let held = Settings::of(scratch.db(), "supervisor-a").await.unwrap();

  assert_eq!((held.live_hearing, held.live_voice), (None, None));
  assert_eq!((held.silence_ms(), held.patience_ms()), (300, 2000));

  let change = json!({
    "agent": "supervisor-a", "liveHearing": 3, "liveVoice": 4, "liveSilenceMs": 3000, "livePatienceMs": 10000
  });
  let resets = saved(scratch.db(), Path::new("/nonexistent"), &change, "tester").await.unwrap();

  assert!(!resets, "no session starts afresh over the live talk");

  let other = json!({ "agent": "supervisor-a", "brainOn": false });

  saved(scratch.db(), Path::new("/nonexistent"), &other, "tester").await.unwrap();

  let held = Settings::of(scratch.db(), "supervisor-a").await.unwrap();

  assert_eq!((held.live_hearing, held.live_voice), (Some(3), Some(4)));
  assert_eq!((held.silence_ms(), held.patience_ms()), (3000, 10000));

  let cleared = json!({
    "agent": "supervisor-a", "liveHearing": null, "liveVoice": null, "liveSilenceMs": null, "livePatienceMs": null
  });

  saved(scratch.db(), Path::new("/nonexistent"), &cleared, "tester").await.unwrap();

  let held = Settings::of(scratch.db(), "supervisor-a").await.unwrap();

  assert_eq!((held.live_hearing, held.live_voice), (None, None));
  assert_eq!((held.silence_ms(), held.patience_ms()), (300, 2000));
}

#[tokio::test]
async fn a_live_wait_out_of_bounds_or_out_of_order_is_refused() {
  let scratch = Scratch::new().await;

  supervisor(scratch.db(), "supervisor-a", &[]).await;

  let save = async |mut change: serde_json::Value| {
    change["agent"] = json!("supervisor-a");
    saved(scratch.db(), Path::new("/nonexistent"), &change, "tester").await
  };

  for bad in [json!(0), json!("3"), json!(1.5)] {
    for field in ["liveHearing", "liveVoice"] {
      assert!(save(json!({ field: bad })).await.is_err(), "{field} {bad}");
    }
  }

  for (field, out) in [("liveSilenceMs", [299, 3001]), ("livePatienceMs", [599, 10001])] {
    for bad in [json!(out[0]), json!(out[1]), json!(700.5), json!("700")] {
      assert!(save(json!({ field: bad })).await.is_err(), "{field} {bad}");
    }
  }

  save(json!({ "liveSilenceMs": 300, "livePatienceMs": 600 })).await.unwrap();
  assert_eq!(
    save(json!({ "liveSilenceMs": 601 })).await.unwrap_err(),
    "The live talk's wait for an unfinished line, 600 ms, cannot be shorter than for a finished one, 601 ms."
  );
  save(json!({ "liveSilenceMs": 600 })).await.unwrap();
  save(json!({ "liveSilenceMs": 2500, "livePatienceMs": 2500 })).await.unwrap();
  assert!(
    save(json!({ "livePatienceMs": null })).await.is_err(),
    "the default is under the held silence"
  );
  save(json!({ "liveSilenceMs": null, "livePatienceMs": null })).await.unwrap();
  assert!(save(json!({ "liveSilenceMs": 2001 })).await.is_err(), "over the default patience");
}

#[test]
fn a_generation_value_outside_its_bounds_is_refused() {
  let setting = |name: &str| GENERATION.setting(name).unwrap();

  assert_eq!(generation_refusal(setting("temperature"), &json!(0.9), None), None);
  assert!(generation_refusal(setting("top_p"), &json!(0), None).is_some());
  assert!(generation_refusal(setting("top_k"), &json!(2.5), None).is_some());
  assert!(generation_refusal(setting("seed"), &json!(-1), None).is_some());
  assert!(generation_refusal(setting("max_tokens"), &json!(4_096), Some(4_096)).is_some());
  assert!(generation_refusal(setting("repeat_last_n"), &json!("many"), None).is_some());
  assert_eq!(generation_refusal(setting("preserve_thinking"), &json!(false), None), None);
  assert!(generation_refusal(setting("preserve_thinking"), &json!(0), None).is_some());
  assert!(generation_refusal(setting("temperature"), &json!(true), None).is_some());
}

#[test]
fn a_switch_is_shown_with_no_bounds() {
  let shown = generation_settings(None);
  let switch = shown.iter().find(|one| one["name"] == "preserve_thinking").unwrap();

  assert_eq!(switch, &json!({ "name": "preserve_thinking", "switch": true, "template": true }));
}

#[test]
fn the_answer_ceiling_s_bound_is_the_window_s() {
  let shown = generation_settings(Some(8_192));
  let ceiling = shown.iter().find(|one| one["name"] == "max_tokens").unwrap();

  assert_eq!(ceiling["max"], json!(8_191.0));
  assert_eq!(ceiling["whole"], json!(true));
  assert!(shown.iter().find(|one| one["name"] == "temperature").unwrap().get("whole").is_none());
}
