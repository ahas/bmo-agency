//! What the integration tests stand on: a store of the test's own, the fixed ids they name the owner and a
//! job's unit by, the writer of a stand-in program, and a systemd stand-in.

#![allow(dead_code)]

pub mod queue;

pub use agency_testing::herdr;
pub use agency_testing::program::executable;
pub use agency_testing::service::service;

use std::path::{Path, PathBuf};

pub use crate::support::scratch::Scratch;

/// The owner's user id, which is also the chat id of the owner's private chat.
pub const OWNER: i64 = 42;
/// A job's unit name.
pub const UNIT: &str = "bmo-task-1";

/// A systemd stand-in written into a folder that is the whole of a machine's PATH: it answers
/// `systemctl --user is-active` for each unit asked, `active` for a unit named on a line of `alive`
/// beside it, or for every unit while a file `all` stands beside it, and `inactive` for any other; and
/// nothing at all while a file `silent` stands beside it, as a bus it could not reach answers. The
/// folder, to put on a machine's PATH.
pub fn systemd_stand_in(folder: &Path) -> PathBuf {
  executable(
    &folder.join("systemctl"),
    r#"#!/bin/sh
here=${0%/*}
[ -e "$here/silent" ] && exit 1
shift 2
for unit in "$@"; do
  name=${unit%.service}
  state=inactive
  [ -e "$here/all" ] && state=active
  if [ -e "$here/alive" ]; then
    while IFS= read -r one; do [ "$one" = "$name" ] && state=active; done < "$here/alive"
  fi
  echo "$state"
done
"#,
  );

  folder.to_path_buf()
}
