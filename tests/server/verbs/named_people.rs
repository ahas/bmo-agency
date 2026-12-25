//! What of a room's people a session is handed, and when.

use agency_server::verbs::named_people::{HEAD, Heard, Listed, OPENING_CHARS, Told};
use bmo_brain_client::{AddressLine, AddressedPerson};

fn person(key: &str, names: &[&str], lines: &[(i64, &str)]) -> AddressedPerson {
  AddressedPerson {
    key: key.to_owned(),
    names: names.iter().map(|name| (*name).to_owned()).collect(),
    lines: lines
      .iter()
      .map(|(id, text)| AddressLine {
        id: *id,
        text: (*text).to_owned(),
      })
      .collect(),
  }
}

fn listed(people: Vec<AddressedPerson>) -> Listed {
  Listed {
    heard: Heard::Room("-100".to_owned()),
    people,
  }
}

#[test]
fn the_opening_leaves_out_who_passes_the_limit_and_their_name_brings_them() {
  let long = "x".repeat(OPENING_CHARS);
  let list = listed(vec![
    person("1", &["Alder"], &[(1, "Call Alder chief.")]),
    person("2", &["Birch", "Twig"], &[(2, &long)]),
    person("3", &["Cedar"], &[(3, "Call Cedar boss.")]),
    person("4", &["Dale"], &[]),
  ]);
  let mut told = Told::default();
  let opening = list.hand(&mut told, None).unwrap();

  assert!(opening.starts_with(HEAD) && opening.contains("Call Alder chief."), "{opening}");
  assert!(!opening.contains("Birch") && !opening.contains("Cedar") && !opening.contains("Dale"));
  assert_eq!(list.hand(&mut told, None), None);

  // A nickname, with a particle after it.
  let named = list.hand(&mut told, Some("say hi to Twig\u{d55c}\u{d14c}")).unwrap();

  assert!(named.contains(&long), "{named}");
  assert_eq!(list.hand(&mut told, Some("Birch again, and Alder")), None);
  assert_eq!(list.hand(&mut told, Some("Cedarwood smells nice")), None, "a name inside a word");
}

#[test]
fn a_name_several_go_by_is_asked_about_once_and_a_longer_name_settles_it() {
  let list = listed(vec![
    person("1", &["Robin Hale", "Robin"], &[(1, "Call Robin captain.")]),
    person("2", &["Robin"], &[]),
  ]);
  let mut told = Told::default();
  let opening = list.hand(&mut told, None).unwrap();

  assert!(opening.contains("Robin (another person goes by it too)"), "{opening}");
  assert_eq!(list.hand(&mut told, Some("greet Robin Hale")), None);

  let asked = list.hand(&mut told, Some("greet Robin")).unwrap();

  assert!(
    asked.contains("Do not choose") && asked.contains("no form of address is set"),
    "{asked}"
  );
  assert_eq!(list.hand(&mut told, Some("Robin, I said")), None);
}

#[test]
fn a_row_edited_since_it_was_handed_is_handed_again() {
  let mut told = Told::default();
  let before = listed(vec![person("1", &["Alder"], &[(1, "Call Alder chief.")])]);
  let after = listed(vec![person("1", &["Alder"], &[(9, "Call Alder captain.")])]);

  before.hand(&mut told, None).unwrap();

  let handed = after.hand(&mut told, None).unwrap();

  assert!(handed.contains("captain"), "{handed}");
  assert_eq!(after.hand(&mut told, None), None);
}
