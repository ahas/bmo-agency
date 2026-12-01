//! The road under the agency's own calls between units, as the base gives it
//! (`docs/transport.md` of bmo-app-sdk): a unit's socket where one answers beside its port on this
//! machine, its address everywhere else. What crosses the wire is the same either way.

/// A client for calls to `url`, on the road the transport gives the unit standing there.
pub fn client(url: &str) -> reqwest::Client {
  bmo_app_transport::apply(reqwest::Client::builder(), url)
    .build()
    .expect("a client with no TLS always builds")
}
