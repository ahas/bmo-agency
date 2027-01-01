use agency_server::control::supervisor_settings::*;
use bmo_agency_client::LiveRoad;
use policy::chat_line::TalkDuty;
use policy::control_words::CONTROL_WORDS;
use policy::fill_marks;
use policy::supervisors::GENERATION;
use serde_json::json;
use store::run;

use crate::support::grounds;
use crate::support::plugged::every_service;
use crate::support::rows::supervisor;
use crate::support::scratch::Scratch;
use crate::support::standing;

#[tokio::test]
async fn the_live_talk_starts_off_and_a_save_switches_it_alone() {
  let scratch = Scratch::new().await;

  supervisor(scratch.db(), "supervisor-a", &[]).await;

  assert!(!Settings::of(scratch.db(), "supervisor-a").await.unwrap().live_on);

  let on = json!({ "agent": "supervisor-a", "liveOn": true });
  let resets = saved(scratch.db(), &every_service(), &on, "tester").await.unwrap();

  assert!(!resets, "no session starts afresh over the live talk");
  assert!(Settings::of(scratch.db(), "supervisor-a").await.unwrap().live_on);
  assert_eq!(
    saved(
      scratch.db(),
      &every_service(),
      &json!({ "agent": "supervisor-a", "liveOn": 1 }),
      "tester"
    )
    .await
    .unwrap_err(),
    "The live talk switch is on or off."
  );
}

#[tokio::test]
async fn a_save_naming_the_live_talk_review_is_refused_as_no_field_of_a_supervisors() {
  let scratch = Scratch::new().await;

  supervisor(scratch.db(), "supervisor-a", &[]).await;

  let change = json!({ "agent": "supervisor-a", "liveReview": true });

  assert_eq!(
    saved(scratch.db(), &every_service(), &change, "tester").await.unwrap_err(),
    fill_marks(&CONTROL_WORDS.supervisors.not_field, &[("field", "liveReview")])
  );
}

#[tokio::test]
async fn how_forward_it_is_in_a_talk_of_several_reads_as_asked_until_saved_and_takes_three_words() {
  let scratch = Scratch::new().await;

  supervisor(scratch.db(), "supervisor-a", &[]).await;

  let held =
    async || Settings::of(scratch.db(), "supervisor-a").await.unwrap().live_forwardness().to_owned();
  let save = async |mut change: serde_json::Value| {
    change["agent"] = json!("supervisor-a");
    saved(scratch.db(), &every_service(), &change, "tester").await
  };

  assert_eq!(held().await, "asked");

  for word in ["pauses", "free", "asked"] {
    assert!(
      !save(json!({ "liveForwardness": word })).await.unwrap(),
      "no session starts afresh over how forward it is"
    );
    save(json!({ "liveOn": true })).await.unwrap();
    assert_eq!(held().await, word);
  }

  save(json!({ "liveForwardness": "free" })).await.unwrap();
  save(json!({ "liveForwardness": null })).await.unwrap();
  assert_eq!(held().await, "asked");

  for refused in [json!("always"), json!(true)] {
    assert_eq!(
      save(json!({ "liveForwardness": refused })).await.unwrap_err(),
      r#"The participation level in a talk of several is null, "asked", "pauses" or "free"."#
    );
  }
}

