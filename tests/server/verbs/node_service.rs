//! The machines a node verb asks (docs/work-nodes.md, 「The workplace on a node」): whatever fills the
//! `agency/machines` slot, as the data root names the account service.

use agency_server::peers::machines::of_machine;

use crate::support::attached::filled;

#[tokio::test]
async fn a_verb_asks_what_fills_the_machines_slot_and_reads_no_service_as_no_node() {
  let data = tempfile::tempdir().unwrap();

  assert!(
    of_machine(data.path()).node_rows().await.unwrap().is_empty(),
    "with no account service, no machine is asked and none is listed"
  );

  // A port nothing listens on: the filler is asked, and its silence is a fault, never an empty list read as no
  // node kept.
  filled(data.path(), "agency/machines", "http://127.0.0.1:9");

  assert!(of_machine(data.path()).node_rows().await.is_err());
}
