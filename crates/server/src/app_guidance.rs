//! The apps' pieces of the agents' prompts, read from the brain at each composition (docs/prompt-layers.md).
//! What the brain answered last is kept under the data folder and stands in while the brain does not answer,
//! so a composition is refused only where neither stands.

use std::path::{Path, PathBuf};

use bmo_brain_client::PromptLine;
use harness_machine::app_guidance::{Guidance, Piece};
use serde::{Deserialize, Serialize};

use crate::Refusal;
use crate::lines::fault;
use crate::peers::brain::ADDRESS;
use crate::places::Ground;

/// Both lines' pieces.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Read {
  pub chat: Guidance,
  pub worker: Guidance,
}

#[derive(Serialize, Deserialize)]
struct Kept {
  chat: Vec<Piece>,
  worker: Vec<Piece>,
}

impl From<Kept> for Read {
  fn from(kept: Kept) -> Self {
    Self {
      chat: Guidance(kept.chat),
      worker: Guidance(kept.worker),
    }
  }
}

fn kept_at(data: &Path) -> PathBuf {
  data.join("agency").join("app-guidance.json")
}

/// The pieces the brain answered last, none where none were kept.
pub fn kept(data: &Path) -> Option<Read> {
  let text = std::fs::read(kept_at(data)).ok()?;

  serde_json::from_slice::<Kept>(&text).ok().map(Read::from)
}

fn keep(data: &Path, answered: &Kept) {
  let path = kept_at(data);
  let written = serde_json::to_vec(answered).map_err(|why| why.to_string()).and_then(|bytes| {
    if std::fs::read(&path).is_ok_and(|standing| standing == bytes) {
      return Ok(());
    }

    path
      .parent()
      .map_or(Ok(()), agent_host::disk::private_dir)
      .and_then(|()| agent_host::disk::publish_bytes(&path, &bytes))
      .map_err(|why| why.to_string())
  });

  if let Err(why) = written {
    eprintln!("agency: the apps' guidance was not kept at {}: {why}", path.display());
  }
}

// Both lines as the brain answers them; none where no brain is deployed.
async fn answered(ground: &Ground) -> Result<Option<Kept>, String> {
  let brain = ground.peers.brain.as_ref();
  let (chat, worker) = tokio::try_join!(brain.prompts(PromptLine::Chat), brain.prompts(PromptLine::Worker))
    .map_err(|why| why.to_string())?;

  match (chat, worker) {
    (Some(chat), Some(worker)) => Ok(Some(Kept { chat, worker })),
    _ if ground.vars().get(ADDRESS.url).is_some_and(|url| !url.trim().is_empty()) => {
      Err(format!("no client could be made for the brain {} names", ADDRESS.url))
    }
    _ => Ok(None),
  }
}

/// The pieces a composition is made with: none where no brain is deployed, the brain's answer, else what it
/// answered last.
pub async fn read(ground: &Ground) -> Result<Read, Refusal> {
  let data = &ground.roots.data;

  match answered(ground).await {
    Ok(Some(answer)) => {
      keep(data, &answer);

      Ok(answer.into())
    }
    Ok(None) => Ok(Read::default()),
    Err(why) => match kept(data) {
      Some(read) => {
        eprintln!("agency: the apps' guidance is the one read last, since the brain did not answer: {why}");

        Ok(read)
      }
      None => Err(fault(format!(
        "the apps' guidance could not be read: {why}; no earlier reading is kept at {}",
        kept_at(data).display()
      ))),
    },
  }
}
