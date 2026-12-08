//! The platform's supply by relation (docs/supply.md, 「The platform's supply by relation」): a person the account
//! service answers `admin` on the platform runs on the platform's own supply, reserved nowhere, where their order
//! leaves none, and the road judgement and the own-agent read count it alike; their own supply is still taken first,
//! a model another person owns is none of it, and a person the relations do not grant it, or a check unanswered,
//! closes as the order alone leaves it.

use agency_server::control::claude_accounts::Carrying;
use agency_server::supply::{Choice, Shortfall, Source, carries, choose, judged};

use super::{PERSON, asked, personal_key};
use crate::support::grounds::{deepseek_road, ground_on};
use crate::support::relations::Stub;
use crate::support::scratch::Scratch;

const MODEL: &str = "deepseek-flash";

// The registration the runs go out on, owned by the account given or by no one.
async fn registration(scratch: &Scratch, owner: Option<i64>) {
  scratch
    .run(
      r#"INSERT INTO "registered_models" ("name", "label", "model", "context_tokens", "answer_tokens",
           "thinking", "walked", "added_at", "owner_account") VALUES ($1, $1, $1, 32768, 4096, 0, 0, 0, $2)"#,
      vec![MODEL.into(), owner.into()],
    )
    .await;
}

// What a run of the person's takes on the road, what the road judgement answers, and what the own-agent read says.
async fn judgements(
  ground: &agency_server::places::Ground,
  provider: &'static str,
) -> (Choice, Result<Carrying, Shortfall>, Vec<bool>) {
  let ask = asked(Some(PERSON), provider);
  let choice = choose(ground, &ask).await.unwrap();
  let judgement = judged(ground, &ask).await.unwrap().map_err(|closed| closed.why);
  let carried = carries(ground, PERSON, provider, &[MODEL.to_owned()]).await.unwrap();

  (choice, judgement, carried)
}

fn shortfall(choice: Choice) -> Shortfall {
  match choice {
    Choice::Closed(closed) => closed.why,
    Choice::Go(chosen) => panic!("the run was due to be closed: {chosen:?}"),
  }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_platform_administrator_runs_on_the_platform_s_registration_once_their_order_leaves_none() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let ground = ground_on(scratch.db().clone(), home.path());
  let stub = Stub::on(scratch.db(), &home.path().join("data")).await;

  registration(&scratch, None).await;
  stub.admin(PERSON);

  let (choice, judgement, carried) = judgements(&ground, "registered").await;
  let Choice::Go(chosen) = choice else {
    panic!("the administrator's run was due to go out: {choice:?}")
  };

  assert_eq!((chosen.source, chosen.account), (Source::Deployment, Some(PERSON)));
  // The Claude logins such a run walks are the person's own alone, as every run's are.
  assert_eq!(judgement, Ok(Carrying::Own(PERSON)));
  assert_eq!(carried, vec![true]);
  assert_eq!(scratch.count(r#"SELECT COUNT(*) FROM "supply_reservations""#, vec![]).await, 0);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_person_the_relations_do_not_grant_or_do_not_answer_for_closes_as_their_order_leaves_it() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let ground = ground_on(scratch.db().clone(), home.path());
  let stub = Stub::on(scratch.db(), &home.path().join("data")).await;

  registration(&scratch, None).await;

  let (choice, judgement, carried) = judgements(&ground, "registered").await;

  assert_eq!(shortfall(choice), Shortfall::NoPersonal, "not granted");
  assert_eq!(judgement, Err(Shortfall::NoPersonal));
  assert_eq!(carried, vec![false]);

  stub.admin(PERSON);
  stub.answering(false);

  let (choice, judgement, carried) = judgements(&ground, "registered").await;

  assert_eq!(shortfall(choice), Shortfall::NoPersonal, "unanswered");
  assert_eq!(judgement, Err(Shortfall::NoPersonal));
  assert_eq!(carried, vec![false]);
}

#[tokio::test(flavor = "multi_thread")]
async fn an_administrator_s_own_supply_is_taken_first_and_another_s_model_is_no_platform_supply() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let ground = ground_on(scratch.db().clone(), home.path());
  let stub = Stub::on(scratch.db(), &home.path().join("data")).await;

  deepseek_road(home.path());
  personal_key(scratch.db(), "deepseek").await;
  registration(&scratch, Some(8)).await;
  stub.admin(PERSON);

  let Choice::Go(own) = choose(&ground, &asked(Some(PERSON), "deepseek")).await.unwrap() else {
    panic!("the administrator's own key was due to carry the run");
  };

  assert_eq!(own.source, Source::Personal);

  let (choice, judgement, carried) = judgements(&ground, "registered").await;

  assert_eq!(shortfall(choice), Shortfall::NoPersonal, "another person's registration");
  assert_eq!(judgement, Err(Shortfall::NoPersonal));
  assert_eq!(carried, vec![false]);
}
