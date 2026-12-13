//! Whose secret space a caller's secrets stand in (docs/tools.md, 「Whose secret space」): a unit's caller its
//! unit's space, a person their own whatever their standing, and the platform's a caller of no account; each space's
//! folder, its secrets' addresses and the label a record carries it under.

use std::path::Path;

use tool_call::secret_space::SecretSpace;

#[test]
fn each_space_names_its_folder_its_addresses_and_its_label() {
  let root = Path::new("/data");
  let spaces = [
    (SecretSpace::Platform, "/data/env", "key", "platform"),
    (SecretSpace::Person("8".to_owned()), "/data/env/users/8", "users/8/key", "users/8"),
    (SecretSpace::Unit(12), "/data/env/units/12", "units/12/key", "units/12"),
  ];

  for (space, folder, address, label) in spaces {
    assert_eq!(space.folder(root).as_os_str(), folder, "{space:?}");
    assert_eq!(space.address("key"), address, "{space:?}");
    assert_eq!(space.name_at(address), Some("key"), "{space:?}");
    assert_eq!(space.to_string(), label, "{space:?}");
    assert_eq!(label.parse::<SecretSpace>().as_ref(), Ok(&space), "{space:?}");
  }

  assert_eq!(SecretSpace::Person("8".to_owned()).name_at("users/9/key"), None);
  assert_eq!(SecretSpace::Person("8".to_owned()).name_at("key"), None);
  assert_eq!(SecretSpace::Platform.name_at("users/8/key"), None);

  for label in ["", "users", "users/", "users/..", "users/8/x", "units/x", "env", "Platform"] {
    assert!(label.parse::<SecretSpace>().is_err(), "{label:?}");
  }
}

// "a unit's caller is answered the unit's space"; "a person their own space whatever their standing"; a caller no
// account and no unit owns is answered none, the platform's space being a relation's to give
#[test]
fn a_unit_s_caller_takes_its_unit_s_space_a_person_their_own_and_no_account_none() {
  assert_eq!(SecretSpace::of(Some(12), Some("8")), Some(SecretSpace::Unit(12)));
  assert_eq!(SecretSpace::of(Some(12), None), Some(SecretSpace::Unit(12)));
  assert_eq!(SecretSpace::of(None, Some("8")), Some(SecretSpace::Person("8".to_owned())));
  assert_eq!(SecretSpace::of(None, None), None);
}
