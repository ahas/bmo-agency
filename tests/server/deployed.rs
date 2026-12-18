//! What a checkout's testbed declaration says, read again only where its file changed.

use std::path::Path;

use agency_server::deployed::{declared_name, deploy_root};

fn declare(checkout: &Path, text: &str) {
  std::fs::write(checkout.join("testbed.toml"), text).unwrap();
}

#[test]
fn an_edited_declaration_is_read_again() {
  let checkout = tempfile::tempdir().unwrap();

  declare(checkout.path(), "name = \"first\"\n");
  assert_eq!(declared_name(checkout.path()).as_deref(), Some("first"));

  declare(checkout.path(), "name = \"second-name\"\n[deploy]\nroot = \"~/live\"\n");
  assert_eq!(declared_name(checkout.path()).as_deref(), Some("second-name"));
  assert_eq!(
    deploy_root(checkout.path(), Path::new("/home/a")),
    Some(Path::new("/home/a/live").to_path_buf())
  );
}

#[test]
fn a_declaration_replaced_by_another_file_of_the_same_length_is_read_again() {
  let checkout = tempfile::tempdir().unwrap();

  declare(checkout.path(), "name = \"aaaa\"\n");
  assert_eq!(declared_name(checkout.path()).as_deref(), Some("aaaa"));

  let other = checkout.path().join("other");
  std::fs::write(&other, "name = \"bbbb\"\n").unwrap();
  std::fs::rename(&other, checkout.path().join("testbed.toml")).unwrap();

  assert_eq!(declared_name(checkout.path()).as_deref(), Some("bbbb"));
}

#[test]
fn a_removed_declaration_reads_as_none_and_a_restored_one_is_read() {
  let checkout = tempfile::tempdir().unwrap();

  declare(checkout.path(), "name = \"kept\"\n");
  assert_eq!(declared_name(checkout.path()).as_deref(), Some("kept"));

  std::fs::remove_file(checkout.path().join("testbed.toml")).unwrap();
  assert_eq!(declared_name(checkout.path()), None);

  declare(checkout.path(), "name = \"kept\"\n");
  assert_eq!(declared_name(checkout.path()).as_deref(), Some("kept"));
}

#[test]
fn a_declaration_that_does_not_parse_reads_as_none() {
  let checkout = tempfile::tempdir().unwrap();

  declare(checkout.path(), "name = [\n");
  assert_eq!(declared_name(checkout.path()), None);
}