#[tokio::test]
async fn who_answers_a_live_talk_reads_as_a_separate_session_until_saved_and_starts_no_session() {
  let scratch = Scratch::new().await;

  supervisor(scratch.db(), "supervisor-a", &[]).await;

  let held = async || {
    let held = Settings::of(scratch.db(), "supervisor-a").await.unwrap();

    (held.answers_live().to_owned(), held.live_road.clone(), held.live_exchange())
  };
  let save = async |mut change: serde_json::Value| {
    change["agent"] = json!("supervisor-a");
    saved(scratch.db(), &every_service(), &change, "tester").await
  };

  assert_eq!(held().await, ("separate".to_owned(), None, true));

  // The part each session takes in the talk, which picks the rules it is given.
  let duties = async || {
    let held = Settings::of(scratch.db(), "supervisor-a").await.unwrap();

    ["supervisor-a", "own-5_supervisor-a", "live-5_supervisor-a"].map(|place| held.talk_duty(place))
  };

  assert_eq!(duties().await, [TalkDuty::Beside, TalkDuty::Beside, TalkDuty::Apart]);

  let change = json!({
    "liveAnswer": "working",
    "liveRoad": { "provider": "provider-a", "model": "model-a" },
    "liveExchange": false
  });

  assert!(!save(change).await.unwrap(), "no session starts afresh over the live talk");

  let road = LiveRoad {
    provider: "provider-a".to_owned(),
    model: "model-a".to_owned(),
  };

  assert_eq!(held().await, ("working".to_owned(), Some(road), false));
  assert_eq!(duties().await, [TalkDuty::Working, TalkDuty::Working, TalkDuty::Apart]);

  save(json!({ "liveAnswer": null, "liveRoad": null, "liveExchange": null }))
    .await
    .unwrap();
  assert_eq!(held().await, ("separate".to_owned(), None, true));

  for (change, refusal) in [
    (
      json!({ "liveAnswer": "both" }),
      "The live talk is answered by null, \"separate\" or \"working\".",
    ),
    (
      json!({ "liveRoad": { "provider": "provider-a" } }),
      "The live talk's road is null or a provider and a model.",
    ),
    (
      json!({ "liveRoad": { "provider": "provider-a", "model": "model-a", "effort": "high" } }),
      "The live talk's road is null or a provider and a model.",
    ),
    (
      json!({ "liveExchange": 1 }),
      "The exchange between the live talk's two sessions is null, on or off.",
    ),
  ] {
    assert_eq!(save(change).await.unwrap_err(), refusal);
  }

  assert_eq!(held().await, ("separate".to_owned(), None, true));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_live_road_no_supervisor_could_run_on_is_refused_and_one_it_could_is_listed() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let data = home.path().join("data");

  std::fs::create_dir_all(&data).unwrap();
  grounds::deepseek_road(home.path());

  let server = standing::stand_server(home.path(), &data, &scratch.address(), "secret");

  supervisor(
    scratch.db(),
    "supervisor-a",
    &[("provider", "deepseek".into()), ("model", "deepseek-flash".into())],
  )
  .await;

  let asked = async |method: reqwest::Method, path: &str, body: serde_json::Value| {
    let answer = reqwest::Client::new()
      .request(method, format!("http://127.0.0.1:{}{path}", server.port))
      .bearer_auth("secret")
      .json(&body)
      .send()
      .await
      .unwrap();

    (answer.status().as_u16(), answer.json::<serde_json::Value>().await.unwrap())
  };
  let settings = "/supervisors/supervisor-a/settings";
  let unknown = json!({ "liveRoad": { "provider": "nobody", "model": "model-a" } });
  let (status, refused) = asked(reqwest::Method::PATCH, settings, unknown).await;

  assert_eq!((status >= 400, refused["field"].as_str()), (true, Some("liveRoad")), "{refused}");

  let chosen = json!({ "liveRoad": { "provider": "deepseek", "model": "deepseek-flash" } });
  let (status, answered) = asked(reqwest::Method::PATCH, settings, chosen).await;

  assert_eq!(status, 200, "{answered}");

  let (_, listed) = asked(reqwest::Method::GET, "/supervisors", serde_json::Value::Null).await;
  let held = listed["items"]
    .as_array()
    .unwrap()
    .iter()
    .find(|one| one["name"] == "supervisor-a")
    .unwrap_or_else(|| panic!("{listed}"));

  assert_eq!(
    (
      held["liveAnswer"].as_str(),
      held["liveExchange"].as_bool(),
      held["liveRoad"]["model"].as_str()
    ),
    (Some("separate"), Some(true), Some("deepseek-flash"))
  );
}

#[tokio::test]
async fn an_output_language_is_one_of_those_offered_kept_until_null_and_starts_no_session() {
  let scratch = Scratch::new().await;

  supervisor(scratch.db(), "supervisor-a", &[]).await;

  let languages = async || {
    let held = Settings::of(scratch.db(), "supervisor-a").await.unwrap();

    [held.message_language, held.voice_language, held.briefing_language]
  };
  let save = async |mut change: serde_json::Value| {
    change["agent"] = json!("supervisor-a");
    saved(scratch.db(), &every_service(), &change, "tester").await
  };

  assert_eq!(languages().await, [None, None, None]);

  let change = json!({ "messageLanguage": "ja", "voiceLanguage": "en", "briefingLanguage": "ko" });

  assert!(!save(change).await.unwrap(), "no session starts afresh over an output language");
  save(json!({ "liveOn": true })).await.unwrap();
  assert_eq!(languages().await, ["ja", "en", "ko"].map(|one| Some(one.to_owned())));

  save(json!({ "voiceLanguage": null })).await.unwrap();
  assert_eq!(languages().await, [Some("ja".to_owned()), None, Some("ko".to_owned())]);

  for (change, refusal) in [
    (
      json!({ "messageLanguage": "fr" }),
      "The messageLanguage setting is null or one of ko, en, ja, zh-CN.",
    ),
    (json!({ "voiceLanguage": "ja" }), "The voiceLanguage setting is null or one of ko, en."),
    (
      json!({ "briefingLanguage": 1 }),
      "The briefingLanguage setting is null or one of ko, en.",
    ),
  ] {
    assert_eq!(save(change).await.unwrap_err(), refusal);
  }

  assert_eq!(languages().await, [Some("ja".to_owned()), None, Some("ko".to_owned())]);
}

