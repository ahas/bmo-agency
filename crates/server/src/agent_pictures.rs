//! The pictures of a question a run apart on Claude Code is asked (docs/own-llm.md, 「An agent answers as a
//! model」): read off the request's `data:` addresses and laid in a folder that run alone works in.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

use data_url::DataUrl;

/// One picture of a question: the file name it is read under and its bytes.
#[derive(Debug, PartialEq, Eq)]
pub struct Picture {
  pub name: String,
  pub bytes: Vec<u8>,
}

/// The picture an image part's address holds, the `nth` of its question: a `data:` address of a PNG, JPEG, WebP
/// or GIF, and none for any other, a web address among them.
pub fn picture(address: &str, nth: usize) -> Option<Picture> {
  let data = DataUrl::process(address).ok()?;
  let mime = data.mime_type();
  let ending = match (mime.type_.as_str(), mime.subtype.as_str()) {
    ("image", "png") => "png",
    ("image", "jpeg") => "jpg",
    ("image", "webp") => "webp",
    ("image", "gif") => "gif",
    _ => return None,
  };
  let (bytes, _) = data.decode_to_vec().ok()?;

  Some(Picture {
    name: format!("picture-{nth}.{ending}"),
    bytes,
  })
}

// The folders runs hold now.
static HELD: Mutex<BTreeSet<PathBuf>> = Mutex::new(BTreeSet::new());

/// One run's folder of pictures, removed with them once the run is over or let go.
///
/// The folders are named by the lowest number no run holds, so the logins' trust entries and the program's
/// records, both kept by folder, stay as few as the runs that ever stood at once.
pub(crate) struct Folder(PathBuf);

impl Folder {
  pub(crate) fn lay(under: &Path, pictures: &[Picture]) -> std::io::Result<Self> {
    let folder = {
      let mut held = HELD.lock().unwrap_or_else(PoisonError::into_inner);
      let free = (1..)
        .map(|number| under.join(format!("pictures-{number}")))
        .find(|at| !held.contains(at))
        .expect("a folder no run holds");

      held.insert(free.clone());
      Self(free)
    };

    // What a run that was killed with the server left there goes before this one reads the folder.
    let _ = std::fs::remove_dir_all(&folder.0);
    std::fs::create_dir_all(&folder.0)?;

    for picture in pictures {
      std::fs::write(folder.0.join(&picture.name), &picture.bytes)?;
    }

    Ok(folder)
  }

  pub(crate) fn path(&self) -> &Path {
    &self.0
  }
}

impl Drop for Folder {
  fn drop(&mut self) {
    let _ = std::fs::remove_dir_all(&self.0);
    HELD.lock().unwrap_or_else(PoisonError::into_inner).remove(&self.0);
  }
}
