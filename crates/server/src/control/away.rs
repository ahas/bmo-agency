//! The requests a front sends on to the front that answers them (docs/api.md, 「The control port」): each as it
//! came, and its answer as it comes back.

use axum::body::{Body, HttpBody};
use axum::extract::Request;
use axum::http::{HeaderMap, HeaderName, StatusCode, header};
use axum::response::{IntoResponse, Response};
use reqwest::redirect::Policy;
use url::Url;

use super::Refused;

pub(super) struct Away {
  to: Url,
  client: reqwest::Client,
}

impl Away {
  pub(super) fn to(to: Url) -> Self {
    let client = bmo_app_transport::apply(reqwest::Client::builder().redirect(Policy::none()), to.as_str())
      .build()
      .expect("a client with no TLS always builds");

    Self { to, client }
  }

  pub(super) async fn forward(&self, request: Request) -> Response {
    let (parts, body) = request.into_parts();
    let mut url = self.to.clone();

    url.set_path(parts.uri.path());
    url.set_query(parts.uri.query());

    let mut headers = end_to_end(parts.headers);

    headers.remove(header::HOST);

    let mut sent = self.client.request(parts.method, url).headers(headers);

    if !body.is_end_stream() {
      sent = sent.body(reqwest::Body::wrap_stream(body.into_data_stream()));
    }

    match sent.send().await {
      Ok(answered) => {
        let status = answered.status();
        let headers = end_to_end(answered.headers().clone());

        (status, headers, Body::from_stream(answered.bytes_stream())).into_response()
      }
      Err(why) => {
        eprintln!("agency: the jobs' routes at {} did not answer: {why}", self.to);
        Refused::new(StatusCode::SERVICE_UNAVAILABLE, "The job pipeline did not answer")
          .with_code("job-pipeline-unanswered")
          .into_response()
      }
    }
  }
}

// The headers without the hop-by-hop ones, those the `connection` header names among them.
fn end_to_end(mut headers: HeaderMap) -> HeaderMap {
  let named: Vec<HeaderName> = headers
    .get_all(header::CONNECTION)
    .iter()
    .filter_map(|value| value.to_str().ok())
    .flat_map(|value| value.split(','))
    .filter_map(|name| name.trim().parse().ok())
    .collect();
  let hop = [
    header::CONNECTION,
    header::PROXY_AUTHENTICATE,
    header::PROXY_AUTHORIZATION,
    header::TE,
    header::TRAILER,
    header::TRANSFER_ENCODING,
    header::UPGRADE,
    HeaderName::from_static("keep-alive"),
  ];

  for name in hop.into_iter().chain(named) {
    headers.remove(name);
  }

  headers
}
