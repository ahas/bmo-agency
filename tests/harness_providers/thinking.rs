//! Whether a run thinks, as each provider answers it from its road's switch, its effort word and its model's
//! default (docs/provider-order.md, 「Effort and thinking」).

use harness_providers::registered::Registered;
use harness_providers::{Provider, providers};

const SWITCHES: [Option<bool>; 3] = [None, Some(true), Some(false)];
const HELD: [Option<bool>; 3] = [None, Some(true), Some(false)];

// Every word a road of the provider may hold, with the empty word of a road that names none.
fn words(provider: &dyn Provider) -> Vec<String> {
  std::iter::once(String::new())
    .chain(provider.declared().effort.words.iter().cloned())
    .collect()
}

// Each provider answers what the one rule every step read before answered, over every word it holds: the switch,
// else a road naming no effort takes the model's own, else the line's own, and a named word thinks unless it is
// `none`.
#[test]
fn every_provider_but_the_registry_answers_as_a_step_did_over_every_word_it_holds() {
  for provider in providers().into_iter().filter(|provider| provider.name() != Registered.name()) {
    for effort in words(provider) {
      for switch in SWITCHES {
        for held in HELD {
          let before = switch
            .unwrap_or_else(|| if effort.is_empty() { held.unwrap_or(true) } else { effort != "none" });

          assert_eq!(
            provider.run_thinks(switch, &effort, held),
            before,
            "{} with {switch:?}, {effort:?} and {held:?}",
            provider.name()
          );
        }
      }
    }
  }
}

// A registration answers as a gateway run on it did: the switch, else its own words, else its own default.
#[test]
fn a_registration_answers_as_its_gateway_run_did() {
  for effort in words(&Registered) {
    for switch in SWITCHES {
      for held in [true, false] {
        let before = switch.unwrap_or(match effort.as_str() {
          "thinking" => true,
          "no-thinking" => false,
          _ => held,
        });

        assert_eq!(
          Registered.run_thinks(switch, &effort, Some(held)),
          before,
          "{switch:?}, {effort:?}, {held}"
        );
      }
    }
  }
}

// `none` is a run that does not think on the providers whose words hold it, and a word that says nothing of
// thinking leaves a road naming no switch to the model's own where it names no effort.
#[test]
fn none_is_no_thinking_where_a_provider_s_words_hold_it() {
  for provider in providers() {
    let holds_none = provider.declared().effort.words.iter().any(|word| word == "none");

    if holds_none {
      assert!(!provider.run_thinks(None, "none", Some(true)), "{}", provider.name());
      assert!(
        provider.run_thinks(Some(true), "none", Some(false)),
        "{} keeps the switch",
        provider.name()
      );
    }

    assert!(!provider.run_thinks(None, "", Some(false)), "{} takes the model's own", provider.name());
  }
}
