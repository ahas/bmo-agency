//! The source a run takes as it starts (docs/supply.md, 「Choosing a source as a run starts」, 「Owned
//! supply」): the deployment's own runs the platform's, unreserved and unasked; a person's personal supply alone
//! with no hook; a member or registration the person owns their personal supply, its refusal marking no key of
//! theirs and passing it over to nothing else, and another person's nothing; a word of the hook's order that names
//! no source agency knows passed over, nothing reserved on it; personal supply alone where the hook fails or
//! answers what does not read; no source holding another person's Claude login, each person's runs carrying their
//! own alone (「Who owns a login」); and a closed run naming why the last source failed in a sentence of its own.

use std::collections::BTreeMap;

use agency_server::control::claude_accounts::{Carrying, Judging, carried_for_user};
use agency_server::supply::{Choice, Chosen, Shortfall, Source, choose, pass_owned, refuse_personal_key};
use axum::http::StatusCode;
use policy::fill_marks;
use policy::supply::SUPPLY;
use serde_json::json;

use super::{Consumer, PERSON, account_service, asked, personal_key};
use crate::support::grounds::{deepseek_road, ground_on, ground_with, signed_in};
use crate::support::relations::Stub;
use crate::support::scratch::Scratch;

fn going(choice: Choice) -> Chosen {
  match choice {
    Choice::Go(chosen) => chosen,
    Choice::Closed(closed) => panic!("the run was due to go out: {closed:?}"),
  }
}

// The source a closed run named last, and why it could not be taken.
fn closed(choice: Choice) -> (String, String) {
  match choice {
    Choice::Closed(closed) => (closed.source, closed.reason),
    Choice::Go(chosen) => panic!("the run was due to be closed: {chosen:?}"),
  }
}

