//! Folders walked by their open handles: no link is followed and no mount entered, so nothing outside the folder
//! a walk began in is read or removed.

use std::collections::HashSet;
use std::ffi::{CStr, CString};
use std::os::fd::{AsFd, BorrowedFd, OwnedFd};
use std::path::Path;

use rustix::fs::{AtFlags, CWD, Dir, FileType, Mode, OFlags, ResolveFlags, Stat};
use rustix::io::Errno;

const DIRECTORY: OFlags =
  OFlags::RDONLY.union(OFlags::DIRECTORY).union(OFlags::NOFOLLOW).union(OFlags::CLOEXEC);

/// The folder at `path`, which is itself no link.
pub(crate) fn open(path: &Path) -> Result<OwnedFd, Errno> {
  rustix::fs::openat(CWD, path, DIRECTORY, Mode::empty())
}

/// The folder `name` directly in `parent`, on the same mount: a mounted one answers `XDEV`.
pub(crate) fn open_in(parent: BorrowedFd, name: &CStr) -> Result<OwnedFd, Errno> {
  let within = ResolveFlags::BENEATH | ResolveFlags::NO_SYMLINKS | ResolveFlags::NO_XDEV;

  rustix::fs::openat2(parent, name, DIRECTORY, Mode::empty(), within)
}

pub(crate) fn stat_in(parent: BorrowedFd, name: &CStr) -> Result<Stat, Errno> {
  rustix::fs::statat(parent, name, AtFlags::SYMLINK_NOFOLLOW)
}

pub(crate) fn is_folder(stat: &Stat) -> bool {
  FileType::from_raw_mode(stat.st_mode) == FileType::Directory
}

/// The names in a folder, read whole.
pub(crate) fn names(folder: BorrowedFd) -> Result<Vec<CString>, Errno> {
  let mut names = vec![];

  for entry in Dir::read_from(folder)? {
    let name = entry?.file_name().to_owned();

    if name.as_bytes() != b"." && name.as_bytes() != b".." {
      names.push(name);
    }
  }

  Ok(names)
}

/// The later of an entry's last change of content and of state, in seconds.
pub(crate) fn changed(stat: &Stat) -> i64 {
  stat.st_mtime.max(stat.st_ctime)
}

/// What a folder holds: its disk use, its latest change and the first thing that could not be read.
#[derive(Default)]
pub(crate) struct Measure {
  pub bytes: u64,
  pub newest: i64,
  pub fault: Option<Errno>,
  linked: HashSet<(u64, u64)>,
}

impl Measure {
  fn add(&mut self, stat: &Stat) {
    self.newest = self.newest.max(changed(stat));

    // A file of several names takes its blocks once.
    if is_folder(stat) || stat.st_nlink < 2 || self.linked.insert((stat.st_dev, stat.st_ino)) {
      self.bytes += u64::try_from(stat.st_blocks).unwrap_or(0) * 512;
    }
  }

  fn failed(&mut self, fault: Errno) {
    self.fault.get_or_insert(fault);
  }

  /// The folder and everything under it added.
  pub fn walk(&mut self, folder: BorrowedFd) {
    match rustix::fs::fstat(folder) {
      Ok(stat) => self.add(&stat),
      Err(fault) => self.failed(fault),
    }

    let entries = names(folder).unwrap_or_else(|fault| {
      self.failed(fault);
      vec![]
    });

    for name in entries {
      match stat_in(folder, &name) {
        Ok(stat) if is_folder(&stat) => match open_in(folder, &name) {
          Ok(inner) => self.walk(inner.as_fd()),
          Err(fault) => self.failed(fault),
        },
        Ok(stat) => self.add(&stat),
        // Gone between the listing and the look.
        Err(Errno::NOENT) => {}
        Err(fault) => self.failed(fault),
      }
    }
  }
}

// An entry removed from `folder`, the folder made writable where it refuses.
fn unlink(folder: BorrowedFd, name: &CStr, flags: AtFlags) -> Result<(), Errno> {
  match rustix::fs::unlinkat(folder, name, flags) {
    Err(Errno::ACCESS | Errno::PERM) => {
      let mode = Mode::from_raw_mode(rustix::fs::fstat(folder)?.st_mode);

      rustix::fs::fchmod(folder, mode | Mode::RWXU)?;
      rustix::fs::unlinkat(folder, name, flags)
    }
    other => other,
  }
}

/// Everything in `folder` removed.
pub(crate) fn empty(folder: BorrowedFd) -> Result<(), Errno> {
  for name in names(folder)? {
    if is_folder(&stat_in(folder, &name)?) {
      empty(open_in(folder, &name)?.as_fd())?;
      unlink(folder, &name, AtFlags::REMOVEDIR)?;
    } else {
      unlink(folder, &name, AtFlags::empty())?;
    }
  }

  Ok(())
}
