//! The machines a node verb asks (docs/work-nodes.md, 「The workplace on a node」): whatever fills the
//! `agency/machines` slot, as the data root names the account service.

use agency_server::peers::machines::of_machine;
use axum::extract::Path;
use axum::routing::get;
use axum::{Json, Router};
use serde_json::json;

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

#[tokio::test]
async fn a_hub_node_s_variables_are_the_names_the_service_answers_and_none_where_one_is_missing() {
  let target = |Path(node): Path<String>| async move {
    let mut answer = json!({
      "hubAddress": "http://127.0.0.1:9",
      "hubTokenFile": "~/hub.env",
      "agentName": "agent",
      "hubVariables": { "key": "A_KEY", "credential": "A_CREDENTIAL", "port": "A_PORT", "streamPorts": "SOME_PORTS" },
    });

    if node == "partial" {
      answer["hubVariables"].as_object_mut().unwrap().remove("streamPorts");
    }

    Json(answer)
  };
  let service = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
  let address = format!("http://{}", service.local_addr().unwrap());
  let app = Router::new().route("/nodes/{node}/target", get(target));

  tokio::spawn(async move { axum::serve(service, app).await });

  let data = tempfile::tempdir().unwrap();

  filled(data.path(), "agency/machines", &address);

  let machines = of_machine(data.path());
  let named = machines.hub_reach("whole").await.unwrap().unwrap().variables.unwrap();

  assert_eq!(
    (
      named.key.as_str(),
      named.credential.as_str(),
      named.port.as_str(),
      named.stream_ports.as_str()
    ),
    ("A_KEY", "A_CREDENTIAL", "A_PORT", "SOME_PORTS")
  );
  assert_eq!(machines.hub_reach("partial").await.unwrap().unwrap().variables, None);
}