#[tokio::test(flavor = "multi_thread")]
async fn the_deployment_s_own_runs_go_out_unreserved_and_unasked() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  crate::support::grounds::standalone(&home.path().join("data"));
  let ground = ground_on(scratch.db().clone(), home.path());
  let consumer = Consumer::stand().await;

  consumer.register(&ground);

  let chosen = going(choose(&ground, &asked(None, "deepseek")).await.unwrap());

  assert_eq!((chosen.source, chosen.account), (Source::Deployment, None));

  assert!(consumer.heard().is_empty(), "the hook is asked nothing for the deployment's own runs");
  consumer.down().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn with_no_hook_a_person_takes_their_own_supply_alone() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let _relations = Stub::on(scratch.db(), &home.path().join("data")).await;
  let ground = ground_on(scratch.db().clone(), home.path());

  // A Claude Code run of a person with no login of their own is lent no platform account either.
  for provider in ["deepseek", "claude-code"] {
    assert_eq!(
      closed(choose(&ground, &asked(Some(PERSON), provider)).await.unwrap()),
      ("personal".to_owned(), fill_marks(&SUPPLY.words.no_personal, &[("provider", provider)])),
      "{provider}"
    );
  }

  personal_key(scratch.db(), "deepseek").await;

  let chosen = going(choose(&ground, &asked(Some(PERSON), "deepseek")).await.unwrap());

  assert_eq!((chosen.source, chosen.order), (Source::Personal, vec!["personal".to_owned()]));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_person_s_own_member_or_registration_is_their_personal_supply_and_another_s_offers_nothing() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let _relations = Stub::on(scratch.db(), &home.path().join("data")).await;
  let ground = ground_on(scratch.db().clone(), home.path());
  let consumer = Consumer::stand().await;

  deepseek_road(home.path());
  registration_named(&scratch, "deepseek-flash").await;
  consumer.register(&ground);
  consumer.answers("order", json!({ "sources": ["personal", "plan"] }));
  consumer.answers("reserve:plan", json!({ "accepted": true, "reservation": "r-plan", "amountUsd": 1.0 }));

  for (owner, kind) in [(PERSON, "registered"), (8, "registered"), (PERSON, "deepseek"), (8, "deepseek")] {
    owned_by(&scratch, home.path(), owner).await;

    let choice = choose(&ground, &asked(Some(PERSON), kind)).await.unwrap();

    if owner == PERSON {
      assert_eq!(going(choice).source, Source::Owned, "{kind} owned by the person");
    } else {
      // The platform's sources are no more, so the word is passed over and the person's own is what is left.
      assert_eq!(closed(choice).0, "personal", "{kind} owned by another");
    }
  }

  assert!(
    !consumer.ops().contains(&"reserve".to_owned()),
    "nothing is reserved on a person's own model"
  );
  assert_eq!(scratch.count(r#"SELECT COUNT(*) FROM "supply_reservations""#, vec![]).await, 0);
  consumer.down().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_refusal_of_a_model_the_person_owns_marks_no_key_of_theirs() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let _relations = Stub::on(scratch.db(), &home.path().join("data")).await;
  let ground = ground_on(scratch.db().clone(), home.path());
  let refused =
    || scratch.count(r#"SELECT COUNT(*) FROM "personal_supply" WHERE "refused_at" IS NOT NULL"#, vec![]);

  deepseek_road(home.path());
  registration_named(&scratch, "deepseek-flash").await;
  personal_key(scratch.db(), "deepseek").await;

  // The member the person owns is taken before their key, and its refusal leaves the key standing.
  owned_by(&scratch, home.path(), PERSON).await;

  let owned = going(choose(&ground, &asked(Some(PERSON), "deepseek")).await.unwrap());

  assert_eq!(owned.source, Source::Owned);
  assert_eq!(refuse_personal_key(&ground, &owned).await.unwrap(), None);
  assert_eq!(refused().await, 0);

  // On another's member the run goes out on the person's key, which its refusal marks.
  owned_by(&scratch, home.path(), 8).await;

  let keyed = going(choose(&ground, &asked(Some(PERSON), "deepseek")).await.unwrap());

  assert_eq!(keyed.source, Source::Personal);
  assert!(refuse_personal_key(&ground, &keyed).await.unwrap().is_some());
  assert_eq!(refused().await, 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_model_the_person_owns_passed_over_offers_them_nothing_else() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let _relations = Stub::on(scratch.db(), &home.path().join("data")).await;
  let ground = ground_on(scratch.db().clone(), home.path());
  let consumer = Consumer::stand().await;

  deepseek_road(home.path());
  registration_named(&scratch, "deepseek-flash").await;
  owned_by(&scratch, home.path(), PERSON).await;
  consumer.register(&ground);
  consumer.answers("order", json!({ "sources": ["personal", "plan"] }));
  consumer.answers("reserve:plan", json!({ "accepted": true, "reservation": "r-plan", "amountUsd": 1.0 }));

  let owned = going(choose(&ground, &asked(Some(PERSON), "deepseek")).await.unwrap());
  let passed = pass_owned(&ground, &owned).await.unwrap();

  assert_eq!(closed(passed).1, SUPPLY.words.no_order, "the platform's source word is passed over");
  assert!(
    !consumer.ops().contains(&"reserve".to_owned()),
    "nothing is reserved past a person's own model"
  );
  consumer.down().await;
}

// A registration under the name given, with no address.
async fn registration_named(scratch: &Scratch, name: &str) {
  scratch
    .run(
      r#"INSERT INTO "registered_models" ("name", "label", "model", "context_tokens", "answer_tokens",
           "thinking", "walked", "added_at") VALUES ($1, $1, $1, 32768, 4096, 0, 0, 0)"#,
      vec![name.into()],
    )
    .await;
}

// The deepseek road's member and the registration of its name both owned by the account given.
async fn owned_by(scratch: &Scratch, home: &std::path::Path, account: i64) {
  let file = home.join("data/llm-gateway/members.json");
  let mut members: serde_json::Value =
    serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();

  members[0]["account"] = account.into();
  std::fs::write(&file, members.to_string()).unwrap();
  scratch
    .run(r#"UPDATE "registered_models" SET "owner_account" = $1"#, vec![account.into()])
    .await;
}

// The platform's sources are no more: a word of the order naming one is passed over and nothing is reserved on it,
// so a person's run takes their own supply where they hold it and is closed for want of it where they do not
// (docs/supply.md, 「The sources」).
#[tokio::test(flavor = "multi_thread")]
async fn the_platform_s_old_source_words_are_passed_over_and_nothing_is_reserved_on_them() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let _relations = Stub::on(scratch.db(), &home.path().join("data")).await;
  let ground = ground_on(scratch.db().clone(), home.path());
  let consumer = Consumer::stand().await;

  consumer.register(&ground);
  consumer.answers("order", json!({ "sources": ["credits", "plan", "personal", "global"] }));
  consumer.answers("reserve", json!({ "accepted": true, "reservation": "r", "amountUsd": 1.0 }));

  assert_eq!(
    closed(choose(&ground, &asked(Some(PERSON), "deepseek")).await.unwrap()),
    (
      "personal".to_owned(),
      fill_marks(&SUPPLY.words.no_personal, &[("provider", "deepseek")])
    )
  );

  personal_key(scratch.db(), "deepseek").await;

  let chosen = going(choose(&ground, &asked(Some(PERSON), "deepseek")).await.unwrap());

  assert_eq!(chosen.source, Source::Personal);
  assert_eq!(consumer.ops(), ["order", "order"], "nothing is reserved");
  assert_eq!(scratch.count(r#"SELECT COUNT(*) FROM "supply_reservations""#, vec![]).await, 0);
  consumer.down().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_hook_that_fails_or_does_not_read_leaves_personal_supply_alone() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let _relations = Stub::on(scratch.db(), &home.path().join("data")).await;
  let ground = ground_on(scratch.db().clone(), home.path());
  let consumer = Consumer::stand().await;
  let no_personal = fill_marks(&SUPPLY.words.no_personal, &[("provider", "deepseek")]);

  consumer.register(&ground);
  consumer.answers("reserve", json!({ "accepted": true, "reservation": "r", "amountUsd": 1.0 }));
  consumer.replies("order", StatusCode::INTERNAL_SERVER_ERROR, json!({}));

  assert_eq!(
    closed(choose(&ground, &asked(Some(PERSON), "deepseek")).await.unwrap()),
    ("personal".to_owned(), no_personal.clone())
  );

  consumer.replies("order", StatusCode::OK, json!({ "answer": "not an answer" }));

  assert_eq!(
    closed(choose(&ground, &asked(Some(PERSON), "deepseek")).await.unwrap()),
    ("personal".to_owned(), no_personal)
  );

  personal_key(scratch.db(), "deepseek").await;

  let chosen = going(choose(&ground, &asked(Some(PERSON), "deepseek")).await.unwrap());

  assert_eq!((chosen.source, chosen.order), (Source::Personal, vec!["personal".to_owned()]));
  assert_eq!(consumer.ops(), ["order", "order", "order"], "nothing is reserved");
  assert_eq!(scratch.count(r#"SELECT COUNT(*) FROM "supply_reservations""#, vec![]).await, 0);
  consumer.down().await;
}

// The ids of the Claude accounts a run carrying `carrying` may go out on, in order.
async fn carried(scratch: &Scratch, carrying: Carrying) -> Vec<String> {
  let home = tempfile::tempdir().unwrap();
  let ground = ground_on(scratch.db().clone(), home.path());

  carried_for_user(Judging::of(&ground), carrying)
    .await
    .unwrap()
    .into_iter()
    .map(|account| account.id)
    .collect()
}

// No source holds a Claude login of another person's: every login is a person's or a unit's, and another person's
// run goes out on one only through their organisation's, so a person with no login of their own is closed for want of
// it, and each person's own runs carry their own logins alone (docs/supply.md, 「Who owns a login」).
#[tokio::test(flavor = "multi_thread")]
async fn no_source_holds_another_person_s_claude_login_and_each_person_s_runs_carry_their_own_alone() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let _relations = Stub::on(scratch.db(), &home.path().join("data")).await;
  let ground = ground_on(scratch.db().clone(), home.path());
  let consumer = Consumer::stand().await;
  let login = home.path().join("login");

  signed_in(&login);
  scratch.run(r#"DELETE FROM "claude_accounts""#, vec![]).await;
  scratch
    .run(
      r#"INSERT INTO "claude_accounts"
           ("id", "name", "place", "enabled", "credential_kind", "credential_path", "added_at", "owner_account")
         VALUES ('owner', 'owner', 1, 1, 'directory', $1, 0, 1),
                ('eight', 'eight', 2, 1, 'directory', $1, 0, 8)"#,
      vec![login.to_string_lossy().into_owned().into()],
    )
    .await;
  consumer.register(&ground);
  consumer.answers("order", json!({ "sources": ["personal", "global"] }));
  consumer.answers(
    "reserve:global",
    json!({ "accepted": true, "reservation": "r-global", "amountUsd": 1.0 }),
  );

  assert_eq!(
    closed(choose(&ground, &asked(Some(PERSON), "claude-code")).await.unwrap()),
    (
      "personal".to_owned(),
      fill_marks(&SUPPLY.words.no_personal, &[("provider", "claude-code")])
    )
  );
  assert_eq!(carried(&scratch, Carrying::Own(1)).await, ["owner"]);
  assert_eq!(carried(&scratch, Carrying::Own(8)).await, ["eight"]);
  assert!(
    carried(&scratch, Carrying::Nobody).await.is_empty(),
    "a run nobody stands behind carries no login"
  );
  consumer.down().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_closed_run_names_the_reason_the_last_source_failed_in_a_sentence_of_its_own() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let _relations = Stub::on(scratch.db(), &home.path().join("data")).await;
  let ground = ground_on(scratch.db().clone(), home.path());
  let consumer = Consumer::stand().await;
  let why = |choice: Choice| match choice {
    Choice::Closed(closed) => (closed.why, closed.sentence),
    Choice::Go(chosen) => panic!("the run was due to be closed: {chosen:?}"),
  };

  consumer.register(&ground);
  consumer.answers("order", json!({ "sources": ["personal", "global"] }));
  consumer.answers("reserve:global", json!({ "accepted": true, "reservation": "r", "amountUsd": 1.0 }));

  // A Claude Code run of a person with no login of their own: no credits ran out, so the person is not told to top
  // up.
  let (shortfall, sentence) = why(choose(&ground, &asked(Some(PERSON), "claude-code")).await.unwrap());

  assert_eq!(shortfall, Shortfall::NoPersonal);
  assert_eq!(shortfall.word(), "no-personal");
  assert!(!sentence.contains("Top up"), "{sentence}");

  // A gateway road whose only key of the person's own its provider refused, the old platform word passed over: the
  // last tried names why.
  consumer.answers("order", json!({ "sources": ["global", "personal"] }));
  personal_key(scratch.db(), "deepseek").await;
  scratch
    .run(
      r#"UPDATE "personal_supply" SET "refused_at" = 1 WHERE "owner_account" = $1"#,
      vec![PERSON.into()],
    )
    .await;

  let (shortfall, sentence) = why(choose(&ground, &asked(Some(PERSON), "deepseek")).await.unwrap());

  assert_eq!(shortfall, Shortfall::OwnRefused);
  assert_eq!(
    sentence,
    fill_marks(&SUPPLY.words.closed.own_refused, &[("settings", &SUPPLY.words.settings_section)])
  );

  // Every reason says its own sentence.
  let sentences = [
    &SUPPLY.words.closed.no_order,
    &SUPPLY.words.closed.withheld,
    &SUPPLY.words.closed.no_personal,
    &SUPPLY.words.closed.own_refused,
    &SUPPLY.words.closed.no_organisation,
    &SUPPLY.words.closed.organisation_refused,
    &SUPPLY.words.closed.ran_out,
  ];

  assert_eq!(sentences.iter().collect::<std::collections::BTreeSet<_>>().len(), sentences.len());
  consumer.down().await;
}

// A login held and resting is a limit with its end, one held and shut otherwise is closed, and only holding none
// is said as holding none; a source that holds nothing never replaces what an earlier one said.
#[tokio::test(flavor = "multi_thread")]
async fn a_closed_run_says_a_limit_or_a_held_login_only_where_one_is_held() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let (address, serving) = account_service().await;
  let vars =
    BTreeMap::from([("WEB_ADDRESS".to_owned(), address), ("WEB_TOKEN".to_owned(), "chain".to_owned())]);
  let ground = ground_with(scratch.db().clone(), home.path(), &vars);
  let consumer = Consumer::stand().await;
  let login = home.path().join("login");
  let now = agency_server::now_ms() / 1000;

  signed_in(&login);
  scratch.run(r#"DELETE FROM "claude_accounts""#, vec![]).await;
  consumer.register(&ground);
  consumer.answers("order", json!({ "sources": ["personal", "organisation"] }));

  let add = |id: &str, owner: &str, owned_by: i64| {
    let sql = format!(
      r#"INSERT INTO "claude_accounts"
           ("id", "name", "place", "enabled", "credential_kind", "credential_path", "added_at", "{owner}")
         VALUES ('{id}', '{id}', 1, 1, 'directory', $1, 0, {owned_by})"#
    );

    (sql, vec![login.to_string_lossy().into_owned().into()])
  };
  let rest = async |id: &str, until: i64, kind: &str| {
    scratch
      .run(
        r#"INSERT INTO "settings" ("key", "value") VALUES ($1, $2)
           ON CONFLICT ("key") DO UPDATE SET "value" = EXCLUDED."value""#,
        vec![format!("rest_until:{id}").into(), format!("{until} {kind} {now}").into()],
      )
      .await;
  };
  let said = async |credential: Option<&'static str>| {
    let mut asking = asked(Some(PERSON), "claude-code");

    asking.credential = credential;

    match choose(&ground, &asking).await.unwrap() {
      Choice::Closed(closed) => (closed.why, closed.reopens_at),
      Choice::Go(chosen) => panic!("the run was due to be closed: {chosen:?}"),
    }
  };

  assert_eq!(said(None).await, (Shortfall::NoOrganisation, None));

  let (sql, values) = add("mine", "owner_account", PERSON);

  scratch.run(&sql, values).await;
  rest("mine", now + 3600, "limit").await;
  assert_eq!(said(None).await, (Shortfall::Limit, Some((now + 3600) * 1000)));

  rest("mine", now + 3600, "refused").await;
  assert_eq!(said(None).await, (Shortfall::OwnClosed, None));

  // The unit's login at its limit says more than the person's own that waits for them.
  let (sql, values) = add("team", "owner_unit", 4);

  scratch.run(&sql, values).await;
  rest("team", now + 7200, "limit").await;
  assert_eq!(said(None).await, (Shortfall::Limit, Some((now + 7200) * 1000)));

  // A road naming one login is judged on that login alone.
  let (sql, values) = add("spare", "owner_account", PERSON);

  scratch.run(&sql, values).await;
  scratch
    .run(r#"UPDATE "claude_accounts" SET "enabled" = 0 WHERE "id" = 'spare'"#, vec![])
    .await;
  rest("mine", now + 3600, "limit").await;
  assert_eq!(said(Some("spare")).await, (Shortfall::OwnClosed, None));
  assert_eq!(said(Some("mine")).await, (Shortfall::Limit, Some((now + 3600) * 1000)));

  consumer.down().await;
  serving.abort();
}