#[tokio::test]
async fn the_live_talk_s_registrations_and_waits_are_kept_as_saved_and_cleared_by_null() {
  let scratch = Scratch::new().await;

  supervisor(scratch.db(), "supervisor-a", &[]).await;

  let held = Settings::of(scratch.db(), "supervisor-a").await.unwrap();

  assert_eq!((held.live_hearing, held.live_voice), (None, None));
  assert_eq!((held.silence_ms(), held.patience_ms()), (300, 1200));

  let change = json!({
    "agent": "supervisor-a", "liveHearing": 3, "liveVoice": 4, "liveSilenceMs": 3000, "livePatienceMs": 10000
  });
  let resets = saved(scratch.db(), &every_service(), &change, "tester").await.unwrap();

  assert!(!resets, "no session starts afresh over the live talk");

  let other = json!({ "agent": "supervisor-a", "brainOn": false });

  saved(scratch.db(), &every_service(), &other, "tester").await.unwrap();

  let held = Settings::of(scratch.db(), "supervisor-a").await.unwrap();

  assert_eq!((held.live_hearing, held.live_voice), (Some(3), Some(4)));
  assert_eq!((held.silence_ms(), held.patience_ms()), (3000, 10000));

  let cleared = json!({
    "agent": "supervisor-a", "liveHearing": null, "liveVoice": null, "liveSilenceMs": null, "livePatienceMs": null
  });

  saved(scratch.db(), &every_service(), &cleared, "tester").await.unwrap();

  let held = Settings::of(scratch.db(), "supervisor-a").await.unwrap();

  assert_eq!((held.live_hearing, held.live_voice), (None, None));
  assert_eq!((held.silence_ms(), held.patience_ms()), (300, 1200));
}

