use agency_server::control::supervisor_settings::*;
use policy::supervisors::GENERATION;
use serde_json::json;

use crate::support::rows::supervisor;
use crate::support::scratch::Scratch;

#[tokio::test]
async fn the_live_talk_starts_off_and_a_save_switches_it_alone() {
  let scratch = Scratch::new().await;

  supervisor(scratch.db(), "supervisor-a", &[]).await;

  assert!(!Settings::of(scratch.db(), "supervisor-a").await.unwrap().live_on);

  let on = json!({ "agent": "supervisor-a", "liveOn": true });
  let resets = saved(scratch.db(), &on, "tester").await.unwrap();

  assert!(!resets, "no session starts afresh over the live talk");
  assert!(Settings::of(scratch.db(), "supervisor-a").await.unwrap().live_on);
  assert_eq!(
    saved(scratch.db(), &json!({ "agent": "supervisor-a", "liveOn": 1 }), "tester")
      .await
      .unwrap_err(),
    "The live talk switch is on or off."
  );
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
  let resets = saved(scratch.db(), &change, "tester").await.unwrap();

  assert!(!resets, "no session starts afresh over the live talk");

  let other = json!({ "agent": "supervisor-a", "brainOn": false });

  saved(scratch.db(), &other, "tester").await.unwrap();

  let held = Settings::of(scratch.db(), "supervisor-a").await.unwrap();

  assert_eq!((held.live_hearing, held.live_voice), (Some(3), Some(4)));
  assert_eq!((held.silence_ms(), held.patience_ms()), (3000, 10000));

  let cleared = json!({
    "agent": "supervisor-a", "liveHearing": null, "liveVoice": null, "liveSilenceMs": null, "livePatienceMs": null
  });

  saved(scratch.db(), &cleared, "tester").await.unwrap();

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
    saved(scratch.db(), &change, "tester").await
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
  assert!(save(json!({ "liveSilenceMs": 1201 })).await.is_err(), "over the default patience");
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
