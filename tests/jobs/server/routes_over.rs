//! The pipeline's routes served on a port of their own (docs/api.md, 「The control port」): agency's port answers
//! them as before, by sending each on, and the pipeline's port answers them alone.

use crate::support::scratch::Scratch;
use crate::support::standing;

const TOKEN: &str = "secret";

async fn status(base: &str, path: &str, token: Option<&str>) -> u16 {
  let mut request = reqwest::Client::new().get(format!("{base}{path}"));

  if let Some(token) = token {
    request = request.bearer_auth(token);
  }

  request.send().await.unwrap().status().as_u16()
}

#[tokio::test(flavor = "multi_thread")]
async fn the_pipelines_routes_are_answered_on_its_own_port_and_through_agencys() {
  let scratch = Scratch::new().await;
  let home = tempfile::tempdir().unwrap();
  let server = standing::stand_server_with(
    home.path(),
    &home.path().join("data"),
    &scratch.address(),
    TOKEN,
    &[("AGENCY_JOB_ROUTES", "http")],
  );
  let said = |line: &str| {
    server
      .said
      .iter()
      .find_map(|said| said.strip_prefix(line))
      .unwrap_or_else(|| panic!("no {line:?} in {:?}", server.said))
  };
  let served = said("agency: the jobs' routes are served on ");

  assert_eq!(said("agency: the jobs' routes are forwarded to "), served);

  let agency = format!("http://127.0.0.1:{}", server.port);

  assert_eq!(status(&agency, "/jobs", Some(TOKEN)).await, 200);
  assert_eq!(status(served, "/jobs", Some(TOKEN)).await, 200);
  assert_eq!(status(served, "/health", Some(TOKEN)).await, 404);
  assert_eq!(status(&agency, "/jobs", None).await, 401);
}
