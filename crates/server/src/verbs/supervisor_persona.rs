//! `bmo-agency supervisor persona` (docs/cli.md, 「A persona from the public lists」): a persona plugin of the public
//! lists found, shown and installed from the shell for the account that will own the supervisor, through the tool
//! host's catalogue asked as the deployment's issuer.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use bmo_pocket_client::Pocket;
use bmo_pocket_client::catalogue::{CatalogueApp, CataloguePreview, CataloguePublicPage};
use clap::{Parser, Subcommand};
use policy::organisation::ORGANISATION;
use reqwest::Method;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};

use super::supervisor_add::{account_service, operator, owner_of, said, settings};
use super::{Answer, VerbError};
use crate::chain::{self, Subject};
use crate::installed_items::PERSONA;
use crate::lines::token::issuer_pocket_in;

const LIST: &str = "supervisor persona list";
const SHOW: &str = "supervisor persona show";
const ADD: &str = "supervisor persona add";

/// The language a text is printed in where the item writes it in several.
const PRINTED: &str = "en";

#[derive(Subcommand, Debug)]
pub enum PersonaVerb {
  /// The public plugins that hold a persona.
  List(ListArgs),
  /// What a repository holds and the commit it stands on; nothing is kept.
  Show(ShowArgs),
  /// A repository installed past its review, printing the names its personas are chosen by.
  Add(InstallArgs),
}

#[derive(Parser, Debug, Default)]
pub struct ListArgs {
  /// The order they are listed in.
  #[arg(long, default_value = "popular", value_parser = ["popular", "newest", "name"])]
  pub sort: String,
  /// Words each plugin listed holds.
  #[arg(long, allow_hyphen_values = true)]
  pub search: Option<String>,
  /// The account it is listed for: the one platform administrator where none is named.
  #[arg(long, value_name = "ACCOUNT")]
  pub owner: Option<i64>,
}

#[derive(Parser, Debug, Default)]
pub struct ShowArgs {
  /// The repository, as `<owner>/<name>` or its address.
  pub repository: String,
  /// The account it is shown to: the one platform administrator where none is named.
  #[arg(long, value_name = "ACCOUNT")]
  pub owner: Option<i64>,
}

#[derive(Parser, Debug, Default)]
pub struct InstallArgs {
  /// The repository, as `<owner>/<name>` or its address.
  pub repository: String,
  /// The commit `show` printed, refused where the repository stands elsewhere now.
  #[arg(long)]
  pub commit: String,
  /// The provider it is reviewed on where no supervisor stands to review it.
  #[arg(long)]
  pub provider: String,
  /// The model it is reviewed on where no supervisor stands to review it.
  #[arg(long)]
  pub model: String,
  /// That road's effort, the provider's own where none is named.
  #[arg(long)]
  pub effort: Option<String>,
  /// The account it is installed for: the one platform administrator where none is named.
  #[arg(long, value_name = "ACCOUNT")]
  pub owner: Option<i64>,
}

/// The tool host and the deployment a persona verb asks it under.
pub struct At<'a> {
  pub pocket: &'a Pocket,
  pub data_root: &'a Path,
  pub vars: &'a BTreeMap<String, String>,
}

impl At<'_> {
  // A catalogue route asked as the deployment's own call, which the review's road is taken from.
  async fn ask<T: DeserializeOwned>(
    &self,
    noun: &str,
    method: Method,
    path: &str,
    body: Option<&Value>,
  ) -> Result<T, VerbError> {
    let refused = |why: String| VerbError::Refused(format!("{noun}: {why}"));
    let reply = self
      .pocket
      .ask(method, path, body)
      .await
      .map_err(|why| refused(format!("the tool host did not answer: {why}")))?;

    if !reply.status.is_success() {
      return Err(refused(said(reply.status.as_u16(), reply.json().as_ref())));
    }

    serde_json::from_slice(&reply.body).map_err(|why| refused(format!("the answer does not read: {why}")))
  }
}

// The company the person stands in, as their chain's path for the share scope names it: its first unit.
async fn company_of(at: &At<'_>, person: i64) -> Result<i64, VerbError> {
  let unread =
    |why: String| VerbError::Refused(format!("{ADD}: the company of account {person} was not read: {why}"));
  let service = account_service(at.data_root, at.vars);
  let answer =
    chain::resolve(&service, ORGANISATION.personal_apps.share_scope.key.as_str(), Subject::Person(person))
      .await
      .map_err(|why| unread(why.to_string()))?
      .ok_or_else(|| unread("the account service holds no such person".to_owned()))?;

  chain::path_of(&answer)
    .iter()
    .find_map(|link| link.strip_prefix("unit:")?.parse().ok())
    .ok_or_else(|| unread("they stand in no company".to_owned()))
}

