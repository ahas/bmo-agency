//! What the tools that act for the owner's supervisors on agency's server share: an entry as a manifest declares
//! it, its full name, and whether a session holds the capability it is shown for.

use crate::session::Session;

/// The namespace the entries are shown under.
pub const NAMESPACE: &str = "agency";

/// One entry: its name, title and description, and its input's schema file beside the manifest.
pub struct Entry {
  pub name: &'static str,
  pub title: &'static str,
  pub description: &'static str,
  pub input: &'static str,
}

/// An entry's full name.
pub fn full_name(name: &str) -> String {
  format!("{NAMESPACE}/{name}")
}

impl Session {
  /// Whether somebody holds the session and its record carries `capability`.
  pub fn holds(&self, capability: &str) -> bool {
    !self.holder_name.trim().is_empty() && self.capabilities.contains(capability)
  }
}
