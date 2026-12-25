//! Agency's service standing on a scratch store.

use crate::scratch::Scratch;

/// Agency's service on the scratch store, its configuration read from the variables named alone.
pub fn service(scratch: &Scratch, set: &[(&str, String)]) -> agency_server::Service {
  let variables: std::collections::HashMap<String, String> =
    set.iter().map(|(name, value)| ((*name).to_owned(), value.clone())).collect();

  agency_server::Service::new(
    scratch.db().clone(),
    agency_server::config::Config::read(|name| variables.get(name).cloned()).unwrap(),
  )
}
