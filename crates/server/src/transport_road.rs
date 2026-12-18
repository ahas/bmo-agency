//! The road under the agency's own calls between units, as the base gives it
//! (`docs/transport.md` of bmo-app-sdk): a unit's socket where one answers beside its port on this
//! machine, its address everywhere else. What crosses the wire is the same either way.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};

/// A client for calls to `url`, on the road the transport gives the unit standing there. One client is kept
/// for each road and handed out as a clone, so the system's certificates are read once and not at each call;
/// it keeps no idle connection, so a unit that restarts leaves none stale.
pub fn client(url: &str) -> reqwest::Client {
  static HELD: OnceLock<Mutex<HashMap<Option<PathBuf>, reqwest::Client>>> = OnceLock::new();

  let road = bmo_app_transport::socket_at(url);
  let mut held = HELD.get_or_init(Mutex::default).lock().unwrap_or_else(|poisoned| poisoned.into_inner());

  held
    .entry(road.clone())
    .or_insert_with(|| {
      let builder = reqwest::Client::builder().pool_max_idle_per_host(0);
      // The road is looked up once and the client is built for that very road, so a socket gone between the
      // look-up and the build leaves no address client kept under the socket's name.
      let builder = match &road {
        Some(socket) => builder.unix_socket(socket.as_path()),
        None => builder,
      };

      builder.build().expect("a client with no TLS always builds")
    })
    .clone()
}
