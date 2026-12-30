//! What the tests of agency and of the job pipeline share: the harness's own workspace binaries started for a test,
//! stand-ins for the services, the session backend and the tool host, a scratch store of a test's own with a ground
//! and rows seeded on it, and git run under a neutral author.

pub mod access;
pub mod attached;
pub mod bearers;
pub mod binary;
pub mod connections;
pub mod door;
pub mod gates;
pub mod git;
pub mod grounds;
pub mod herdr;
pub mod peers;
pub mod program;
pub mod relations;
pub mod rows;
pub mod scratch;
pub mod service;
pub mod standing;
pub mod supply;
pub mod tool_host;
pub mod wait;
pub mod wording;

use std::path::Path;

/// Agency's repository root, where the programs a test stands find the prompts and the documents.
pub fn root() -> &'static Path {
  Path::new(env!("CARGO_MANIFEST_DIR"))
    .ancestors()
    .nth(2)
    .expect("the crate stands two folders under the root")
}

/// Declares a harness's `binary` and `standing` modules over its own workspace binaries: the crate's, with the
/// functions that start a program reading the harness's binaries.
#[macro_export]
macro_rules! harness_binaries {
  ($list:expr) => {
    pub mod binary {
      static BINARIES: $crate::binary::Binaries =
        $crate::binary::Binaries::new(env!("CARGO_PKG_NAME"), $list);

      pub fn binaries() -> &'static $crate::binary::Binaries {
        &BINARIES
      }

      pub fn path(binary: &str) -> std::path::PathBuf {
        BINARIES.path(binary)
      }
    }

    #[allow(dead_code)]
    pub mod standing {
      use std::path::Path;

      use super::binary::binaries;
      use $crate::connections::Seat;
      pub use $crate::standing::*;

      pub fn stand_server(home: &Path, data: &Path, store: &str, token: &str) -> Standing {
        $crate::standing::stand_server(binaries(), home, data, store, token)
      }

      pub fn stand_server_with(
        home: &Path,
        data: &Path,
        store: &str,
        token: &str,
        variables: &[(&str, &str)],
      ) -> Standing {
        $crate::standing::stand_server_with(binaries(), home, data, store, token, variables)
      }

      pub fn stand_server_seated(
        seat: Seat,
        home: &Path,
        data: &Path,
        store: &str,
        token: &str,
        variables: &[(&str, &str)],
      ) -> Standing {
        $crate::standing::stand_server_seated(binaries(), seat, home, data, store, token, variables)
      }

      pub fn stand_pipeline(
        home: &Path,
        data: &Path,
        store: &str,
        token: &str,
        ports: (&HeldPort, u16),
        variables: &[(&str, &str)],
      ) -> Standing {
        $crate::standing::stand_pipeline(binaries(), home, data, store, token, ports, variables)
      }
    }
  };
}