#[tokio::test]
async fn a_live_wait_out_of_bounds_or_out_of_order_is_refused() {
  let scratch = Scratch::new().await;

  supervisor(scratch.db(), "supervisor-a", &[]).await;

  let save = async |mut change: serde_json::Value| {
    change["agent"] = json!("supervisor-a");
    saved(scratch.db(), &every_service(), &change, "tester").await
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

#[tokio::test]
async fn the_live_talk_session_s_settings_are_kept_as_saved_and_cleared_by_null() {
  let scratch = Scratch::new().await;

  supervisor(scratch.db(), "supervisor-a", &[]).await;

  let held = async || {
    let held = Settings::of(scratch.db(), "supervisor-a").await.unwrap();

    (held.live_effort, held.live_thinking, held.live_advisor)
  };
  let save = async |mut change: serde_json::Value| {
    change["agent"] = json!("supervisor-a");
    saved(scratch.db(), &every_service(), &change, "tester").await
  };

  assert_eq!(held().await, (None, None, None));

  let change = json!({ "liveEffort": "high", "liveThinking": false, "liveAdvisor": " model-a " });

  assert!(!save(change).await.unwrap(), "no session starts afresh over the live talk");
  save(json!({ "liveOn": true })).await.unwrap();
  assert_eq!(held().await, (Some("high".to_owned()), Some(false), Some("model-a".to_owned())));

  for (change, refusal) in [
    (
      json!({ "liveEffort": "most" }),
      "The live talk's effort is null or one of low, medium, high, xhigh, max.",
    ),
    (json!({ "liveThinking": 1 }), "The live talk's thinking is null, on or off."),
    (json!({ "liveAdvisor": true }), "The live talk's advisor is null or a model's name."),
  ] {
    assert_eq!(save(change).await.unwrap_err(), refusal);
  }

  save(json!({ "liveEffort": null, "liveThinking": null, "liveAdvisor": null }))
    .await
    .unwrap();
  assert_eq!(held().await, (None, None, None));
}

#[tokio::test(flavor = "multi_thread")]
async fn the_live_talk_session_takes_what_its_model_takes_and_nothing_of_the_supervisor_s_road() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let data = home.path().join("data");

  std::fs::create_dir_all(&data).unwrap();
  grounds::deepseek_road(home.path());

  let server = standing::stand_server(home.path(), &data, &scratch.address(), "secret");

  supervisor(
    scratch.db(),
    "supervisor-a",
    &[
      ("model", "claude-sonnet-4-6".into()),
      ("effort", "high".into()),
      ("thinking", "on".into()),
      ("advisor", "claude-opus-5-5".into()),
    ],
  )
  .await;

  let asked = async |method: reqwest::Method, path: &str, body: serde_json::Value| {
    let answer = reqwest::Client::new()
      .request(method, format!("http://127.0.0.1:{}{path}", server.port))
      .bearer_auth("secret")
      .json(&body)
      .send()
      .await
      .unwrap();

    (answer.status().as_u16(), answer.json::<serde_json::Value>().await.unwrap())
  };
  let settings = "/supervisors/supervisor-a/settings";
  let save = async |change: serde_json::Value| asked(reqwest::Method::PATCH, settings, change).await;
  let taken = async || {
    let (_, read) = asked(reqwest::Method::GET, settings, serde_json::Value::Null).await;

    read["liveTaken"].clone()
  };
  let fastest = |provider: &str, model: &str| json!({ "provider": provider, "model": model, "effort": "low", "thinking": false, "advisor": null });

  assert_eq!(taken().await, fastest("claude-code", "claude-sonnet-4-6"));

  let chosen = json!({ "liveEffort": "max", "liveThinking": true, "liveAdvisor": "claude-opus-5-5" });
  let (status, answered) = save(chosen).await;
  let as_chosen = json!({
    "provider": "claude-code", "model": "claude-sonnet-4-6",
    "effort": "max", "thinking": true, "advisor": "claude-opus-5-5"
  });

  assert_eq!((status, &answered["liveTaken"]), (200, &as_chosen), "{answered}");

  let (_, listed) = asked(reqwest::Method::GET, "/supervisors/supervisor-a", serde_json::Value::Null).await;

  assert_eq!(
    (&listed["liveEffort"], &listed["liveThinking"], &listed["liveAdvisor"]),
    (&json!("max"), &json!(true), &json!("claude-opus-5-5"))
  );

  let (status, refused) = save(json!({ "liveAdvisor": "claude-haiku-4-5" })).await;

  assert_eq!((status, refused["field"].as_str()), (400, Some("liveAdvisor")), "{refused}");

  // The supervisor moves to a model that takes neither what the settings name.
  run(
    scratch.db(),
    r#"UPDATE "supervisors" SET "provider" = 'openrouter', "model" = 'model-a', "effort" = NULL,
         "advisor" = NULL"#,
    vec![],
  )
  .await
  .unwrap();

  let mut kept = fastest("openrouter", "model-a");

  kept["thinking"] = json!(true);
  assert_eq!(taken().await, kept);

  for (change, field) in [
    (json!({ "liveThinking": false }), "liveEffort"),
    (json!({ "liveEffort": null }), "liveAdvisor"),
  ] {
    let (status, refused) = save(change).await;

    assert_eq!((status, refused["field"].as_str()), (400, Some(field)), "{refused}");
  }

  // A refused save writes nothing, and a road for the talk alone is saved as before.
  assert_eq!(taken().await, kept);

  let cleared = json!({
    "liveEffort": null, "liveThinking": null, "liveAdvisor": null,
    "liveRoad": { "provider": "deepseek", "model": "deepseek-flash" }
  });
  let (status, answered) = save(cleared).await;

  assert_eq!(
    (status, &answered["liveTaken"]),
    (200, &fastest("deepseek", "deepseek-flash")),
    "{answered}"
  );
}

#[tokio::test]
async fn a_save_refuses_a_wrong_value_by_its_own_words_and_keeps_a_persona_and_the_thinking_switch() {
  let scratch = Scratch::new().await;

  supervisor(scratch.db(), "supervisor-a", &[]).await;

  let save = async |mut change: serde_json::Value| {
    change["agent"] = json!("supervisor-a");
    saved(scratch.db(), &every_service(), &change, "tester").await
  };
  let words = &CONTROL_WORDS.supervisors;

  for (change, refusal) in [
    (json!({ "referenceOn": 1 }), &words.reference),
    (json!({ "brainOn": "on" }), &words.brain),
    (json!({ "thinking": "on" }), &words.thinking),
    (json!({ "registration": "no-such-registration" }), &words.registration),
  ] {
    assert_eq!(&save(change).await.unwrap_err(), refusal);
  }

  // The first wrong field of a save is the one it is refused for.
  assert_eq!(save(json!({ "brainOn": 1, "referenceOn": 1 })).await.unwrap_err(), words.reference);
  assert!(save(json!({ "persona": 7 })).await.is_err());
  assert!(
    save(json!({ "persona": "x".repeat(policy::supervisors::SUPERVISORS.persona_most + 1) }))
      .await
      .is_err()
  );

  save(json!({ "persona": "Speaks plainly.", "thinking": true })).await.unwrap();

  let held = async || {
    let row = store::one(
      scratch.db(),
      r#"SELECT "persona" FROM "supervisor_settings" WHERE "agent" = 'supervisor-a'"#,
      vec![],
    )
    .await
    .unwrap()
    .unwrap();

    row.try_get::<Option<String>>("", "persona").unwrap()
  };

  assert_eq!(held().await.as_deref(), Some("Speaks plainly."));

  save(json!({ "persona": "  " })).await.unwrap();
  assert_eq!(held().await, None);
}