pub async fn list(asked: &ListArgs, at: &At<'_>) -> Result<Answer, VerbError> {
  let owner = owner_of(LIST, asked.owner, at.data_root, at.vars).await?;
  let mut lines = Vec::new();
  let mut failures = BTreeSet::new();
  let mut cursor: Option<String> = None;

  loop {
    let mut query = url::form_urlencoded::Serializer::new(String::new());

    query.append_pair("contents", PERSONA).append_pair("sort", &asked.sort);

    if let Some(search) = &asked.search {
      query.append_pair("q", search);
    }

    if let Some(cursor) = &cursor {
      query.append_pair("cursor", cursor);
    }

    let path = format!("/catalogue/{owner}/public?{}", query.finish());
    let page: CataloguePublicPage = at.ask(LIST, Method::GET, &path, None).await?;

    failures.extend(page.sources.into_iter().filter_map(|source| {
      source
        .failure
        .map(|why| format!("{LIST}: the list {} was not read: {why}", source.address))
    }));
    lines.extend(page.items.into_iter().map(|plugin| {
      format!(
        "{}\t{} stars\t{}: {}",
        plugin.repository,
        plugin.stars,
        written(&plugin.titles),
        written(&plugin.descriptions)
      )
    }));
    cursor = page.next_cursor;

    if cursor.is_none() {
      break;
    }
  }

  if lines.is_empty() {
    lines.push(format!("{LIST}: no public plugin holding a persona was found."));
  }

  lines.extend(failures);
  Ok(Answer::from(lines))
}

pub async fn show(asked: &ShowArgs, at: &At<'_>) -> Result<Answer, VerbError> {
  let owner = owner_of(SHOW, asked.owner, at.data_root, at.vars).await?;
  let body = json!({ "url": asked.repository });
  let path = format!("/catalogue/{owner}/github/preview");
  let shown: CataloguePreview = at.ask(SHOW, Method::POST, &path, Some(&body)).await?;
  let mut lines = vec![shown.repository, format!("commit {}", shown.commit)];

  lines.extend(shown.parts.iter().map(|part| {
    format!(
      "{} {}\t{}: {}",
      part.kind,
      part.name,
      written(&part.titles),
      written(&part.descriptions)
    )
  }));

  for (label, asked_for) in
    [("network", &shown.permissions.network), ("secrets", &shown.permissions.secrets)]
  {
    if !asked_for.is_empty() {
      lines.push(format!("asks for {label}: {}", asked_for.join(", ")));
    }
  }

  if !shown.memories.is_empty() {
    lines.push(format!("leaves {} memory lessons", shown.memories.len()));
  }

  lines.extend(shown.left_out.iter().map(|left| format!("left out: {} {}", left.kind, left.name)));
  Ok(Answer::from(lines))
}

pub async fn install(asked: &InstallArgs, at: &At<'_>) -> Result<Answer, VerbError> {
  let owner = owner_of(ADD, asked.owner, at.data_root, at.vars).await?;
  // The catalogue installs nothing for an administrator who names no company.
  let company = company_of(at, owner).await?;
  let mut road = json!({ "provider": asked.provider, "model": asked.model });

  if let Some(effort) = &asked.effort {
    road["effort"] = json!(effort);
  }

  let body = json!({ "url": asked.repository, "commit": asked.commit, "reviewRoad": road });
  let path = format!("/catalogue/{owner}/github/install?company={company}");
  let installed: CatalogueApp = at.ask(ADD, Method::POST, &path, Some(&body)).await?;
  let personas: Vec<String> = installed
    .parts
    .iter()
    .filter_map(|part| part.piece.as_ref().map(|piece| format!("{piece}\t{}", written(&part.titles))))
    .collect();

  if personas.is_empty() {
    return Ok(Answer::from(vec![format!(
      "{ADD}: {} is installed and holds no persona.",
      installed.name
    )]));
  }

  Ok(Answer::from(personas))
}

// A text of an item on one line, in the printed language else the first it is written in.
fn written(texts: &BTreeMap<String, String>) -> String {
  let text = texts
    .get(PRINTED)
    .or_else(|| texts.values().next())
    .map(String::as_str)
    .unwrap_or_default();

  text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// `supervisor persona` as the shell runs it.
pub async fn run(data_root: &Path, asked: &PersonaVerb) -> Result<Answer, VerbError> {
  let noun = match asked {
    PersonaVerb::List(_) => LIST,
    PersonaVerb::Show(_) => SHOW,
    PersonaVerb::Add(_) => ADD,
  };
  operator(noun, data_root)?;
  let vars = settings(data_root);
  let pocket = issuer_pocket_in(data_root, &vars)
    .ok_or_else(|| VerbError::Refused(format!("{noun}: the tool host's issuer token is not there")))?;
  let at = At {
    pocket: &pocket,
    data_root,
    vars: &vars,
  };

  match asked {
    PersonaVerb::List(asked) => list(asked, &at).await,
    PersonaVerb::Show(asked) => show(asked, &at).await,
    PersonaVerb::Add(asked) => install(asked, &at).await,
  }
}
