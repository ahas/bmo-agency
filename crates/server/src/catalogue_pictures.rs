//! The pictures kept to show what is read off a repository or a public list, by their SHA-256 under the data root,
//! the type beside each; the longest unread are dropped past the bound (docs/api.md, 「catalogue」).

use std::io;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use policy::catalogue::CATALOGUE;
use sha2::{Digest, Sha256};

use crate::places::Ground;

pub(crate) const SVG: &str = "image/svg+xml";

/// The types a picture is served as.
pub(crate) const TYPES: [&str; 3] = ["image/png", "image/jpeg", SVG];

// The file beside a picture that holds its type.
const TYPE: &str = "type";

fn folder(ground: &Ground) -> PathBuf {
  ground.roots.data.join(crate::catalogue::STAGING).join("pictures")
}

/// Whether a word is a SHA-256 in lower-case hex, which alone becomes a path here.
pub fn is_hash(word: &str) -> bool {
  word.len() == 64 && word.bytes().all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'))
}

// Written whole under a name of its own and moved into place, so no reader sees half a file.
async fn write(file: &Path, bytes: &[u8]) -> io::Result<()> {
  let part = file.with_extension(format!("part-{}", crate::skills::fresh_version()));

  tokio::fs::write(&part, bytes).await?;
  tokio::fs::rename(&part, file).await
}

/// Keeps a picture and answers the hash it is read by.
pub async fn keep(ground: &Ground, kind: &str, bytes: &[u8]) -> io::Result<String> {
  let folder = folder(ground);
  let sha256 = hex::encode(Sha256::digest(bytes));
  let file = folder.join(&sha256);

  tokio::fs::create_dir_all(&folder).await?;
  write(&file.with_extension(TYPE), kind.as_bytes()).await?;
  write(&file, bytes).await?;

  if let Err(why) = trim(&folder, CATALOGUE.kept_bytes).await {
    eprintln!("catalogue: the kept pictures were not trimmed: {why}");
  }

  Ok(sha256)
}

/// A kept picture's type and bytes, marked as read now.
pub async fn read(ground: &Ground, sha256: &str) -> Option<(String, Vec<u8>)> {
  if !is_hash(sha256) {
    return None;
  }

  let file = folder(ground).join(sha256);
  let kind = tokio::fs::read_to_string(file.with_extension(TYPE)).await.ok()?;
  let bytes = tokio::fs::read(&file).await.ok()?;
  let touched = std::fs::File::options()
    .write(true)
    .open(&file)
    .and_then(|held| held.set_modified(SystemTime::now()));

  if let Err(why) = touched {
    eprintln!("catalogue: the reading of a kept picture was not marked: {why}");
  }

  Some((kind, bytes))
}

/// Drops the longest unread pictures of the folder until the rest hold at most `most` bytes.
pub async fn trim(folder: &Path, most: u64) -> io::Result<()> {
  let mut entries = tokio::fs::read_dir(folder).await?;
  let mut held = Vec::new();
  let mut bytes = 0;

  while let Some(entry) = entries.next_entry().await? {
    let path = entry.path();

    if path.extension().is_some() {
      continue;
    }

    // One dropped beside this look is nothing to count.
    let Ok(metadata) = entry.metadata().await else {
      continue;
    };

    bytes += metadata.len();
    held.push((metadata.modified()?, metadata.len(), path));
  }

  held.sort();

  for (_, size, path) in held {
    if bytes <= most {
      break;
    }

    for file in [path.clone(), path.with_extension(TYPE)] {
      match tokio::fs::remove_file(&file).await {
        Err(why) if why.kind() != io::ErrorKind::NotFound => return Err(why),
        _ => {}
      }
    }

    bytes -= size;
  }

  Ok(())
}
