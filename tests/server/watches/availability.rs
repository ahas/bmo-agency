//! Whether an agent on a registration can be used now (docs/agent-control.md, 「An agent that cannot be used now」):
//! a registration gone, switched off or placed nowhere holds its runs back, so does its card service's held
//! placement, its engine standing aside and its most runs met; and its state word follows the same reading.

use agency_server::control::registry::Registration;
use agency_server::watches::availability::{health_unusable, most_runs_met, row_unusable, state, state_of};

fn registration(card_service: Option<&str>, most_runs: Option<i64>) -> Registration {
  Registration {
    name: "coder-flash".into(),
    label: "Coder Flash".into(),
    model: "coder-flash".into(),
    context_tokens: card_service.is_none().then_some(262_144),
    answer_tokens: 16_384,
    thinking: false,
    walked: false,
    keeps_research: false,
    card_service: card_service.map(str::to_owned),
    role_files: false,
    languages: vec![],
    owner_account: None,
    owner_unit: None,
    enabled: true,
    most_runs,
    addresses: vec![],
  }
}

#[test]
fn a_registration_holds_its_runs_back_by_its_row_its_health_and_its_most_runs() {
  let placed = registration(Some("flash"), Some(2));

  assert!(row_unusable("gone", None).unwrap().contains("stands no more"));
  assert!(
    row_unusable(
      "coder-flash",
      Some(&Registration {
        enabled: false,
        ..placed.clone()
      })
    )
    .unwrap()
    .contains("off")
  );
  assert!(
    row_unusable("coder-flash", Some(&registration(None, None)))
      .unwrap()
      .contains("no address")
  );
  assert_eq!(row_unusable("coder-flash", Some(&placed)), None);

  assert!(health_unusable(&placed, Some("held")).unwrap().contains("card service flash"));
  assert_eq!(health_unusable(&placed, None), None);

  assert_eq!(most_runs_met(&placed, 1), None);
  assert!(most_runs_met(&placed, 2).unwrap().contains("at most 2 runs at once, and 2 run on it"));
  assert_eq!(most_runs_met(&registration(Some("flash"), None), 9), None, "no number of its own");

  assert_eq!(state_of(&placed, None), state::ON);
  assert_eq!(state_of(&placed, Some("held")), state::CARD_HELD);
  assert_eq!(state_of(&registration(None, None), None), state::NO_ADDRESS);
  assert_eq!(
    state_of(
      &Registration {
        enabled: false,
        ..placed
      },
      None
    ),
    state::OFF
  );
}
