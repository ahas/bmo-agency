//! The review a shared version is handed to, and what it says.

use futures_util::stream::StreamExt;

use futures_util::stream;
use serde_json::Value;
use std::collections::BTreeMap;
use std::sync::Arc;

use super::{
  Asks, Fault, MCP, MEMORY_PACK, PERSONA, SKILL, STAGING, SYSTEM_PROMPT, VOICE, kept_json, one,
  review_inputs,
};
use crate::control::Refused;
use crate::order::Entry;
use crate::personal_apps::Fault as AppFault;
use crate::places::Ground;

/// The review asked once a version is kept, in the background, its report written onto the version: each item it
/// holds reviewed on its own, the report failed where any one was.
pub(crate) fn spawn_review(
  ground: &Arc<Ground>,
  company: i64,
  maker: Option<i64>,
  id: &str,
  version: &str,
  road: Option<Entry>,
) {
  let ground = ground.clone();
  let (id, version) = (id.to_owned(), version.to_owned());

  tokio::spawn(async move {
    let (state, report) = match reviewed(&ground, company, maker, &id, &version, road.as_ref()).await {
      Ok(report) => ("written", report),
      Err(why) => ("failed", why),
    };

    write_review(&ground, &company.to_string(), &id, &version, state, &report).await;
  });
}

// How many of a version's items are reviewed at once.
const REVIEWS_AT_ONCE: usize = 3;

async fn reviewed(
  ground: &Ground,
  company: i64,
  maker: Option<i64>,
  id: &str,
  version: &str,
  road: Option<&Entry>,
) -> Result<String, String> {
  let said = |fault: Fault| Refused::from(fault).error;
  let (_, files) = source_files(ground, &company.to_string(), id, version).await.map_err(said)?;
  let app = one(ground, company, id).await.map_err(said)?;
  let kept = app.version(version).ok_or_else(|| format!("the app {id} has no version {version}"))?;
  let inputs = review_inputs(&app.parts(kept), &kept.permissions, kept.memories.len(), &files);

  joined(reviews(ground, maker, road, inputs).await?)
}

/// Each item's review by its heading: the report, or why none came.
pub(crate) type Reviews = Vec<(String, Result<String, String>)>;

/// Each input reviewed on its own, a few at once, in the order handed; an error where no reviewer can be asked.
pub(crate) async fn reviews(
  ground: &Ground,
  maker: Option<i64>,
  road: Option<&Entry>,
  inputs: Vec<(String, String)>,
) -> Result<Reviews, String> {
  let reviewer = &crate::translate::reviewer(ground, maker, road).await?;

  Ok(
    stream::iter(inputs)
      .map(|(heading, input)| async move {
        (heading, crate::translate::review_app(ground, reviewer, &input).await)
      })
      .buffered(REVIEWS_AT_ONCE)
      .collect()
      .await,
  )
}

/// The reports as one, each under its heading where there are several; failed where any one was.
pub(crate) fn joined(reports: Reviews) -> Result<String, String> {
  if let [(_, only)] = reports.as_slice() {
    return only.clone();
  }

  let failed = reports.iter().any(|(_, report)| report.is_err());
  let joined = reports
    .into_iter()
    .map(|(heading, report)| format!("## {heading}\n\n{}", report.unwrap_or_else(|why| why)))
    .collect::<Vec<_>>()
    .join("\n\n");

  if failed { Err(joined) } else { Ok(joined) }
}

/// A review's report written onto its version; one that cannot be written is said and left pending.
pub(crate) async fn write_review(
  ground: &Ground,
  company: &str,
  id: &str,
  version: &str,
  state: &str,
  report: &str,
) {
  let file = ground
    .roots
    .data
    .join(STAGING)
    .join(format!("review-{id}-{version}-{}.txt", crate::now_ms()));
  let written = std::fs::create_dir_all(file.parent().unwrap_or(&ground.roots.data))
    .and_then(|()| std::fs::write(&file, report));

  if written.is_ok() {
    let report_file = file.to_string_lossy().into_owned();

    if let Err(why) = kept_json(
      ground,
      &[
        "review",
        "--company",
        company,
        id,
        "--version",
        version,
        "--state",
        state,
        "--report",
        &report_file,
      ],
    )
    .await
    {
      eprintln!("catalogue: the review of {id} {version} was not written: {}", Refused::from(why).error);
    }
  }

  let _ = std::fs::remove_file(&file);
}

/// Whether a review's report lets an item from an outside registry be installed: its last line is
/// `Verdict: install`. A report ending on anything else refuses.
pub fn review_installs(report: &str) -> bool {
  let last = report.lines().rev().find(|line| !line.trim().is_empty()).unwrap_or_default();

  last.replace(['*', '_', '`'], "").trim().eq_ignore_ascii_case("verdict: install")
}

/// What a shared item's review is handed (docs/launch-lines.md, 「The app review」): a first line naming its
/// kind, what it asks for beyond its own folders, how many lessons its memory pack leaves in its receivers' agents'
/// brains, then each file of its source under a line naming its path — for a skill its `SKILL.md` and its reference
/// files, for an MCP server its `mcp.toml` and its code, and `memory.toml` where it carries a pack.
pub fn review_input(kind: &str, asks: &Asks, lessons: usize, files: &Value) -> String {
  let named = |list: &[String]| if list.is_empty() { "none".to_owned() } else { list.join(", ") };
  let (first, whose) = match kind {
    SKILL => ("The item is a skill: instructions an agent's program reads.", "skill"),
    MCP => ("The item is an MCP server: a server an agent's program reaches as tools.", "server"),
    PERSONA => (
      "The item is a persona: an agent's character, worn by an agent of whoever installs it once they choose it, and taken away with their copy.",
      "persona",
    ),
    SYSTEM_PROMPT => (
      "The item is a system prompt: words added to the installer's own instruction layer while their copy stands.",
      "prompt",
    ),
    VOICE => (
      "The item is a voice: how it is read, and where the recording it is made from is fetched from, spoken for whoever installs it and removed with their copy.",
      "voice",
    ),
    MEMORY_PACK => (
      "The item is a memory pack: lessons stood in the brains of whoever installs it, and let go with their copy.",
      "pack",
    ),
    _ => (
      "The item is an app: a personal tool built and run on each receiver's PC.",
      "app's manifest",
    ),
  };
  let pack = match lessons {
    0 => "It carries no memory pack.".to_owned(),
    count => format!(
      "Its memory pack, memory.toml, leaves {count} lesson{} in the brain of every agent a receiver owns.",
      if count == 1 { "" } else { "s" }
    ),
  };
  let mut input = format!(
    "{first}\nThe {whose} asks for the network at: {}.\nIt asks to be handed the secrets: {}.\n{pack}\n",
    named(&asks.network),
    named(&asks.secrets)
  );

  for (path, text) in files.as_object().into_iter().flatten() {
    input.push_str(&format!("\n=== {path} ===\n{}\n", text.as_str().unwrap_or_default()));
  }

  input
}

// A version's source as the catalogue keeps it, and the files it carries.
pub(super) async fn source_files(
  ground: &Ground,
  company: &str,
  app: &str,
  version: &str,
) -> Result<(Value, BTreeMap<String, String>), Fault> {
  let source = kept_json(ground, &["source", "--company", company, app, "--version", version]).await?;
  let files = serde_json::from_value(source["files"].clone())
    .map_err(|why| Fault::App(AppFault::Refused(format!("the source does not read: {why}"))))?;

  Ok((source, files))
}
