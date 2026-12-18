//! The road a call to the agency travels: its socket where one answers beside its port on this
//! machine, its address everywhere else (`docs/api.md`, 「Calls agency makes」); and what the published client
//! makes of an answer on it.

use axum::Json;
use axum::http::StatusCode;
use axum::routing::{get, post};
use bmo_agency_client::AgencyClient;
use serde_json::json;

/// A stand-in agency answering its health as the road that brought the call named it.
fn road(said: &'static str) -> axum::Router {
  axum::Router::new().route(
    "/health",
    get(move || async move { Json(json!({ "ready": true, "reason": null, "version": said })) }),
  )
}

async fn version(client: &AgencyClient) -> String {
  client.get_health().await.expect("the agency answered").version
}

#[tokio::test]
async fn a_call_to_the_agency_with_a_socket_beside_its_port_is_answered_on_that_socket() {
  let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
  let base = format!("http://{}", listener.local_addr().unwrap());
  let standing = bmo_app_transport::beside(&listener)
    .into_iter()
    .next()
    .expect("the socket beside the port");
  let (on_socket, held) = standing.into_parts();
  let over_address = tokio::spawn(async move { axum::serve(listener, road("address")).await });
  let over_socket = tokio::spawn(async move { axum::serve(on_socket, road("socket")).await });

  let client = AgencyClient::new(&base, "the-token").expect("the client takes the address");
  assert_eq!(
    version(&client).await,
    "socket",
    "the published client reached the agency by its socket"
  );

  over_address.abort();
  over_socket.abort();
  drop(held);
}

#[tokio::test]
async fn a_call_to_the_agency_with_no_socket_beside_its_port_is_answered_on_its_address() {
  let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
  let base = format!("http://{}", listener.local_addr().unwrap());
  if let Some(standing) = bmo_app_transport::path_for(&base) {
    let _ = std::fs::remove_file(standing);
  }
  let over_address = tokio::spawn(async move { axum::serve(listener, road("address")).await });

  let client = AgencyClient::new(&base, "the-token").expect("the client takes the address");
  assert_eq!(version(&client).await, "address", "with no socket the address carries the call");

  over_address.abort();
}

#[tokio::test]
async fn an_interrupt_answered_for_a_run_still_going_reads_as_the_run() {
  let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
  let base = format!("http://{}", listener.local_addr().unwrap());
  let going = json!({
    "run": "run-7", "sessionId": "a-session", "state": "running", "waiting": null,
    "outcome": null, "ending": null,
  });
  let router = axum::Router::new().route(
    "/sessions/{session}/interrupt",
    post(move || async move { (StatusCode::ACCEPTED, Json(going)) }),
  );
  let over_address = tokio::spawn(async move { axum::serve(listener, router).await });

  let client = AgencyClient::new(&base, "the-token").expect("the client takes the address");
  let run = client.create_sessions_interrupt("a-session").await;

  assert_eq!(run.expect("a 202 answers the run").state, "running");

  over_address.abort();
}

#[tokio::test]
async fn the_client_follows_the_socket_that_appears_and_the_address_once_it_is_gone() {
  let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
  let base = format!("http://{}", listener.local_addr().unwrap());
  if let Some(standing) = bmo_app_transport::path_for(&base) {
    let _ = std::fs::remove_file(standing);
  }
  let over_address = tokio::spawn(async move { axum::serve(listener, road("address")).await });
  let ask = || async {
    agency_server::transport_road::client(&base)
      .get(format!("{base}/health"))
      .send()
      .await
      .expect("the call was answered")
      .json::<serde_json::Value>()
      .await
      .unwrap()["version"]
      .as_str()
      .unwrap()
      .to_owned()
  };

  assert_eq!(ask().await, "address");

  let on_the_same_port = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
  let socket_base = format!("http://{}", on_the_same_port.local_addr().unwrap());
  let standing = bmo_app_transport::beside(&on_the_same_port)
    .into_iter()
    .next()
    .expect("the socket beside the port");
  let (on_socket, held) = standing.into_parts();
  let over_socket = tokio::spawn(async move { axum::serve(on_socket, road("socket")).await });
  let over_other = tokio::spawn(async move { axum::serve(on_the_same_port, road("address")).await });
  let ask_socket = || async {
    agency_server::transport_road::client(&socket_base)
      .get(format!("{socket_base}/health"))
      .send()
      .await
      .expect("the call was answered")
      .json::<serde_json::Value>()
      .await
      .unwrap()["version"]
      .as_str()
      .unwrap()
      .to_owned()
  };

  assert_eq!(ask_socket().await, "socket", "the socket that appeared carries the next call");
  assert_eq!(ask_socket().await, "socket", "and the client kept for that road carries the one after");

  over_socket.abort();
  drop(held);
  let _ = std::fs::remove_file(bmo_app_transport::path_for(&socket_base).unwrap());

  assert_eq!(ask_socket().await, "address", "with the socket gone the address carries the call");

  over_address.abort();
  over_other.abort();
}
