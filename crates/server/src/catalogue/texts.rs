//! An item's text in each language, and its listing.

use bmo_agency_client::{CatalogueApp, CatalogueListingEdit};
use serde_json::json;

use super::{DEFAULT_LANGUAGE, Fault, LOCALES, Reader, entry, kept_json, one, owners, publish, seen_app};
use crate::places::Ground;

// One locale's text written on the record, marked as a translation's where `machine` says so; the locale cleared where
// no title is given.
async fn write_text(
  ground: &Ground,
  company: i64,
  id: &str,
  locale: &str,
  text: Option<(&str, &str, Option<&str>)>,
  machine: bool,
) -> Result<(), Fault> {
  let company = company.to_string();
  let mut words = vec!["text", "--company", company.as_str(), id, "--locale", locale];

  match text {
    Some((title, description, details)) => {
      words.extend(["--title", title, "--description", description]);

      if let Some(details) = details {
        words.extend(["--details", details]);
      }

      if machine {
        words.push("--machine");
      }
    }
    None => words.push("--clear"),
  }

  kept_json(ground, &words).await.map(|_| ())
}

fn locale_named(locale: &str) -> Result<&'static str, Fault> {
  LOCALES
    .iter()
    .find(|(one, _)| *one == locale)
    .map(|(_, language)| *language)
    .ok_or_else(|| Fault::BadRequest(format!("{locale} is no locale: ko, en, ja or zh-CN")))
}

/// One locale's text set by the plugin's owner, its machine mark taken away; the locale cleared where no title
/// and no description are given.
pub async fn text(
  ground: &Ground,
  reader: &Reader,
  id: &str,
  locale: &str,
  title: Option<&str>,
  description: Option<&str>,
) -> Result<CatalogueApp, Fault> {
  seen_app(ground, reader, id).await?;
  locale_named(locale)?;
  owners::may_edit(ground, reader, id).await?;

  let text = match (title, description) {
    (None, None) => None,
    (title, description) => Some((title.unwrap_or_default(), description.unwrap_or_default(), None)),
  };

  write_text(ground, reader.company(), id, locale, text, false).await?;
  entry(ground, reader, id).await
}

/// What a publisher sets of a plugin's listing written on the record, with no new version.
pub async fn set_listing(
  ground: &Ground,
  reader: &Reader,
  id: &str,
  edit: &CatalogueListingEdit,
) -> Result<CatalogueApp, Fault> {
  seen_app(ground, reader, id).await?;
  owners::may_edit(ground, reader, id).await?;

  let file = publish::Staged::write(ground, "listing", &json!(edit).to_string())?;
  let company = reader.company().to_string();

  kept_json(ground, &["listing", "--company", &company, id, "--listing", &file.path()]).await?;
  entry(ground, reader, id).await
}

/// Each locale of the four the item holds no title in filled by `translate`, from the maker's title, description and
/// long description, and written with the machine mark (docs/person-nodes.md, 「Shared apps」); a locale a
/// translation wrote that lacks the long description is given it, and one whose translation fails is left out.
/// `translate` is handed the language's name and the text, and answers the translation.
pub async fn fill_languages<F, Done>(
  ground: &Ground,
  reader: &Reader,
  id: &str,
  translate: F,
) -> Result<CatalogueApp, Fault>
where
  F: Fn(&'static str, String) -> Done,
  Done: std::future::Future<Output = Result<String, String>>,
{
  let (app, view) = seen_app(ground, reader, id).await?;

  if !view.may.translate {
    return Err(Fault::Forbidden(format!("the languages of {id} are not the person's to fill")));
  }

  let own = app.language.as_deref().unwrap_or(DEFAULT_LANGUAGE);
  let long = app.listing.details.get(own);

  // A locale's text holds a title and a description, so a plugin with no one-line description has nothing to fill.
  if app.description.trim().is_empty() {
    return entry(ground, reader, id).await;
  }

  for (locale, language) in LOCALES {
    let held = app.titles.get(locale);
    let details_missing = long.is_some() && !app.listing.details.contains_key(locale);
    let ours = app.machine.iter().any(|one| one == locale);

    if app.language.as_deref() == Some(locale) || (held.is_some() && !(ours && details_missing)) {
      continue;
    }

    let filled: Result<(String, String, Option<String>), String> = async {
      let (title, description) = match held {
        Some(title) => (title.clone(), app.descriptions.get(locale).cloned().unwrap_or_default()),
        None => (
          translate(language, app.title.clone()).await?,
          translate(language, app.description.clone()).await?,
        ),
      };
      let details = match long.filter(|_| details_missing) {
        Some(long) => Some(translate(language, long.clone()).await?),
        None => None,
      };

      Ok((title, description, details))
    }
    .await;

    match filled {
      Ok((title, description, details)) => {
        let text = (title.trim(), description.trim(), details.as_deref().map(str::trim));

        write_text(ground, reader.company(), id, locale, Some(text), true).await?;
      }
      Err(why) => eprintln!("catalogue: {id} was not translated into {language}: {why}"),
    }
  }

  entry(ground, reader, id).await
}

/// The language a plugin's plain text is written in.
pub(crate) async fn language_of(ground: &Ground, company: i64, id: &str) -> Result<String, Fault> {
  let app = one(ground, company, id).await?;

  Ok(app.language.unwrap_or_else(|| DEFAULT_LANGUAGE.to_owned()))
}
